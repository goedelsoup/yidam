use anyhow::{Context as _, Result};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;
use tar::Builder;

use super::yaml_text::quoted;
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

/// [`quoted`], and `null` for a field the manifest states it has no value for.
fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_string(), quoted)
}

/// Every file a bundle copies, by its path in the archive. The same path below `.yidam/` is
/// where it was read.
fn copied(model: &DomainModel) -> Vec<(String, &[u8])> {
    let mut out: Vec<(String, &[u8])> = Vec::new();
    for cls in &model.classes {
        out.push((format!("corpus/{}", cls.filename), &cls.content));
    }
    for inst in &model.instances {
        out.push((format!("corpus/{}", inst.rel), &inst.content));
    }
    for skill in &model.skills {
        out.push((format!("skills/{}", skill.filename), &skill.content));
    }
    for decision in &model.decisions {
        out.push((
            format!("decisions/{}", decision.filename),
            &decision.content,
        ));
    }
    for role in &model.roles {
        out.push((format!("roles/{}", role.rel), &role.content));
    }
    out
}

/// Whether a file at `path` is one [`copied`] takes, by its name alone.
///
/// By name because a file removed since `HEAD` is on no disk to be walked, and a bundle without
/// it is not what `HEAD` holds. `copies_names_the_files_a_bundle_copies` holds it to the walks.
fn copies(path: &str) -> bool {
    let Some((dir, rel)) = path
        .strip_prefix(".yidam/")
        .and_then(|below| below.split_once('/'))
    else {
        return false;
    };
    let nested = rel.contains('/');
    let is = |ext: &str| {
        std::path::Path::new(rel)
            .extension()
            .is_some_and(|x| x == ext)
    };
    match dir {
        "corpus" if rel.ends_with(".ont.yml") => !nested,
        "corpus" => nested && is("yml"),
        "skills" => !nested && is("md") && rel != "README.md",
        "decisions" => !nested && is("yml"),
        "roles" => nested && !crate::walk::has_dot_part(rel),
        _ => false,
    }
}

/// Whether a bundle may copy a file from below `dir`, which has no `/` after it.
fn copies_below(dir: &str) -> bool {
    matches!(
        dir,
        ".yidam" | ".yidam/corpus" | ".yidam/skills" | ".yidam/decisions" | ".yidam/roles"
    ) || copies(&format!("{dir}/x.yml"))
}

/// Whether `path` is in a git directory below `.yidam`, from which a bundle copies nothing. Git
/// lists the files of a bare repository as it does any others.
fn in_git_dir(root: &std::path::Path, path: &str) -> bool {
    std::path::Path::new(path)
        .ancestors()
        .take_while(|at| *at != std::path::Path::new(".yidam"))
        .filter(|at| !at.as_os_str().is_empty())
        .any(|at| crate::walk::is_git_dir(&root.join(at)))
}

/// The files of a bundle of `root` that the commit its manifest names does not hold as the
/// bundle has them (#2853). None where there is no commit to name.
///
/// Not the vector index, which is built from the corpus and which a repository normally ignores.
///
/// It is git's answer, and git compares a file with the index as well as with `HEAD`. So an edit
/// staged and then undone on disk is here, as are a change of mode alone and a file untracked with
/// `rm --cached`, though the bundle holds the bytes `HEAD` does. A repository inside this one is
/// here whole. `not_in_head` says what git does not see.
fn uncommitted(root: &std::path::Path, model: &DomainModel) -> Result<Vec<String>> {
    if model.provenance.commit == crate::git::UNKNOWN_COMMIT {
        return Ok(Vec::new());
    }
    let changed = super::operational::not_in_head(root, &[".yidam"])
        .context("asking git whether the files to bundle are committed")?;
    Ok(changed
        .into_iter()
        .filter(|path| match path.strip_suffix('/') {
            Some(dir) => copies_below(dir),
            None => copies(path),
        })
        .filter(|path| !in_git_dir(root, path))
        .collect())
}

