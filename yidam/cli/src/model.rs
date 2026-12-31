use anyhow::Result;
use std::path::Path;

use crate::corpus::graph_check::render_graph_check;
use crate::corpus::views::{render_corpus_index, render_decisions_log, render_skills_index};
use crate::corpus::{link_target, CORPUS_DIR};
use crate::embed_config::{EmbedConfig, EMBED_CONFIG_FILENAME};
use crate::git::{genesis_date, genesis_message, head_commit_short};
use crate::paths::{yidam_corpus_dir, yidam_decisions_dir, yidam_index_dir, yidam_skills_dir};
use crate::walk::{walk_decision_files, walk_md_files, walk_ont_files};

/// A single `.ont.yml` class schema file from the corpus directory.
pub struct OntClass {
    pub filename: String,
    pub content: Vec<u8>,
}

/// The class of an instance at `rel` under the corpus: [`crate::paths::class_of_path`], with
/// the `unknown` this module has always answered for a file with no directory.
fn class_of_rel(rel: &Path) -> String {
    match crate::paths::class_of_path(rel) {
        c if c.is_empty() => "unknown".to_string(),
        c => c,
    }
}

/// A single corpus instance `.yml` file, including its class name.
pub struct InstanceFile {
    /// The first directory under the corpus: `a` for `a/b/x.yml`, by
    /// [`crate::paths::class_of_path`] (#1958). `unknown` for a file with no directory.
    pub class: String,
    /// The file's own name: `x.yml` for `a/b/x.yml`.
    pub filename: String,
    /// The path under the corpus directory, with forward slashes: `a/b/x.yml`.
    ///
    /// What names the node (#1637). `class` and `filename` are not enough for a node below
    /// its class directory: `a/b/x.yml` and `a/c/x.yml` share both.
    pub rel: String,
    pub content: Vec<u8>,
}

impl InstanceFile {
    /// The instance at `rel`, a path under the corpus directory with forward slashes, with
    /// `class` and `filename` read off it the way [`load_domain_model`] reads them off disk.
    pub fn new(rel: impl Into<String>, content: Vec<u8>) -> Self {
        let rel = rel.into();
        let path = Path::new(&rel);
        let class = class_of_rel(path);
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        Self {
            class,
            filename,
            rel,
            content,
        }
    }

    /// The node's id: its path under the corpus directory without `.yml`, every directory
    /// kept, as [`crate::corpus::NodeId::of_rel`] and the other readers have it.
    pub(crate) fn id(&self) -> crate::corpus::NodeId {
        crate::corpus::NodeId::written(&self.rel)
    }
}

/// A single skill `.md` file from the skills directory.
pub struct SkillFile {
    pub filename: String,
    pub content: Vec<u8>,
}

/// A single decision `.yml` file from the decisions directory.
pub struct DecisionFile {
    pub filename: String,
    pub content: Vec<u8>,
}

/// A file under `.yidam/roles/` (RFC-0079 §11): a role's `role.toml`, fixtures, judges and
/// measures, which travel in a bundle so its corpus can be a rule layer.
pub struct RoleFile {
    /// `<role>/<path>`, `/`-separated, relative to `.yidam/roles/`.
    pub rel: String,
    pub content: Vec<u8>,
}

/// Vector index artefacts, present only when `yidam index build` has run.
pub struct IndexData {
    /// Raw Arrow IPC bytes — written verbatim to `index/corpus.arrow` in the bundle.
    pub arrow_ipc: Vec<u8>,
    /// The bytes of `index/tonpa.arrow`, the rows of installed dependencies, when
    /// `index-build` wrote one (#2333). Decoded by [`dependency_rows`] and by nothing that
    /// publishes: a bundle, a push and an export carry [`Self::arrow_ipc`], this corpus's
    /// rows, and never these.
    pub tonpa_ipc: Option<Vec<u8>>,
    /// Raw `meta.json` bytes — written verbatim to `index/meta.json` in the bundle.
    pub meta_raw: Vec<u8>,
    /// Parsed metadata — used to extract field values (e.g. `model_name`).
    pub meta: serde_json::Value,
    /// Embedding reproducibility contract — written to `index/embed.config.json`
    /// in the bundle. `None` for indexes built before the contract existed;
    /// rebuild with `yidam index build` to emit it.
    pub embed_config: Option<EmbedConfig>,
    /// Whose index this is (RFC-0069). `Shared` is the main worktree's, read from a linked
    /// worktree that has none of its own.
    pub source: crate::index_source::IndexSource,
    /// The directory it was read from.
    pub dir: std::path::PathBuf,
}

impl IndexData {
    /// Whether the index carries the `properties` column `retrieve --where` reads (#1029).
    ///
    /// Read off the Arrow schema and not off `meta.json`'s `columns`, because the schema is
    /// the artefact a search reads and the list is a description of it: an index whose
    /// `meta.json` was rewritten by hand still has, or lacks, the column. `meta.json` lists
    /// the columns for a reader with no Arrow decoder, and `index_rows` is what reads them.
    #[cfg(any(feature = "vector-read", feature = "export-sqlite"))]
    pub fn has_properties_column(&self) -> bool {
        arrow_ipc::reader::FileReader::try_new(std::io::Cursor::new(&self.arrow_ipc), None)
            .map(|r| r.schema().column_with_name("properties").is_some())
            .unwrap_or(false)
    }
}

/// Immutable provenance fields stamped at load time.
pub struct Provenance {
    pub commit: String,
    pub genesis: String,
    pub domain: String,
    pub generated_at: u64,
    /// The full hash of the genesis commit — the one identity every corpus has and no two share.
    ///
    /// Here because the RDF export needs to say *which corpus* a subject belongs to and
    /// `render_rdf_turtle` is a pure function of this model. RFC-0032 §2's defect is that two
    /// corpora holding `concept/foo` mint the same subject, and no field on this struct could say
    /// which corpus was speaking. `domain` cannot stand in — it is prose from the genesis commit
    /// ("Ohio education funding") — and `genesis` is a *date*.
    ///
    /// **Not the declared package name, which was the first attempt.** RFC-0032 §4.5 keeps the
    /// declared name for identifiers a person reads or types, and that is right there. It is wrong
    /// here for two reasons, one measured and one structural:
    ///
    /// - **Zero of sixteen corpora declare one.** None of them even has a `.yidam/tonpa.toml`. A
    ///   subject built on it falls back to a constant for every corpus that exists, which leaves
    ///   §2's collision precisely where it was while appearing to fix it.
    /// - **A subject must not change.** A nickname can be chosen later, and the day a corpus
    ///   declared one every subject it had ever published would name something else. The genesis
    ///   hash is fixed at the first commit and cannot be renamed.
    ///
    /// The readable name is what a tool argument and a printed id use; a triple in somebody's
    /// store is read by machines, and there the properties that matter are *unique* and *stable*.
    /// `None` only for a tree with no commits, which no export can be run against anyway.
    pub genesis_hash: Option<String>,
    /// The name the corpus is published under, twelve characters (RFC-0064 §2.2).
    ///
    /// For an authored corpus, the first twelve characters of [`Self::genesis_hash`]. For a
    /// projection, the id its producer declared in `.yidam/corpus/corpus.toml`, while
    /// `genesis_hash` is `None`: the host repository's first commit is shared by every site a
    /// producer projects into it, so it names none of them. Every consumer that uses genesis as
    /// a *name* — RDF subjects, vector keys, warehouse rows — reads this field instead.
    pub corpus_id: Option<String>,
    /// The producer, when the corpus is a projection (RFC-0064 §1).
    pub generated_by: Option<String>,
    /// The base others may cite this corpus's nodes under, where it declares a usable one
    /// ([`crate::public_base::of_corpus`]). A bundle's manifest carries it (#2568).
    pub public_base: Option<String>,
}

