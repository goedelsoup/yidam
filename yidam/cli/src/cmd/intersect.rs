//! `yidam intersect`: one corpus's rules, read against another corpus through a role
//! (RFC-0079, Phases 2 to 4, 6 and 8: #2118, #2119, #2120, #2122 and #2124).
//!
//! A **role** is a directory in the rule corpus, `.yidam/roles/<role>/`, whose `role.toml`
//! declares abstract classes, their typed properties, and the relationships between them. The
//! rule corpus's **norms** are ordinary nodes of the class the role names, and each carries a
//! `selects` query written in the role's vocabulary. A **binding**,
//! `.yidam/intersections/<name>.toml`, is authored by the host and says how a **subject**
//! corpus fills the role.
//!
//! Phase 2 answers one question: which subject nodes does each norm apply to, and what
//! could not be asked. It does it with the query checker and executor `query` already has.
//! A role becomes a schema the checker reads, so a norm is typechecked with no subject in
//! sight. A norm's `selects` is translated into the subject's names, one query per
//! combination of subject classes, and each translation passes the subject's own check before
//! it runs. No executor is written here, and nothing is written to disk.
//!
//! Phase 3 evaluates a norm's `judges` module over the reduct of what the norm selected
//! ([`reduct`]), and holds the module to the equivariance law ([`judge`]): each selected node
//! is `satisfied`, `violated` or `undetermined`, and a module that breaks the law, or fails
//! any other way, gives no verdict at all and is listed under `failures`.
//!
//! Phase 4 evaluates a norm's `measures` script over the same reduct ([`measure`]) and holds
//! its rows to the same law: each selected node may carry named quantities, and a script that
//! fails gives none. A build without `calculators-gluon` evaluates no script and reports the
//! measure `declined`, which is not a failure.
//!
//! Phase 8 (#2124) lets `run --land` commit what a run returned ([`land`]): one record per
//! binding, each row naming the files and pins it rests on. Every other invocation still
//! writes nothing.
//!
//! Phase 6 (#2122) reads a subject against several layers at once. Each layer is evaluated
//! alone, and the host's `[[precedence]]` marks a preempted verdict, or quantity (RFC-0087
//! §5), without changing it.
//! Nodes that norms of two layers select with no precedence between them are listed under
//! `overlaps`, and not judged.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::{Deserialize, Serialize};

use crate::cmd::lint::checks::class_of;
use crate::cmd::query::{check, exec, lang};
use crate::corpus::{Class, Edges, Node};
use crate::newer::PinAt;
use crate::report::Format;
use crate::universal::Universal;

pub(crate) mod collate;
pub(crate) mod diff;
mod judge;
#[cfg(test)]
pub(crate) mod keys;
pub(crate) mod land;
pub(crate) mod maps;
mod measure;
mod reduct;

pub(crate) use maps::{translate, Direction, Maps, RelBinding, Translation};

