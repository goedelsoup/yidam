//! A corpus read for this command: its nodes, its schema, and where its `roles/` is read from.
//!
//! The host's own, a dependency's or a commit's opens as one [`Opened`], so what reads it does
//! not ask which it was.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::cmd::query::{check, exec};
use crate::corpus::{Class, Edges, Node};
use crate::newer::PinAt;
use crate::universal::Universal;

/// A corpus read for this command: the host's own, or a dependency's.
pub(crate) struct Opened {
    /// `"."`, or the dependency's name.
    pub(super) name: String,
    /// The corpus's `roles/`, on disk or in a commit's tree.
    pub(super) roles: RoleFiles,
    pub(super) nodes: Vec<Node>,
    pub(super) edges: Edges,
    pub(super) classes: Vec<Class>,
    pub(super) universal: Universal,
    /// The prefix [`exec::id_of`] strips.
    pub(super) corpus_dir: String,
    /// What a node's `rel` is prefixed with to make it a path from the corpus's own root.
    pub(super) rel_prefix: &'static str,
    pub(super) pin: String,
    /// Where the corpus's own `.yidam.toml` is, which says whether a `role.toml` this binary
    /// refuses may be a later release's (#2592).
    pub(super) manifest: PinAt,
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
    pub(super) fn names(&self) -> Result<Vec<String>> {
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
    pub(super) fn read(&self, role: &str, rel: &str) -> std::io::Result<Option<Vec<u8>>> {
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
    pub(super) fn fixtures(&self, role: &str) -> Result<Vec<String>> {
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
    pub(super) fn host(root: &Path) -> Self {
        let graph = crate::cmd::query::Graph::load(root);
        Self::local(
            graph,
            RoleFiles::Disk(root.join(".yidam").join("roles")),
            PinAt::Disk(root.to_path_buf()),
        )
    }

    /// The host's own corpus from `graph`, with its roles read from `roles`: the working
    /// tree's, or a commit's (RFC-0085 §1). `manifest` is where that state's `.yidam.toml` is.
    pub(super) fn local(
        graph: crate::cmd::query::Graph,
        roles: RoleFiles,
        manifest: PinAt,
    ) -> Self {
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

    /// `locked` is what [`require_pinned_subject`](super::pins::require_pinned_subject) or
    /// [`require_pinned_layer`](super::pins::require_pinned_layer) returned: the lock entry the
    /// installed copy was verified against, or `None` for a live path.
    pub(super) fn dependency(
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
    pub(super) fn installed(root: &Path, name: &str, pin: String) -> Self {
        Self::read(
            name,
            &crate::paths::tonpa_dir(root).join(name).join("corpus"),
            pin,
        )
    }

    /// A dependency's corpus from `dir`, its `corpus/`, with `roles/` beside it.
    pub(super) fn read(name: &str, dir: &Path, pin: String) -> Self {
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
                _ => PinAt::Installed(name.to_string()),
            },
        }
    }

    pub(super) fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.name == name)
    }

    pub(super) fn schema(&self) -> check::Schema<'_> {
        check::Schema {
            classes: &self.classes,
            universal: &self.universal,
            authored: exec::authored(&self.nodes),
        }
    }

    /// The declared type of a property on a class, or `None` when neither the class nor the
    /// universal properties declare it.
    pub(super) fn property_type(&self, class: &str, property: &str) -> Option<String> {
        self.universal
            .declared_type_for(self.class(class), property)
            .map(str::to_string)
    }
}

/// A node's id as the report spells it: `class/name`, without the file's extension.
pub(super) fn node_id(node: &Node, corpus_dir: &str) -> String {
    strip_yml(exec::id_of(node, corpus_dir))
}

pub(super) fn strip_yml(id: String) -> String {
    match id.strip_suffix(".yml") {
        Some(stripped) => stripped.to_string(),
        None => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clone at `.yidam/roles` has a `.git` beside the roles, and it is not one (#2955).
    #[test]
    fn a_git_directory_among_the_roles_is_not_a_role() {
        let tmp = tempfile::tempdir().unwrap();
        for dir in [".git", "critic"] {
            std::fs::create_dir(tmp.path().join(dir)).unwrap();
        }
        let files = RoleFiles::Disk(tmp.path().to_path_buf());
        assert_eq!(files.names().unwrap(), ["critic"]);
    }
}