/// The one `Provenance` every test fixture in this crate is built from.
///
/// Seven test modules used to write the literal out by hand, and one of them —
/// `cmd/export_sqlite.rs` — is behind a feature gate whose **tests no pull-request job
/// compiles**. #922's `ci (cli · feature check)` clippies the gated code itself on every pull
/// request, and deliberately without `--all-targets`, so a `#[cfg(test)]` fixture inside a
/// gated module is still first compiled on `main`. So adding a field meant
/// editing eight places while the compiler could only complain about seven, and `9f33a37`
/// reddened `main` exactly that way: P3 added `genesis_hash`, six fixtures were updated, the
/// gated one was not, and every gate a pull request runs agreed the change was complete.
///
/// The fix is not vigilance. It is that a field added here is added to all seven call sites at
/// once, so a gated fixture cannot fall behind an ungated struct. `#[derive(Default)]` would
/// have done the same for tests and cost the compiler error that keeps
/// [`load_domain_model`]'s construction honest, which is why this is a `#[cfg(test)]`
/// function and not a trait impl.
///
/// Override with functional-update syntax where a test needs a particular value:
/// `Provenance { genesis_hash: Some("…".into()), ..test_provenance() }`. Only
/// `cmd/export_rdf.rs` does, and only for `genesis_hash`, because its subjects are minted
/// from it.
#[cfg(test)]
pub fn test_provenance() -> Provenance {
    Provenance {
        commit: "abc1234".into(),
        genesis: "2026-01-01".into(),
        domain: "test-domain".into(),
        // A plausible 2026 instant rather than the epoch, so a renderer that formats it emits
        // a date that reads as a corpus date. Asserted by no test; `cmd/export_rdf.rs` checks
        // only that the `^^xsd:dateTime` type survives.
        generated_at: 1_780_000_000,
        genesis_hash: None,
        corpus_id: None,
        generated_by: None,
        public_base: None,
    }
}

/// The corpus #1637 is about, for every consumer's test of it: two nodes below their class
/// directories that share a directory name and a file name, a sibling one of them links to,
/// and one node directly under its class directory.
///
/// Under the class rule `a/b/x.yml` and `c/b/x.yml` were both `b/x`, and `x`'s link to
/// `y.yml` resolved to `b/y`. Each is a node of its own now, and the link reaches `a/b/y`.
/// Each node is its top directory's class (#1958), and says so.
#[cfg(test)]
pub(crate) mod nested_fixture {
    use super::{DomainModel, InstanceFile, RenderedViews};
    use std::path::Path;

    /// Each node's path under the corpus directory, and its file.
    pub(crate) const FILES: &[(&str, &str)] = &[
        (
            "a/b/x.yml",
            "class: a\nlabel: X in a\nlinks:\n  - target: y.yml\n    relationship: cites\n",
        ),
        ("a/b/y.yml", "class: a\nlabel: Y in a\n"),
        ("a/z.yml", "class: a\nlabel: Z\n"),
        ("c/b/x.yml", "class: c\nlabel: X in c\n"),
    ];

    /// The ids the four nodes are, in id order.
    pub(crate) const IDS: [&str; 4] = ["a/b/x", "a/b/y", "a/z", "c/b/x"];

