use anyhow::Result;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;
use tar::Builder;

use crate::model::{load_domain_model, DomainModel};
use crate::paths::resolve_root;

fn add_bytes<W: Write>(tar: &mut Builder<W>, path: &str, data: &[u8]) -> Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, path, data)?;
    Ok(())
}

/// `text` as a double-quoted YAML scalar that reads back as `text` (#2848).
///
/// Not the YAML library's own writer, which leaves a plain word bare: a manifest is quoted
/// throughout, and one that needs no escape keeps the bytes it always had. The escapes are the
/// ones JSON and YAML share.
fn quoted(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // What YAML does not count as printable, and the line breaks YAML 1.1 folds.
            c if c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
                ) =>
            {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// [`quoted`], and `null` for a field the manifest states it has no value for.
fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_string(), quoted)
}

/// Serialize `model` into the `.yiz` bundle format and return the raw bytes.
///
/// This function is **pure**: it reads no files and has no side effects.
/// All disk I/O happens in [`load_domain_model`] before this is called.
///
/// # Bundle layout (version 1)
///
/// The output is a gzip-compressed tar archive:
///
/// ```text
/// manifest.yml          provenance + counts (see fields below)
/// corpus/<name>.ont.yml class schema files
/// corpus/<class>/<name>.yml instance files, each at its path under the corpus directory
/// skills/<name>.md      skill markdown files
/// decisions/<name>.yml  decision record files
/// roles/<role>/<path>   every file of every role: role.toml, fixtures, judges, measures
/// index/corpus.md       rendered instance table
/// index/graph.md        graph integrity check report
/// index/decisions.md    rendered decisions table
/// index/skills.md       rendered skills table
/// index/corpus.arrow    Arrow IPC for the WASM web shell (if index present)
/// index/meta.json       vector index metadata (if index present)
/// index/embed.config.json embedding reproducibility contract (if index present)
/// ```
///
/// ## `manifest.yml` fields
///
/// | Field                | Type    | Description                                   |
/// |----------------------|---------|-----------------------------------------------|
/// | `bundle_version`     | string  | Format version ("1"). Bumped on breaking change|
/// | `commit`             | string  | Short SHA of HEAD at bundle time               |
/// | `genesis`            | string? | ISO date of the first commit; `null` in a projection |
/// | `genesis_hash`       | string? | Full SHA of the first commit, or `null`       |
/// | `corpus_id`          | string? | The name the corpus is published under (RFC-0064 §2.2) |
/// | `public_base`        | string? | The base the corpus declares; absent when it has none (#2568) |
/// | `generated_at`       | integer | Unix timestamp (seconds) of bundle creation   |
/// | `domain`             | string  | Domain name extracted from the genesis commit |
/// | `classes`            | integer | Count of `.ont.yml` schema files              |
/// | `instances`          | integer | Count of corpus instance files                |
/// | `skills`             | integer | Count of skill files                          |
/// | `decisions`          | integer | Count of decision files                       |
/// | `vector_index_model` | string? | Embedding model name, or `null` if no index   |
///
/// Every string is double-quoted, with what YAML would misread escaped ([`quoted`]).
///
/// ## Versioning policy
///
/// `bundle_version` is incremented **only on breaking changes**:
/// removing a field, renaming a field, changing a field's type, or removing a
/// file from the archive layout. Adding new fields or new archive entries is
/// non-breaking. Consumers MUST ignore unknown fields and unknown archive paths.
///
/// The reader refuses a version it does not know and names the value it read
/// ([`crate::deps::extract_bundle`]). Incrementing the number is therefore what stops an
/// older binary from unpacking a later format.
///
/// `genesis_hash` is the first field added under that policy, and it is why the policy
/// needs a second half: a *new consumer* reading it meets bundles produced before it
/// existed, and those carry no such field. **Absence means unidentified — never zero, and
/// never a shared constant.** A constant would be the same string for every bundle that
/// predates the field, which is the conflation the value exists to prevent (RFC-0032 §2).
/// So the version stays `"1"` — nothing that could read a bundle before can fail to read
/// one now — and the burden is on the reader to have an answer for `None`.
///
/// `roles/` is the first entry added under it (RFC-0079 §11). A reader from before it skips
/// the entry and still unpacks the corpus; a reader after it meets older bundles with no
/// `roles/`, and their corpus is a subject only, never a rule layer.
pub(crate) fn render_bundle(model: &DomainModel) -> Result<Vec<u8>> {
    let p = &model.provenance;
    let index_model = model
        .index
        .as_ref()
        .map(|idx| idx.meta["model_name"].as_str().unwrap_or("unknown"));

    // `genesis` is a date, and two corpora created on one day share it — so it can order
    // bundles and cannot identify them. `genesis_hash` is the field that can: the first
    // commit's full hash, fixed at genesis and unrenameable. `null` rather than a placeholder
    // for a tree with no root commit; the versioning note above says why absence must stay
    // absent.
    //
    // A projection has no genesis of its own: its root commit is the host repository's, which
    // every site the producer projects there shares (RFC-0064 §2.2). Both genesis fields are
    // `null` for one, and `corpus_id` is the field that names it. Written in both modes, so a
    // reader that has it never needs the fallback.
    let (genesis, genesis_hash) = match &p.generated_by {
        Some(_) => (None, None),
        None => (Some(p.genesis.as_str()), p.genesis_hash.as_deref()),
    };

    // Written only where there is one, so a corpus that declares none has the manifest it had.
    let public_base_line = match &p.public_base {
        Some(base) => format!("public_base: {}\n", quoted(base)),
        None => String::new(),
    };

    let manifest = format!(
        "bundle_version: {}\n\
         commit: {}\n\
         genesis: {}\n\
         genesis_hash: {}\n\
         corpus_id: {}\n\
         {public_base_line}\
         generated_at: {}\n\
         domain: {}\n\
         classes: {}\n\
         instances: {}\n\
         skills: {}\n\
         decisions: {}\n\
         vector_index_model: {}\n",
        quoted(crate::deps::BUNDLE_VERSION),
        quoted(&p.commit),
        quoted_or_null(genesis),
        quoted_or_null(genesis_hash),
        quoted_or_null(p.corpus_id.as_deref()),
        p.generated_at,
        quoted(&p.domain),
        model.classes.len(),
        model.instances.len(),
        model.skills.len(),
        model.decisions.len(),
        quoted_or_null(index_model),
    );

    let gz = GzEncoder::new(Vec::new(), Compression::default());
    let mut tar = Builder::new(gz);

    add_bytes(&mut tar, "manifest.yml", manifest.as_bytes())?;

    for cls in &model.classes {
        add_bytes(&mut tar, &format!("corpus/{}", cls.filename), &cls.content)?;
    }
    for inst in &model.instances {
        add_bytes(&mut tar, &format!("corpus/{}", inst.rel), &inst.content)?;
    }
    for skill in &model.skills {
        add_bytes(
            &mut tar,
            &format!("skills/{}", skill.filename),
            &skill.content,
        )?;
    }
    for decision in &model.decisions {
        add_bytes(
            &mut tar,
            &format!("decisions/{}", decision.filename),
            &decision.content,
        )?;
    }
    for role in &model.roles {
        add_bytes(&mut tar, &format!("roles/{}", role.rel), &role.content)?;
    }

    add_bytes(
        &mut tar,
        "index/corpus.md",
        model.rendered.corpus_index.as_bytes(),
    )?;
    add_bytes(
        &mut tar,
        "index/graph.md",
        model.rendered.graph_check.as_bytes(),
    )?;
    add_bytes(
        &mut tar,
        "index/decisions.md",
        model.rendered.decisions_log.as_bytes(),
    )?;
    add_bytes(
        &mut tar,
        "index/skills.md",
        model.rendered.skills_index.as_bytes(),
    )?;

    if let Some(idx) = &model.index {
        add_bytes(&mut tar, "index/corpus.arrow", &idx.arrow_ipc)?;
        add_bytes(&mut tar, "index/meta.json", &idx.meta_raw)?;
        if let Some(cfg) = &idx.embed_config {
            add_bytes(
                &mut tar,
                "index/embed.config.json",
                &serde_json::to_vec_pretty(cfg)?,
            )?;
        }
    }

    let gz = tar.into_inner()?;
    Ok(gz.finish()?)
}