/// Whether a bundle of `root` holds anything its commit does not, said on stderr where it does.
pub(super) fn warn_if_uncommitted(root: &std::path::Path, model: &DomainModel) -> Result<bool> {
    const NAMED: usize = 5;
    let files = uncommitted(root, model)?;
    if files.is_empty() {
        return Ok(false);
    }
    let more = match files.len().saturating_sub(NAMED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let named: Vec<&str> = files.iter().take(NAMED).map(String::as_str).collect();
    crate::stderr::log_line!(
        "warning: the bundle is built over uncommitted edits, so commit {} does not hold its \
         contents: {}{more}. Its manifest.yml says `uncommitted: true`.",
        model.provenance.commit,
        named.join(", "),
    );
    Ok(true)
}

/// The flag that accepts a bundle [`refuse_uncommitted`] would refuse, as each command spells it.
const ALLOW_UNCOMMITTED: &str = "--allow-uncommitted";

/// Why the bundle at `root` may not be sent, where it says that its commit does not hold its
/// contents (#2899). `None` where it does not say so, and where there is no bundle.
///
/// `vault push --bundle` and `policy gate disclose/derived --kind bundle` ask this, and the
/// scaffold's `release.yml` asks the gate. Not a rule in `.yidam/policy/`: a repository that
/// replaced `disclose/derived` before this existed would accept every marked bundle and not know.
/// The flag is the one way to accept one.
pub(super) fn refuse_uncommitted(root: &std::path::Path) -> Option<String> {
    let bundle = crate::vault::Derived::Bundle.path(root);
    let marked = crate::deps::says_uncommitted(std::fs::File::open(bundle).ok()?);
    marked.then(|| {
        format!(
            "`.yidam/bundle.yiz` says `uncommitted: true`: it was built over uncommitted edits, so \
             the commit it names does not hold its contents. Commit them and build it again, or \
             pass `{ALLOW_UNCOMMITTED}` to accept it"
        )
    })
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
/// roles/<role>/<path>   every role's files but the dot-named: role.toml, fixtures, judges, measures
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
/// | `uncommitted`        | bool?   | `true` where a file it copies is not in `commit` as packed; else absent (#2853) |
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
/// `uncommitted` is absent from a bundle of a clean tree, and from every bundle older than the
/// field. So absence does not say that the tree was clean.
///
/// `roles/` is the first entry added under it (RFC-0079 §11). A reader from before it skips
/// the entry and still unpacks the corpus; a reader after it meets older bundles with no
/// `roles/`, and their corpus is a subject only, never a rule layer.
///
/// `uncommitted` is what [`warn_if_uncommitted`] answered: this function asks git nothing.
pub(crate) fn render_bundle(model: &DomainModel, uncommitted: bool) -> Result<Vec<u8>> {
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

    let uncommitted_line = if uncommitted {
        "uncommitted: true\n"
    } else {
        ""
    };

    let manifest = format!(
        "bundle_version: {}\n\
         commit: {}\n\
         {uncommitted_line}\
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

    for (path, content) in copied(model) {
        add_bytes(&mut tar, &path, content)?;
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

/// Bundle ontology, corpus, skills, decisions, roles, and vector index into `.yidam/bundle.yiz`.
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
    let uncommitted = warn_if_uncommitted(&root, &model)?;
    let bytes = render_bundle(&model, uncommitted)?;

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
        let bytes = render_bundle(&minimal_model(Some(index)), false).unwrap();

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
        let bytes = render_bundle(&minimal_model(Some(index)), false).unwrap();

        let entries = archive_entries(&bytes);
        assert!(entries.iter().any(|(p, _)| p == "index/corpus.arrow"));
        assert!(!entries.iter().any(|(p, _)| p == "index/embed.config.json"));
    }

    fn manifest_of(model: &DomainModel) -> String {
        let bytes = render_bundle(model, false).unwrap();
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

    /// Every kind of file the four directories may hold, those a bundle leaves behind included.
    fn stage_every_kind(root: &std::path::Path) -> Vec<String> {
        let files = [
            "corpus/README.md",
            "corpus/corpus.toml",
            "corpus/loose.yml",
            "corpus/note.ont.yml",
            "corpus/note/.yml",
            "corpus/note/a b.yml",
            "corpus/note/deep/b.yml",
            "corpus/note/nested.ont.yml",
            "corpus/note/notes.md",
            "corpus/.ont.yml",
            "skills/README.md",
            "skills/s.md",
            "skills/s.txt",
            "skills/deep/README.md",
            "skills/deep/s.md",
            "decisions/README.md",
            "decisions/d.yml",
            "decisions/deep/d.yml",
            "decisions/x.ont.yml",
            "roles/README.md",
            "roles/critic/role.toml",
            "roles/critic/README.md",
            "roles/critic/fixtures/f.yml",
            "roles/critic/.DS_Store",
            "roles/critic/.role.toml.swp",
            "roles/critic/.hidden/x",
            "roles/critic/fixtures/.cache/y.yml",
            "roles/.drafts/role.toml",
        ];
        for rel in files {
            let at = root.join(".yidam").join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "label: x\n").unwrap();
        }
        files.map(|rel| format!(".yidam/{rel}")).to_vec()
    }

    /// The files whose edit makes a bundle uncommitted are the files it holds, no more and no
    /// fewer: [`copies`] decides one by name and the model's walks decide the other.
    #[test]
    fn copies_names_the_files_a_bundle_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let staged = stage_every_kind(root);
        let model = load_domain_model(root).unwrap();

        let mut packed: Vec<String> = archive_entries(&render_bundle(&model, false).unwrap())
            .into_iter()
            // What a bundle writes rather than copies. Everything else has to be a file `copies`
            // names, so a directory newly packed fails here until it is one.
            .filter(|(path, _)| path != "manifest.yml" && !path.starts_with("index/"))
            .map(|(path, _)| format!(".yidam/{path}"))
            .collect();
        packed.sort();
        let mut named: Vec<String> = staged.into_iter().filter(|path| copies(path)).collect();
        named.sort();
        assert_eq!(named, packed);
        assert!(packed.len() > 5, "{packed:?}");
    }

    /// #2853, file by file: what git says of each file a bundle holds, and of those it does not.
    #[test]
    fn a_file_the_commit_does_not_hold_as_packed_is_uncommitted() {
        use crate::git::fixture::git_out;
        // Below the repository's root too, where git names a path by the longer one.
        for below in ["", "sites/one"] {
            let tmp = tempfile::tempdir().unwrap();
            crate::git::fixture::init(tmp.path());
            let root = tmp.path().join(below);
            std::fs::create_dir_all(&root).unwrap();
            let staged = stage_every_kind(&root);
            std::fs::write(tmp.path().join(".gitignore"), "ignored*\n.yidam/index/\n").unwrap();
            git_out(tmp.path(), &["add", "-A"]);
            git_out(tmp.path(), &["commit", "-q", "-m", "genesis: x"]);
            let found = || uncommitted(&root, &load_domain_model(&root).unwrap()).unwrap();
            assert_eq!(found(), Vec::<String>::new(), "a clean tree, {below:?}");

            // Every file at once, and the whole answer compared: exactly the ones a bundle holds.
            let mut want: Vec<String> = staged.iter().filter(|p| copies(p)).cloned().collect();
            want.sort();
            for path in &staged {
                std::fs::write(root.join(path), "label: y\n").unwrap();
            }
            assert_eq!(found(), want, "edited, {below:?}");
            git_out(tmp.path(), &["add", "-A"]);
            assert_eq!(found(), want, "staged, {below:?}");
            std::fs::remove_dir_all(root.join(".yidam/corpus")).unwrap();
            assert_eq!(found(), want, "the corpus removed, {below:?}");
            git_out(tmp.path(), &["add", "-A"]);
            assert_eq!(found(), want, "the removal staged, {below:?}");
            git_out(tmp.path(), &["reset", "-q", "--hard"]);
            assert_eq!(found(), Vec::<String>::new(), "put back, {below:?}");

            for path in [
                ".yidam/corpus/new/über x.yml",
                ".yidam/corpus/note/ignored.yml",
                ".yidam/roles/new/fixtures/f.toml",
                ".yidam/skills/ignored.md",
                ".yidam/skills/new.txt",
                ".yidam/index/corpus.arrow",
                ".yidam/catalog/new.md",
                "unrelated.yml",
            ] {
                let at = root.join(path);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(&at, "label: new\n").unwrap();
            }
            assert_eq!(
                found(),
                [
                    ".yidam/corpus/new/über x.yml",
                    ".yidam/corpus/note/ignored.yml",
                    ".yidam/roles/new/fixtures/f.toml",
                    ".yidam/skills/ignored.md",
                ],
                "never committed, {below:?}"
            );
        }
    }

    /// Git names a repository inside this one by its directory and lists no file of it. It counts
    /// where a bundle copies from below that directory, whether this one tracks it or not.
    #[test]
    fn a_repository_inside_the_corpus_is_uncommitted_when_git_says_so() {
        use crate::git::fixture::git_out;
        let commit = |at: &std::path::Path| {
            git_out(at, &["add", "-A"]);
            git_out(at, &["commit", "-q", "-m", "genesis: x"]);
        };
        // The repository inside, and the file of it that is edited.
        for (inner, file, counts) in [
            (".yidam", "corpus/note/a.yml", true),
            (".yidam/corpus", "note/a.yml", true),
            (".yidam/corpus/note", "a.yml", true),
            (".yidam/corpus/note/deep", "a.yml", true),
            (".yidam/roles", "critic/role.toml", true),
            (".yidam/roles/critic", "role.toml", true),
            (".yidam/roles/critic/.hidden", "x.toml", false),
            (".yidam/skills", "s.md", true),
            (".yidam/skills/deep", "s.md", false),
            (".yidam/catalog", "c.md", false),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            crate::git::fixture::init(root);
            std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();
            std::fs::write(root.join("README.md"), "x\n").unwrap();
            commit(root);
            let found = || uncommitted(root, &load_domain_model(root).unwrap()).unwrap();
            let want: Vec<String> = counts.then(|| format!("{inner}/")).into_iter().collect();

            let at = root.join(inner).join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, "label: x\n").unwrap();
            crate::git::fixture::init(&root.join(inner));
            commit(&root.join(inner));
            assert_eq!(found(), want, "untracked {inner}");

            commit(root);
            assert_eq!(found(), Vec::<String>::new(), "tracked {inner}, clean");
            // What a person may have set, and what would hide the edit.
            git_out(root, &["config", "diff.ignoreSubmodules", "all"]);
            std::fs::write(&at, "label: y\n").unwrap();
            assert_eq!(found(), want, "tracked {inner}, edited");
        }
    }

    /// A role is packed without its dot-named files and directories, at any depth, and one that is
    /// itself dot-named is not packed at all.
    #[test]
    fn a_bundle_leaves_out_what_is_dot_named_in_a_role() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        stage_every_kind(root);
        let model = load_domain_model(root).unwrap();
        let mut packed: Vec<String> = archive_entries(&render_bundle(&model, false).unwrap())
            .into_iter()
            .map(|(path, _)| path)
            .filter(|path| path.starts_with("roles/"))
            .collect();
        packed.sort();
        assert_eq!(
            packed,
            [
                "roles/critic/README.md",
                "roles/critic/fixtures/f.yml",
                "roles/critic/role.toml",
            ]
        );
    }

    /// A repository inside the corpus is packed by its files, not by what git keeps of it
    /// (#2955). A submodule keeps a `.git` file there, and that is left out too.
    #[test]
    fn a_bundle_holds_no_nested_git_directory() {
        use crate::git::fixture;
        for inner in [
            ".yidam/roles",
            ".yidam/roles/critic",
            ".yidam/corpus",
            ".yidam/corpus/note",
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            fixture::init(root);
            for (file, text) in [
                (".yidam/corpus/note.ont.yml", "class: note\n"),
                (".yidam/corpus/note/a.yml", "class: note\nlabel: A\n"),
                (".yidam/roles/critic/role.toml", "name = \"critic\"\n"),
                (".yidam/roles/judge/role.toml", "name = \"judge\"\n"),
                (
                    ".yidam/roles/judge/.git",
                    "gitdir: ../../../.git/modules/judge\n",
                ),
            ] {
                let at = root.join(file);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, text).unwrap();
            }
            let packed = || -> Vec<String> {
                let bundle = render_bundle(&load_domain_model(root).unwrap(), false).unwrap();
                archive_entries(&bundle).into_iter().map(|e| e.0).collect()
            };
            let no_git = |names: &[String]| {
                let git = |n: &&String| n.split('/').any(|part| part == ".git");
                assert_eq!(names.iter().find(git), None, "{inner}");
            };
            let before = packed();
            no_git(&before);
            assert!(before.iter().any(|n| n == "roles/critic/role.toml"));

            // A `.git` file that names no repository would stop `git add` in the one around it.
            std::fs::remove_file(root.join(".yidam/roles/judge/.git")).unwrap();
            let nested = root.join(inner);
            fixture::init(&nested);
            fixture::git(
                &nested,
                &["remote", "add", "origin", "https://example.invalid/x.git"],
            );
            fixture::commit(&nested, "genesis: x");
            // A branch git keeps in a file that is named as a node is.
            fixture::git(&nested, &["branch", "fix/a.yml"]);
            let after = packed();
            no_git(&after);
            assert_eq!(after, before, "{inner}");
        }
    }

    /// A git directory under another name is one by what it holds: a bare clone, the `.bare` that
    /// worktrees share, or a `.git` in another case.
    #[test]
    fn a_bundle_holds_no_git_directory_under_another_name() {
        use crate::git::fixture;
        let tmp = tempfile::tempdir().unwrap();
        let (root, src) = (tmp.path().join("c"), tmp.path().join("src"));
        std::fs::create_dir(&src).unwrap();
        fixture::init(&src);
        fixture::commit(&src, "genesis: x");
        fixture::git(&src, &["branch", "fix/a.yml"]);
        for (file, text) in [
            (".yidam/corpus/note.ont.yml", "class: note\n"),
            (".yidam/corpus/note/a.yml", "class: note\nlabel: A\n"),
            (".yidam/roles/critic/role.toml", "name = \"critic\"\n"),
        ] {
            let at = root.join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        fixture::init(&root);
        fixture::commit(&root, "genesis: x");
        let packed = || -> Vec<String> {
            let bundle = render_bundle(&load_domain_model(&root).unwrap(), false).unwrap();
            archive_entries(&bundle).into_iter().map(|e| e.0).collect()
        };
        let before = packed();
        for at in [
            ".yidam/roles/x.git",
            ".yidam/roles/.bare",
            ".yidam/roles/critic/.GIT",
            ".yidam/corpus/note/y.git",
            ".yidam/corpus/z",
        ] {
            fixture::git(&root, &["clone", "-q", "--mirror", "../src", at]);
            assert_eq!(packed(), before, "{at}");
            // Nothing of it is packed, so it is no reason to call the bundle uncommitted. Git
            // names the repository a `.GIT` belongs to by its directory, where it is one.
            if !at.ends_with(".GIT") {
                let model = load_domain_model(&root).unwrap();
                assert_eq!(
                    uncommitted(&root, &model).unwrap(),
                    Vec::<String>::new(),
                    "{at}"
                );
            }
            std::fs::remove_dir_all(root.join(at)).unwrap();
        }
    }

    /// With no commit there is none to be wrong about, in a repository or out of one.
    #[test]
    fn a_tree_with_no_commit_is_not_uncommitted() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        stage_every_kind(root);
        let found = || uncommitted(root, &load_domain_model(root).unwrap()).unwrap();
        assert!(found().is_empty());
        crate::git::fixture::git_out(root, &["init", "-q"]);
        assert!(found().is_empty());
    }

    /// The field is there only where it is true, and a reader decodes it.
    #[test]
    fn the_manifest_says_uncommitted_only_where_it_is() {
        let model = minimal_model(None);
        let clean = manifest_of(&model);
        assert!(!clean.contains("uncommitted"), "{clean}");
        assert!(!crate::deps::parse_manifest(&clean).uncommitted);

        let bytes = render_bundle(&model, true).unwrap();
        let (_, data) = archive_entries(&bytes).swap_remove(0);
        let edited = String::from_utf8(data).unwrap();
        assert_eq!(edited.replace("uncommitted: true\n", ""), clean);
        let read = crate::deps::parse_manifest(&edited);
        assert!(read.uncommitted);
        assert_eq!(read.commit.as_deref(), Some("abc1234"));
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

        let entries = archive_entries(&render_bundle(&model, false).unwrap());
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

        let entries =
            archive_entries(&render_bundle(&load_domain_model(root).unwrap(), false).unwrap());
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

        let bytes = render_bundle(&nested_fixture::model(), false).unwrap();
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
        let bytes = render_bundle(&model, false).unwrap();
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