#[derive(Debug, Subcommand)]
pub enum IntersectCommand {
    /// Check every role against its fixtures, every binding against its subject, and every
    /// collation against each of its seats
    ///
    /// With a name, checks that one binding or collation. Exits nonzero on a load error, a
    /// norm the role or a subject refuses, a seat that could not be read, or any gap.
    Check {
        /// A binding or a collation under `.yidam/intersections/`, without `.toml`
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Say which subject nodes each norm of a binding applies to, and what could not be asked
    ///
    /// Exits nonzero on a load error or a norm that could not be evaluated, and not on a gap.
    /// Exits 1 on a `violated` verdict too, where the binding sets `fail_on_violated = true`.
    /// Writes nothing unless `--land` is given.
    Run {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the rows as `.yidam/runs/intersect/<name>/record.json`, each with the files
        /// and pins it rests on. Refused unless every seat is pinned or committed
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read a binding at two commits of the host and say which bound nodes entered, left or
    /// moved
    ///
    /// Each commit is read from its tree, and neither is checked out. A node is the same node
    /// at both when its path is, or when it moved with `yidam rename`. Refuses a live path
    /// seat and a dependency seat whose pin differs between the two. Writes nothing.
    Diff {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Two commits of the host, `<base>..<head>`
        range: String,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read one role against many seats and print one table: a row per norm, a column per
    /// seat
    ///
    /// Reads a collation, `[template]` and `[[seats]]`, and evaluates the template once per
    /// seat as `run` would evaluate a binding with that seat as its subject. Exits nonzero on
    /// a load error, a seat that could not be read, or a norm that could not be evaluated,
    /// and not on a gap. Writes nothing unless `--land` is given.
    Collate {
        /// A collation under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the table as `.yidam/runs/intersect/<name>/record.json`, a row per cell with
        /// the files and pins it rests on. Refused unless every seat is pinned or committed,
        /// and every cell was evaluated
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

/// `yidam intersect`'s arguments.
#[derive(clap::Args, Debug)]
pub struct IntersectArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: IntersectCommand,
}

impl IntersectArgs {
    /// Run `yidam intersect` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

pub fn run(root: Option<&Path>, sub: IntersectCommand) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    match sub {
        IntersectCommand::Check { name, format } => check_command(&root, name.as_deref(), format),
        IntersectCommand::Run {
            name,
            land: true,
            format,
        } => land::run(&root, &name, format),
        IntersectCommand::Diff {
            name,
            range,
            format,
        } => diff::run(&root, &name, &range, format),
        IntersectCommand::Collate {
            name,
            land: true,
            format,
        } => land::run_collation(&root, &name, format),
        IntersectCommand::Collate { name, format, .. } => {
            let report = collate::evaluate(&root, &name)?;
            let passed = report.failures.is_empty();
            crate::report::gate(&root, format, report, passed, collate::print)
        }
        IntersectCommand::Run { name, format, .. } => {
            let (report, _) = evaluate_binding(&root, &name)?;
            let passed = report.passed();
            crate::report::gate(&root, format, report, passed, print_run)
        }
    }
}

// ── the files ─────────────────────────────────────────────────────────────────

/// `role.toml`, as written.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RoleFile {
    #[serde(default)]
    description: String,
    norms: NormsDecl,
    #[serde(default)]
    classes: BTreeMap<String, RoleClassDecl>,
    #[serde(default)]
    relationships: BTreeMap<String, RoleRelDecl>,
}

/// The local class whose nodes are the norms, and the property carrying each rule form.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct NormsDecl {
    class: String,
    selects: String,
    /// The property naming each norm's `judges` module, a `.rego` file beside `role.toml`.
    #[serde(default)]
    judges: Option<String>,
    /// The property naming each norm's `measures` script, a `.glu` file beside `role.toml`.
    #[serde(default)]
    measures: Option<String>,
    /// The property listing the role properties each norm's rule reads of a node it selects.
    #[serde(default)]
    reads: Option<String>,
    /// The parameters a norm may hold, by name: each the name of a property on the norm's
    /// node, whose value its `measures` script reads beside `selected` (RFC-0087 §1).
    #[serde(default)]
    parameters: BTreeMap<String, RolePropDecl>,
}

/// The one parameter type the first version carries (RFC-0087, open question 2).
const PARAMETER_TYPE: &str = "number";

/// The signal a script's selection already arrives as, so no parameter may take its name.
const SELECTED: &str = "selected";

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RoleClassDecl {
    #[serde(default)]
    description: String,
    #[serde(default)]
    properties: BTreeMap<String, RolePropDecl>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RolePropDecl {
    r#type: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RoleRelDecl {
    from: String,
    to: String,
    #[serde(default)]
    description: String,
}

/// A fixture: a small subject written in the role's own vocabulary.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct FixtureFile {
    #[serde(default)]
    nodes: Vec<FixtureNode>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct FixtureNode {
    id: String,
    class: String,
    #[serde(default)]
    #[cfg_attr(test, schemars(with = "BTreeMap<String, serde_json::Value>"))]
    properties: BTreeMap<String, toml::Value>,
    #[serde(default)]
    links: Vec<FixtureLink>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct FixtureLink {
    relationship: String,
    to: String,
}

/// `.yidam/intersections/<name>.toml`, as written.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct BindingFile {
    /// Whether a `violated` verdict fails `intersect run` on this binding (#2624). The host
    /// opts in: a default of true would make a dependency's rule a gate on the host's CI the
    /// day it is installed.
    #[serde(default)]
    fail_on_violated: bool,
    subject: SubjectDecl,
    #[serde(default)]
    layers: Vec<LayerDecl>,
    #[serde(default)]
    precedence: Vec<PrecedenceDecl>,
}

/// Which side the host follows where two layers both judge one node (RFC-0079 §10). A side that
/// names only its layer stands for the norm of the same name as the other side's (#2769).
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct PrecedenceDecl {
    /// A layer's name, or `<layer>:<norm>`.
    over: String,
    /// A layer's name, or `<layer>:<norm>`.
    by: String,
    /// A node in the host's own corpus that says why.
    because: String,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct SubjectDecl {
    corpus: String,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct LayerDecl {
    /// What the report and `[[precedence]]` call the layer. Defaults to `corpus`.
    #[serde(default)]
    name: Option<String>,
    corpus: String,
    role: String,
    /// Role class → the subject classes under it.
    #[serde(default)]
    classes: maps::ClassMap,
    /// Role class → subject class → role property → subject property.
    #[serde(default)]
    properties: maps::PropertyMap,
    /// Role relationship → the subject relationship, and which way it is written.
    #[serde(default)]
    relationships: maps::RelationshipMap,
}

impl LayerDecl {
    /// The layer's three maps, as written.
    fn maps(&self) -> Maps {
        Maps {
            classes: self.classes.clone(),
            properties: self.properties.clone(),
            relationships: self.relationships.clone(),
        }
    }

    /// Refuse maps that contradict each other, which the file shows whatever the role and the
    /// subject declare: a subject class under two role classes, or a property mapped for a class
    /// the layer does not bind.
    fn refuse_contradiction(&self, file: &str) -> Result<()> {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for (role_class, subject_classes) in &self.classes {
            for sc in subject_classes {
                if let Some(prev) = seen.insert(sc, role_class) {
                    if prev != role_class {
                        bail!(
                            "{file}: subject class `{sc}` sits under both `{prev}` and \
                             `{role_class}`; a subject class has one role class per layer"
                        );
                    }
                }
            }
        }
        for (role_class, by_subject) in &self.properties {
            for sc in by_subject.keys() {
                if seen.get(sc.as_str()) != Some(&role_class.as_str()) {
                    bail!(
                        "{file}: properties are mapped for `{role_class}` on `{sc}`, which the \
                         binding does not put under `{role_class}`"
                    );
                }
            }
        }
        Ok(())
    }
}

// ── a corpus, opened ──────────────────────────────────────────────────────────

/// A corpus read for this command: the host's own, or a dependency's.
pub(crate) struct Opened {
    /// `"."`, or the dependency's name.
    name: String,
    /// The corpus's `roles/`, on disk or in a commit's tree.
    roles: RoleFiles,
    nodes: Vec<Node>,
    edges: Edges,
    classes: Vec<Class>,
    universal: Universal,
    /// The prefix [`exec::id_of`] strips.
    corpus_dir: String,
    /// What a node's `rel` is prefixed with to make it a path from the corpus's own root.
    rel_prefix: &'static str,
    pin: String,
    /// Where the corpus's own `.yidam.toml` is, which says whether a `role.toml` this binary
    /// refuses may be a later release's (#2592).
    manifest: PinAt,
}

/// Where a corpus's `roles/` is read from: a directory on disk, or the files a commit's tree
/// holds under it (RFC-0085 §1). Every reader of a role, its norms' rule files and its
/// fixtures reads through this, so a role at a past commit loads as the one on disk does.
pub(crate) enum RoleFiles {
    /// The `roles/` directory.
    Disk(PathBuf),
    /// Every file under `roles/` at a commit, keyed by its path below `roles/`, such as
    /// `evidence/role.toml`.
    Tree(BTreeMap<String, Vec<u8>>),
}

impl RoleFiles {
    /// Each role's directory name, sorted. A file directly under `roles/` is not a role.
    fn names(&self) -> Result<Vec<String>> {
        let mut names: Vec<String> = match self {
            Self::Disk(dir) => match std::fs::read_dir(dir) {
                Ok(entries) => entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir() && !crate::walk::is_git_dir(&e.path()))
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .collect(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
            },
            Self::Tree(files) => files
                .keys()
                .filter_map(|k| k.split_once('/').map(|(role, _)| role.to_string()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        names.sort();
        Ok(names)
    }

    /// The bytes of `rel`, a path below the role's directory, or `None` when it is not there.
    fn read(&self, role: &str, rel: &str) -> std::io::Result<Option<Vec<u8>>> {
        match self {
            Self::Disk(dir) => match std::fs::read(dir.join(role).join(rel)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            },
            Self::Tree(files) => Ok(files.get(&format!("{role}/{rel}")).cloned()),
        }
    }

    /// The stems of the `.toml` files in a role's `fixtures/`, sorted.
    fn fixtures(&self, role: &str) -> Result<Vec<String>> {
        let mut stems: Vec<String> = match self {
            Self::Disk(dir) => {
                let fixtures = dir.join(role).join("fixtures");
                match std::fs::read_dir(&fixtures) {
                    Ok(entries) => entries
                        .filter_map(|e| e.ok())
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
                        .collect(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                    Err(e) => {
                        return Err(e).with_context(|| format!("reading {}", fixtures.display()))
                    }
                }
            }
            Self::Tree(files) => {
                let prefix = format!("{role}/fixtures/");
                files
                    .keys()
                    .filter_map(|k| k.strip_prefix(&prefix))
                    .filter(|f| !f.contains('/'))
                    .filter_map(|f| f.strip_suffix(".toml"))
                    .map(str::to_string)
                    .collect()
            }
        };
        stems.sort();
        Ok(stems)
    }
}

impl Opened {
    fn host(root: &Path) -> Self {
        let graph = crate::cmd::query::Graph::load(root);
        Self::local(
            graph,
            RoleFiles::Disk(root.join(".yidam").join("roles")),
            PinAt::Disk(root.to_path_buf()),
        )
    }

    /// The host's own corpus from `graph`, with its roles read from `roles`: the working
    /// tree's, or a commit's (RFC-0085 §1). `manifest` is where that state's `.yidam.toml` is.
    fn local(graph: crate::cmd::query::Graph, roles: RoleFiles, manifest: PinAt) -> Self {
        Self {
            name: ".".to_string(),
            roles,
            nodes: graph.nodes,
            edges: graph.edges,
            classes: graph.classes,
            universal: graph.universal,
            corpus_dir: graph.corpus_dir,
            rel_prefix: "",
            pin: "local".to_string(),
            manifest,
        }
    }

    /// `locked` is what [`require_pinned_subject`] or [`require_pinned_layer`] returned: the
    /// lock entry the installed copy was verified against, or `None` for a live path.
    fn dependency(
        root: &Path,
        name: &str,
        locked: Option<&crate::deps::LockedPackage>,
    ) -> Result<Self> {
        let Some(dep) = crate::deps::resolved(root)?
            .into_iter()
            .find(|d| d.name == name)
        else {
            bail!(
                "`{name}` is not `.` and not a dependency this repository can read: declare it \
                 in .yidam/tonpa.toml, and fetch it if it is not a path"
            );
        };
        let pin = match (dep.kind, locked) {
            (crate::deps::DependencyKind::Fetched, Some(p)) => p.pin().to_string(),
            (crate::deps::DependencyKind::Path, _) => "unpinned".to_string(),
            (crate::deps::DependencyKind::Fetched, None) => bail!(
                "`{name}` is read from an installed copy that was not checked against \
                 tonpa.lock"
            ),
        };
        Ok(Self::read(name, &dep.corpus_dir, pin))
    }

    /// The copy installed under `.yidam/tonpa/<name>/`, which the caller has verified is the
    /// one `pin` names.
    fn installed(root: &Path, name: &str, pin: String) -> Self {
        Self::read(
            name,
            &crate::paths::tonpa_dir(root).join(name).join("corpus"),
            pin,
        )
    }

    /// A dependency's corpus from `dir`, its `corpus/`, with `roles/` beside it.
    fn read(name: &str, dir: &Path, pin: String) -> Self {
        let owner = dir.parent().unwrap_or(dir).to_path_buf();
        let overlay = crate::corpus::Overlay::default();
        let nodes =
            crate::corpus::load_nodes(&owner, &crate::walk::walk_corpus_instances(dir), &overlay);
        Self {
            name: name.to_string(),
            roles: RoleFiles::Disk(owner.join("roles")),
            edges: Edges::build(&nodes),
            nodes,
            classes: crate::corpus::load_classes(
                &owner,
                &crate::walk::walk_ont_files(dir),
                &overlay,
            ),
            universal: Universal::parse(
                &std::fs::read_to_string(dir.join("universal.yml")).unwrap_or_default(),
            ),
            corpus_dir: "corpus".to_string(),
            rel_prefix: ".yidam/",
            pin,
            // A live path's `corpus/` is under the sibling's `.yidam/`, with its pin above that.
            manifest: match owner.parent() {
                Some(root) if owner.ends_with(".yidam") => PinAt::Disk(root.to_path_buf()),
                _ => PinAt::Nowhere,
            },
        }
    }

    fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.name == name)
    }

    fn schema(&self) -> check::Schema<'_> {
        check::Schema {
            classes: &self.classes,
            universal: &self.universal,
            authored: exec::authored(&self.nodes),
        }
    }

    /// The declared type of a property on a class, or `None` when neither the class nor the
    /// universal properties declare it.
    fn property_type(&self, class: &str, property: &str) -> Option<String> {
        self.universal
            .declared_type_for(self.class(class), property)
            .map(str::to_string)
    }
}

/// A rule layer's role files must be what the report's pin says they are (RFC-0079 §11).
///
/// A live path dependency is read in place and reported `unpinned`. A pinned path dependency
/// is read from its materialised copy, which the lock must hash the role of and which must
/// still verify. A fetched bundle, or a bundled copy named only in the lock, is read from its
/// unpacked archive, which must still be the one locked and must carry `roles/`. Anything
/// else is refused by name, with no fallback: a layer read from files the pin does not cover
/// would report a pin it does not have.
fn require_pinned_layer(
    root: &Path,
    name: &str,
    role: &str,
) -> Result<Option<crate::deps::LockedPackage>> {
    let Some(locked) = locked_seat(root, "layer", name)? else {
        return Ok(None);
    };
    let tonpa = crate::paths::tonpa_dir(root);
    if locked.rev.is_some() {
        if !locked.roles.contains_key(role) {
            bail!(
                "layer `{name}` is a pinned path dependency and tonpa.lock hashes no role \
                 `{role}` for it; run `yidam tonpa install` to lock the roles at its commit"
            );
        }
    } else if !tonpa.join(name).join("roles").is_dir() {
        bail!(
            "layer `{name}` is a bundle with no roles/; it was built before rule files \
             travelled in a bundle (RFC-0079 §11), so rebuild it with this CLI"
        );
    }
    require_installed(root, "layer", name, &locked)?;
    Ok(Some(locked))
}

/// A dependency subject is held to its pin as a layer is (#2285), less the roles a subject
/// does not read: a live path is read in place and reported `unpinned`, and an installed copy
/// must be the one `tonpa.lock` pins. Otherwise the report's `subject.pin` would name a commit
/// whose bytes were not the ones read.
fn require_pinned_subject(root: &Path, name: &str) -> Result<Option<crate::deps::LockedPackage>> {
    let Some(locked) = locked_seat(root, "subject", name)? else {
        return Ok(None);
    };
    require_installed(root, "subject", name, &locked)?;
    Ok(Some(locked))
}

/// The lock entry a dependency seat is read under, or `None` for a live path dependency,
/// which has none. `seat` is `subject` or `layer`.
fn locked_seat(root: &Path, seat: &str, name: &str) -> Result<Option<crate::deps::LockedPackage>> {
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    let dep = config.dependencies.get(name);
    if dep.is_some_and(crate::deps::Dependency::is_live_path) {
        return Ok(None);
    }
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    let Some(locked) = lock.packages.into_iter().find(|p| p.name == name) else {
        match dep {
            Some(_) => bail!(
                "{seat} `{name}` is not installed: tonpa.lock has no entry for it; run `yidam \
                 tonpa install`"
            ),
            None => bail!("{seat} `{name}` is not a dependency declared in .yidam/tonpa.toml"),
        }
    };
    Ok(Some(locked))
}

/// The copy under `.yidam/tonpa/<name>/` must be the one `locked` pins.
fn require_installed(
    root: &Path,
    seat: &str,
    name: &str,
    locked: &crate::deps::LockedPackage,
) -> Result<()> {
    if !crate::deps::verify_installed(name, &crate::paths::tonpa_dir(root), locked)? {
        bail!(
            "{seat} `{name}` is not the copy tonpa.lock pins; run `yidam tonpa install` to \
             restore it"
        );
    }
    Ok(())
}

// ── roles ─────────────────────────────────────────────────────────────────────

/// One norm: a node of the role's norm class, and its `selects` parsed.
struct Norm {
    /// `class/name`.
    id: String,
    /// The node file, from the rule corpus's root.
    rel: String,
    sha256: String,
    selects: String,
    /// `Err` is a `selects` that does not parse — a failure, reported, rather than a load
    /// error, because it is the same kind of mistake as one the role's check refuses.
    query: std::result::Result<lang::Query, check::Rejection>,
    /// The module that judges what it selects, where the norm names one.
    judge: Option<judge::Judge>,
    /// The script that measures what it selects, where the norm names one.
    measure: Option<measure::Measure>,
    /// The role's declared parameters this norm holds a value for, by name. What its
    /// `measures` script is passed, and nothing else of the node.
    parameters: Vec<ParameterRow>,
    /// The properties of the class it selects that its rule reads, as the norm lists them. A
    /// subject class that leaves one unbound is not put to the norm (RFC-0079 §4). Empty where
    /// the norm lists none, and then nothing is known of what its rule reads.
    reads: Vec<String>,
}

impl Norm {
    /// Whether anything is evaluated over this norm's reduct.
    fn has_rule(&self) -> bool {
        self.judge.is_some() || self.measure.is_some()
    }

    /// The files this one norm is read from: its node, its `judges` module and the test
    /// beside it, and its `measures` script.
    fn files(&self) -> Vec<FileRow> {
        let judged = self.judge.iter().flat_map(|j| {
            std::iter::once((&j.module.rel, &j.module.sha256))
                .chain(j.test.iter().map(|t| (&t.rel, &t.sha256)))
        });
        let measured = self
            .measure
            .iter()
            .map(|m| (&m.script.rel, &m.script.sha256));
        std::iter::once((&self.rel, &self.sha256))
            .chain(judged)
            .chain(measured)
            .map(|(path, sha256)| FileRow {
                path: path.clone(),
                sha256: sha256.clone(),
            })
            .collect()
    }
}

struct Fixture {
    name: String,
    rel: String,
    sha256: String,
    nodes: Vec<Node>,
    edges: Edges,
}

/// The directory a fixture's node ids are read under.
const FIXTURE_DIR: &str = "corpus";

impl Fixture {
    fn view(&self) -> reduct::View<'_> {
        reduct::View {
            nodes: &self.nodes,
            edges: &self.edges,
            corpus_dir: FIXTURE_DIR,
        }
    }
}

struct Role {
    name: String,
    file: RoleFile,
    toml_rel: String,
    toml_sha256: String,
    schema: Vec<Class>,
    universal: Universal,
    norms: Vec<Norm>,
    fixtures: Vec<Fixture>,
}

impl Role {
    fn schema(&self) -> check::Schema<'_> {
        check::Schema {
            classes: &self.schema,
            universal: &self.universal,
            authored: BTreeMap::new(),
        }
    }

    /// Every file this role contributed, with its hash.
    fn files(&self, with_fixtures: bool) -> Vec<FileRow> {
        let mut files = vec![FileRow {
            path: self.toml_rel.clone(),
            sha256: self.toml_sha256.clone(),
        }];
        files.extend(self.norms.iter().map(|n| FileRow {
            path: n.rel.clone(),
            sha256: n.sha256.clone(),
        }));
        // Every rule file evaluated, once each though two norms may share a module.
        let mut judged: BTreeMap<&str, &str> = BTreeMap::new();
        for j in self.norms.iter().filter_map(|n| n.judge.as_ref()) {
            for f in std::iter::once(&j.module).chain(j.test.as_ref()) {
                judged.insert(&f.rel, &f.sha256);
            }
        }
        // A measure's script is listed in every build, evaluated or declined: the report says
        // which files the answer was read from, and a declined script is one of them.
        for m in self.norms.iter().filter_map(|n| n.measure.as_ref()) {
            judged.insert(&m.script.rel, &m.script.sha256);
        }
        files.extend(judged.into_iter().map(|(path, sha256)| FileRow {
            path: path.to_string(),
            sha256: sha256.to_string(),
        }));
        if with_fixtures {
            files.extend(self.fixtures.iter().map(|f| FileRow {
                path: f.rel.clone(),
                sha256: f.sha256.clone(),
            }));
        }
        files
    }
}

/// Every role a corpus carries, sorted by name.
///
/// All of them, even when one is asked for: a class named as the norm class by two roles is a
/// load error, and that cannot be seen from one role.
fn load_roles(corpus: &Opened) -> Result<Vec<Role>> {
    let mut roles: Vec<Role> = Vec::new();
    for name in corpus.roles.names()? {
        let role = load_role(corpus, &name)?;
        if let Some(other) = roles
            .iter()
            .find(|r| r.file.norms.class == role.file.norms.class)
        {
            bail!(
                "roles `{}` and `{name}` in `{}` both name `{}` as their norm class; a class \
                 holds the norms of one role only",
                other.name,
                corpus.name,
                role.file.norms.class
            );
        }
        roles.push(role);
    }
    Ok(roles)
}

/// A file this command reads strictly, under the line that names a later release where `pin`
/// explains the refusal (#2592, #2763). `file` is what the error calls it.
fn read_toml<T: serde::de::DeserializeOwned>(file: &str, text: &str, pin: &PinAt) -> Result<T> {
    toml::from_str(text).map_err(|e| {
        let newer = crate::newer::cause(&e, pin);
        let refused = anyhow::Error::new(e).context(format!("{file} does not load"));
        crate::newer::explained(refused, newer)
    })
}

fn load_role(corpus: &Opened, name: &str) -> Result<Role> {
    let toml_rel = format!(".yidam/roles/{name}/role.toml");
    let bytes = corpus
        .roles
        .read(name, "role.toml")
        .map_err(anyhow::Error::new)
        .and_then(|b| b.ok_or_else(|| anyhow::anyhow!("no such file")))
        .with_context(|| format!("role `{name}` has no readable {toml_rel}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let what = format!("{toml_rel} in `{}`", corpus.name);
    let file: RoleFile = read_toml(&what, &text, &corpus.manifest)?;
    crate::tiers::warn_keys(crate::tiers::Kind::Role, &text);

    for (parameter, decl) in &file.norms.parameters {
        if parameter == SELECTED {
            bail!(
                "{toml_rel}: parameter `{SELECTED}` is the signal a measure's selection already \
                 arrives as; name the parameter something else"
            );
        }
        if decl.r#type != PARAMETER_TYPE {
            bail!(
                "{toml_rel}: parameter `{parameter}` is of type `{}`; the first version carries \
                 numbers only, so a parameter's type is `{PARAMETER_TYPE}`",
                decl.r#type
            );
        }
    }

    for (rel, decl) in &file.relationships {
        for end in [&decl.from, &decl.to] {
            if !file.classes.contains_key(end) {
                bail!("{toml_rel}: relationship `{rel}` names `{end}`, which the role does not declare as a class");
            }
        }
    }

    let schema = role_schema(name, &file)?;
    let norms = load_norms(corpus, name, &file)?;
    let fixtures = load_fixtures(corpus, name, &file)?;

    Ok(Role {
        name: name.to_string(),
        toml_rel,
        toml_sha256: crate::deps::sha256_hex(&bytes),
        file,
        schema,
        universal: Universal::parse(""),
        norms,
        fixtures,
    })
}

/// The role as class files the query checker can read.
///
/// Each relationship is an edge on its `from` class, and every class is `exhaustive`, so a
/// hop the role does not declare is refused rather than allowed by silence.
fn role_schema(role: &str, file: &RoleFile) -> Result<Vec<Class>> {
    let mut out = Vec::new();
    for (name, decl) in &file.classes {
        let properties: Vec<serde_json::Value> = decl
            .properties
            .iter()
            .map(|(p, d)| {
                serde_json::json!({ "name": p, "type": d.r#type, "description": d.description })
            })
            .collect();
        let edges: Vec<serde_json::Value> = file
            .relationships
            .iter()
            .filter(|(_, r)| &r.from == name)
            .map(|(rel, r)| {
                serde_json::json!({
                    "relationship": rel,
                    "target": r.to,
                    "direction": "out",
                    "description": r.description,
                })
            })
            .collect();
        let doc = serde_json::json!({
            "class": name,
            "label": name,
            "description": decl.description,
            "edge_policy": "exhaustive",
            "properties": properties,
            "edges": edges,
        });
        let text = yidam_core::yaml::to_string(&doc)
            .with_context(|| format!("writing role `{role}`'s class `{name}` as a schema"))?;
        out.push(Class::parse(
            format!(".yidam/roles/{role}/{name}.ont.yml"),
            text,
        ));
    }
    Ok(out)
}

fn load_norms(corpus: &Opened, role: &str, file: &RoleFile) -> Result<Vec<Norm>> {
    let mut norms = Vec::new();
    for node in &corpus.nodes {
        if class_of(node) != file.norms.class {
            continue;
        }
        let id = node_id(node, &corpus.corpus_dir);
        let Some(selects) = exec::node_scalars(node, &file.norms.selects)
            .into_iter()
            .next()
        else {
            bail!(
                "norm `{id}` of role `{role}` carries no `{}`; every norm says what it selects",
                file.norms.selects
            );
        };
        let query = lang::parse(&selects).map_err(|e| check::Rejection {
            step: e.token,
            code: check::code::PARSE,
            message: e.message,
        });
        if let Ok(q) = &query {
            for step in &q.steps {
                if step.class == "*" {
                    bail!(
                        "norm `{id}` selects `*`; a norm names the role's classes, and `*` \
                         would be read against whatever the subject declares"
                    );
                }
                if step.anchor.is_some() {
                    bail!(
                        "norm `{id}` selects by a semantic anchor; an anchor ranks by an \
                         embedding of the subject, which the rule corpus did not compute"
                    );
                }
            }
        }
        let judge = match &file.norms.judges {
            Some(prop) => match exec::node_scalars(node, prop).into_iter().next() {
                Some(name) => Some(judge::load(&corpus.roles, role, &id, &name)?),
                None => None,
            },
            None => None,
        };
        let measure = match &file.norms.measures {
            Some(prop) => match exec::node_scalars(node, prop).into_iter().next() {
                Some(name) => Some(measure::load(&corpus.roles, role, &id, &name)?),
                None => None,
            },
            None => None,
        };
        let parameters = norm_parameters(node, &id, role, file)?;
        let reads = norm_reads(node, &id, role, file)?;
        if !reads.is_empty() && judge.is_none() && measure.is_none() {
            bail!(
                "norm `{id}` of role `{role}` lists what its rule reads ({}) and names no rule",
                reads.join(", ")
            );
        }
        norms.push(Norm {
            id,
            rel: format!("{}{}", corpus.rel_prefix, node.rel),
            sha256: crate::deps::sha256_hex(node.text.as_bytes()),
            selects,
            query,
            judge,
            measure,
            parameters,
            reads,
        });
    }
    norms.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(norms)
}

/// The values a norm holds for the role's declared parameters, in the order of their names.
///
/// A declared name the node does not carry, or carries as null, is passed nothing. A value
/// that is not a finite number is a load error in every build, whether or not this one runs
/// the script. A property the role does not declare is not read at all.
fn norm_parameters(
    node: &Node,
    id: &str,
    role: &str,
    file: &RoleFile,
) -> Result<Vec<ParameterRow>> {
    let mut out = Vec::new();
    for name in file.norms.parameters.keys() {
        let Some(value) = node
            .inst
            .properties
            .as_ref()
            .and_then(|m| m.get(yidam_core::yaml::Value::String(name.clone())))
        else {
            continue;
        };
        let number = match value {
            yidam_core::yaml::Value::Null => continue,
            yidam_core::yaml::Value::Number(n) => match (n.as_i64(), n.as_f64()) {
                (Some(i), _) => Some(serde_json::Number::from(i)),
                (None, Some(f)) => serde_json::Number::from_f64(f),
                _ => None,
            },
            _ => None,
        };
        let Some(number) = number else {
            bail!(
                "norm `{id}` of role `{role}` holds a `{name}` that is not a number; the role \
                 declares `{name}` a parameter of type `{PARAMETER_TYPE}`, and its value is an \
                 integer or a finite decimal"
            );
        };
        out.push(ParameterRow {
            name: name.clone(),
            value: serde_json::Value::Number(number),
        });
    }
    Ok(out)
}

/// The role properties a norm says its rule reads: one name, or a list of them.
///
/// Anything else is a load error, since a list read as empty would judge the nodes it was
/// written to leave out. Whether the role declares each name is [`role_checked`]'s to say.
fn norm_reads(node: &Node, id: &str, role: &str, file: &RoleFile) -> Result<Vec<String>> {
    use yidam_core::yaml::Value;
    let Some(property) = &file.norms.reads else {
        return Ok(Vec::new());
    };
    let value = node
        .inst
        .properties
        .as_ref()
        .and_then(|m| m.get(Value::String(property.clone())));
    let names: Option<Vec<String>> = match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::String(name)) => Some(vec![name.clone()]),
        Some(Value::Sequence(items)) => items
            .iter()
            .map(|i| i.as_str().map(str::to_string))
            .collect(),
        Some(_) => None,
    };
    names.with_context(|| {
        format!(
            "norm `{id}` of role `{role}` holds a `{property}` that is not a property's name or \
             a list of them"
        )
    })
}

fn load_fixtures(corpus: &Opened, role: &str, file: &RoleFile) -> Result<Vec<Fixture>> {
    let files = &corpus.roles;
    let mut out = Vec::new();
    for stem in files.fixtures(role)? {
        let rel = format!(".yidam/roles/{role}/fixtures/{stem}.toml");
        let bytes = files
            .read(role, &format!("fixtures/{stem}.toml"))
            .map_err(anyhow::Error::new)
            .and_then(|b| b.ok_or_else(|| anyhow::anyhow!("no such file")))
            .with_context(|| format!("reading {rel}"))?;
        let text = String::from_utf8_lossy(&bytes);
        let parsed: FixtureFile = read_toml(&rel, &text, &corpus.manifest)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Fixture, &text);
        let nodes = fixture_nodes(&rel, file, &parsed)?;
        out.push(Fixture {
            name: stem,
            rel,
            sha256: crate::deps::sha256_hex(&bytes),
            edges: Edges::build(&nodes),
            nodes,
        });
    }
    Ok(out)
}

/// A fixture's nodes, built in memory as the node files they stand for.
///
/// Each is parsed by [`Node::parse`] from the YAML a node file would hold, under a path no
/// corpus has, so the executor and the edge resolver read it exactly as they read a node on
/// disk.
fn fixture_nodes(rel: &str, role: &RoleFile, fixture: &FixtureFile) -> Result<Vec<Node>> {
    let mut classes: BTreeMap<&str, &str> = BTreeMap::new();
    for n in &fixture.nodes {
        let Some(class) = role.classes.get(&n.class) else {
            bail!(
                "{rel}: node `{}` is of class `{}`, which the role does not declare",
                n.id,
                n.class
            );
        };
        if classes.insert(&n.id, &n.class).is_some() {
            bail!("{rel}: two nodes are called `{}`", n.id);
        }
        if let Some(p) = n
            .properties
            .keys()
            .find(|p| !class.properties.contains_key(*p))
        {
            bail!(
                "{rel}: node `{}` sets `{p}`, which the role does not declare on `{}`",
                n.id,
                n.class
            );
        }
    }

    let mut nodes = Vec::new();
    for n in &fixture.nodes {
        let mut links = Vec::new();
        for link in &n.links {
            let Some(decl) = role.relationships.get(&link.relationship) else {
                bail!(
                    "{rel}: node `{}` links by `{}`, which the role does not declare",
                    n.id,
                    link.relationship
                );
            };
            if decl.from != n.class {
                bail!(
                    "{rel}: node `{}` links by `{}`, which the role authors on `{}`",
                    n.id,
                    link.relationship,
                    decl.from
                );
            }
            let Some(target_class) = classes.get(link.to.as_str()) else {
                bail!(
                    "{rel}: node `{}` links to `{}`, which the fixture does not hold",
                    n.id,
                    link.to
                );
            };
            if *target_class != decl.to {
                bail!(
                    "{rel}: node `{}` links by `{}` to a `{target_class}`; the role says it lands on `{}`",
                    n.id,
                    link.relationship,
                    decl.to
                );
            }
            links.push(serde_json::json!({
                "target": format!("../{target_class}/{}.yml", link.to),
                "relationship": link.relationship,
            }));
        }
        let properties: serde_json::Map<String, serde_json::Value> = n
            .properties
            .iter()
            .map(|(k, v)| (k.clone(), toml_to_json(v)))
            .collect();
        let doc = serde_json::json!({
            "class": n.class,
            "label": n.id,
            "properties": properties,
            "links": links,
        });
        let text = yidam_core::yaml::to_string(&doc)
            .with_context(|| format!("{rel}: writing node `{}`", n.id))?;
        let node_rel = format!("corpus/{}/{}.yml", n.class, n.id);
        nodes.push(Node::parse(
            PathBuf::from("/fixture").join(&node_rel),
            node_rel,
            text,
        ));
    }
    Ok(nodes)
}

fn toml_to_json(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::from(*i),
        toml::Value::Float(f) => serde_json::Value::from(*f),
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
        toml::Value::Array(a) => serde_json::Value::Array(a.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => serde_json::Value::Object(
            t.iter()
                .map(|(k, v)| (k.clone(), toml_to_json(v)))
                .collect(),
        ),
    }
}

/// A node's id as the report spells it: `class/name`, without the file's extension.
fn node_id(node: &Node, corpus_dir: &str) -> String {
    strip_yml(exec::id_of(node, corpus_dir))
}

fn strip_yml(id: String) -> String {
    match id.strip_suffix(".yml") {
        Some(stripped) => stripped.to_string(),
        None => id,
    }
}

// ── the binding ───────────────────────────────────────────────────────────────

/// A binding's layer, checked against its role and its subject.
struct Layer {
    /// The layer's name: its `name`, or its corpus.
    name: String,
    maps: Maps,
}

impl Layer {
    /// The layer a role's fixtures are read through: every role class bound to itself, every
    /// property to itself, every relationship to itself the same way round. A fixture is
    /// written in the role's vocabulary, so this is the binding it already is, and it lets
    /// one [`reduct::build`] serve `check` on fixtures and `run` on a subject.
    fn identity(role: &RoleFile) -> Self {
        let maps = Maps {
            classes: role
                .classes
                .keys()
                .map(|c| (c.clone(), vec![c.clone()]))
                .collect(),
            properties: role
                .classes
                .iter()
                .map(|(c, decl)| {
                    let props = decl
                        .properties
                        .keys()
                        .map(|p| (p.clone(), p.clone()))
                        .collect();
                    (c.clone(), BTreeMap::from([(c.clone(), props)]))
                })
                .collect(),
            relationships: role
                .relationships
                .keys()
                .map(|r| {
                    (
                        r.clone(),
                        RelBinding {
                            relationship: r.clone(),
                            direction: Direction::Same,
                        },
                    )
                })
                .collect(),
        };
        Self {
            name: ".".to_string(),
            maps,
        }
    }
}

/// The seats a binding or a collation names, by corpus: what a landing pins or holds to
/// `HEAD`, and what a cluster pod has to install before it can evaluate (#2286, #2355).
pub(crate) struct Seats {
    /// The corpora read as subjects, each `.` or a dependency's name: a binding's one subject,
    /// or a collation's seats in the file's order.
    pub subjects: Vec<String>,
    /// Each rule corpus's `(corpus, role)`: a binding's layers in its order, or a collation's
    /// one template.
    pub layers: Vec<(String, String)>,
    /// A collation's seat names, in the file's order. Empty for a binding.
    pub seat_names: Vec<String>,
}

impl Seats {
    /// The seats of the binding or collation `name` from `text`, without evaluating it. `pin` is
    /// where the `.yidam.toml` of the state `text` was read at is.
    ///
    /// It is parsed as `intersect` parses it, so a file `intersect` refuses has no seats (#2770).
    pub(crate) fn of(name: &str, text: &str, pin: &PinAt) -> Result<Self> {
        match shape(&binding_file(name), text)? {
            Some(Shape::Collation) => Ok(collate::Collation::parse(name, text, pin)?.seats()),
            _ => Ok(Binding::parse(name, text.to_string(), pin)?.seats()),
        }
    }

    /// The seats of `name` as the working tree at `root` holds it, refused in the words
    /// `intersect` refuses it in.
    pub(crate) fn read(root: &Path, name: &str) -> Result<Self> {
        match shape_on_disk(root, name) {
            Some(Shape::Collation) => Ok(collate::Collation::read(root, name)?.seats()),
            _ => Ok(Binding::read(root, name)?.seats()),
        }
    }

    /// [`Seats::read`] for a run that has not started. `intersect collate` reports a seat whose
    /// maps contradict each other and reads the others, but no record lands from that table. So
    /// what such a seat's pod would only report is refused here.
    pub(crate) fn read_for_a_run(root: &Path, name: &str) -> Result<Self> {
        if shape_on_disk(root, name) == Some(Shape::Collation) {
            let collation = collate::Collation::read(root, name)?;
            collation.refuse_contradictions()?;
            return Ok(collation.seats());
        }
        Self::read(root, name)
    }

    /// Whether these are a collation's.
    pub(crate) fn is_collation(&self) -> bool {
        !self.seat_names.is_empty()
    }

    /// The command that lands this record from a checkout.
    pub(crate) fn land_command(&self, name: &str) -> String {
        match self.is_collation() {
            true => format!("yidam intersect collate {name} --land"),
            false => format!("yidam intersect run {name} --land"),
        }
    }

    /// The dependencies among them, each once, subjects first.
    pub(crate) fn dependencies(&self) -> Vec<&str> {
        let mut deps: Vec<&str> = Vec::new();
        let corpora = self
            .subjects
            .iter()
            .map(String::as_str)
            .chain(self.layers.iter().map(|(corpus, _)| corpus.as_str()));
        for corpus in corpora {
            if corpus != "." && !deps.contains(&corpus) {
                deps.push(corpus);
            }
        }
        deps
    }
}

/// `intersect run` reads a binding, and refuses a collation by naming the command that reads
/// one (RFC-0086 §1).
fn refuse_collation(file: &str, name: &str, text: &str) -> Result<()> {
    if shape(file, text)? == Some(Shape::Collation) {
        bail!(
            "{file} is a collation, `[template]` and `[[seats]]`, and not a binding; read it \
             with `yidam intersect collate {name}`"
        );
    }
    Ok(())
}

/// The binding file `name` is read from, from the repository's root.
pub(crate) fn binding_file(name: &str) -> String {
    format!(".yidam/intersections/{name}.toml")
}

fn binding_path(root: &Path, name: &str) -> PathBuf {
    root.join(".yidam")
        .join("intersections")
        .join(format!("{name}.toml"))
}

/// Every binding the host authors, by name. A collation beside them is not one (RFC-0086 §1).
pub(crate) fn binding_names(root: &Path) -> Result<Vec<String>> {
    Ok(intersection_names(root)?
        .into_iter()
        .filter(|n| shape_on_disk(root, n) != Some(Shape::Collation))
        .collect())
}

/// Every collation the host authors, by name.
pub(crate) fn collation_names(root: &Path) -> Result<Vec<String>> {
    Ok(intersection_names(root)?
        .into_iter()
        .filter(|n| shape_on_disk(root, n) == Some(Shape::Collation))
        .collect())
}

/// The two shapes a file under `.yidam/intersections/` may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// `[subject]` and `[[layers]]`: one subject read against layered rule corpora.
    Binding,
    /// `[template]` and `[[seats]]`: one role read against many subjects (RFC-0086).
    Collation,
}

/// The shape `text` is written in, read off its top-level tables. `None` where it does not
/// parse as TOML or names neither, so the typed read gives the error. A file with both is
/// refused: each command reads one shape of file and writes one report.
fn shape(file: &str, text: &str) -> Result<Option<Shape>> {
    let Ok(table) = text.parse::<toml::Table>() else {
        return Ok(None);
    };
    match (
        table.contains_key("subject"),
        table.contains_key("template"),
    ) {
        (true, true) => bail!(
            "{file} has both `[subject]` and `[template]`: a binding is a subject and its \
             layers, read by `intersect run`, and a collation is a template and its seats, read \
             by `intersect collate`; a file is one or the other"
        ),
        (true, false) => Ok(Some(Shape::Binding)),
        (false, true) => Ok(Some(Shape::Collation)),
        (false, false) => Ok(None),
    }
}

/// The shape of `.yidam/intersections/<name>.toml` as the working tree holds it, where it
/// reads as one.
fn shape_on_disk(root: &Path, name: &str) -> Option<Shape> {
    let text = std::fs::read_to_string(binding_path(root, name)).ok()?;
    shape(&binding_file(name), &text).ok().flatten()
}

/// Every `.toml` under `.yidam/intersections/`, binding or collation, by name.
fn intersection_names(root: &Path) -> Result<Vec<String>> {
    let dir = root.join(".yidam").join("intersections");
    let mut names: Vec<String> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    names.sort();
    Ok(names)
}

/// A binding that loads and names something its corpora do not hold. A rename or a deletion in
/// one of them is enough to cause it, so it is a verdict on the repository and exits 1, where a
/// binding that contradicts itself is a load error and exits 2 (RFC-0079, the amendment on
/// missing names; #2596).
fn names_missing(why: String) -> anyhow::Error {
    crate::report::GateFailed::saying(why).into()
}

/// Check the binding's maps against the role and the subject. A name either does not declare
/// is [`names_missing`]; a map that contradicts another is a load error; what the binding leaves
/// out is a gap, computed later.
fn check_layer(decl: LayerDecl, role: &Role, subject: &Opened, file: &str) -> Result<Layer> {
    // [`Binding::parse`] has refused these already. A collation's seat is held to them here, so
    // that one is reported and the other seats are read.
    decl.refuse_contradiction(file)?;
    for (role_class, subject_classes) in &decl.classes {
        if !role.file.classes.contains_key(role_class) {
            return Err(names_missing(format!(
                "{file}: `{role_class}` is not a class of role `{}`",
                role.name
            )));
        }
        for sc in subject_classes {
            if subject.class(sc).is_none() {
                return Err(names_missing(format!(
                    "{file}: `{sc}` is not a class the subject `{}` declares",
                    subject.name
                )));
            }
        }
    }

    for (role_class, by_subject) in &decl.properties {
        let Some(class_decl) = role.file.classes.get(role_class) else {
            return Err(names_missing(format!(
                "{file}: `{role_class}` is not a class of role `{}`",
                role.name
            )));
        };
        for (sc, props) in by_subject {
            for (role_prop, subject_prop) in props {
                let Some(prop_decl) = class_decl.properties.get(role_prop) else {
                    return Err(names_missing(format!(
                        "{file}: `{role_class}.{role_prop}` is not a property role `{}` declares",
                        role.name
                    )));
                };
                let Some(subject_type) = subject.property_type(sc, subject_prop) else {
                    return Err(names_missing(format!(
                        "{file}: `{sc}.{subject_prop}` is not a property the subject `{}` declares",
                        subject.name
                    )));
                };
                if subject_type != prop_decl.r#type {
                    return Err(names_missing(format!(
                        "{file}: `{role_class}.{role_prop}` is a `{}` and `{sc}.{subject_prop}` \
                         is a `{subject_type}`; a bound property keeps the role's type",
                        prop_decl.r#type
                    )));
                }
            }
        }
    }

    for (role_rel, binding) in &decl.relationships {
        let Some(rel_decl) = role.file.relationships.get(role_rel) else {
            return Err(names_missing(format!(
                "{file}: `{role_rel}` is not a relationship of role `{}`",
                role.name
            )));
        };
        // The subject edge is written by the class on this end, and the query checker
        // licenses a hop from the authoring class's `edges:` — so every subject class on the
        // authoring end must declare it.
        let (author, other) = match binding.direction {
            Direction::Same => (&rel_decl.from, &rel_decl.to),
            Direction::Reversed => (&rel_decl.to, &rel_decl.from),
        };
        let targets: Vec<&String> = decl.classes.get(other).into_iter().flatten().collect();
        for sc in decl.classes.get(author).into_iter().flatten() {
            let declared = subject.class(sc).is_some_and(|c| {
                c.edges.iter().any(|e| {
                    e.relationship == binding.relationship
                        && e.direction.as_deref() != Some("in")
                        && (e.target == "*" || targets.iter().any(|t| **t == e.target))
                })
            });
            if !declared {
                return Err(names_missing(format!(
                    "{file}: `{role_rel}` is bound to `{}` {}, and subject class `{sc}` under \
                     `{author}` declares no `{}` edge to a class under `{other}`",
                    binding.relationship,
                    match binding.direction {
                        Direction::Same => "the same way round",
                        Direction::Reversed => "reversed",
                    },
                    binding.relationship
                )));
            }
        }
    }

    refuse_two_unbound(&decl, role, file)?;

    Ok(Layer {
        maps: decl.maps(),
        name: decl.name.unwrap_or(decl.corpus),
    })
}

/// Refuse a layer that binds neither the class nor the relationship its role gives one name
/// (#2829). A gap names a term by its name alone, so the two gaps would read as one. With either
/// bound there is one gap at most on the name, and the layer is read.
fn refuse_two_unbound(decl: &LayerDecl, role: &Role, file: &str) -> Result<()> {
    let maps = decl.maps();
    for name in role.file.relationships.keys() {
        if role.file.classes.contains_key(name)
            && maps.subject_classes(name).is_empty()
            && !maps.relationships.contains_key(name)
        {
            bail!(
                "{} in `{}`: `{name}` is both a class and a relationship, and {file} binds \
                 neither; a gap names a term by its name alone, so bind one of them, or give one \
                 of them another name in the role",
                role.toml_rel,
                decl.corpus
            );
        }
    }
    Ok(())
}

/// A name with what it is in the role, for a term `maps` leaves unbound. A name that is both is
/// the one left unbound, since [`refuse_two_unbound`] lets one be. A term that is neither, such
/// as a filter on a hop, is itself.
fn spell_term(term: &str, role: &RoleFile, maps: &Maps) -> String {
    if role.classes.contains_key(term) && maps.subject_classes(term).is_empty() {
        format!("class {term}")
    } else if role.relationships.contains_key(term) {
        format!("relationship {term}")
    } else {
        term.to_string()
    }
}

/// A query as it would be written.
fn spell(query: &lang::Query) -> String {
    let step = |s: &lang::Step| match s.filter.is_empty() {
        true => s.class.clone(),
        false => format!(
            "{}[{}]",
            s.class,
            s.filter
                .iter()
                .map(lang::Pred::spelled)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let mut out = String::new();
    for (i, s) in query.steps.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, " {} ", query.hops[i - 1].spelled());
        }
        out.push_str(&step(s));
    }
    out
}

// ── the report ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct FileRow {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Serialize)]
pub struct SubjectRow {
    pub corpus: String,
    pub pin: String,
}

#[derive(Debug, Serialize)]
pub struct LayerRow {
    /// The layer's `name` in the binding, or its corpus where it gives none.
    pub name: String,
    pub corpus: String,
    pub role: String,
    pub pin: String,
    pub files: Vec<FileRow>,
}

#[derive(Debug, Serialize)]
pub struct NormRow {
    pub layer: String,
    pub norm: String,
    /// `aligned`, `partial` or `unaligned`.
    pub alignment: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unasked: Vec<String>,
    pub applies_to: Vec<String>,
    /// The declared parameters the norm holds, each passed to its `measures` script. Absent
    /// where it holds none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    /// One row per selected node, where the norm has a `judges` module and it obeyed the law.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    /// What the norm's `measures` script said, where it ran and obeyed the law.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    /// The script's own summary: about the norm and no one node.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    /// Why this binary did not evaluate the norm's `measures` script. Not a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
}

/// One parameter a norm holds: a property its role declares, and the number it holds
/// (RFC-0087 §2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterRow {
    pub name: String,
    /// An integer or a finite decimal.
    pub value: serde_json::Value,
}