/// Bundle ontology, corpus, skills, decisions, and vector index into `.yidam/bundle.yiz`.
///
/// Backwards-compatible entry point; `yidam export --format bundle` is the canonical form.
pub fn bundle(root: Option<&std::path::Path>) -> Result<()> {
    let root = resolve_root(root)?;
    // The same gate `run_export` applies, because this is the same operation reached by an
    // older name. Without it the two disagreed: `export --format bundle` created `.yidam/`
    // and wrote an empty bundle into a directory that was not a corpus, while this exited 1
    // with `No such file or directory (os error 2)` — not a refusal, just the write failing
    // for want of a parent directory, naming neither the path nor the cause.
    crate::paths::require_yidam_repo(&root)?;
    super::export::ExportFormat::Bundle.clear(&root)?;
    crate::public_base::warn_if_unusable(&root);
    let model = load_domain_model(&root)?.local_index_only();
    let bytes = render_bundle(&model)?;

    let output = root.join(".yidam").join("bundle.yiz");
    std::fs::write(&output, &bytes)?;

    let index_note = if model.index.is_some() {
        " + vector index"
    } else {
        " (no vector index — run `yidam index build` first)"
    };
    println!(
        "Bundle written: {} classes, {} instances, {} skills, {} decisions{index_note}, \
         {} bytes → {}",
        model.classes.len(),
        model.instances.len(),
        model.skills.len(),
        model.decisions.len(),
        bytes.len(),
        output.display(),
    );
    Ok(())
}