    /// The fixture as a model, built the way [`super::load_domain_model`] builds one.
    pub(crate) fn model() -> DomainModel {
        DomainModel {
            classes: vec![],
            instances: FILES
                .iter()
                .map(|(rel, body)| InstanceFile::new(*rel, body.as_bytes().to_vec()))
                .collect(),
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index: None,
            provenance: super::test_provenance(),
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    /// The fixture on disk, in a git repository at `root`, with one class file per class.
    pub(crate) fn stage(root: &Path) {
        crate::git::fixture::init(root);
        for class in ["a", "c"] {
            crate::git::fixture::write(
                root,
                &format!(".yidam/corpus/{class}.ont.yml"),
                &format!("class: {class}\nlabel: {class}\n"),
            );
        }
        for (rel, body) in FILES {
            crate::git::fixture::write(root, &format!(".yidam/corpus/{rel}"), body);
        }
    }
}

/// One node, `a/n`, whose links are every kind of target a link resolver has to decide
/// (#1637), and the nodes a link resolved into the corpus can land on. Each caller that
/// resolves the model's links is tested against [`link_fixture::CASES`] at its own output.
#[cfg(test)]
pub(crate) mod link_fixture {
    use super::{DomainModel, InstanceFile, RenderedViews};
    use std::path::Path;

    /// Each target `a/n` writes, and what it resolves to: a node's id where it lands inside the
    /// corpus directory, and the target as written where it leaves it and stays out.
    pub(crate) const CASES: &[(&str, &str)] = &[
        ("x.yml", "a/x"),
        ("../../corpus/a/y.yml", "a/y"),
        ("../../catalog/c.md", "../../catalog/c.md"),
        ("../../corpusx/x.yml", "../../corpusx/x.yml"),
        ("../../../../up.yml", "../../../../up.yml"),
        ("/abs.yml", "/abs.yml"),
        (r"b\x.yml", "a/b/x"),
        ("", "a"),
        (".", "a"),
        ("..", ""),
        ("../a.ont.yml", "a.ont"),
    ];

    /// The nodes, each by its path under the corpus directory. `a/n.yml` is built from
    /// [`CASES`], every link `cites`.
    pub(crate) fn files() -> Vec<(&'static str, String)> {
        let links: String = CASES
            .iter()
            .map(|(target, _)| format!("  - target: '{target}'\n    relationship: cites\n"))
            .collect();
        let n = format!("class: a\nlabel: N\nlinks:\n{links}");
        vec![
            ("a/n.yml", n),
            ("a/x.yml", "class: a\nlabel: X\n".into()),
            ("a/y.yml", "class: a\nlabel: Y\n".into()),
            ("a/abs.yml", "class: a\nlabel: Abs\n".into()),
            ("a/b/x.yml", "class: b\nlabel: B X\n".into()),
        ]
    }

    /// What `a/n`'s links resolve to, in the order it writes them.
    pub(crate) fn resolved() -> Vec<(String, String)> {
        CASES
            .iter()
            .map(|(_, id)| (id.to_string(), "cites".to_string()))
            .collect()
    }

    /// The fixture as a model, built the way [`super::load_domain_model`] builds one.
    pub(crate) fn model() -> DomainModel {
        DomainModel {
            classes: vec![],
            instances: files()
                .into_iter()
                .map(|(rel, body)| InstanceFile::new(rel, body.into_bytes()))
                .collect(),
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index: None,
            provenance: super::test_provenance(),
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    /// The nodes written under `corpus_dir`, with a class file for `a` and `b`.
    pub(crate) fn write(corpus_dir: &Path) {
        let mut files = files();
        files.push(("a.ont.yml", "class: a\nlabel: a\n".into()));
        files.push(("b.ont.yml", "class: b\nlabel: b\n".into()));
        for (rel, body) in files {
            let path = corpus_dir.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
    }
}

/// Pre-rendered Markdown views, computed once by [`load_domain_model`] so that
/// export renderers can be pure functions with no disk reads.
pub struct RenderedViews {
    pub corpus_index: String,
    pub graph_check: String,
    pub decisions_log: String,
    pub skills_index: String,
}

/// All domain data assembled from disk in one pass.
///
/// Every export renderer receives a `&DomainModel` and returns bytes — no
/// further disk I/O is required.
pub struct DomainModel {
    pub classes: Vec<OntClass>,
    pub instances: Vec<InstanceFile>,
    pub skills: Vec<SkillFile>,
    pub decisions: Vec<DecisionFile>,
    /// Every file of every role but the dot-named, sorted by `rel`; empty when there is no role.
    pub roles: Vec<RoleFile>,
    pub index: Option<IndexData>,
    pub provenance: Provenance,
    pub rendered: RenderedViews,
}

impl DomainModel {
    /// This model with any index borrowed from the main worktree dropped (RFC-0069 §4).
    ///
    /// For the commands that package or publish an index: `export`, `bundle` and
    /// `index-push`. A shared index was built for another checkout and is stamped with that
    /// checkout's commit, and what they write is a claim about the tree they ran in.
    pub fn local_index_only(mut self) -> Self {
        if self
            .index
            .as_ref()
            .is_some_and(|i| i.source != crate::index_source::IndexSource::Local)
        {
            self.index = None;
        }
        self
    }
}

/// The domain a genesis commit names, or `None` where its subject names none.
///
/// **This used to accept only `chore: genesis — <name>`, which the bootstrap never writes.**
/// `yidam/prelude/skills/bootstrap.md` step 8 is the authority on the commit sequence — *"this
/// block is the whole list, and the harness reads these verbs"* — and the root commit's verb
/// there is `genesis`, with `overlay` for existing-repo mode. `chore` is not in the closed
/// vocabulary at all: `yidam vocabulary --check "chore: genesis — x"` reports it as
/// unrecognised. So the one form this function accepted was the one form a conforming corpus
/// could not use, and every bootstrapped repository fell back to its directory name with a
/// warning (#452).
///
/// The subject may carry a summary after an em dash — `genesis: incidents — the retrospective
/// corpus` — and the domain is the part before it.
///
/// `chore: genesis — <name>` is still accepted, because repositories were created against the
/// old expectation and a corpus that used to parse must keep parsing.
fn domain_from_genesis(first_line: &str) -> Option<String> {
    let rest = first_line
        .strip_prefix("chore: genesis \u{2014} ")
        .or_else(|| first_line.strip_prefix("genesis:"))
        .or_else(|| first_line.strip_prefix("overlay:"))?;
    let name = rest
        .split('\u{2014}')
        .next()
        .unwrap_or(rest)
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

/// Load all domain data from `root` into a [`DomainModel`].
///
/// This is the single disk-access point for the export pipeline. Everything
/// that can be derived from the loaded data (rendered views, archive bytes)
/// is computed downstream without touching the filesystem.
pub fn load_domain_model(root: &Path) -> Result<DomainModel> {
    Ok(load_with_corpus(root)?.0)
}

pub(crate) fn load_with_corpus(root: &Path) -> Result<(DomainModel, crate::corpus::Corpus)> {
    let corpus_dir = yidam_corpus_dir(root);
    let decisions_dir = yidam_decisions_dir(root);
    let skills_dir = yidam_skills_dir(root);
    // Not always `root/.yidam/index`: a linked worktree with none of its own reads its main
    // worktree's, under RFC-0069's ancestry rule. `index_dir` is only read when one was found.
    let resolved = crate::index_source::resolve(root);
    let (index_dir, index_source) = match resolved.found() {
        Some((dir, source)) => (dir.to_path_buf(), source),
        None => (
            yidam_index_dir(root),
            crate::index_source::IndexSource::Local,
        ),
    };

    let mut classes = Vec::new();
    for path in walk_ont_files(&corpus_dir) {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        classes.push(OntClass {
            filename,
            content: std::fs::read(&path)?,
        });
    }

    let mut instances = Vec::new();
    let (read, bytes) = crate::corpus::Corpus::with_instance_bytes(root)?;
    for (path, content) in read.instance_paths().iter().zip(bytes) {
        // `class` and `filename` off the native path, as before #1637, so a `\` in a file
        // name on a platform where it is not a separator changes neither.
        let class = class_of_rel(path.strip_prefix(&corpus_dir).unwrap_or(path));
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        let rel = crate::paths::slash(path.strip_prefix(&corpus_dir).unwrap_or(path));
        instances.push(InstanceFile {
            class,
            filename,
            rel,
            content,
        });
    }

    let mut skills = Vec::new();
    for path in walk_md_files(&skills_dir) {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        skills.push(SkillFile {
            filename,
            content: std::fs::read(&path)?,
        });
    }

    let mut decisions = Vec::new();
    for path in walk_decision_files(&decisions_dir) {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        decisions.push(DecisionFile {
            filename,
            content: std::fs::read(&path)?,
        });
    }

    // Every file of a role but the dot-named: a `.DS_Store`, an editor's swap file or what is in a
    // `.cache/` is not the role's. A file directly under `roles/` belongs to no role.
    //
    // A pinned path dependency differs. It carries the dot-named files its commit holds, since the
    // lock hashes each role by them, and leaving one out would refuse every lock written with it.
    let roles_dir = root.join(".yidam").join("roles");
    let mut roles: Vec<RoleFile> = if roles_dir.is_dir() {
        let packed = |rel: &str| rel.contains('/') && !crate::walk::has_dot_part(rel);
        crate::deps::tree_entries_if(&roles_dir, packed)?
            .into_iter()
            .map(|(rel, content)| RoleFile { rel, content })
            .collect()
    } else {
        Vec::new()
    };
    roles.sort_by(|a, b| a.rel.as_bytes().cmp(b.rel.as_bytes()));

    let arrow_path = index_dir.join("corpus.arrow");
    let meta_path = index_dir.join("meta.json");
    let index = if arrow_path.exists() && meta_path.exists() {
        let arrow_ipc = std::fs::read(&arrow_path)?;
        // Absent from an index built before #2333, and from one whose corpus has no
        // dependency to index. Either way there are no such rows, which is what `None` says.
        let tonpa_ipc = std::fs::read(index_dir.join("tonpa.arrow")).ok();
        let meta_raw = std::fs::read(&meta_path)?;
        let meta = serde_json::from_slice(&meta_raw).unwrap_or(serde_json::Value::Null);
        let embed_config_path = index_dir.join(EMBED_CONFIG_FILENAME);
        // `Err` when the index is refused outright, `Ok(None)` when it is read without a
        // contract — an index built before the contract existed, or one whose contract is not
        // JSON this binary can parse.
        let embed_config: std::result::Result<Option<EmbedConfig>, String> = if embed_config_path
            .exists()
        {
            match serde_json::from_str::<EmbedConfig>(&std::fs::read_to_string(&embed_config_path)?)
            {
                // A contract from a later yidam (RFC-0060 §2.5). Read without it, its rows
                // would be ranked under terms this binary does not know — passages taken
                // for nodes was the first such misreading — so the index is not loaded.
                Ok(cfg) => cfg.known_version().map(|()| Some(cfg)).map_err(|e| {
                    format!(
                        "[warn] not reading the vector index at {}: {e:#}",
                        index_dir.display()
                    )
                }),
                Err(e) => {
                    crate::stderr::log_line!(
                        "[warn] {} is not a valid embed config ({e}) — \
                             rebuild with `yidam index build`",
                        embed_config_path.display()
                    );
                    Ok(None)
                }
            }
        } else {
            crate::stderr::log_line!(
                "[warn] index has no {EMBED_CONFIG_FILENAME} — \
                     rebuild with `yidam index build` to pin the embedding contract"
            );
            Ok(None)
        };
        match embed_config {
            Ok(embed_config) => Some(IndexData {
                arrow_ipc,
                tonpa_ipc,
                meta_raw,
                meta,
                embed_config,
                source: index_source,
                dir: index_dir.clone(),
            }),
            Err(refused) => {
                crate::stderr::log_line!("{refused}");
                None
            }
        }
    } else {
        None
    };

    let commit = head_commit_short(root);
    // Read here rather than in the exporter, because every export renderer is a pure function
    // of this model and does no disk I/O of its own.
    //
    // A projection has no genesis of its own (RFC-0064 §2.2): the host repository's first
    // commit is shared by every site its producer projects, so its date is not the corpus's
    // age, its message is not the corpus's domain, and its hash is not the corpus's name.
    let generated_by = crate::projection::mode(root)?
        .generated_by()
        .map(str::to_string);
    let (genesis, genesis_msg, genesis_hash, corpus_id) = match &generated_by {
        None => {
            let hash = crate::git::genesis_hash(root);
            let id = hash.as_deref().map(crate::s3vectors::request::corpus_id);
            (genesis_date(root), genesis_message(root), hash, id)
        }
        Some(by) => (
            crate::git::UNKNOWN_COMMIT.to_string(),
            String::new(),
            None,
            Some(crate::projection::declared_id(root, by)?),
        ),
    };
    let first_line = genesis_msg.lines().next().unwrap_or("").trim();
    let domain = if let Some(name) = domain_from_genesis(first_line) {
        name
    } else {
        let fallback = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();
        // Only a commit that exists can misname the domain. A bundle unpacked into scratch by
        // `serve --bundle` has no git at all, and its directory is already named for the
        // manifest's domain (#1269).
        if genesis_hash.is_some() {
            crate::stderr::log_line!(
                "[warn] genesis commit {first_line:?} names no domain — expected `genesis: \
                 <domain>`, as the bootstrap skill's step 8 writes it. Using directory name \
                 {fallback:?}"
            );
        }
        fallback
    };
    let generated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Prefix "../corpus/": this rendering goes into the export bundle at `index/corpus.md`,
    // where the instances sit at `corpus/<class>/<file>` (see `cmd::bundle`). One directory
    // up and over. It was root-relative here too, so the bundle's index was dead the same
    // way the README's was, one layer further from anyone who would notice.
    // One reading of the corpus for both renderings, where each used to walk and parse the
    // tree for itself. See [`crate::corpus::Corpus`].
    let corpus_index = render_corpus_index("../corpus/", &read);
    let (graph_check, _) = render_graph_check(&read);
    let decisions_log = render_decisions_log(&decisions_dir, &Default::default());
    let skills_index = render_skills_index(&skills_dir, &Default::default());

    Ok((
        DomainModel {
            classes,
            instances,
            skills,
            decisions,
            roles,
            index,
            provenance: Provenance {
                commit,
                genesis,
                domain,
                generated_at,
                genesis_hash,
                corpus_id,
                generated_by,
                public_base: crate::public_base::of_corpus(root).unwrap_or_default(),
            },
            rendered: RenderedViews {
                corpus_index,
                graph_check,
                decisions_log,
                skills_index,
            },
        },
        read,
    ))
}

/// One row of the vector index, decoded from `index/corpus.arrow`.
#[cfg(any(feature = "vector-read", feature = "export-sqlite"))]
pub struct VectorRow {
    pub path: String,
    pub class: String,
    pub label: String,
    /// Which passage of its node this row holds (RFC-0060): 0 for the first, and for every
    /// row of an index built before passages, which held one row per node.
    pub passage: u32,
    /// The passage's text — the node's whole composed text when it fit the budget.
    pub text: String,
    pub vector: Vec<f32>,
    /// The `properties` column, when the index was built with one (#1029): a JSON object of
    /// the node's declared `date` and `number` values, as `EmbedRecord::properties` wrote it.
    ///
    /// `None` on a row from an index built before the column existed, and on a row whose
    /// node carries no ordered property — the two are told apart by
    /// [`IndexData::columns`], not here. An old index still decodes, which is the point: a
    /// build that reads this column must not refuse the index it was asked to read, and a
    /// `--where` against a column-less index is a rejection at the call rather than a
    /// failure at load.
    pub properties: Option<String>,
    /// The installed dependency this row's node belongs to (#2333), and `None` for every
    /// row of `corpus.arrow`: that file holds this corpus's rows and has no such column.
    pub origin: Option<String>,
}

/// Decode the Arrow IPC index into rows — shared by the MCP server's
/// `retrieve` and the sqlite export, so vectors are read one way everywhere.
///
/// **This corpus's rows, and only those.** Every caller that publishes an index reads it
/// through here — `index-push`, the sqlite export — and a dependency's rows are not this
/// corpus's to publish. They are in a second file and [`dependency_rows`] reads them.
#[cfg(any(feature = "vector-read", feature = "export-sqlite"))]
pub fn index_rows(index: &IndexData) -> Result<Vec<VectorRow>> {
    decode_rows(&index.arrow_ipc, "index/corpus.arrow")
}

/// The rows of installed dependencies, decoded from `index/tonpa.arrow` (#2333). Empty when
/// the index holds no such file.
///
/// Every row carries [`VectorRow::origin`]. Whether a row is *used* is the caller's
/// question — the dependency may have been uninstalled since the index was built, and
/// `tonpa.toml` may have turned `merge_imported_index` off — and `retrieval::load` is the
/// one caller, so it is asked once.
#[cfg(feature = "vector-read")]
pub fn dependency_rows(index: &IndexData) -> Result<Vec<VectorRow>> {
    match &index.tonpa_ipc {
        Some(bytes) => decode_rows(bytes, "index/tonpa.arrow"),
        None => Ok(Vec::new()),
    }
}

#[cfg(any(feature = "vector-read", feature = "export-sqlite"))]
fn decode_rows(ipc: &[u8], file: &str) -> Result<Vec<VectorRow>> {
    use anyhow::Context;
    use arrow_array::cast::AsArray;

    let reader = arrow_ipc::reader::FileReader::try_new(std::io::Cursor::new(ipc), None)
        .with_context(|| format!("reading {file}"))?;
    let mut rows = Vec::new();
    for batch in reader {
        let batch = batch?;
        let col = |name: &str| -> Result<&arrow_array::StringArray> {
            batch
                .column_by_name(name)
                .and_then(|c| c.as_any().downcast_ref())
                .with_context(|| format!("index column {name:?} missing or not a string"))
        };
        let paths = col("path")?;
        let classes = col("class")?;
        let labels = col("label")?;
        let texts = col("text")?;
        // Optional, by name: an index built before RFC-0060 has no such column, holds one
        // row per node, and every row is passage 0.
        let passages: Option<&arrow_array::UInt32Array> = batch
            .column_by_name("passage")
            .and_then(|c| c.as_any().downcast_ref());
        // Optional, by name: an index built before #1029 has no such column and still reads.
        let properties: Option<&arrow_array::StringArray> = batch
            .column_by_name("properties")
            .and_then(|c| c.as_any().downcast_ref());
        // Optional, by name: `tonpa.arrow` has it and `corpus.arrow` does not.
        let origins: Option<&arrow_array::StringArray> = batch
            .column_by_name("origin")
            .and_then(|c| c.as_any().downcast_ref());
        let vectors = batch
            .column_by_name("vector")
            .map(|c| c.as_fixed_size_list())
            .context("index column \"vector\" missing")?;

        for i in 0..batch.num_rows() {
            let values = vectors.value(i);
            let floats = values.as_primitive::<arrow_array::types::Float32Type>();
            rows.push(VectorRow {
                path: paths.value(i).to_string(),
                class: classes.value(i).to_string(),
                label: labels.value(i).to_string(),
                passage: passages.map_or(0, |p| p.value(i)),
                text: texts.value(i).to_string(),
                vector: floats.values().to_vec(),
                properties: properties
                    .filter(|p| arrow_array::Array::is_valid(*p, i))
                    .map(|p| p.value(i).to_string()),
                origin: origins
                    .filter(|o| arrow_array::Array::is_valid(*o, i))
                    .map(|o| o.value(i).to_string()),
            });
        }
    }
    Ok(rows)
}

/// One corpus instance parsed into graph form — the shared view consumed by
/// the MCP server and the graph-shaped exporters (GraphML, RDF).
#[derive(Debug)]
pub struct NodeView {
    /// The stable node id: the node's path under the corpus without `.yml`, `<class>/<name>`
    /// for a node directly under its class directory and `a/b/x` for `a/b/x.yml` (#1637).
    pub id: String,
    pub class: String,
    pub label: String,
    pub description: String,
    /// Raw YAML source of the instance file.
    pub content: String,
    /// Outgoing edges: (target node id, relationship).
    pub links: Vec<(String, String)>,
    /// Which corpus this node came from: `None` for this repository, `Some(pkg)` for an
    /// installed dependency.
    ///
    /// Kept beside the id rather than folded into it, so every existing consumer that
    /// parses `<class>/<name>` keeps working and a caller must *choose* to look at foreign
    /// nodes. [`NodeView::qualified_id`] is the disambiguated form for display.
    pub origin: Option<String>,
}

impl NodeView {
    /// The id to show a reader: `pkg::class/name` for a dependency, `class/name` for a
    /// local node.
    ///
    /// Two corpora may legitimately hold the same `class/name`; without this a retrieval
    /// result naming one of them is not an answer to "which node is this".
    pub fn qualified_id(&self) -> String {
        match &self.origin {
            Some(pkg) => format!("{pkg}::{}", self.id),
            None => self.id.clone(),
        }
    }

    /// Whether this node belongs to this repository rather than to a dependency.
    pub fn is_local(&self) -> bool {
        self.origin.is_none()
    }
}

pub(crate) fn file_stem(filename: &str) -> String {
    Path::new(filename)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| filename.to_string())
}

/// Parse every corpus instance into a [`NodeView`], resolving link targets
/// to node ids. Instances that fail YAML parsing degrade to empty fields
/// rather than being dropped — the node exists even if malformed.
///
/// A link is resolved by [`link_target`] from the node's repository-relative path, since a
/// model has no root: a target inside `.yidam/corpus` is a node's id, and any other is kept as
/// the node wrote it.
///
/// **Not a duplicate of [`crate::corpus`]'s read, and it cannot become one** (#1116). A
/// [`DomainModel`] carries instance *bytes* that may have arrived as a bundle: there is no
/// path to read and no root to open a [`crate::corpus::Corpus`] on, and the loaders there
/// take both. What is shared is the record — [`crate::corpus::parse_or_default`] is the one
/// place bytes become a [`crate::parse::CorpusInstance`], so a file this cannot read degrades
/// the same way here as it does under the gate. The parse outcome it returns is dropped
/// because a [`NodeView`] has nowhere to carry it and no consumer of this asks; `malformed-yaml`
/// reports the working tree's copy of the same file.
pub fn corpus_nodes(model: &DomainModel) -> Vec<NodeView> {
    model.instances.iter().map(corpus_node).collect()
}

/// One instance as [`corpus_nodes`] reads it.
pub(crate) fn corpus_node(inst: &InstanceFile) -> NodeView {
    let content = String::from_utf8_lossy(&inst.content);
    // A reader of a node sees its prose, not the tags of a block in it (RFC-0058 §2.5).
    let content = crate::regen::strip_markers(&content).into_owned();
    let (parsed, _malformed): (crate::parse::CorpusInstance, _) =
        crate::corpus::parse_or_default(&content);
    node_view(inst, content, &parsed)
}

/// Reuse the parse made for the graph when serving a freshly loaded model.
pub(crate) fn loaded_view(inst: &InstanceFile, node: &crate::corpus::Node) -> NodeView {
    if node.malformed.is_some() || std::str::from_utf8(&inst.content).is_err() {
        return corpus_node(inst);
    }
    node_view(inst, node.prose().to_owned(), &node.inst)
}

fn node_view(
    inst: &InstanceFile,
    content: String,
    parsed: &crate::parse::CorpusInstance,
) -> NodeView {
    let path = Path::new(CORPUS_DIR).join(&inst.rel);
    let links = parsed
        .links
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter_map(|l| {
            l.target.as_ref().map(|t| {
                (
                    link_target(Path::new(CORPUS_DIR), &path, t),
                    l.relationship.clone().unwrap_or_else(|| "link".to_string()),
                )
            })
        })
        .collect();
    NodeView {
        id: inst.id().into_string(),
        class: inst.class.clone(),
        label: parsed.label.clone().unwrap_or_default(),
        description: parsed.description.clone().unwrap_or_default(),
        content,
        links,
        origin: None,
    }
}

/// The instance `id` names, read alone, or `None` where it is not `<class>/<name>` spelled as
/// the walk spells it (#2685).
///
/// **It finds what [`load_domain_model`] finds and nothing else**, so a caller that gets `None`
/// falls back to that. Each step down is read from the directory's own listing rather than
/// opened by name: on a case-insensitive disk `Concept/Levy` opens `concept/levy.yml`, and the
/// walk has no node of that id. A link is not followed, as the walk follows none.
pub(crate) fn one_instance(corpus_dir: &Path, id: &str) -> Option<InstanceFile> {
    // A `\` in a file name is a separator in an id, which only the whole walk can untangle.
    if id.contains('\\') || !id.contains('/') {
        return None;
    }
    let rel = format!("{id}.yml");
    let mut dir = corpus_dir.to_path_buf();
    let mut parts = rel.split('/').peekable();
    while let Some(part) = parts.next() {
        let entry = listed(&dir, part).ok()??;
        dir.push(part);
        match parts.peek() {
            Some(_) if entry.is_dir() => {}
            None if entry.is_file() && !part.ends_with(".ont.yml") => {}
            _ => return None,
        }
    }
    Some(InstanceFile::new(rel, std::fs::read(&dir).ok()?))
}

/// The class file declaring `class`, or `None` where no class file has that name.
///
/// A class file that is there and cannot be read is an error and not `None`. Without it a node
/// is missing the names its class derives, and nothing in the answer would say so.
pub(crate) fn one_class(
    corpus_dir: &Path,
    class: &str,
) -> std::io::Result<Option<crate::corpus::Class>> {
    let filename = format!("{class}.ont.yml");
    if !listed(corpus_dir, &filename)?.is_some_and(|t| t.is_file()) {
        return Ok(None);
    }
    let content = std::fs::read(corpus_dir.join(&filename))?;
    Ok(Some(crate::corpus::Class::parse(
        filename,
        String::from_utf8_lossy(&content).into_owned(),
    )))
}

/// What `dir` lists under exactly `name`.
fn listed(dir: &Path, name: &str) -> std::io::Result<Option<std::fs::FileType>> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() == *name {
            return entry.file_type().map(Some);
        }
    }
    Ok(None)
}

// ── installed dependencies ────────────────────────────────────────────────────
//
// `yidam tonpa` fetched a bundle, hashed it, locked it, and unpacked a whole corpus into
// `.yidam/tonpa/<pkg>/` — and until this existed nothing in the CLI ever read it. The
// package manager was complete and its product had no consumer, which meant a repository
// could declare a dependency, verify it, commit the lock, and observe no difference in
// anything the tool could tell it.
//
// What a dependency is allowed to be, here, is deliberately narrow: **readable and
// searchable, never an edge target.** An edge in this model is a claim, and the
// constitution governs who may assert one; a citation into a corpus with a different
// ontology, its own electors, and its own revision history is a different object from a
// local edge, and it wants its own argument rather than arriving as a side effect of a
// package manager. So foreign nodes carry their own links for display, no local edge ever
// resolves to one, and traversal does not cross the boundary.

/// Names of the dependencies the graph reads, sorted: each name `tonpa.lock` holds whose copy
/// is on disk, under the lock's spelling, and each live path dependency (#1995).
///
/// A locked package whose copy is missing is not named: this answers "what a reader can
/// actually be shown", and a declared-but-uninstalled dependency is `tonpa status`'s
/// question, not this one. A lock that does not load is an error, not an empty answer.
pub fn dependency_names(root: &Path) -> anyhow::Result<Vec<String>> {
    Ok(crate::deps::resolved(root)?
        .into_iter()
        .map(|d| d.name)
        .collect())
}

/// Every corpus instance in one installed dependency, as [`NodeView`]s tagged with its name.
///
/// The layout mirrors this repository's own — `corpus/<class>/<name>.yml` — because a bundle
/// is a corpus. That is why the parsing below is the same parsing, and why a change to how
/// instances are read cannot apply to one and not the other.
///
/// **It still cannot be [`crate::corpus::Corpus`]** (#1116). The directory it walks is an
/// unpacked *dependency's* corpus under `.yidam/tonpa/`, which is not a repository: there is
/// no root to resolve, no `.yidam/config.yml` to read a corpus directory out of, and the
/// class is the containing directory's name rather than anything the model would derive. The
/// record is shared where it can be — [`crate::corpus::parse_or_default`] — so a malformed
/// dependency node degrades here the way a local one does. Its outcome is dropped: a
/// dependency's files are not this repository's to report on, which is the same boundary the
/// note above draws for edges.
pub fn dependency_nodes(root: &Path, package: &str) -> anyhow::Result<Vec<NodeView>> {
    let Some(dep) = crate::deps::resolved(root)?
        .into_iter()
        .find(|d| d.name == package)
    else {
        return Ok(Vec::new());
    };
    Ok(dependency_corpus_nodes(&dep.corpus_dir, package))
}

/// Every node in one dependency's corpus directory, read as [`dependency_nodes`] reads it.
///
/// Split out so `tonpa` can count what it just unpacked under `.yidam/tonpa/<name>/corpus`
/// (#1945). That directory may not be the one [`crate::deps::resolved`] answers for the
/// name — a path dependency of the same name wins there — so the count reads it by path.
/// The number in the lock is then the number of nodes the graph gets, class files excluded.
pub fn dependency_corpus_nodes(corpus_dir: &Path, package: &str) -> Vec<NodeView> {
    let Ok(classes) = std::fs::read_dir(corpus_dir) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut class_dirs: Vec<_> = classes.filter_map(|e| e.ok()).collect();
    class_dirs.sort_by_key(|e| e.file_name());

    for class_entry in class_dirs {
        if !class_entry.path().is_dir() || crate::walk::is_git_dir(&class_entry.path()) {
            continue; // `<name>.ont.yml` schema files sit beside the class directories
        }
        let class = class_entry.file_name().to_string_lossy().into_owned();
        dependency_dir_nodes(corpus_dir, &class_entry.path(), &class, package, &mut out);
    }
    out
}

/// The nodes in one directory of a dependency's corpus, and in every directory below it.
///
/// `dir_rel` is `dir` under `corpus_dir` with forward slashes, and a node's class is read off
/// its path under the corpus as [`load_domain_model`] reads it (#1958). A node below its
/// class directory is read and named by its whole path (#1637), as it is in this repository's
/// own corpus: a bundle writes it there. A link is resolved from the file read, against the
/// dependency's own corpus directory, so one inside the package is the id its node has here.
fn dependency_dir_nodes(
    corpus_dir: &Path,
    dir: &Path,
    dir_rel: &str,
    package: &str,
    out: &mut Vec<NodeView>,
) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = files
        .filter_map(|e| e.ok())
        .filter(|e| !crate::walk::is_git_dir(&e.path()))
        .collect();
    files.sort_by_key(|e| e.file_name());

    for f in files {
        let path = f.path();
        let name = f.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            let sub = format!("{dir_rel}/{}", name);
            dependency_dir_nodes(corpus_dir, &path, &sub, package, out);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let content = crate::regen::strip_markers(&content).into_owned();
        let (parsed, _malformed): (crate::parse::CorpusInstance, _) =
            crate::corpus::parse_or_default(&content);
        let rel = format!("{dir_rel}/{}", name);
        let id = crate::corpus::NodeId::written(&rel);
        let links = parsed
            .links
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                l.target.as_ref().map(|t| {
                    (
                        link_target(corpus_dir, &path, t),
                        l.relationship.clone().unwrap_or_else(|| "link".to_string()),
                    )
                })
            })
            .collect();
        out.push(NodeView {
            id: id.into_string(),
            class: class_of_rel(Path::new(&rel)),
            label: parsed.label.unwrap_or_default(),
            description: parsed.description.unwrap_or_default(),
            content,
            links,
            origin: Some(package.to_string()),
        });
    }
}