/// One named quantity a `measures` script gives a selected node (RFC-0079 §7).
#[derive(Debug, Serialize, Deserialize)]
pub struct QuantityRow {
    pub node: String,
    /// The signal's name, which is the norm's own and claims nothing corpus-wide.
    pub name: String,
    /// Text, an integer, a number or a flag. A text that named a node is its id.
    pub value: serde_json::Value,
    /// The other side's norms the host's `[[precedence]]` follows over this one on this node,
    /// where they measure it too. The row stands: precedence changes no value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preempted_by: Vec<PreemptionRow>,
}

/// One entry of a `measures` script's summary.
#[derive(Debug, Serialize, Deserialize)]
pub struct SummaryRow {
    pub name: String,
    pub value: serde_json::Value,
}

/// What a `judges` module says of one selected node (RFC-0079 §6).
#[derive(Debug, Serialize, Deserialize)]
pub struct VerdictRow {
    pub node: String,
    /// `satisfied`, `violated` or `undetermined`.
    #[serde(deserialize_with = "verdict_word")]
    pub verdict: Word,
    /// The other side's verdicts the host's `[[precedence]]` follows over this one. The row
    /// stands: precedence changes no verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preempted_by: Vec<PreemptionRow>,
}

/// A norm on the `by` side of a `[[precedence]]` entry that judges, or measures, the node an
/// `over` row judges, or measures.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PreemptionRow {
    pub layer: String,
    pub norm: String,
    /// The host's node that says why.
    pub because: String,
}

