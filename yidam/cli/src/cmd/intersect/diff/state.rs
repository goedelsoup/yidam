//! A state: everything a binding reads, at one commit of the host (RFC-0085 §1).
//!
//! | Part | Read from |
//! |---|---|
//! | the binding | the commit's tree |
//! | `tonpa.toml` and `tonpa.lock` | the commit's tree |
//! | the host's own corpus | the commit's tree, by [`Graph::at_with`] |
//! | the host's own roles | the commit's tree |
//! | a dependency seat | the installed copy, when it is the pin that commit's lock names |
//! | a pinned path seat the installed copy is not | its sibling at the lock's rev, by tree |
//!
//! Nothing is checked out. Every tree is listed from the root, which need not be the top of
//! the repository (#2338), so a host below the git top level reads its own files.
//!
//! A [`State`] holds its corpora as [`Corpora`], which is what [`super::super::evaluate::evaluate`]
//! reads: a later phase evaluates a state as `intersect run` evaluates the working tree.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::cmd::query::at::{self, Blobs, Revision};
use crate::cmd::query::Graph;
#[cfg(feature = "tonpa")]
use crate::cmd::tonpa::pinned;
use crate::deps::{LockFile, LockedPackage, TonpaConfig};
use crate::newer::PinAt;

use super::super::binding::{Binding, Corpora};
use super::super::decl::binding_file;
use super::super::opened::{Opened, RoleFiles};
use super::super::precedence::Circle;

/// The host's corpus, from the root: what the local subject seat rests on.
pub(crate) const CORPUS: &str = ".yidam/corpus";
const ROLES: &str = ".yidam/roles";
const TONPA_TOML: &str = ".yidam/tonpa.toml";
const TONPA_LOCK: &str = ".yidam/tonpa/tonpa.lock";

/// What a seat of a binding is, at one state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeatKind {
    Subject,
    Layer,
}

impl SeatKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Subject => "subject",
            Self::Layer => "layer",
        }
    }
}

/// Everything a binding reads at one commit of the host.
pub(crate) struct State {
    pub(crate) revision: Revision,
    pub(crate) binding: Binding,
    pub(crate) config: TonpaConfig,
    pub(crate) lock: LockFile,
    /// The host's own corpus, and each dependency seat once [`State::open_dependencies`] has
    /// held it to this state's lock.
    pub(crate) corpora: Corpora,
    /// Each local file this state read, with its blob: what a local seat's `moved` compares.
    local: BTreeMap<String, String>,
}

impl State {
    /// The binding `name`, its declarations and the host's own corpus and roles, at
    /// `revision`. Dependency seats are opened by [`State::open_dependencies`], once
    /// [`super::diff`] has checked that both states' bindings name the same seats.
    pub(crate) fn read(
        root: &Path,
        name: &str,
        revision: Revision,
        blobs: &mut Blobs,
    ) -> Result<Self> {
        let file = binding_file(name);
        let short = short(&revision.commit);
        let entries = at::tree_under(
            root,
            &revision.commit,
            &[&file, TONPA_TOML, TONPA_LOCK, ROLES],
        )?;
        let mut texts = read(root, &entries)?;
        let Some(text) = texts.remove(&file) else {
            bail!(
                "no binding `{name}` at {} ({short}): {file} is not in that commit's tree",
                revision.rev
            );
        };
        let manifest = PinAt::Commit(root.to_path_buf(), revision.commit.clone());
        let binding = Binding::parse(name, text, &manifest)
            .map_err(|e| {
                Circle::advise(
                    e,
                    "A commit cannot be edited. Give a range whose two commits hold no circle, \
                     such as one that starts at the commit that removed it.",
                )
            })
            .with_context(|| format!("reading the binding at {} ({short})", revision.rev))?;
        let config = match texts.remove(TONPA_TOML) {
            Some(text) => crate::deps::parse_config(&at_path(TONPA_TOML, short), &text, &manifest)?,
            None => TonpaConfig::default(),
        };
        let lock = match texts.remove(TONPA_LOCK) {
            Some(text) => crate::deps::parse_lock(&at_path(TONPA_LOCK, short), &text, &manifest)?,
            None => LockFile::default(),
        };

        let mut local: BTreeMap<String, String> = entries
            .into_iter()
            .filter(|e| e.path == file || e.path.starts_with(&format!("{ROLES}/")))
            .map(|e| (e.path, e.blob))
            .collect();
        let mut corpora = Corpora::default();
        if binding.reads_host() {
            let graph = Graph::at_with(root, &revision.commit, blobs)
                .with_context(|| format!("reading the host's corpus at {short}"))?;
            local.extend(
                at::tree_under(root, &revision.commit, &[CORPUS])?
                    .into_iter()
                    .map(|e| (e.path, e.blob)),
            );
            let roles = texts
                .into_iter()
                .filter_map(|(path, text)| {
                    let rel = path.strip_prefix(&format!("{ROLES}/"))?.to_string();
                    Some((rel, text.into_bytes()))
                })
                .collect();
            corpora.insert(Opened::local(graph, RoleFiles::Tree(roles), manifest));
        }
        Ok(Self {
            revision,
            binding,
            config,
            lock,
            corpora,
            local,
        })
    }