/// Every node from every dependency the graph reads, in dependency-name order.
pub fn all_dependency_nodes(root: &Path) -> anyhow::Result<Vec<NodeView>> {
    Ok(crate::deps::resolved(root)?
        .iter()
        .flat_map(|d| dependency_corpus_nodes(&d.corpus_dir, &d.name))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// #1637: the two `x` nodes are two nodes, each named by its whole path, and `x`'s link
    /// to its sibling reaches the id the sibling has. The node directly under its class
    /// directory is `a/z`, as it always was; every node's class is the first directory under
    /// the corpus (#1958).
    #[test]
    fn corpus_nodes_names_a_nested_node_by_its_whole_path() {
        let nodes = corpus_nodes(&nested_fixture::model());
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, nested_fixture::IDS);
        let classes: Vec<&str> = nodes.iter().map(|n| n.class.as_str()).collect();
        assert_eq!(classes, ["a", "a", "a", "c"]);
        assert_eq!(
            nodes[0].links,
            vec![("a/b/y".to_string(), "cites".to_string())]
        );
    }

    /// The model resolves each of `a/n`'s links to what [`link_fixture::CASES`] says (#1637).
    #[test]
    fn corpus_nodes_resolves_every_kind_of_link_target() {
        let nodes = corpus_nodes(&link_fixture::model());
        let n = nodes.iter().find(|n| n.id == "a/n").unwrap();
        assert_eq!(n.links, link_fixture::resolved());
    }

    /// A dependency's node resolves its links against the dependency's own corpus directory:
    /// a link inside the package lands on the id the package's node has, and one that leaves
    /// it is kept as written (#1637).
    #[test]
    fn dependency_nodes_resolves_every_kind_of_link_target() {
        let tmp = TempDir::new().unwrap();
        let pkg = crate::paths::tonpa_dir(tmp.path()).join("dep");
        fs::create_dir_all(&pkg).unwrap();
        fs::write(pkg.join("manifest.yml"), "name: dep\n").unwrap();
        link_fixture::write(&pkg.join("corpus"));
        crate::deps::test_lock::lock(tmp.path(), &["dep"]);

        let nodes = dependency_nodes(tmp.path(), "dep").unwrap();
        let n = nodes.iter().find(|n| n.id == "a/n").unwrap();
        assert_eq!(n.links, link_fixture::resolved());
    }

    /// A copy unpacked from a bundle an earlier release built may hold a nested `.git` (#2955).
    #[test]
    fn a_dependency_s_nested_git_directory_holds_no_node() {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path();
        for at in ["note", "note/.git/refs/heads/fix", ".git/refs/heads/fix"] {
            fs::create_dir_all(corpus.join(at)).unwrap();
            fs::write(corpus.join(at).join("a.yml"), "class: note\n").unwrap();
        }
        let nodes = dependency_corpus_nodes(corpus, "up");
        assert_eq!(nodes.len(), 1, "{nodes:?}");
    }

    /// A dependency's corpus directory holds its class files beside the class directories, and
    /// neither they nor a file that is not `.yml` is a node (#1945). The nested node is one.
    #[test]
    fn dependency_corpus_nodes_counts_nodes_not_class_files() {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path().join("corpus");
        fs::create_dir_all(corpus.join("gage/sub")).unwrap();
        fs::create_dir_all(corpus.join("site")).unwrap();
        fs::write(corpus.join("gage.ont.yml"), "class: gage\n").unwrap();
        fs::write(corpus.join("site.ont.yml"), "class: site\n").unwrap();
        fs::write(corpus.join("gage/mill-creek.yml"), "label: Mill creek\n").unwrap();
        fs::write(corpus.join("gage/sub/outlet.yml"), "label: Outlet\n").unwrap();
        fs::write(corpus.join("gage/notes.md"), "not a node\n").unwrap();
        fs::write(corpus.join("site/dam.yml"), "label: Dam\n").unwrap();

        let nodes = dependency_corpus_nodes(&corpus, "upstream");
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["gage/mill-creek", "gage/sub/outlet", "site/dam"]);
        let classes: Vec<&str> = nodes.iter().map(|n| n.class.as_str()).collect();
        assert_eq!(classes, ["gage", "gage", "site"]);
        assert!(nodes
            .iter()
            .all(|n| n.origin.as_deref() == Some("upstream")));
    }

    /// The model read off disk carries each node's path, and names a nested node by it.
    #[test]
    fn load_domain_model_keeps_a_nested_node_s_path() {
        let tmp = TempDir::new().unwrap();
        nested_fixture::stage(tmp.path());
        let model = load_domain_model(tmp.path()).unwrap();

        let rels: Vec<&str> = model.instances.iter().map(|i| i.rel.as_str()).collect();
        assert_eq!(rels, ["a/b/x.yml", "a/b/y.yml", "a/z.yml", "c/b/x.yml"]);
        let classes: Vec<&str> = model.instances.iter().map(|i| i.class.as_str()).collect();
        assert_eq!(classes, ["a", "a", "a", "c"]);
        let ids: Vec<String> = corpus_nodes(&model).into_iter().map(|n| n.id).collect();
        assert_eq!(ids, nested_fixture::IDS);
    }

    /// A file directly under the corpus has no class directory, and its class is `unknown`, not
    /// the empty string.
    #[test]
    fn a_file_with_no_class_directory_is_of_class_unknown() {
        assert_eq!(class_of_rel(Path::new("x.yml")), "unknown");
        assert_eq!(class_of_rel(Path::new("a/x.yml")), "a");
    }

    use crate::git::fixture::init as init_git_repo;

    #[test]
    fn load_domain_model_round_trip() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        init_git_repo(root);

        let corpus = root.join(".yidam").join("corpus");
        let class_dir = corpus.join("reach");
        fs::create_dir_all(&class_dir).unwrap();
        fs::write(corpus.join("reach.ont.yml"), "class: reach\n").unwrap();
        fs::write(class_dir.join("alpha.yml"), "class: reach\nlabel: Alpha\n").unwrap();

        let skills_dir = root.join(".yidam").join("skills");
        fs::create_dir_all(&skills_dir).unwrap();
        fs::write(skills_dir.join("my-skill.md"), "---\nname: my-skill\n---\n").unwrap();

        let model = load_domain_model(root).unwrap();

        assert_eq!(model.classes.len(), 1);
        assert_eq!(model.classes[0].filename, "reach.ont.yml");
        assert_eq!(model.instances.len(), 1);
        assert_eq!(model.instances[0].class, "reach");
        assert_eq!(model.instances[0].filename, "alpha.yml");
        assert_eq!(model.skills.len(), 1);
        assert_eq!(model.skills[0].filename, "my-skill.md");
        assert_eq!(model.decisions.len(), 0);
        assert!(model.index.is_none());
        assert!(model.rendered.corpus_index.contains("alpha.yml"));
    }

    #[test]
    fn load_domain_model_reads_embed_config() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        init_git_repo(root);

        let index_dir = root.join(".yidam").join("index");
        fs::create_dir_all(&index_dir).unwrap();
        fs::write(index_dir.join("corpus.arrow"), b"stub").unwrap();
        fs::write(index_dir.join("meta.json"), "{}").unwrap();
        let cfg = EmbedConfig::for_fastembed_model(
            "Xenova/all-MiniLM-L6-v2",
            384,
            "onnx/model_quantized.onnx",
            "AllMiniLML6V2Q",
        );
        fs::write(
            index_dir.join(EMBED_CONFIG_FILENAME),
            serde_json::to_string_pretty(&cfg).unwrap(),
        )
        .unwrap();

        let model = load_domain_model(root).unwrap();
        let index = model.index.expect("index should load");
        assert_eq!(index.embed_config, Some(cfg));
    }

    #[test]
    fn load_domain_model_tolerates_missing_embed_config() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        init_git_repo(root);

        let index_dir = root.join(".yidam").join("index");
        fs::create_dir_all(&index_dir).unwrap();
        fs::write(index_dir.join("corpus.arrow"), b"stub").unwrap();
        fs::write(index_dir.join("meta.json"), "{}").unwrap();

        let model = load_domain_model(root).unwrap();
        let index = model.index.expect("index should load");
        assert_eq!(index.embed_config, None);
    }
}