/// One norm of one layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NormRef {
    pub layer: String,
    pub norm: String,
}

/// A node that norms of more than one layer select, with no `[[precedence]]` between them.
/// Listed, and not judged.
#[derive(Debug, Serialize)]
pub struct OverlapRow {
    pub node: String,
    pub norms: Vec<NormRef>,
}

/// A `violated` verdict that fails the run of a binding with `fail_on_violated` (#2624).
#[derive(Debug, Serialize)]
pub struct ViolationRow {
    pub layer: String,
    pub norm: String,
    pub node: String,
}

#[derive(Debug, Serialize)]
pub struct Gap {
    /// One of [`GAP_KINDS`].
    pub kind: &'static str,
    pub layer: String,
    pub term: Option<String>,
    pub subject_class: Option<String>,
    pub norms: Vec<String>,
    /// For `missing-property`: the selected nodes that carry no value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// What each name in `term` is in the role. The text reports read it, and the JSON does not
    /// hold it (#2829).
    #[serde(skip)]
    pub(crate) spelled: Option<Spelled>,
}

impl Gap {
    /// `term` as the text reports print it: where the role gives a class and a relationship one
    /// of its names, it says which of the two is unbound.
    fn text_term(&self) -> Option<&str> {
        match &self.spelled {
            Some(s) if s.shared => Some(&s.text),
            _ => self.term.as_deref(),
        }
    }
}

/// A gap's `term` with what each name in it is in the role. A role may give a class and a
/// relationship one name, so a diff tells two states' gaps apart by `text` and not by `term`.
/// [`refuse_two_unbound`] keeps it unambiguous at one state.
#[derive(Debug)]
pub(crate) struct Spelled {
    /// "class source", "relationship source", or several with a comma between.
    pub(crate) text: String,
    /// Whether one of the names is both a class and a relationship.
    pub(crate) shared: bool,
}

impl Spelled {
    fn of<T: AsRef<str>>(names: &[T], role: &RoleFile, maps: &Maps) -> Self {
        let names = || names.iter().map(AsRef::as_ref);
        Self {
            text: names()
                .map(|n| spell_term(n, role, maps))
                .collect::<Vec<_>>()
                .join(", "),
            shared: names()
                .any(|n| role.classes.contains_key(n) && role.relationships.contains_key(n)),
        }
    }
}

/// The five kinds of gap, in the order the report lists them (RFC-0079 §9).
pub const GAP_KINDS: [&str; 5] = [
    "unbound-term",
    "unaligned-norm",
    "missing-property",
    "unbound-subject-class",
    "empty-norm",
];

/// A norm that could not be evaluated: refused by the role's check, or, translated, by the
/// subject's; or a `judges` module that failed, which gives no verdict on any node; or a
/// `measures` script that failed, which gives no quantity.
#[derive(Debug, Default, Serialize)]
pub struct Failure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub norm: String,
    /// The `selects` refused, or, for a judge's or a measure's failure, its file's path.
    pub query: String,
    pub code: String,
    pub message: String,
    /// The fixture a role's check was reading when its judge failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixture: Option<String>,
    /// The rule that failed: `data.norm.violated`, or a test's path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// For `intersection-not-equivariant`: `tokens`, `order` or `unbound-nodes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<String>,
    /// For `intersection-not-equivariant`: the first row that differs, by node id, or
    /// `summary` where a measure's summary differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
}

impl Failure {
    /// A rule file's refusal, as the report writes it: a judge's module or a measure's script.
    fn ruled(
        layer: Option<String>,
        norm: &Norm,
        file: &judge::RuleFile,
        refusal: judge::Refusal,
    ) -> Self {
        Self {
            layer,
            norm: norm.id.clone(),
            query: file.rel.clone(),
            code: refusal.code.to_string(),
            message: refusal.message,
            fixture: None,
            rule: refusal.rule,
            variation: refusal.variation.map(str::to_string),
            row: refusal.row,
        }
    }
}

/// A closed report word. Spelled through this alias where a row is read back, since serde
/// would borrow a field it sees written as `&str` from the input.
pub(crate) type Word = &'static str;

/// One of a closed set of report words, read back as the `&'static str` the report holds.
/// A collation's seat pod writes its column as JSON, and the pod that collates reads it back
/// (RFC-0086, Phase 6).
pub(crate) fn report_word<'de, D: serde::Deserializer<'de>>(
    d: D,
    words: &[&'static str],
) -> std::result::Result<&'static str, D::Error> {
    let got = String::deserialize(d)?;
    words
        .iter()
        .find(|w| **w == got)
        .copied()
        .ok_or_else(|| serde::de::Error::unknown_variant(&got, &[]))
}

fn verdict_word<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<&'static str, D::Error> {
    report_word(d, &["satisfied", "violated", "undetermined"])
}

fn verdict_rows(rows: BTreeMap<String, judge::Verdict>) -> Vec<VerdictRow> {
    rows.into_iter()
        .map(|(node, v)| VerdictRow {
            node,
            verdict: v.as_str(),
            preempted_by: Vec::new(),
        })
        .collect()
}

/// A measure's answer as the report's three fields: `(quantities, summary, declined)`.
type Measured = (Option<Vec<QuantityRow>>, Vec<SummaryRow>, Option<String>);

fn measured(outcome: measure::Outcome) -> Measured {
    match outcome {
        measure::Outcome::Declined(reason) => (None, Vec::new(), Some(reason.to_string())),
        measure::Outcome::Measured(rows) => (
            Some(
                rows.quantities
                    .into_iter()
                    .map(|((node, name), value)| QuantityRow {
                        node,
                        name,
                        value,
                        preempted_by: Vec::new(),
                    })
                    .collect(),
            ),
            rows.summary
                .into_iter()
                .map(|(name, value)| SummaryRow { name, value })
                .collect(),
            None,
        ),
    }
}

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub intersection: String,
    pub subject: SubjectRow,
    pub layers: Vec<LayerRow>,
    pub norms: Vec<NormRow>,
    pub gaps: Vec<Gap>,
    pub failures: Vec<Failure>,
    /// Nodes selected by norms of more than one layer with no `[[precedence]]` between them.
    pub overlaps: Vec<OverlapRow>,
    /// The verdicts that fail this run, where the binding sets `fail_on_violated`: empty when
    /// none does, and absent from a binding that did not opt in and from `check`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violations: Option<Vec<ViolationRow>>,
    /// The record `--land` committed. Absent from a run that was not asked to land.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landed: Option<land::Landed>,
}

impl RunReport {
    /// `intersect run`'s own verdict: every norm was evaluated, and no verdict the binding
    /// fails on was given.
    fn passed(&self) -> bool {
        self.failures.is_empty() && self.violations.as_ref().is_none_or(Vec::is_empty)
    }
}

/// The files a run read, for a record that names them (RFC-0079, the landed record). The
/// report lists a layer's files once; a landed row lists the ones its own norm used.
struct Basis {
    /// The binding file, from the host's root.
    binding: FileRow,
    /// Each layer's files, by the layer's name.
    layers: BTreeMap<String, LayerBasis>,
    /// What the binding says that does nothing, for stderr. No report field holds it.
    warnings: Vec<String>,
}

/// The files one layer read.
struct LayerBasis {
    /// The layer's `role.toml`, from the rule corpus's root.
    role: FileRow,
    /// Each norm's own files, by norm id.
    norms: BTreeMap<String, Vec<FileRow>>,
}

#[derive(Debug, Serialize)]
pub struct FixtureRow {
    pub fixture: String,
    pub applies_to: Vec<String>,
    /// As [`NormRow::verdicts`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    /// As [`NormRow::quantities`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    /// As [`NormRow::summary`], for the fixture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    /// As [`NormRow::declined`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RoleNormRow {
    pub norm: String,
    /// As [`NormRow::parameters`]: what the norm's script is passed over each fixture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    pub fixtures: Vec<FixtureRow>,
}

#[derive(Debug, Serialize)]
pub struct RoleRow {
    pub corpus: String,
    pub role: String,
    pub description: String,
    pub files: Vec<FileRow>,
    pub norms: Vec<RoleNormRow>,
    pub failures: Vec<Failure>,
}