    /// The commit, cut short for a message or the text report.
    pub(crate) fn short(&self) -> &str {
        short(&self.revision.commit)
    }

    /// Each dependency seat of the binding, `(kind, corpus, role)`, subject first.
    pub(crate) fn dependency_seats(&self) -> Vec<(SeatKind, &str, Option<&str>)> {
        let subject = self.binding.subject();
        let mut seats = Vec::new();
        if subject != "." {
            seats.push((SeatKind::Subject, subject, None));
        }
        for (_, corpus, role) in self.binding.layers() {
            if corpus != "." {
                seats.push((SeatKind::Layer, corpus, Some(role)));
            }
        }
        seats
    }

    /// The lock entry a dependency seat is read under at this state, or a refusal naming the
    /// seat: a live path has no state at a past commit (RFC-0085 §2), and a seat the lock
    /// does not name has no pin to hold the installed copy to.
    pub(crate) fn locked(&self, kind: SeatKind, name: &str) -> Result<&LockedPackage> {
        let seat = kind.as_str();
        let rev = &self.revision.rev;
        let short = self.short();
        let declared = self.config.dependencies.get(name);
        if declared.is_some_and(crate::deps::Dependency::is_live_path) {
            bail!(
                "the {seat} `{name}` is a live path dependency at {rev} ({short}), and \
                 `intersect diff` reads every seat at a pin: a working tree is not a pin, and \
                 it has no state at a past commit. Pin it with `yidam tonpa add \
                 <path>@<commit>`, or install it as a fetched bundle."
            );
        }
        let Some(locked) = self.lock.packages.iter().find(|p| p.name == name) else {
            match declared {
                Some(_) => bail!(
                    "the {seat} `{name}` is not installed at {rev} ({short}): that commit's \
                     tonpa.lock has no entry for it"
                ),
                None => bail!(
                    "the {seat} `{name}` is not a dependency declared in .yidam/tonpa.toml at \
                     {rev} ({short})"
                ),
            }
        };
        Ok(locked)
    }

    /// Open each dependency seat at the pin this state's lock names (RFC-0085 §2).
    ///
    /// The installed copy serves a state whose lock pins it, as [`verify_installed`] says. A
    /// pinned path dependency it does not serve is read at its sibling, at the commit the lock
    /// names, by tree, and held to that lock entry by `pinned::verify_at`; so a seat whose
    /// pin moved is read at each pin, and nothing under `.yidam/tonpa/` is written. A fetched
    /// bundle it does not serve is refused, naming the archive that is missing: a bundle
    /// carries no history, and one copy is installed (open question 6).
    ///
    /// [`verify_installed`]: crate::deps::verify_installed
    pub(crate) fn open_dependencies(&mut self, root: &Path, blobs: &mut Blobs) -> Result<()> {
        let tonpa = crate::paths::tonpa_dir(root);
        let mut opened: Vec<Opened> = Vec::new();
        for (kind, name, role) in self.dependency_seats() {
            let locked = self.locked(kind, name)?;
            let seat = kind.as_str();
            let (rev, short) = (&self.revision.rev, self.short());
            if let Some(role) = role {
                if locked.rev.is_some() && !locked.roles.contains_key(role) {
                    bail!(
                        "the layer `{name}` is a pinned path dependency and tonpa.lock at \
                         {short} hashes no role `{role}` for it"
                    );
                }
            }
            if self.corpora.get(name).is_some() || opened.iter().any(|o| o.name == name) {
                continue;
            }
            if crate::deps::verify_installed(name, &tonpa, locked)? {
                if role.is_some()
                    && locked.rev.is_none()
                    && !tonpa.join(name).join("roles").is_dir()
                {
                    bail!(
                        "the layer `{name}` is a bundle with no roles/; it was built before \
                         rule files travelled in a bundle (RFC-0079 §11), so rebuild it with \
                         this CLI"
                    );
                }
                opened.push(Opened::installed(root, name, locked.pin().to_string()));
            } else if let Some(sha) = locked.rev.as_deref() {
                let read = at_pin(root, name, sha, locked, blobs).with_context(|| {
                    format!(
                        "reading the {seat} `{name}` at {sha}, the pin tonpa.lock at {rev} \
                         ({short}) names, from its sibling {}: the copy installed under \
                         .yidam/tonpa/ is another pin",
                        locked.url
                    )
                })?;
                opened.push(read);
            } else {
                bail!(
                    "the {seat} `{name}` is a fetched bundle pinned at {} by tonpa.lock at {rev} \
                     ({short}), and the copy installed under .yidam/tonpa/ is not that pin. A \
                     bundle carries no history, so `intersect diff` reads one only from its \
                     installed copy, and it fetches nothing (RFC-0085 open question 6). \
                     Missing: the archive {} with sha256 {}. Run `yidam tonpa install` at a \
                     checkout of {short} to read that state, diff a range whose locks both pin \
                     the installed copy, or pin `{name}` as a path dependency, which is read \
                     at any commit",
                    locked.pin(),
                    locked.url,
                    locked.sha256
                );
            }
        }
        for o in opened {
            self.corpora.insert(o);
        }
        Ok(())
    }