/// `yidam bundle`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct BundleArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl BundleArgs {
    /// Run `yidam bundle` as these arguments ask.
    pub fn run(self) -> Result<()> {
        bundle(self.root.as_deref())
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::BundleArgs;

    #[derive(Parser)]
    struct BundleArgsHarness {
        #[command(flatten)]
        args: BundleArgs,
    }

    fn bundle_args(argv: &[&str]) -> Result<BundleArgs, clap::Error> {
        BundleArgsHarness::try_parse_from(std::iter::once("bundle").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn bundle_declares_root_alone() {
        assert_eq!(
            crate::cmd::args::declared::<BundleArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
    }

    #[test]
    fn bundle_bare_reads_here() {
        assert!(bundle_args(&[]).unwrap().root.as_deref().is_none());
    }

    #[test]
    fn bundle_root_lands_in_its_field() {
        let a = bundle_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn bundle_takes_no_format_and_no_positional() {
        let e = bundle_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
        let e = bundle_args(&["there"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed_config::EmbedConfig;
    use crate::model::{IndexData, Provenance, RenderedViews};
    use flate2::read::GzDecoder;
    use std::io::Read;

    fn minimal_model(index: Option<IndexData>) -> DomainModel {
        DomainModel {
            classes: vec![],
            instances: vec![],
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index,
            provenance: crate::model::test_provenance(),
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    fn archive_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut archive = tar::Archive::new(GzDecoder::new(bytes));
        archive
            .entries()
            .unwrap()
            .map(|e| {
                let mut e = e.unwrap();
                let path = e.path().unwrap().to_string_lossy().into_owned();
                let mut data = Vec::new();
                e.read_to_end(&mut data).unwrap();
                (path, data)
            })
            .collect()
    }

    #[test]
    fn bundle_includes_embed_config_when_present() {
        let cfg = EmbedConfig::for_fastembed_model(
            "Xenova/all-MiniLM-L6-v2",
            384,
            "onnx/model_quantized.onnx",
            "AllMiniLML6V2Q",
        );
        let index = IndexData {
            arrow_ipc: b"stub".to_vec(),
            tonpa_ipc: None,
            meta_raw: b"{}".to_vec(),
            meta: serde_json::json!({}),
            source: crate::index_source::IndexSource::Local,
            dir: std::path::PathBuf::new(),
            embed_config: Some(cfg.clone()),
        };
        let bytes = render_bundle(&minimal_model(Some(index))).unwrap();

        let entries = archive_entries(&bytes);
        let (_, data) = entries
            .iter()
            .find(|(p, _)| p == "index/embed.config.json")
            .expect("bundle should contain index/embed.config.json");
        let parsed: EmbedConfig = serde_json::from_slice(data).unwrap();
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn bundle_omits_embed_config_when_absent() {
        let index = IndexData {
            arrow_ipc: b"stub".to_vec(),
            tonpa_ipc: None,
            meta_raw: b"{}".to_vec(),
            meta: serde_json::json!({}),
            source: crate::index_source::IndexSource::Local,
            dir: std::path::PathBuf::new(),
            embed_config: None,
        };
        let bytes = render_bundle(&minimal_model(Some(index))).unwrap();

        let entries = archive_entries(&bytes);
        assert!(entries.iter().any(|(p, _)| p == "index/corpus.arrow"));
        assert!(!entries.iter().any(|(p, _)| p == "index/embed.config.json"));
    }

    fn manifest_of(model: &DomainModel) -> String {
        let bytes = render_bundle(model).unwrap();
        let (_, data) = archive_entries(&bytes)
            .into_iter()
            .find(|(p, _)| p == "manifest.yml")
            .expect("every bundle carries a manifest");
        String::from_utf8(data).unwrap()
    }

    /// RFC-0032 §4.5 and the addressing plan's decision C both say a consumer can tell two
    /// corpora apart "using the genesis digest each manifest already carries". Until #781 no
    /// manifest carried one — `genesis` is an ISO *date*, which two corpora created on one day
    /// share. Asserted through the decoder rather than by substring, so the field a reader
    /// gets is the field the writer wrote.
    #[test]
    fn the_manifest_carries_the_genesis_hash_a_reader_can_decode() {
        let model = DomainModel {
            provenance: Provenance {
                genesis_hash: Some("da4eeb36530f1111222233334444555566667777".into()),
                ..crate::model::test_provenance()
            },
            ..minimal_model(None)
        };
        let manifest = manifest_of(&model);
        assert_eq!(
            crate::deps::parse_manifest(&manifest)
                .genesis_hash
                .as_deref(),
            Some("da4eeb36530f1111222233334444555566667777")
        );
        assert!(
            manifest.contains("genesis: \"2026-01-01\""),
            "the date is still its own field, not replaced:\n{manifest}"
        );
    }

    /// #2568: the base is in the manifest where the corpus declares one, and a corpus that
    /// declares none has the manifest it always had.
    #[test]
    fn the_manifest_carries_a_declared_public_base_and_no_empty_one() {
        let model = DomainModel {
            provenance: Provenance {
                public_base: Some("https://c.example.org".into()),
                ..crate::model::test_provenance()
            },
            ..minimal_model(None)
        };
        assert_eq!(
            crate::deps::parse_manifest(&manifest_of(&model))
                .public_base
                .as_deref(),
            Some("https://c.example.org")
        );
        assert!(!manifest_of(&minimal_model(None)).contains("public_base"));
    }

    /// A tree with no root commit has no identity, and the manifest says so rather than
    /// standing in a placeholder. A constant here would be the same string for every such
    /// bundle, which is the conflation RFC-0032 §2 is about — so absence has to survive the
    /// round trip as absence.
    #[test]
    fn a_corpus_with_no_root_commit_writes_a_null_that_reads_back_absent() {
        let manifest = manifest_of(&minimal_model(None));
        assert!(
            manifest.contains("genesis_hash: null"),
            "expected an explicit null:\n{manifest}"
        );
        assert_eq!(crate::deps::parse_manifest(&manifest).genesis_hash, None);
    }

    /// Text a string field of the manifest may hold, by what YAML would make of it (#2848).
    fn awkward() -> Vec<String> {
        let mut texts: Vec<String> = [
            "the \"river\" survey",
            r"a \q b",
            r"ends in \",
            "rivers: a survey",
            "two\nlines\r\n\tand a tab",
            "- item",
            "# comment",
            "a # comment",
            "@home",
            "trailing ",
            " leading",
            "",
            "null",
            "42",
            "Überfluß — 川の調査 🏞",
            "it's {a: [b, *c, &d]} %e `f` |g >h",
            "\u{0}\u{1b}\u{7f}\u{80}\u{85}\u{9f}\u{a0}\u{2028}\u{2029}\u{feff}\u{fffe}\u{ffff}",
            "\u{feff}first",
        ]
        .map(String::from)
        .to_vec();
        texts.push("a long \"subject\" ".repeat(20_000));
        texts
    }

    /// #2848: every string field reads back as it was, whatever it holds. A genesis subject is
    /// the producer's prose and cannot be changed afterwards.
    #[test]
    fn every_string_field_of_the_manifest_reads_back_as_written() {
        for text in awkward() {
            let shown: String = text.chars().take(60).collect();
            let index = IndexData {
                arrow_ipc: b"stub".to_vec(),
                tonpa_ipc: None,
                meta_raw: b"{}".to_vec(),
                meta: serde_json::json!({ "model_name": text }),
                source: crate::index_source::IndexSource::Local,
                dir: std::path::PathBuf::new(),
                embed_config: None,
            };
            let model = DomainModel {
                provenance: Provenance {
                    commit: text.clone(),
                    genesis: text.clone(),
                    domain: text.clone(),
                    generated_at: 1,
                    genesis_hash: Some(text.clone()),
                    corpus_id: Some(text.clone()),
                    generated_by: None,
                    public_base: Some(text.clone()),
                },
                ..minimal_model(Some(index))
            };
            let (read, why) = crate::deps::parse_manifest_reporting(&manifest_of(&model));
            assert_eq!(why, None, "{shown:?}");
            for (field, value) in [
                ("commit", read.commit),
                ("genesis", read.genesis),
                ("domain", read.domain),
                ("genesis_hash", read.genesis_hash),
                ("corpus_id", read.corpus_id),
                ("public_base", read.public_base),
                ("vector_index_model", read.vector_index_model),
            ] {
                assert!(value.as_ref() == Some(&text), "{field} of {shown:?}");
            }
            assert_eq!(read.instances, Some(0), "{shown:?}");
        }
    }

    /// The bytes of an ordinary manifest, which #2848 did not move.
    #[test]
    fn an_ordinary_manifest_keeps_its_bytes() {
        let index = IndexData {
            arrow_ipc: b"stub".to_vec(),
            tonpa_ipc: None,
            meta_raw: b"{}".to_vec(),
            meta: serde_json::json!({ "model_name": "BAAI/bge-small-en-v1.5" }),
            source: crate::index_source::IndexSource::Local,
            dir: std::path::PathBuf::new(),
            embed_config: None,
        };
        let model = DomainModel {
            provenance: Provenance {
                domain: "Überfluß: it's a survey".into(),
                genesis_hash: Some("da4eeb36530f".into()),
                corpus_id: Some("da4eeb36530f".into()),
                public_base: Some("https://c.example.org".into()),
                ..crate::model::test_provenance()
            },
            ..minimal_model(Some(index))
        };
        assert_eq!(
            manifest_of(&model),
            "bundle_version: \"1\"\n\
             commit: \"abc1234\"\n\
             genesis: \"2026-01-01\"\n\
             genesis_hash: \"da4eeb36530f\"\n\
             corpus_id: \"da4eeb36530f\"\n\
             public_base: \"https://c.example.org\"\n\
             generated_at: 1780000000\n\
             domain: \"Überfluß: it's a survey\"\n\
             classes: 0\n\
             instances: 0\n\
             skills: 0\n\
             decisions: 0\n\
             vector_index_model: \"BAAI/bge-small-en-v1.5\"\n"
        );
        assert_eq!(
            manifest_of(&minimal_model(None)),
            "bundle_version: \"1\"\n\
             commit: \"abc1234\"\n\
             genesis: \"2026-01-01\"\n\
             genesis_hash: null\n\
             corpus_id: null\n\
             generated_at: 1780000000\n\
             domain: \"test-domain\"\n\
             classes: 0\n\
             instances: 0\n\
             skills: 0\n\
             decisions: 0\n\
             vector_index_model: null\n"
        );
    }

    /// The manifest is written line by line, so "it parses" is not a given for any field added
    /// to it. Both spellings of the new field, held to the whole document decoding.
    #[test]
    fn the_manifest_is_wellformed_yaml_either_way() {
        for model in [
            minimal_model(None),
            DomainModel {
                provenance: Provenance {
                    genesis_hash: Some("da4eeb36530f".into()),
                    ..crate::model::test_provenance()
                },
                ..minimal_model(None)
            },
        ] {
            let manifest = manifest_of(&model);
            let value: yidam_core::yaml::Value = yidam_core::yaml::from_str(&manifest)
                .unwrap_or_else(|e| panic!("manifest is not YAML: {e}\n{manifest}"));
            assert_eq!(value["bundle_version"].as_str(), Some("1"));
            assert_eq!(value["domain"].as_str(), Some("test-domain"));
        }
    }

    /// A projection's manifest names it by its declared id and claims no genesis: the host's
    /// root commit is shared by every site the producer projects there (RFC-0064 §2.2).
    #[test]
    fn a_projection_s_manifest_carries_its_id_and_no_genesis() {
        let model = DomainModel {
            provenance: Provenance {
                genesis_hash: Some("da4eeb36530f1111222233334444555566667777".into()),
                corpus_id: Some("3f9c2a71b0de".into()),
                generated_by: Some("site mirror".into()),
                ..crate::model::test_provenance()
            },
            ..minimal_model(None)
        };
        let manifest = manifest_of(&model);
        let decoded = crate::deps::parse_manifest(&manifest);
        assert_eq!(decoded.corpus_id.as_deref(), Some("3f9c2a71b0de"));
        assert_eq!(decoded.genesis_hash, None, "{manifest}");
        assert_eq!(decoded.genesis, None, "{manifest}");
    }

    /// What a bundle packs is what a private path is compared with (#2666). `vault push`, the
    /// release gate and `export` all read that list, and it had neither roles nor the index.
    ///
    /// Every `.yidam/` directory of the fixture holds a word of its own, so a directory whose
    /// text comes out under another one's name is caught too.
    #[test]
    fn the_list_a_private_path_is_compared_with_is_what_a_bundle_packs() {
        use crate::vault::{derived_sources, Derived};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let word = |dir: &str| format!("canary-{dir}-end");
        for (dir, file, text) in [
            ("corpus", "note.ont.yml", "class: note\nlabel: WORD\n"),
            (
                "corpus",
                "note/a.yml",
                "class: note\nlabel: WORD\nlinks:\n  - target: ../../catalog/c.md\n    relationship: cites\n",
            ),
            ("catalog", "c.md", "---\nname: WORD\n---\nWORD\n"),
            (
                "skills",
                "s.md",
                "---\nname: s\ndescription: WORD\n---\n# S\n",
            ),
            ("decisions", "d.yml", "id: d\ntitle: WORD\n"),
            ("roles", "critic/role.toml", "name = \"WORD\"\n"),
            ("index", "corpus.arrow", "WORD"),
            ("index", "meta.json", "{\"model_name\": \"WORD\"}"),
            ("asks", "a.yml", "WORD"),
            ("bench", "b.yml", "WORD"),
            ("computed", "c.json", "WORD"),
            ("constitution", "c.md", "WORD"),
            ("embeddings", "note/a.json", "WORD"),
            ("policy", "p.rego", "# WORD"),
            ("sangha", "s.md", "WORD"),
            ("sources", "s.toml", "# WORD"),
            ("warehouse", "w.toml", "# WORD"),
        ] {
            let at = root.join(".yidam").join(dir).join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text.replace("WORD", &word(dir))).unwrap();
        }
        let model = load_domain_model(root).unwrap();
        // No `..`: a kind of material added to a bundle stops here until the fixture holds one.
        let DomainModel {
            classes,
            instances,
            skills,
            decisions,
            roles,
            index,
            provenance: _,
            rendered: _,
        } = &model;
        assert!(!classes.is_empty() && !instances.is_empty() && !skills.is_empty());
        assert!(!decisions.is_empty() && !roles.is_empty() && index.is_some());

        let entries = archive_entries(&render_bundle(&model).unwrap());
        let mut packed: std::collections::BTreeSet<String> = entries
            .iter()
            .filter_map(|(path, _)| Some(format!(".yidam/{}", path.split_once('/')?.0)))
            .collect();
        for dir in std::fs::read_dir(root.join(".yidam")).unwrap() {
            let dir = dir.unwrap().file_name().into_string().unwrap();
            let word = word(&dir);
            let holds = |d: &[u8]| d.windows(word.len()).any(|w| w == word.as_bytes());
            if entries.iter().any(|(_, data)| holds(data)) {
                packed.insert(format!(".yidam/{dir}"));
            }
        }
        // No file of the catalog is packed. The rows of a real index carry its text, and this
        // index is not a real one. See `derived_sources`.
        packed.insert(".yidam/catalog".to_string());

        let listed = derived_sources(Derived::Bundle);
        assert_eq!(packed, listed.iter().map(|s| s.to_string()).collect());
    }

    /// The corpus index in a bundle is read from where it sits, `index/corpus.md`, and each
    /// link in it resolves to an instance the same bundle carries at `corpus/<class>/<file>`.
    ///
    /// Built through [`load_domain_model`] and [`render_bundle`] and not through the renderer
    /// alone, because the prefix the links carry is chosen where the model is loaded.
    #[test]
    fn every_link_in_the_bundles_corpus_index_resolves_to_an_instance_in_the_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let corpus = root.join(".yidam").join("corpus");
        for (class, name) in [("reach", "alpha"), ("basin", "beta")] {
            std::fs::create_dir_all(corpus.join(class)).unwrap();
            std::fs::write(
                corpus.join(class).join(format!("{name}.yml")),
                format!("class: {class}\nlabel: {name}\n"),
            )
            .unwrap();
        }

        let entries = archive_entries(&render_bundle(&load_domain_model(root).unwrap()).unwrap());
        let (_, index) = entries
            .iter()
            .find(|(p, _)| p == "index/corpus.md")
            .expect("the bundle carries its corpus index at index/corpus.md");
        let index = String::from_utf8(index.clone()).unwrap();

        let mut resolved = Vec::new();
        for line in index.lines() {
            let Some(open) = line.find("](") else {
                continue;
            };
            let rest = &line[open + 2..];
            let target = &rest[..rest.find(')').unwrap()];
            // What a markdown client does: the link is relative to the directory the index is in.
            let from_bundle_root = target
                .strip_prefix("../")
                .unwrap_or_else(|| panic!("{target:?} points inside index/, not out of it"));
            assert!(
                entries.iter().any(|(p, _)| p == from_bundle_root),
                "{target:?} names no file in the bundle; it holds {:?}",
                entries.iter().map(|(p, _)| p).collect::<Vec<_>>()
            );
            resolved.push(from_bundle_root.to_string());
        }
        resolved.sort();
        assert_eq!(
            resolved,
            ["corpus/basin/beta.yml", "corpus/reach/alpha.yml"]
        );
    }

    /// #1637: a bundle carries each node below its class directory at its own path, so the two
    /// `x` nodes are two files and not one written twice, and the dependency reader names each
    /// node it unpacks by the id the producing corpus has for it.
    #[test]
    fn a_nested_node_survives_the_round_trip_through_a_dependency() {
        use crate::model::nested_fixture;

        let bytes = render_bundle(&nested_fixture::model()).unwrap();
        let mut corpus: Vec<String> = archive_entries(&bytes)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| p.starts_with("corpus/"))
            .collect();
        corpus.sort();
        assert_eq!(
            corpus,
            nested_fixture::IDS.map(|id| format!("corpus/{id}.yml")),
        );

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        crate::deps::extract_bundle(&bytes, &crate::paths::tonpa_dir(root).join("dep")).unwrap();
        crate::deps::test_lock::lock(root, &["dep"]);
        let nodes = crate::model::dependency_nodes(root, "dep").unwrap();
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, nested_fixture::IDS);
        let classes: Vec<&str> = nodes.iter().map(|n| n.class.as_str()).collect();
        assert_eq!(classes, ["a", "a", "a", "c"]);
        assert_eq!(nodes[0].links, [("a/b/y".to_string(), "cites".to_string())]);
    }
    /// RFC-0079 §11: a role travels in the bundle under `roles/`, lands beside the corpus
    /// where a rule layer reads it, and a reader that knows nothing of roles still reads the
    /// corpus out of the same archive.
    #[test]
    fn a_role_travels_in_the_bundle_and_the_corpus_still_reads() {
        use crate::model::{nested_fixture, RoleFile};

        let mut model = nested_fixture::model();
        model.roles = vec![
            RoleFile {
                rel: "court/role.toml".into(),
                content: b"subject = \"x\"\n".to_vec(),
            },
            RoleFile {
                rel: "court/fixtures/one.toml".into(),
                content: b"# fixture\n".to_vec(),
            },
        ];
        let bytes = render_bundle(&model).unwrap();
        let mut roles: Vec<String> = archive_entries(&bytes)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| p.starts_with("roles/"))
            .collect();
        roles.sort();
        assert_eq!(
            roles,
            ["roles/court/fixtures/one.toml", "roles/court/role.toml"]
        );

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dest = crate::paths::tonpa_dir(root).join("dep");
        crate::deps::extract_bundle(&bytes, &dest).unwrap();
        assert_eq!(
            std::fs::read(dest.join("roles/court/role.toml")).unwrap(),
            b"subject = \"x\"\n"
        );
        crate::deps::test_lock::lock(root, &["dep"]);
        let nodes = crate::model::dependency_nodes(root, "dep").unwrap();
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, nested_fixture::IDS);
    }
}