#[cfg(test)]
mod genesis_domain_tests {
    use super::domain_from_genesis;

    /// The form `yidam/prelude/skills/bootstrap.md` step 8 actually writes.
    #[test]
    fn the_verb_the_bootstrap_writes_is_accepted() {
        assert_eq!(
            domain_from_genesis("genesis: my-domain").as_deref(),
            Some("my-domain")
        );
        assert_eq!(
            domain_from_genesis("overlay: my-domain").as_deref(),
            Some("my-domain")
        );
    }

    /// A subject may carry a summary after an em dash; the domain is what precedes it.
    ///
    /// These are **real genesis subjects**, taken from bootstrapped corpora under
    /// `yidam/tests/results/`, not invented for the test. The em-dash split was a guess about
    /// subject shape until they were looked at — `bootstrap.md` step 8 fixes the verb and says
    /// nothing about what follows it — and every one of them carries a class/instance count
    /// after the dash.
    #[test]
    fn a_summary_after_an_em_dash_is_not_part_of_the_domain() {
        for (subject, domain) in [
            (
                "genesis: causal inference in observational studies \u{2014} 7 classes, 13 instances",
                "causal inference in observational studies",
            ),
            ("genesis: causal inference \u{2014} 3 classes", "causal inference"),
            ("genesis: reports fixture", "reports fixture"),
            (
                "genesis: incidents \u{2014} the retrospective corpus",
                "incidents",
            ),
        ] {
            assert_eq!(
                domain_from_genesis(subject).as_deref(),
                Some(domain),
                "subject {subject:?}"
            );
        }
    }