    /// The blobs this state read under `prefixes`, from the root.
    pub(crate) fn local_under(&self, prefixes: &[&str]) -> BTreeMap<&str, &str> {
        self.local
            .iter()
            .filter(|(path, _)| {
                prefixes
                    .iter()
                    .any(|p| path.as_str() == *p || path.starts_with(&format!("{p}/")))
            })
            .map(|(p, b)| (p.as_str(), b.as_str()))
            .collect()
    }
}

#[cfg(feature = "tonpa")]
/// A pinned path dependency at `sha`, read from its sibling's object store as a host's own
/// corpus is read at a commit, after the bytes there are held to `locked`. The roles are read
/// as a tree, like a host's roles at a commit. Nothing is written.
fn at_pin(
    root: &Path,
    name: &str,
    sha: &str,
    locked: &LockedPackage,
    blobs: &mut Blobs,
) -> Result<Opened> {
    let sibling = root.join(&locked.url);
    let roles = pinned::verify_at(name, &sibling, locked)?;
    let graph = Graph::at_with(&sibling, sha, blobs)?;
    let roles = roles
        .into_iter()
        .flat_map(|(role, files)| {
            files
                .into_iter()
                .map(move |(rel, bytes)| (format!("{role}/{rel}"), bytes))
        })
        .collect();
    Ok(Opened {
        name: name.to_string(),
        roles: RoleFiles::Tree(roles),
        nodes: graph.nodes,
        edges: graph.edges,
        classes: graph.classes,
        universal: graph.universal,
        corpus_dir: graph.corpus_dir,
        rel_prefix: "",
        pin: locked.pin().to_string(),
        manifest: PinAt::Commit(sibling, sha.to_string()),
    })
}

/// A build without `tonpa` has no reader for a sibling at a pin: the seat is refused, naming
/// the feature.
#[cfg(not(feature = "tonpa"))]
fn at_pin(
    _root: &Path,
    name: &str,
    sha: &str,
    _locked: &LockedPackage,
    _blobs: &mut Blobs,
) -> Result<Opened> {
    bail!(
        "`{name}` at {sha} is read from its sibling, and this build has no `tonpa` feature to \
         read a pinned path dependency with; use a build with `tonpa`, the default"
    )
}

/// A role of the host's own, from the root: what a local layer seat rests on with the corpus.
pub(crate) fn role_path(role: &str) -> String {
    format!("{ROLES}/{role}")
}

/// The first seven characters of a commit.
pub(crate) fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// What an error names for `path` at a commit.
fn at_path(path: &str, short: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{path} at {short}"))
}

/// The text of every entry, by path. A blob git will not return is an error naming it, for
/// [`Blobs`]'s reason: an absent file read as empty would be a state that commit never held.
fn read(root: &Path, entries: &[at::Entry]) -> Result<BTreeMap<String, String>> {
    let shas: Vec<String> = entries.iter().map(|e| e.blob.clone()).collect();
    let blobs = crate::cmd::lint::history::read_blobs(root, &shas);
    let mut out = BTreeMap::new();
    for e in entries {
        let Some(text) = blobs.get(&e.blob) else {
            bail!(
                "the tree names `{}` as blob {} and git could not return it as text",
                e.path,
                e.blob
            );
        };
        out.insert(e.path.clone(), text.clone());
    }
    Ok(out)
}