#[derive(Debug, Serialize)]
pub struct CheckReport {
    pub roles: Vec<RoleRow>,
    pub intersections: Vec<RunReport>,
    /// Every collation, each as `intersect collate` would report it (RFC-0086 §7). Absent
    /// where the host authors none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collations: Vec<collate::CollateReport>,
    /// The gate's verdict: no failure and no gap anywhere.
    pub passed: bool,
}

// ── evaluation ────────────────────────────────────────────────────────────────

/// The role's own check of a norm, or the failure that refuses it.
fn role_checked(
    role: &Role,
    norm: &Norm,
) -> std::result::Result<(lang::Query, check::Checked), Box<Failure>> {
    let refuse = |code: String, message: String| {
        Box::new(Failure {
            layer: None,
            norm: norm.id.clone(),
            query: norm.selects.clone(),
            code,
            message,
            ..Failure::default()
        })
    };
    let query = match &norm.query {
        Ok(q) => q.clone(),
        Err(r) => return Err(refuse(r.code.to_string(), r.message.clone())),
    };
    let checked = match check::check(&query, &role.schema()) {
        Ok(checked) => checked,
        Err(r) => return Err(refuse(r.code.to_string(), r.message)),
    };
    // A name in the norm's list is held to the role as one in its `selects` is.
    let selected = selected_class(&query);
    let declared = selected
        .and_then(|c| role.file.classes.get(c))
        .map(|c| &c.properties);
    if let Some(unknown) = norm
        .reads
        .iter()
        .find(|r| !declared.is_some_and(|d| d.contains_key(*r)))
    {
        return Err(refuse(
            check::code::UNDECLARED_PROPERTY.to_string(),
            format!(
                "the norm says its rule reads `{unknown}`, which role `{}` does not declare on \
                 `{}`, the class the norm selects",
                role.name,
                selected.unwrap_or_default()
            ),
        ));
    }
    Ok((query, checked))
}

/// The role class whose nodes a query selects: its last step's.
fn selected_class(query: &lang::Query) -> Option<&str> {
    query.steps.last().map(|s| s.class.as_str())
}

/// Every norm of a role against every fixture.
fn evaluate_role(role: &Role) -> RoleRow {
    let mut norms = Vec::new();
    let mut failures = Vec::new();
    let identity = Layer::identity(&role.file);
    // Each fixture with unbound nodes added, built once and read by every norm with a rule.
    let unbound: Vec<judge::Unbound> = match role.norms.iter().any(Norm::has_rule) {
        true => role
            .fixtures
            .iter()
            .map(|f| judge::with_unbound_nodes(f.view(), &identity))
            .collect(),
        false => Vec::new(),
    };
    for norm in &role.norms {
        let plan: judge::Plan = match role_checked(role, norm) {
            Ok(q) => vec![q],
            Err(f) => {
                failures.push(*f);
                continue;
            }
        };
        let mut fixtures: Vec<FixtureRow> = role
            .fixtures
            .iter()
            .map(|fixture| FixtureRow {
                fixture: fixture.name.clone(),
                applies_to: judge::select(&plan, fixture.view()).into_iter().collect(),
                verdicts: None,
                quantities: None,
                summary: Vec::new(),
                declined: None,
            })
            .collect();
        if let Some(j) = &norm.judge {
            let judged = judge::compile(j)
                .and_then(|mut policies| {
                    judge::tests(&mut policies)?;
                    Ok(policies)
                })
                .map_err(|r| (None, r))
                .and_then(|mut policies| {
                    let mut rows = Vec::new();
                    for (i, fixture) in role.fixtures.iter().enumerate() {
                        let ids: BTreeSet<String> =
                            fixtures[i].applies_to.iter().cloned().collect();
                        let view = unbound[i].view(FIXTURE_DIR);
                        let unbound_ids = judge::select(&plan, view);
                        let verdicts = judge::lawful(
                            &mut policies,
                            &identity,
                            &role.file,
                            judge::Selected {
                                view: fixture.view(),
                                ids: &ids,
                            },
                            judge::Selected {
                                view,
                                ids: &unbound_ids,
                            },
                        )
                        .map_err(|r| (Some(fixture.name.clone()), r))?;
                        rows.push(verdict_rows(verdicts));
                    }
                    Ok(rows)
                });
            match judged {
                Ok(rows) => {
                    for (row, verdicts) in fixtures.iter_mut().zip(rows) {
                        row.verdicts = Some(verdicts);
                    }
                }
                Err((fixture, refusal)) => failures.push(Failure {
                    fixture,
                    ..Failure::ruled(None, norm, &j.module, refusal)
                }),
            }
        }
        if let Some(m) = &norm.measure {
            // Every fixture or none: a script that fails on one answers for no fixture.
            let all: std::result::Result<Vec<Measured>, _> = role
                .fixtures
                .iter()
                .enumerate()
                .map(|(i, fixture)| {
                    let ids: BTreeSet<String> = fixtures[i].applies_to.iter().cloned().collect();
                    let view = unbound[i].view(FIXTURE_DIR);
                    let unbound_ids = judge::select(&plan, view);
                    measure::measure(
                        m,
                        &norm.parameters,
                        &identity,
                        &role.file,
                        judge::Selected {
                            view: fixture.view(),
                            ids: &ids,
                        },
                        judge::Selected {
                            view,
                            ids: &unbound_ids,
                        },
                    )
                    .map(measured)
                    .map_err(|r| (fixture.name.clone(), r))
                })
                .collect();
            match all {
                Ok(rows) => {
                    for (row, (quantities, summary, declined)) in fixtures.iter_mut().zip(rows) {
                        row.quantities = quantities;
                        row.summary = summary;
                        row.declined = declined;
                    }
                }
                Err((fixture, refusal)) => failures.push(Failure {
                    fixture: Some(fixture),
                    ..Failure::ruled(None, norm, &m.script, refusal)
                }),
            }
        }
        norms.push(RoleNormRow {
            norm: norm.id.clone(),
            parameters: norm.parameters.clone(),
            fixtures,
        });
    }
    RoleRow {
        corpus: ".".to_string(),
        role: role.name.clone(),
        description: role.file.description.clone(),
        files: role.files(true),
        norms,
        failures,
    }
}

/// The role terms a query names: `(classes, relationships)`. A relationship is named by a hop
/// and by a degree predicate, which counts its links.
fn terms(query: &lang::Query) -> (BTreeSet<&str>, BTreeSet<&str>) {
    (
        query.steps.iter().map(|s| s.class.as_str()).collect(),
        query
            .hops
            .iter()
            .map(|h| h.relationship.as_str())
            .chain(degrees(query))
            .collect(),
    )
}

/// The relationships a query's degree predicates count.
fn degrees(query: &lang::Query) -> impl Iterator<Item = &str> {
    query
        .steps
        .iter()
        .flat_map(|s| &s.filter)
        .filter(|p| p.degree.is_some())
        .map(|p| p.prop.as_str())
}

/// A norm's `selects` in the subject's names. A degree predicate over a relationship the maps
/// do not bind leaves the norm `unaligned`, as a hop over one does: a count of links no
/// relationship carries is not asked, and is not read as a zero (RFC-0086 §6).
///
/// [`translate`] drops such a combination and lists its class as unasked, which `gather` reads
/// as a correspondence that maps no relationship; so the refusal is made here, before it.
///
/// `reads` is what the norm's rule reads of a node it selects. A subject class that leaves one
/// unbound is unasked, as it is where a predicate names the property: the reduct would drop the
/// property, and the rule could not tell that from a node that carries none.
fn translate_norm(query: &lang::Query, reads: &[String], maps: &Maps) -> Translation {
    let mut unbound: Vec<String> = Vec::new();
    for rel in degrees(query) {
        if !maps.relationships.contains_key(rel) && !unbound.iter().any(|u| u == rel) {
            unbound.push(rel.to_string());
        }
    }
    match (unbound.is_empty(), translate(query, maps)) {
        (true, Translation::Unaligned(terms)) => Translation::Unaligned(terms),
        (
            true,
            Translation::Translated {
                mut queries,
                mut unasked,
            },
        ) => {
            let role_class = selected_class(query).unwrap_or_default();
            for sc in maps.subject_classes(role_class) {
                if reads
                    .iter()
                    .any(|r| maps.property(role_class, sc, r).is_none())
                {
                    queries.retain(|q| selected_class(q) != Some(sc.as_str()));
                    unasked.insert(sc.clone());
                }
            }
            Translation::Translated { queries, unasked }
        }
        (false, Translation::Unaligned(mut terms)) => {
            terms.extend(
                unbound
                    .into_iter()
                    .filter(|u| !terms.contains(u))
                    .collect::<Vec<_>>(),
            );
            Translation::Unaligned(terms)
        }
        (false, Translation::Translated { .. }) => Translation::Unaligned(unbound),
    }
}

/// Load one binding, evaluate its layer's norms against its subject, and report.
/// Evaluate one binding: the report, and the files it was read from.
/// Every layer of a binding, each evaluated alone, then the host's precedence and the overlaps
/// between layers (RFC-0079 §10). The order of `[[layers]]` is the order of the report.
fn evaluate_binding(root: &Path, name: &str) -> Result<(RunReport, Basis)> {
    let binding = Binding::read(root, name)?;
    let corpora = Corpora::open(root, &binding)?;
    let (report, basis) = evaluate(&binding, &corpora)?;
    for warning in &basis.warnings {
        crate::stderr::log_line!("{warning}");
    }
    Ok((report, basis))
}

/// A binding file, read and held to what can be checked of it alone: a layer at least, each
/// layer named once, no layer that is its own subject, no maps that contradict each other, and
/// each `[[precedence]]` entry between two of its layers, with no circle among them.
pub(crate) struct Binding {
    /// What `intersect` is given: `.yidam/intersections/<name>.toml` without the extension.
    pub(crate) name: String,
    /// The file, from the host's root.
    pub(crate) file: String,
    /// The bytes as read, which the landed record and a seat's comparison hash.
    pub(crate) text: String,
    decl: BindingFile,
}

impl Binding {
    /// The binding `name` as the working tree holds it.
    fn read(root: &Path, name: &str) -> Result<Self> {
        let path = binding_path(root, name);
        let file = binding_file(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let known = binding_names(root)?;
                bail!(
                    "no binding `{name}`: {file} does not exist{}",
                    match known.is_empty() {
                        true => String::from(", and this repository authors none"),
                        false => format!(" (this repository authors {})", known.join(", ")),
                    }
                )
            }
            Err(e) => return Err(e).with_context(|| format!("reading {file}")),
        };
        Self::parse(name, text, &PinAt::Disk(root.to_path_buf())).map_err(|e| {
            Circle::advise(
                e,
                "Remove one, or name norms on each side that do not meet.",
            )
        })
    }

    /// The binding `name` from `text`, wherever it was read. `pin` is where the `.yidam.toml` of
    /// that state is.
    pub(crate) fn parse(name: &str, text: String, pin: &PinAt) -> Result<Self> {
        let file = binding_file(name);
        refuse_collation(&file, name, &text)?;
        let decl: BindingFile = read_toml(&file, &text, pin)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Binding, &text);
        if decl.layers.is_empty() {
            bail!("{file} names no layer");
        }
        let mut names = BTreeSet::new();
        for layer in &decl.layers {
            let named = layer.name.as_deref().unwrap_or(&layer.corpus);
            if named.is_empty() || named.contains(':') {
                bail!(
                    "{file}: `{named}` is not a layer's name: a name is not empty and has no \
                     `:`, which `[[precedence]]` reads as the start of a norm"
                );
            }
            if !names.insert(named.to_string()) {
                bail!(
                    "{file}: two layers are named `{named}`; a layer is named by its corpus \
                     unless it gives a `name`, so two layers reading one corpus need a `name` \
                     each"
                );
            }
            if layer.corpus == decl.subject.corpus {
                bail!(
                    "{file}: the subject and the layer `{named}` are both `{}`; a corpus's \
                     rules are read against another corpus",
                    layer.corpus
                );
            }
            layer.refuse_contradiction(&file)?;
        }
        refuse_circle(&file, &decl.precedence, &names)?;
        refuse_sides(&file, &decl)?;
        Ok(Self {
            name: name.to_string(),
            file,
            text,
            decl,
        })
    }

    /// The corpora it names, and the role each layer reads.
    fn seats(&self) -> Seats {
        Seats {
            subjects: vec![self.decl.subject.corpus.clone()],
            layers: self
                .layers()
                .map(|(_, corpus, role)| (corpus.to_string(), role.to_string()))
                .collect(),
            seat_names: Vec::new(),
        }
    }

    /// The subject's corpus: `.` or a dependency's name.
    pub(crate) fn subject(&self) -> &str {
        &self.decl.subject.corpus
    }

    /// Each layer's `(name, corpus, role)`, in the binding's order.
    pub(crate) fn layers(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.decl.layers.iter().map(|l| {
            (
                l.name.as_deref().unwrap_or(&l.corpus),
                l.corpus.as_str(),
                l.role.as_str(),
            )
        })
    }

    /// The subject classes a layer binds, under any role class. Empty for a layer the
    /// binding does not name.
    pub(crate) fn bound_classes(&self, layer: &str) -> BTreeSet<&str> {
        self.decl
            .layers
            .iter()
            .filter(|l| l.name.as_deref().unwrap_or(&l.corpus) == layer)
            .flat_map(|l| l.classes.values().flatten().map(String::as_str))
            .collect()
    }

    /// Whether the host's own corpus is read: as the subject, as a layer, or for a
    /// `[[precedence]]`'s `because`.
    pub(crate) fn reads_host(&self) -> bool {
        self.decl.subject.corpus == "."
            || self.decl.layers.iter().any(|l| l.corpus == ".")
            || !self.decl.precedence.is_empty()
    }
}

/// The corpora a binding's seats are read from, by name: `.` for the host's own and each
/// dependency's by its name. Each is opened once, however many seats read it.
///
/// Built from the working tree by [`Corpora::open`], and from a commit by
/// [`diff::State`](diff), so one [`evaluate`] reads either.
#[derive(Default)]
pub(crate) struct Corpora(BTreeMap<String, Opened>);

impl Corpora {
    /// Open every seat of `binding` as the working tree holds it, each dependency held to
    /// its pin (RFC-0079 §11).
    fn open(root: &Path, binding: &Binding) -> Result<Self> {
        let mut corpora = Self::default();
        if binding.reads_host() {
            corpora.insert(Opened::host(root));
        }
        if binding.subject() != "." {
            let dep = binding.subject();
            let locked = require_pinned_subject(root, dep)?;
            corpora.insert(Opened::dependency(root, dep, locked.as_ref())?);
        }
        for (_, corpus, role) in binding.layers() {
            if corpus == "." {
                continue;
            }
            let locked = require_pinned_layer(root, corpus, role)?;
            if !corpora.0.contains_key(corpus) {
                corpora.insert(Opened::dependency(root, corpus, locked.as_ref())?);
            }
        }
        Ok(corpora)
    }

    fn insert(&mut self, opened: Opened) {
        self.0.insert(opened.name.clone(), opened);
    }

    fn get(&self, name: &str) -> Option<&Opened> {
        self.0.get(name)
    }
}