    /// Repositories created against the old expectation must keep parsing.
    #[test]
    fn the_previously_expected_form_still_parses() {
        assert_eq!(
            domain_from_genesis("chore: genesis \u{2014} my-domain").as_deref(),
            Some("my-domain")
        );
    }

    /// `chore` is not in the closed vocabulary, so the old form could never have been used by
    /// a corpus that passes `yidam vocabulary --check`. That is the defect, stated as a test:
    /// the two accepted forms must not be the same form.
    #[test]
    fn a_subject_naming_no_domain_is_none() {
        assert_eq!(domain_from_genesis("genesis:"), None);
        assert_eq!(
            domain_from_genesis("genesis: \u{2014} only a summary"),
            None
        );
        assert_eq!(domain_from_genesis("establish: something else"), None);
        assert_eq!(domain_from_genesis(""), None);
    }
}

#[cfg(test)]
mod lock_tests {
    /// Each reader of the dependency set is an error beside a `tonpa.lock` that does not load
    /// (#1995), not an empty set, and the error names the lock.
    #[test]
    fn each_dependency_reader_is_an_error_beside_a_lock_that_does_not_load() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::deps::test_lock::lock(root, &["upstream"]);
        let lock = crate::paths::tonpa_lock_path(root);
        std::fs::write(&lock, "[[package]\nname = \n").unwrap();
        for (reader, e) in [
            (
                "dependency_names",
                super::dependency_names(root).err().unwrap(),
            ),
            (
                "dependency_nodes",
                super::dependency_nodes(root, "upstream").err().unwrap(),
            ),
            (
                "all_dependency_nodes",
                super::all_dependency_nodes(root).err().unwrap(),
            ),
        ] {
            let e = format!("{e:#}");
            assert!(e.contains("tonpa.lock"), "{reader}: {e}");
        }
    }

    /// Each is an error beside a `tonpa.toml` that does not load, too (#2003), naming it,
    /// and reads the path dependency it declares once the file loads.
    #[test]
    fn each_dependency_reader_is_an_error_beside_a_tonpa_toml_that_does_not_load() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let corpus = crate::paths::yidam_corpus_dir(&tmp.path().join("sib"));
        std::fs::create_dir_all(corpus.join("concept")).unwrap();
        std::fs::write(corpus.join("concept/weir.yml"), "name: Weir\n").unwrap();
        std::fs::create_dir_all(crate::paths::tonpa_dir(&root)).unwrap();
        let config = crate::paths::tonpa_config_path(&root);
        std::fs::write(&config, "[dependencies.sib]\npath = \"../sib\"\n").unwrap();
        assert_eq!(super::dependency_names(&root).unwrap(), ["sib"]);
        assert_eq!(super::all_dependency_nodes(&root).unwrap().len(), 1);

        std::fs::write(&config, "[dependencies.sib]\npath = \"../sib\"\n[broken\n").unwrap();
        for (reader, e) in [
            (
                "dependency_names",
                super::dependency_names(&root).err().unwrap(),
            ),
            (
                "dependency_nodes",
                super::dependency_nodes(&root, "sib").err().unwrap(),
            ),
            (
                "all_dependency_nodes",
                super::all_dependency_nodes(&root).err().unwrap(),
            ),
        ] {
            let e = format!("{e:#}");
            assert!(e.contains("tonpa.toml"), "{reader}: {e}");
        }
    }
}