/// Evaluate `binding` over `corpora`, which hold every seat it reads: what `intersect run`
/// reports, and the files each row rests on.
fn evaluate(binding: &Binding, corpora: &Corpora) -> Result<(RunReport, Basis)> {
    let name = &binding.name;
    let file = binding.file.clone();
    let text = &binding.text;
    let binding = &binding.decl;
    let Some(subject) = corpora.get(&binding.subject.corpus) else {
        bail!(
            "{file}: the subject `{}` was not read",
            binding.subject.corpus
        );
    };
    // The host's own corpus: a layer when one names `.`, and where each `because` must be.
    let host = corpora.get(".");

    let mut outcomes = Vec::new();
    for decl in &binding.layers {
        let Some(rules) = corpora.get(&decl.corpus) else {
            bail!("{file}: the layer corpus `{}` was not read", decl.corpus);
        };
        outcomes.push(evaluate_layer(&file, decl.clone(), subject, rules)?);
    }
    let precedence = resolve_precedence(&file, &binding.precedence, &outcomes, host)?;
    let entries = binding.precedence.iter();
    let warnings = entries.filter_map(|d| pairs_nothing(&file, d, &outcomes));
    let warnings = warnings.collect();

    let mut layers = Vec::new();
    let mut norms = Vec::new();
    let mut gaps = Vec::new();
    let mut failures = Vec::new();
    let mut basis = Basis {
        binding: FileRow {
            path: file,
            sha256: crate::deps::sha256_hex(text.as_bytes()),
        },
        layers: BTreeMap::new(),
        warnings,
    };
    for outcome in outcomes {
        basis.layers.insert(outcome.row.name.clone(), outcome.basis);
        layers.push(outcome.row);
        norms.extend(outcome.norms);
        gaps.extend(outcome.gaps);
        failures.extend(outcome.failures);
    }
    preempt(&mut norms, &precedence);
    let overlaps = overlaps(&norms, &precedence);
    let violations = binding.fail_on_violated.then(|| violations(&norms));

    let report = RunReport {
        intersection: name.to_string(),
        subject: SubjectRow {
            corpus: subject.name.clone(),
            pin: subject.pin.clone(),
        },
        layers,
        norms,
        gaps,
        failures,
        overlaps,
        violations,
        landed: None,
    };
    Ok((report, basis))
}

/// What one layer yields, evaluated alone: its norms see its own reduct and nothing of
/// another layer's.
struct LayerOutcome {
    row: LayerRow,
    norms: Vec<NormRow>,
    gaps: Vec<Gap>,
    failures: Vec<Failure>,
    basis: LayerBasis,
}

/// A layer's role, loaded from the corpus that carries it, and the layer checked against it
/// and the subject. What [`evaluate_layer`] and a diff's reading of a layer both start from.
fn role_and_layer(
    file: &str,
    decl: LayerDecl,
    subject: &Opened,
    rules: &Opened,
) -> Result<(Role, Layer)> {
    let role = role_in(file, rules, &decl.role)?;
    let layer = check_layer(decl, &role, subject, file)?;
    Ok((role, layer))
}

/// The role `name`, loaded from the corpus `rules` carrying it, beside every other role it
/// carries.
fn role_in(file: &str, rules: &Opened, name: &str) -> Result<Role> {
    let mut roles = load_roles(rules)?;
    let Some(at) = roles.iter().position(|r| r.name == name) else {
        return Err(names_missing(format!(
            "{file}: `{}` carries no role `{name}`{}",
            rules.name,
            match roles.is_empty() {
                true => String::new(),
                false => format!(
                    " (it carries {})",
                    roles
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        )));
    };
    Ok(roles.swap_remove(at))
}

/// One layer of a binding, evaluated over `subject` with the rules `rules` holds.
fn evaluate_layer(
    file: &str,
    decl: LayerDecl,
    subject: &Opened,
    rules: &Opened,
) -> Result<LayerOutcome> {
    let (role, layer) = role_and_layer(file, decl, subject, rules)?;
    Ok(evaluate_checked(&role, &layer, subject, rules))
}

/// A layer already checked against `role` and `subject`, evaluated over `subject`. A
/// collation's seat is evaluated here too, as the one layer of its own binding (RFC-0086 §4).
fn evaluate_checked(role: &Role, layer: &Layer, subject: &Opened, rules: &Opened) -> LayerOutcome {
    let corpus = rules.name.clone();

    let subject_schema = subject.schema();
    let by_id: BTreeMap<String, &Node> = subject
        .nodes
        .iter()
        .map(|n| (node_id(n, &subject.corpus_dir), n))
        .collect();

    let mut norms = Vec::new();
    let mut failures = Vec::new();
    let mut unaligned_gaps = Vec::new();
    let mut empty_gaps = Vec::new();
    // (term, subject class) → (nodes, norms)
    let mut missing: BTreeMap<(String, String), (BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();
    let mut parsed: Vec<(&Norm, lang::Query)> = Vec::new();
    let view = reduct::View {
        nodes: &subject.nodes,
        edges: &subject.edges,
        corpus_dir: &subject.corpus_dir,
    };
    // The subject with unbound nodes added, built once and read by every norm with a rule.
    let unbound = role
        .norms
        .iter()
        .any(Norm::has_rule)
        .then(|| judge::with_unbound_nodes(view, layer));

    for norm in &role.norms {
        let query = match role_checked(role, norm) {
            Ok((q, _)) => q,
            Err(mut f) => {
                f.layer = Some(layer.name.clone());
                failures.push(*f);
                continue;
            }
        };
        match translate_norm(&query, &norm.reads, &layer.maps) {
            Translation::Unaligned(terms) => {
                unaligned_gaps.push(Gap {
                    kind: "unaligned-norm",
                    layer: layer.name.clone(),
                    term: Some(terms.join(", ")),
                    subject_class: None,
                    norms: vec![norm.id.clone()],
                    nodes: Vec::new(),
                    spelled: Some(Spelled::of(&terms, &role.file, &layer.maps)),
                });
                norms.push(NormRow {
                    layer: layer.name.clone(),
                    norm: norm.id.clone(),
                    alignment: "unaligned",
                    unasked: Vec::new(),
                    applies_to: Vec::new(),
                    parameters: norm.parameters.clone(),
                    verdicts: None,
                    quantities: None,
                    summary: Vec::new(),
                    declined: None,
                });
            }
            Translation::Translated { queries, unasked } => {
                let mut plan: judge::Plan = Vec::new();
                let mut failed = false;
                for translated in &queries {
                    match check::check(translated, &subject_schema) {
                        Ok(checked) => plan.push((translated.clone(), checked)),
                        // A combination whose hop the subject's schema does not license
                        // joins two classes no edge can join: it selects nothing, and is no
                        // more a failure than a predicate no node satisfies. The binding's
                        // load already refused a relationship whose authoring end lacks it.
                        Err(r) if r.code == check::code::UNLICENSED_HOP => {}
                        Err(r) => {
                            failed = true;
                            failures.push(Failure {
                                layer: Some(layer.name.clone()),
                                norm: norm.id.clone(),
                                query: spell(translated),
                                code: r.code.to_string(),
                                message: r.message,
                                ..Failure::default()
                            });
                        }
                    }
                }
                if failed {
                    // The selection would be a part read as the whole.
                    continue;
                }
                let selected = judge::select(&plan, view);
                // The `unbound-nodes` variation's corpus, and what the norm selects in it.
                let against = unbound.as_ref().filter(|_| norm.has_rule()).map(|u| {
                    let view = u.view(&subject.corpus_dir);
                    (view, judge::select(&plan, view))
                });
                let at = judge::Selected {
                    view,
                    ids: &selected,
                };
                let mut verdicts = None;
                let mut measure: Measured = (None, Vec::new(), None);
                if let Some((unbound_view, unbound_ids)) = &against {
                    let unbound_at = judge::Selected {
                        view: *unbound_view,
                        ids: unbound_ids,
                    };
                    if let Some(j) = &norm.judge {
                        let judged = judge::compile(j).and_then(|mut policies| {
                            judge::lawful(&mut policies, layer, &role.file, at, unbound_at)
                        });
                        match judged {
                            Ok(rows) => verdicts = Some(verdict_rows(rows)),
                            // A rule that failed answers for no node.
                            Err(refusal) => failures.push(Failure::ruled(
                                Some(layer.name.clone()),
                                norm,
                                &j.module,
                                refusal,
                            )),
                        }
                    }
                    if let Some(m) = &norm.measure {
                        match measure::measure(
                            m,
                            &norm.parameters,
                            layer,
                            &role.file,
                            at,
                            unbound_at,
                        ) {
                            Ok(outcome) => measure = measured(outcome),
                            Err(refusal) => failures.push(Failure::ruled(
                                Some(layer.name.clone()),
                                norm,
                                &m.script,
                                refusal,
                            )),
                        }
                    }
                }
                let (quantities, summary, declined) = measure;
                for id in &selected {
                    let Some(node) = by_id.get(id) else { continue };
                    let sc = class_of(node);
                    let Some(rc) = layer.maps.role_class_of(&sc) else {
                        continue;
                    };
                    let Some(bound) = layer.maps.properties.get(rc).and_then(|m| m.get(&sc)) else {
                        continue;
                    };
                    for (role_prop, subject_prop) in bound {
                        if exec::node_scalars(node, subject_prop).is_empty() {
                            let entry = missing
                                .entry((format!("{rc}.{role_prop}"), sc.clone()))
                                .or_default();
                            entry.0.insert(id.clone());
                            entry.1.insert(norm.id.clone());
                        }
                    }
                }
                if selected.is_empty() {
                    empty_gaps.push(Gap {
                        kind: "empty-norm",
                        layer: layer.name.clone(),
                        term: None,
                        subject_class: None,
                        norms: vec![norm.id.clone()],
                        nodes: Vec::new(),
                        spelled: None,
                    });
                }
                norms.push(NormRow {
                    layer: layer.name.clone(),
                    norm: norm.id.clone(),
                    alignment: match unasked.is_empty() {
                        true => "aligned",
                        false => "partial",
                    },
                    unasked: unasked.into_iter().collect(),
                    applies_to: selected.into_iter().collect(),
                    parameters: norm.parameters.clone(),
                    verdicts,
                    quantities,
                    summary,
                    declined,
                });
            }
        }
        parsed.push((norm, query));
    }

    // Unbound terms, each with the norms it cost.
    let mut gaps = Vec::new();
    let naming = |pred: &dyn Fn(&Norm, &lang::Query) -> bool| -> Vec<String> {
        parsed
            .iter()
            .filter(|(n, q)| pred(n, q))
            .map(|(n, _)| n.id.clone())
            .collect()
    };
    for (role_class, decl) in &role.file.classes {
        let subject_classes = layer.maps.subject_classes(role_class);
        if subject_classes.is_empty() {
            gaps.push(Gap {
                kind: "unbound-term",
                layer: layer.name.clone(),
                term: Some(role_class.clone()),
                subject_class: None,
                norms: naming(&|_, q| terms(q).0.contains(role_class.as_str())),
                nodes: Vec::new(),
                spelled: Some(Spelled::of(&[role_class], &role.file, &layer.maps)),
            });
            continue;
        }
        for sc in subject_classes {
            for role_prop in decl.properties.keys() {
                if layer.maps.property(role_class, sc, role_prop).is_none() {
                    gaps.push(Gap {
                        kind: "unbound-term",
                        layer: layer.name.clone(),
                        term: Some(format!("{role_class}.{role_prop}")),
                        subject_class: Some(sc.clone()),
                        norms: naming(&|n, q| {
                            let read = selected_class(q) == Some(role_class.as_str())
                                && n.reads.contains(role_prop);
                            read || q.steps.iter().any(|s| {
                                &s.class == role_class
                                    && s.filter
                                        .iter()
                                        .any(|p| p.degree.is_none() && &p.prop == role_prop)
                            })
                        }),
                        nodes: Vec::new(),
                        spelled: None,
                    });
                }
            }
        }
    }
    for role_rel in role.file.relationships.keys() {
        if !layer.maps.relationships.contains_key(role_rel) {
            gaps.push(Gap {
                kind: "unbound-term",
                layer: layer.name.clone(),
                term: Some(role_rel.clone()),
                subject_class: None,
                norms: naming(&|_, q| terms(q).1.contains(role_rel.as_str())),
                nodes: Vec::new(),
                spelled: Some(Spelled::of(&[role_rel], &role.file, &layer.maps)),
            });
        }
    }
    gaps.extend(unaligned_gaps);
    for ((term, sc), (nodes, norms)) in missing {
        gaps.push(Gap {
            kind: "missing-property",
            layer: layer.name.clone(),
            term: Some(term),
            subject_class: Some(sc),
            norms: norms.into_iter().collect(),
            nodes: nodes.into_iter().collect(),
            spelled: None,
        });
    }
    let mut subject_classes: Vec<&str> = subject.classes.iter().map(|c| c.name.as_str()).collect();
    subject_classes.sort();
    subject_classes.dedup();
    for sc in subject_classes {
        if layer.maps.role_class_of(sc).is_none() {
            gaps.push(Gap {
                kind: "unbound-subject-class",
                layer: layer.name.clone(),
                term: None,
                subject_class: Some(sc.to_string()),
                norms: Vec::new(),
                nodes: Vec::new(),
                spelled: None,
            });
        }
    }
    gaps.extend(empty_gaps);
    // Stable, so each kind keeps the order it was found in.
    gaps.sort_by_key(|g| GAP_KINDS.iter().position(|k| *k == g.kind));

    let basis = LayerBasis {
        role: FileRow {
            path: role.toml_rel.clone(),
            sha256: role.toml_sha256.clone(),
        },
        norms: role
            .norms
            .iter()
            .map(|n| (n.id.clone(), n.files()))
            .collect(),
    };
    LayerOutcome {
        row: LayerRow {
            name: layer.name.clone(),
            corpus,
            role: role.name.clone(),
            pin: rules.pin.clone(),
            files: role.files(false),
        },
        norms,
        gaps,
        failures,
        basis,
    }
}

// ── precedence and overlaps (RFC-0079 §10) ─────────────────────────────────────

/// One side of a `[[precedence]]` entry: a layer, or one norm in it.
#[derive(Debug, PartialEq, Eq)]
struct Side {
    layer: String,
    norm: Option<String>,
}

impl Side {
    /// `<layer>` or `<layer>:<norm>`, split on the first `:`.
    fn parse(text: &str) -> Self {
        match text.split_once(':') {
            Some((layer, norm)) => Self {
                layer: layer.to_string(),
                norm: Some(norm.to_string()),
            },
            None => Self {
                layer: text.to_string(),
                norm: None,
            },
        }
    }

    fn covers(&self, layer: &str, norm: &str) -> bool {
        self.layer == layer && self.norm.as_deref().is_none_or(|n| n == norm)
    }
}

/// A norm's name: its id without the class. The class is the rule corpus's own word for a rule,
/// so `control/retention` in one layer and `rule/retention` in another are the same norm. All
/// that follows the class is the name, directories included: `control/s/x` is `s/x`.
fn norm_name(id: &str) -> &str {
    id.split_once('/').map_or(id, |(_, name)| name)
}

/// `id` with its class left blank: `/s/x` for `control/s/x`. It stands for a norm of that name in
/// a layer whose class is not known, and [`norm_name`] reads the same name from it.
fn classless(id: &str) -> &str {
    id.find('/').and_then(|at| id.get(at..)).unwrap_or(id)
}

/// The two sides of a `[[precedence]]` entry, as the binding writes them.
#[derive(Debug)]
struct Sides {
    over: Side,
    by: Side,
}

impl Sides {
    fn parse(decl: &PrecedenceDecl) -> Self {
        Self {
            over: Side::parse(&decl.over),
            by: Side::parse(&decl.by),
        }
    }

    /// Whether this entry puts the norm `by` before the norm `over`, each a `(layer, id)`. A side
    /// that names only its layer stands for the norm of the same name as the other side's
    /// (#2769), so only an entry that names a norm on each side pairs two of different names.
    fn pairs(&self, over: (&str, &str), by: (&str, &str)) -> bool {
        self.over.covers(over.0, over.1)
            && self.by.covers(by.0, by.1)
            && ((self.over.norm.is_some() && self.by.norm.is_some())
                || norm_name(over.1) == norm_name(by.1))
    }
}

/// Refuse `[[precedence]]` entries that lead back to where they began (#2761). Each verdict in
/// such a circle is preempted by the next, so the binding names no side the host follows.
///
/// The binding alone shows it, so this is a load error whatever the layers judge today. An entry
/// naming no layer, or one layer twice, is left to [`refuse_sides`], which says so.
fn refuse_circle(file: &str, decls: &[PrecedenceDecl], layers: &BTreeSet<String>) -> Result<()> {
    let entries: Vec<(Sides, &PrecedenceDecl)> = decls
        .iter()
        .map(|d| (Sides::parse(d), d))
        .filter(|(s, _)| {
            s.over.layer != s.by.layer
                && layers.contains(&s.over.layer)
                && layers.contains(&s.by.layer)
        })
        .collect();
    let steps = steps(&entries);
    let Some(circle) = (0..entries.len()).find_map(|start| circle_from(&steps, start)) else {
        return Ok(());
    };
    let entries: String = circle
        .iter()
        .filter_map(|i| entries.get(*i))
        .map(|(_, d)| format!("\n  over = \"{}\", by = \"{}\"", d.over, d.by))
        .collect();
    Err(Circle(format!(
        "{file}: these [[precedence]] entries form a circle, so a node they all reach would have \
         no verdict this repository follows:{entries}"
    ))
    .into())
}

/// What [`refuse_circle`] found. What to do about it depends on where the binding was read: a
/// file can be edited, and a commit cannot. So whoever read it says, with [`Circle::advise`].
#[derive(Debug)]
pub(crate) struct Circle(String);

impl std::fmt::Display for Circle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Circle {}

impl Circle {
    /// `e` with `advice` on a line of its own where it is a circle, and as it was otherwise.
    pub(crate) fn advise(e: anyhow::Error, advice: &str) -> anyhow::Error {
        match e.downcast_ref::<Self>() {
            Some(circle) => anyhow::anyhow!("{circle}\n{advice}"),
            None => e,
        }
    }
}

/// A norm as the binding alone shows it: a layer, and an id, which may be [`classless`].
type Place<'a> = (&'a str, &'a str);

/// Where one entry leads from one norm: the entry, the `over` norm and the `by` norm.
type Step<'a> = (usize, Place<'a>, Place<'a>);

/// Every step the entries take between the norms they could meet at. A layer's norms are not
/// read here, so a layer named bare is taken to have a norm of each name any entry gives, and
/// one more that none does.
fn steps<'a>(entries: &'a [(Sides, &PrecedenceDecl)]) -> Vec<Step<'a>> {
    let sides = || entries.iter().flat_map(|(s, _)| [&s.over, &s.by]);
    let mut norms: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for side in sides() {
        let ids = norms.entry(side.layer.as_str()).or_default();
        ids.extend(side.norm.as_deref());
    }
    let stand_ins: BTreeSet<&str> = sides()
        .filter_map(|s| s.norm.as_deref().map(classless))
        .chain([""])
        .collect();
    for ids in norms.values_mut() {
        let named: BTreeSet<&str> = ids.iter().map(|id| norm_name(id)).collect();
        ids.extend(stand_ins.iter().filter(|id| !named.contains(norm_name(id))));
    }
    let of = |side: &'a Side| -> Vec<Place<'a>> {
        match &side.norm {
            Some(id) => vec![(side.layer.as_str(), id.as_str())],
            None => norms
                .get(side.layer.as_str())
                .into_iter()
                .flatten()
                .map(|id| (side.layer.as_str(), *id))
                .collect(),
        }
    };
    let mut steps = Vec::new();
    for (i, (entry, _)) in entries.iter().enumerate() {
        let bys = of(&entry.by);
        for over in of(&entry.over) {
            for by in bys.iter().filter(|by| entry.pairs(over, **by)) {
                steps.push((i, over, *by));
            }
        }
    }
    steps
}

/// The shortest circle that starts with the entry `start`: the entries in it, in the order each
/// leads to the next, and each once. [`Sides::pairs`] says where an entry leads, as it says
/// which rows one marks, so what is refused is what the report could not follow.
fn circle_from(steps: &[Step<'_>], start: usize) -> Option<Vec<usize>> {
    let mut shortest: Option<Vec<usize>> = None;
    for (_, first, next) in steps.iter().filter(|(i, _, _)| *i == start) {
        let mut seen = BTreeSet::from([*next]);
        let mut paths = VecDeque::from([(*next, vec![start])]);
        while let Some((at, path)) = paths.pop_front() {
            if at == *first {
                if shortest.as_ref().is_none_or(|s| path.len() < s.len()) {
                    shortest = Some(path);
                }
                break;
            }
            for (i, _, by) in steps.iter().filter(|(_, over, _)| *over == at) {
                if seen.insert(*by) {
                    let mut path = path.clone();
                    if !path.contains(i) {
                        path.push(*i);
                    }
                    paths.push_back((*by, path));
                }
            }
        }
    }
    shortest
}

/// A `[[precedence]]` entry, checked against the layers and the host's corpus.
struct Precedence {
    sides: Sides,
    because: String,
}

impl Precedence {
    /// Whether this entry stands between these two norms, either way round.
    fn between(&self, a: &NormRef, b: &NormRef) -> bool {
        let (a, b) = ((&*a.layer, &*a.norm), (&*b.layer, &*b.norm));
        self.sides.pairs(a, b) || self.sides.pairs(b, a)
    }
}

/// Each `[[precedence]]` entry's sides must be in two different layers of this binding. The
/// binding alone shows it, so either fault is a load error.
fn refuse_sides(file: &str, binding: &BindingFile) -> Result<()> {
    let layers: Vec<&str> = binding
        .layers
        .iter()
        .map(|l| l.name.as_deref().unwrap_or(&l.corpus))
        .collect();
    for decl in &binding.precedence {
        let Sides { over, by } = Sides::parse(decl);
        for (key, text, side) in [("over", &decl.over, &over), ("by", &decl.by, &by)] {
            if !layers.contains(&side.layer.as_str()) {
                bail!(
                    "{file}: [[precedence]] {key} = \"{text}\" names no layer of this binding \
                     (its layers are {})",
                    layers
                        .iter()
                        .map(|l| format!("`{l}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        if over.layer == by.layer {
            bail!(
                "{file}: [[precedence]] over = \"{}\" and by = \"{}\" are both in layer `{}`; \
                 precedence is between layers, and each layer is evaluated alone",
                decl.over,
                decl.by,
                over.layer
            );
        }
    }
    Ok(())
}

/// Each entry, read against the corpora once [`refuse_sides`] has passed it: a norm its side
/// names must be in that layer, and its `because` must be a node in the host's own corpus. One
/// that is not there is [`names_missing`].
/// An entry whose sides share no norm is kept and preempts nothing: [`pairs_nothing`] says so.
fn resolve_precedence(
    file: &str,
    decls: &[PrecedenceDecl],
    outcomes: &[LayerOutcome],
    host: Option<&Opened>,
) -> Result<Vec<Precedence>> {
    let host_nodes: BTreeSet<String> = host
        .map(|h| h.nodes.iter().map(|n| node_id(n, &h.corpus_dir)).collect())
        .unwrap_or_default();
    let mut resolved = Vec::new();
    for decl in decls {
        let sides = Sides::parse(decl);
        for (key, text, side) in [
            ("over", &decl.over, &sides.over),
            ("by", &decl.by, &sides.by),
        ] {
            if let Some(norm) = &side.norm {
                let holds =
                    |o: &LayerOutcome| o.row.name == side.layer && o.basis.norms.contains_key(norm);
                if !outcomes.iter().any(holds) {
                    return Err(names_missing(format!(
                        "{file}: [[precedence]] {key} = \"{text}\": layer `{}` has no norm \
                         `{norm}`",
                        side.layer
                    )));
                }
            }
        }
        if !host_nodes.contains(&decl.because) {
            return Err(names_missing(format!(
                "{file}: [[precedence]] because = \"{}\" is not a node in this repository's \
                 corpus; the host's reason for following one layer over another is a node of \
                 its own",
                decl.because
            )));
        }
        resolved.push(Precedence {
            sides,
            because: decl.because.clone(),
        });
    }
    Ok(resolved)
}

/// The warning for an entry that preempts nothing because no norm of one layer has the name of
/// a norm on its other side. Not a refusal: a binding that loads today still does, and either
/// corpus can add the norm later.
fn pairs_nothing(file: &str, decl: &PrecedenceDecl, outcomes: &[LayerOutcome]) -> Option<String> {
    let sides = Sides::parse(decl);
    let norms = |layer: &str| {
        let found = outcomes.iter().find(|o| o.row.name == layer);
        found.map(|o| o.basis.norms.keys()).into_iter().flatten()
    };
    let (over, by) = (sides.over.layer.as_str(), sides.by.layer.as_str());
    let paired = norms(over).any(|o| norms(by).any(|b| sides.pairs((over, o), (by, b))));
    (!paired).then(|| {
        format!(
            "warning: {file}: [[precedence]] over = \"{}\" and by = \"{}\" preempts nothing: a \
             layer's name alone stands for the norm of the same name in the other layer, and \
             there is none. Name a norm on each side, as `<layer>:<norm>`.",
            decl.over, decl.by
        )
    })
}

/// Where two norms an entry pairs judge one node, the `over` side's verdict there gains
/// `preempted_by`; where both measure one node, each of its quantities there does (RFC-0087
/// §5). A verdict is preempted only by a verdict and a quantity only by a quantity, and a
/// quantity is matched by its node, not its name. No row is removed and nothing changes value.
fn preempt(norms: &mut [NormRow], precedence: &[Precedence]) {
    let judged = marks(norms, precedence, |n| {
        n.verdicts
            .iter()
            .flatten()
            .map(|v| v.node.clone())
            .collect()
    });
    let measured = marks(norms, precedence, |n| {
        n.quantities
            .iter()
            .flatten()
            .map(|q| q.node.clone())
            .collect()
    });
    for (i, node, mark) in judged {
        let rows = norms.get_mut(i).and_then(|n| n.verdicts.as_mut());
        for row in rows.into_iter().flatten().filter(|v| v.node == node) {
            annotate(&mut row.preempted_by, mark.clone());
        }
    }
    for (i, node, mark) in measured {
        let rows = norms.get_mut(i).and_then(|n| n.quantities.as_mut());
        for row in rows.into_iter().flatten().filter(|q| q.node == node) {
            annotate(&mut row.preempted_by, mark.clone());
        }
    }
}

/// Each `(norm index, node, mark)` where an entry's `over` norm and a `by` norm both have a row
/// of one kind on the node: `rows` names the nodes a norm has a row of that kind on.
fn marks(
    norms: &[NormRow],
    precedence: &[Precedence],
    rows: impl Fn(&NormRow) -> BTreeSet<String>,
) -> Vec<(usize, String, PreemptionRow)> {
    let mut found = Vec::new();
    for (i, over) in norms.iter().enumerate() {
        let ours = rows(over);
        if ours.is_empty() {
            continue;
        }
        for entry in precedence {
            let pairs = |by: &&NormRow| {
                let sides = &entry.sides;
                sides.pairs((&over.layer, &over.norm), (&by.layer, &by.norm))
            };
            for by in norms.iter().filter(pairs) {
                for node in ours.intersection(&rows(by)) {
                    found.push((
                        i,
                        node.clone(),
                        PreemptionRow {
                            layer: by.layer.clone(),
                            norm: by.norm.clone(),
                            because: entry.because.clone(),
                        },
                    ));
                }
            }
        }
    }
    found
}

/// Add `mark` once, keeping the list in one order whatever the order of `[[layers]]`.
fn annotate(list: &mut Vec<PreemptionRow>, mark: PreemptionRow) {
    if let Err(at) = list.binary_search(&mark) {
        list.insert(at, mark);
    }
}

/// Every node that norms of two layers select with no entry between them, with those norms in
/// the report's order. Whether they disagree is not something the binary can know.
fn overlaps(norms: &[NormRow], precedence: &[Precedence]) -> Vec<OverlapRow> {
    let mut by_node: BTreeMap<&str, Vec<NormRef>> = BTreeMap::new();
    for n in norms {
        for node in &n.applies_to {
            by_node.entry(node.as_str()).or_default().push(NormRef {
                layer: n.layer.clone(),
                norm: n.norm.clone(),
            });
        }
    }
    let mut rows = Vec::new();
    for (node, selecting) in by_node {
        let mut listed = vec![false; selecting.len()];
        for (i, a) in selecting.iter().enumerate() {
            for (j, b) in selecting.iter().enumerate().skip(i + 1) {
                if a.layer != b.layer && !precedence.iter().any(|e| e.between(a, b)) {
                    listed[i] = true;
                    listed[j] = true;
                }
            }
        }
        let norms: Vec<NormRef> = selecting
            .into_iter()
            .zip(listed)
            .filter_map(|(n, l)| l.then_some(n))
            .collect();
        if !norms.is_empty() {
            rows.push(OverlapRow {
                node: node.to_string(),
                norms,
            });
        }
    }
    rows
}

/// Every `violated` verdict the host follows, in the report's order. One that is
/// `preempted_by` another is left out: the host has said it goes by the other side there.
fn violations(norms: &[NormRow]) -> Vec<ViolationRow> {
    norms
        .iter()
        .flat_map(|n| {
            n.verdicts
                .iter()
                .flatten()
                .filter(|v| v.verdict == judge::Verdict::Violated.as_str())
                .filter(|v| v.preempted_by.is_empty())
                .map(|v| ViolationRow {
                    layer: n.layer.clone(),
                    norm: n.norm.clone(),
                    node: v.node.clone(),
                })
        })
        .collect()
}

fn check_command(root: &Path, name: Option<&str>, format: Format) -> Result<()> {
    let (roles, names, collations) = match name {
        Some(name) if shape_on_disk(root, name) == Some(Shape::Collation) => {
            (Vec::new(), Vec::new(), vec![name.to_string()])
        }
        Some(name) => (Vec::new(), vec![name.to_string()], Vec::new()),
        None => {
            let host = Opened::host(root);
            let roles = load_roles(&host)?;
            (
                roles.iter().map(evaluate_role).collect(),
                binding_names(root)?,
                collation_names(root)?,
            )
        }
    };
    // Every binding is read before one that names something missing fails the check, so a load
    // error in any of them is not hidden behind it.
    let mut missing = Vec::new();
    let intersections = resolved(
        names.iter().map(|n| {
            // `check` asks whether the binding is sound, so what fails a `run` is not its to say.
            evaluate_binding(root, n).map(|(report, _)| RunReport {
                violations: None,
                ..report
            })
        }),
        &mut missing,
    )?;
    let collations = resolved(
        collations.iter().map(|n| collate::evaluate(root, n)),
        &mut missing,
    )?;
    let passed = roles.iter().all(|r: &RoleRow| r.failures.is_empty())
        && intersections
            .iter()
            .all(|r| r.failures.is_empty() && r.gaps.is_empty())
        && collations
            .iter()
            .all(|c| c.failures.is_empty() && c.gaps.is_empty())
        && missing.is_empty();
    let report = CheckReport {
        roles,
        intersections,
        collations,
        passed,
    };
    if missing.is_empty() {
        return crate::report::gate(root, format, report, passed, print_check);
    }
    crate::report::finish(root, format, report, |r| {
        // With nothing else read, the text would say this repository has no bindings.
        if !r.is_empty() {
            print_check(r);
        }
    })?;
    Err(names_missing(missing.join("\n")))
}

/// The reports among `read`, with what each binding [`names_missing`] added to `missing`. Any
/// other error ends the check.
fn resolved<R>(read: impl Iterator<Item = Result<R>>, missing: &mut Vec<String>) -> Result<Vec<R>> {
    let mut reports = Vec::new();
    for r in read {
        match r {
            Ok(report) => reports.push(report),
            Err(e) if e.downcast_ref::<crate::report::GateFailed>().is_some() => {
                missing.push(format!("{e:#}"))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(reports)
}

// ── text ──────────────────────────────────────────────────────────────────────

fn print_failures(failures: &[Failure]) {
    if failures.is_empty() {
        return;
    }
    println!("  failures:");
    for f in failures {
        let mut at = String::new();
        if let Some(fixture) = &f.fixture {
            let _ = write!(at, " on fixture `{fixture}`");
        }
        if let Some(rule) = &f.rule {
            let _ = write!(at, " in `{rule}`");
        }
        println!(
            "    {}: `{}` refused{at} ({}): {}",
            f.norm, f.query, f.code, f.message
        );
    }
}

/// A quantity's value as a line of text writes it: a text bare, anything else as JSON.
fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The selected nodes, each with its verdict where the norm was judged and its quantities
/// where it was measured, and then the measure's summary.
fn print_selected(
    indent: &str,
    applies_to: &[String],
    verdicts: Option<&[VerdictRow]>,
    quantities: Option<&[QuantityRow]>,
    summary: &[SummaryRow],
) {
    let by_node: BTreeMap<&str, &VerdictRow> = verdicts
        .unwrap_or_default()
        .iter()
        .map(|v| (v.node.as_str(), v))
        .collect();
    for node in applies_to {
        let mut line = format!("{indent}{node}");
        if let Some(v) = by_node.get(node.as_str()) {
            let _ = write!(line, "  {}", v.verdict);
            preempted(&mut line, &v.preempted_by);
        }
        for q in quantities
            .unwrap_or_default()
            .iter()
            .filter(|q| &q.node == node)
        {
            let _ = write!(line, "  {}={}", q.name, plain(&q.value));
            preempted(&mut line, &q.preempted_by);
        }
        println!("{line}");
    }
    if !summary.is_empty() {
        let said: Vec<String> = summary
            .iter()
            .map(|s| format!("{}={}", s.name, plain(&s.value)))
            .collect();
        println!("{indent}summary: {}", said.join(", "));
    }
}

/// The parameters a norm holds, on a line of their own.
fn print_parameters(indent: &str, parameters: &[ParameterRow]) {
    if !parameters.is_empty() {
        let held: Vec<String> = parameters
            .iter()
            .map(|p| format!("{}={}", p.name, plain(&p.value)))
            .collect();
        println!("{indent}parameters: {}", held.join(", "));
    }
}

/// A row's `preempted_by`, after the verdict or quantity it annotates.
fn preempted(line: &mut String, by: &[PreemptionRow]) {
    for p in by {
        let _ = write!(
            line,
            "  preempted by {}:{} (because {})",
            p.layer, p.norm, p.because
        );
    }
}

/// A declined measure, on a line of its own.
fn print_declined(indent: &str, declined: Option<&str>) {
    if let Some(reason) = declined {
        println!("{indent}measures declined: {reason}");
    }
}

fn print_run(report: &RunReport) {
    for layer in &report.layers {
        let named = match layer.name == layer.corpus {
            true => format!("`{}`", layer.corpus),
            false => format!("`{}` (`{}`)", layer.name, layer.corpus),
        };
        println!(
            "{}: subject `{}` ({}), layer {named} role `{}` ({})",
            report.intersection, report.subject.corpus, report.subject.pin, layer.role, layer.pin
        );
    }
    // A layer's name before each norm only where there is more than one to tell apart.
    let several = report.layers.len() > 1;
    for norm in &report.norms {
        println!();
        let id = match several {
            true => format!("{}:{}", norm.layer, norm.norm),
            false => norm.norm.clone(),
        };
        match norm.unasked.is_empty() {
            true => println!("  {id}  {}", norm.alignment),
            false => println!(
                "  {id}  {} (unasked: {})",
                norm.alignment,
                norm.unasked.join(", ")
            ),
        }
        print_parameters("    ", &norm.parameters);
        if norm.applies_to.is_empty() && norm.alignment != "unaligned" {
            println!("    (applies to nothing)");
        }
        print_selected(
            "    ",
            &norm.applies_to,
            norm.verdicts.as_deref(),
            norm.quantities.as_deref(),
            &norm.summary,
        );
        print_declined("    ", norm.declined.as_deref());
    }
    if !report.overlaps.is_empty() {
        println!();
        println!("  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):");
        for overlap in &report.overlaps {
            let norms: Vec<String> = overlap
                .norms
                .iter()
                .map(|n| format!("{}:{}", n.layer, n.norm))
                .collect();
            println!("    {}  {}", overlap.node, norms.join(", "));
        }
    }
    if !report.gaps.is_empty() {
        println!();
        println!("  gaps:");
        for gap in &report.gaps {
            let mut line = format!("    {}", gap.kind);
            if let Some(term) = gap.text_term() {
                let _ = write!(line, "  {term}");
            }
            if let Some(sc) = &gap.subject_class {
                let _ = write!(line, "  on {sc}");
            }
            if !gap.nodes.is_empty() {
                let _ = write!(line, "  at {}", gap.nodes.join(", "));
            }
            if !gap.norms.is_empty() {
                let _ = write!(line, "  ({})", gap.norms.join(", "));
            }
            println!("{line}");
        }
    }
    if !report.failures.is_empty() {
        println!();
    }
    print_failures(&report.failures);
    let violations = report.violations.as_deref().unwrap_or_default();
    if !violations.is_empty() {
        println!();
        println!("  violations (this binding sets fail_on_violated, so each fails the run):");
        for v in violations {
            println!("    {}  {}:{}", v.node, v.layer, v.norm);
        }
    }
}

impl CheckReport {
    fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.intersections.is_empty() && self.collations.is_empty()
    }
}

fn print_check(report: &CheckReport) {
    if report.is_empty() {
        println!("No roles under .yidam/roles/ and no bindings under .yidam/intersections/.");
        return;
    }
    for role in &report.roles {
        println!("role `{}`: {}", role.role, role.description);
        for norm in &role.norms {
            println!("  {}", norm.norm);
            print_parameters("    ", &norm.parameters);
            for fixture in &norm.fixtures {
                let ruled = fixture.verdicts.is_some()
                    || fixture.quantities.is_some()
                    || !fixture.summary.is_empty();
                match (fixture.applies_to.is_empty(), ruled) {
                    (true, false) => println!("    {}: nothing", fixture.fixture),
                    (false, false) => {
                        println!("    {}: {}", fixture.fixture, fixture.applies_to.join(", "))
                    }
                    (empty, true) => {
                        match empty {
                            true => println!("    {}: nothing", fixture.fixture),
                            false => println!("    {}:", fixture.fixture),
                        }
                        print_selected(
                            "      ",
                            &fixture.applies_to,
                            fixture.verdicts.as_deref(),
                            fixture.quantities.as_deref(),
                            &fixture.summary,
                        );
                    }
                }
            }
            // Said once: what declines one fixture's measure declines every fixture's.
            print_declined(
                "    ",
                norm.fixtures.iter().find_map(|f| f.declined.as_deref()),
            );
        }
        print_failures(&role.failures);
        println!();
    }
    for run in &report.intersections {
        print_run(run);
        println!();
    }
    for collation in &report.collations {
        collate::print(collation);
        println!();
    }
    println!(
        "{}",
        match (report.passed, report.collations.is_empty()) {
            (true, _) => "passed",
            (false, true) => "failed: a norm was refused, or the binding left a gap",
            (false, false) =>
                "failed: a norm was refused, a seat was not read, or a map left a gap",
        }
    );
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{IntersectArgs, IntersectCommand};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: IntersectArgs,
    }

    fn parse(argv: &[&str]) -> Result<IntersectArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("intersect").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn intersect_declares_root_and_four_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<Harness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<Harness>();
        assert!(required);
        assert_eq!(names, ["check", "run", "diff", "collate"]);
    }

    #[test]
    fn check_takes_an_optional_name_and_run_requires_one() {
        let a = parse(&["--root", "there", "check"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, IntersectCommand::Check { name: None, .. }));
        let a = parse(&["check", "evidence", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Check { name: Some(n), format } if n == "evidence" && format.is_json()
        ));
        let a = parse(&["run", "evidence"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Run { name, land: false, .. } if name == "evidence"
        ));
        let a = parse(&["run", "evidence", "--land"]).unwrap();
        assert!(matches!(a.sub, IntersectCommand::Run { land: true, .. }));
        assert!(parse(&["check", "evidence", "--land"]).is_err());
        assert!(parse(&["run"]).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn diff_requires_a_name_and_a_range_and_has_no_land() {
        let a = parse(&["diff", "evidence", "main..HEAD", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Diff { name, range, format }
                if name == "evidence" && range == "main..HEAD" && format.is_json()
        ));
        assert!(parse(&["diff", "evidence"]).is_err());
        assert!(parse(&["diff"]).is_err());
        assert!(parse(&["diff", "evidence", "a..b", "--land"]).is_err());
    }

    #[test]
    fn a_precedence_side_is_a_layer_or_a_norm_split_on_the_first_colon() {
        use super::Side;
        assert_eq!(
            Side::parse("site-controls"),
            Side {
                layer: "site-controls".into(),
                norm: None
            }
        );
        let side = Side::parse(".:rule/shared-custody");
        assert_eq!(side.layer, ".");
        assert_eq!(side.norm.as_deref(), Some("rule/shared-custody"));
        assert!(side.covers(".", "rule/shared-custody"));
        assert!(!side.covers(".", "rule/other"));
        assert!(Side::parse("site").covers("site", "rule/any"));
    }

    /// A refused binding is one whose entries send some norm back to itself, read as the report
    /// reads them: a bare side is the norm of the other side's name.
    #[test]
    fn a_circle_is_read_as_the_report_pairs_norms() {
        let refused = |entries: &[(&str, &str)]| {
            let decls: Vec<super::PrecedenceDecl> = entries
                .iter()
                .map(|(over, by)| super::PrecedenceDecl {
                    over: over.to_string(),
                    by: by.to_string(),
                    because: "ruling/x".to_string(),
                })
                .collect();
            let layers = ["a", "b", "c"].map(String::from).into();
            super::refuse_circle("f", &decls, &layers).is_err()
        };
        for circle in [
            &[("a", "b"), ("b", "a")][..],
            &[("a", "b"), ("b", "c"), ("c", "a")],
            &[("a", "b"), ("b:rule/x", "a:control/x")],
            &[("a", "b"), ("b:rule/x", "a")],
            &[("a", "b"), ("b", "a:control/x")],
            &[("a", "b:rule/x"), ("b", "a:control/x")],
            &[("a:control/x", "b:rule/y"), ("b:rule/y", "a:control/x")],
            &[
                ("a", "b"),
                ("b:rule/x", "c:law/y"),
                ("c:law/y", "a:control/x"),
            ],
            &[
                ("a", "b"),
                ("b:rule/x", "a:control/y"),
                ("b:rule/y", "a:control/x"),
            ],
            // A norm in a subdirectory: its name is all that follows the class.
            &[("a", "b"), ("b:rule/s/x", "a")],
            &[("a", "b"), ("b", "a:control/s/x")],
            &[("a", "b:rule/s/x"), ("b:rule/s/x", "a")],
        ] {
            assert!(refused(circle), "{circle:?}");
        }
        for ends in [
            &[("a", "b"), ("b", "c"), ("a", "c")][..],
            &[("a", "b"), ("b:rule/x", "a:control/y")],
            &[("a", "b:rule/x"), ("b:rule/y", "a")],
            &[("a", "b:rule/s/x"), ("b:rule/x", "a")],
            &[("a", "b"), ("b:rule/x", "c:law/y"), ("c", "a")],
            &[("a:control/x", "b:rule/x"), ("b:rule/y", "a:control/y")],
            // An entry between norms of two classes in one layer names one that is not there,
            // which `resolve_precedence` says better.
            &[("a:control/x", "b:rule/x"), ("b:law/x", "a:control/x")],
        ] {
            assert!(!refused(ends), "{ends:?}");
        }
    }

    /// Every binding of up to three entries over two layers, held to the norms the layers have:
    /// it is refused exactly where [`super::Sides::pairs`], which marks the rows, leads some norm
    /// back to itself. `z` is a norm no entry names.
    #[test]
    fn the_circle_check_agrees_with_the_pairs_the_report_marks() {
        let names = ["x", "s/x", "s/y", "z"];
        let norms: Vec<(&str, String)> = [("a", "control"), ("b", "rule")]
            .iter()
            .flat_map(|(layer, class)| names.map(|n| (*layer, format!("{class}/{n}"))))
            .collect();
        let sides = |layer: &str| -> Vec<String> {
            let of = norms
                .iter()
                .filter(|(l, id)| *l == layer && !id.ends_with("/z"));
            let mut sides = vec![layer.to_string()];
            sides.extend(of.map(|(l, id)| format!("{l}:{id}")));
            sides
        };
        let mut all = Vec::new();
        for a in &sides("a") {
            for b in &sides("b") {
                all.push((a.clone(), b.clone()));
                all.push((b.clone(), a.clone()));
            }
        }
        let loops = |entries: &[super::Sides]| {
            // A norm that leads nowhere is in no circle. Drop those until none is left to drop.
            let mut left: Vec<&(&str, String)> = norms.iter().collect();
            loop {
                let leads = |o: &(&str, String)| {
                    left.iter()
                        .any(|b| entries.iter().any(|e| e.pairs((o.0, &o.1), (b.0, &b.1))))
                };
                let kept: Vec<_> = left.iter().copied().filter(|o| leads(o)).collect();
                if kept.len() == left.len() {
                    return !kept.is_empty();
                }
                left = kept;
            }
        };
        let layers = ["a", "b"].map(String::from).into();
        let (mut circles, mut ends) = (0, 0);
        for i in 0..all.len() {
            for j in i..all.len() {
                for k in j..all.len() {
                    let decls: Vec<super::PrecedenceDecl> = [i, j, k]
                        .iter()
                        .map(|n| super::PrecedenceDecl {
                            over: all[*n].0.clone(),
                            by: all[*n].1.clone(),
                            because: "ruling/x".to_string(),
                        })
                        .collect();
                    let entries: Vec<_> = decls.iter().map(super::Sides::parse).collect();
                    let refused = super::refuse_circle("f", &decls, &layers).is_err();
                    assert_eq!(refused, loops(&entries), "{decls:?}");
                    *(if refused { &mut circles } else { &mut ends }) += 1;
                }
            }
        }
        assert!(circles > 100 && ends > 100, "{circles} {ends}");
    }

    #[test]
    fn the_gap_kinds_are_the_five_rfc_0079_names() {
        assert_eq!(
            super::GAP_KINDS,
            [
                "unbound-term",
                "unaligned-norm",
                "missing-property",
                "unbound-subject-class",
                "empty-norm"
            ]
        );
    }
}

#[cfg(test)]
mod nested_git {
    /// A clone at `.yidam/roles` has a `.git` beside the roles, and it is not one (#2955).
    #[test]
    fn a_git_directory_among_the_roles_is_not_a_role() {
        let tmp = tempfile::tempdir().unwrap();
        for dir in [".git", "critic"] {
            std::fs::create_dir(tmp.path().join(dir)).unwrap();
        }
        let files = super::RoleFiles::Disk(tmp.path().to_path_buf());
        assert_eq!(files.names().unwrap(), ["critic"]);
    }
}
