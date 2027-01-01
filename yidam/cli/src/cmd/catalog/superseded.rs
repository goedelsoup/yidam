//! Which nodes cite a source they read before its latest version (#1200).
//!
//! # What was silent
//!
//! A re-fetch of a source whose bytes changed appends a second record ([`super::record`]
//! says why both are kept), and one kind of citation reacts: an unpinned quotation of an entry
//! holding two editions becomes `quotation-unresolved`. Every other kind stays silent — a
//! markdown link, an edge `source:`, a quotation pinned to the old digest. The node goes on
//! citing the entry, and the entry now holds bytes the author never read.
//!
//! `due`'s catalog clock does not see it either. That clock measures **age** against a TTL,
//! so a source re-fetched yesterday reads as fresh whatever its content did. A new version is
//! an event rather than an age, and it is the case that matters most.
//!
//! # What counts as a new version
//!
//! **A digest arriving from an origin the entry already held a digest from.** Not merely a
//! second digest: an entry commonly lists a human-facing page beside a machine endpoint, and
//! the first fetch of the endpoint after the page is a second source, not a second edition.
//! The origin is the record's `from:`, compared the way [`super::fetch`]'s `prior_for`
//! compares it — with one difference, argued where it lives: two records that both say
//! nothing about their origin are read as one source here.
//!
//! **And the same resource at that origin.** One location can answer many distinct requests —
//! an API base URL queried at several endpoints, a download page serving one file per state —
//! and a new endpoint or a new state's file is a second source, not a second edition of the
//! first (#1432). A record's `resource:` names which of them its bytes are, and two records
//! are versions of each other only when origin and resource both match. A record with no
//! `resource:` is read as the location itself, so two of those still match, and an entry that
//! never writes the key behaves exactly as it did before the key existed. A keyed record and an
//! unkeyed one do not match: the unkeyed one is the location's own bytes, or a resource nobody
//! named, and neither is evidence about the keyed one.
//!
//! **And text that changed with the bytes.** Many publishers write a timestamp or a nonce into
//! every response. `catalog fetch` compares what a reader would read in the new bytes with the
//! record before them, and a record that reads the same says so in `same_text_as:` (#2838).
//! Such a record supersedes nothing. The verdict is on the record, so it is the same on a
//! machine that holds neither artifact. A record without the key supersedes by its digest.
//!
//! A text reading (#1172) is not a version. It is a reading of bytes that did not change, and
//! it lives under the record rather than beside it, so it never reaches the digest set read
//! here.
//!
//! # What discharges it
//!
//! **A commit that changes the node, after the commit that recorded the version, under a verb
//! that says somebody read it.** That is any verb but an operational one, and `extract`
//! ([`is_reading`](crate::git::subjects::is_reading)). A commit that adds the node counts whatever
//! its verb, since the version was there to be read when the node was written.
//!
//! Any commit at all used to count, so a `fix:` appending a blank line to every node cleared the
//! list (#3269). Counting only the epistemic verbs was measured and turned down: a history that
//! never used the vocabulary holds readings too, and on one real corpus it took the nodes owed
//! from about 345 to about 1,877.
//!
//! The verb is the author's word, in a commit, in review, which is where every other judgement in
//! this corpus is checked. The precise option #1200 lists, pinning each citation to a digest, asks
//! for a pin on every link, and a link has no pin to write. A quotation pinned to the new digest
//! is a change like any other, and the verb it is committed under decides.
//!
//! # A node keeps its history when it is renamed
//!
//! `yidam rename` suggests `migrate:`, so the move is no reading, and what was read under the old
//! name still counts (#3075). [`Touched::readings`] follows the names back:
//!
//! - A rename with edits in the same commit is followed while git finds the two files at least
//!   half alike. Below that git reports a deletion and an addition, and the node reads as added.
//! - Renames in a row are followed one after another.
//! - A name used again belongs to whichever node held it at the time. A reading of the node that
//!   left is not one of the node that came, nor the other way round.
//! - A rename on a branch merged later is followed from the merge, and a reading the other side
//!   made under the old name counts.
//!
//! A file moved into the corpus from outside it reads as added.
//!
//! A merge prints no diff, so a rename or a reading made only in a merge commit is not seen, and
//! the node stays owed.
//!
//! # What rests on the nodes that cite it
//!
//! A node that cites no source can still rest on one that does, and touching the citing node
//! answers nothing about it (#2874). Where the corpus names the relationships that carry
//! support, in `[due] rests_on`, each node reached against those links from a citing node is
//! owed a look too. **It is discharged by a reading of it at or after a reading of the citing
//! node**, both of them after the version: the same rule, one link on. The same commit counts,
//! since revising a claim and its conclusion together is one act.
//!
//! Every node on a chain is measured against the citing node the chain starts from, not against
//! the node before it. A node that cites the source itself is left to the rule above, and the
//! walk stops at one: what rests on it is measured against it.
//!
//! The walk has no depth limit and visits a node once, so a cycle ends it. The list is bounded by
//! which relationships are named. Over eight derived corpora, a relationship that carries support
//! ran out within three hops; following every relationship reached most of the corpus.
//!
//! # Computed from history, on each run
//!
//! Nothing is stored. History is read only for entries whose working tree already holds two
//! digests from one origin, or a pinned read. Every other entry is answered by one parse. For
//! the rest, the process count does not grow with the catalog (#2218): one `git log` over the
//! catalog gives every entry's commits, one `cat-file` reads what each held, and one `git log`
//! from HEAD says which citing nodes have been read since. The first is also the log each
//! entry's age is read from (#2724). It used to be two `git log` per entry, which cost about
//! three seconds of every `cycle` on a corpus with ninety such entries.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::corpus::{normalize, Corpus};
use crate::git::subjects::is_reading;
use crate::parse::{parse_frontmatter, CatalogArtifact, CatalogLocation};
use crate::paths::{yidam_catalog_dir, yidam_corpus_dir};
use crate::walk::walk_md_files;

/// One entry whose latest version postdates some of the nodes citing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Superseded {
    /// The catalog entry's file stem.
    pub entry: String,
    /// What the superseding commit recorded, for display: `sha256:<12 digits>` for a new
    /// digest, or `` `path` at <8 digits> `` for a pinned read moved onto changed code.
    pub version: String,
    /// The commit that recorded it.
    pub commit: String,
    /// Its commit date, as days since the epoch.
    pub day: i64,
    /// Nodes citing the entry and not read since that commit, repo-relative and sorted. Empty
    /// when only [`Self::dependents`] are owed.
    pub nodes: Vec<String>,
    /// Nodes resting on a node that cites the entry and not looked at since, nearest first and
    /// then by path. Each is the path that reached it, from the citing node to the owed one, so
    /// it holds at least two nodes.
    pub dependents: Vec<Vec<String>>,
}

/// Everything the `due` clock needs from one read.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    /// Entries owed a re-read, with at least one node each.
    pub superseded: Vec<Superseded>,
    /// Entries whose working tree holds more than one version of some origin, or a pinned
    /// read — the ones whose history was read.
    pub versioned: usize,
    /// Of those, the entries whose history could not be read.
    pub unread: usize,
    /// [`Cites::unknown`], where the corpus was read.
    pub unknown: Vec<String>,
}

/// Whether two records name the same origin and the same resource at it, for the purpose of
/// calling one a new version of the other.
///
/// `prior_for` in [`super::fetch`] matches nothing against a record with no `from:`, and is
/// right to: it lends a licence forward, and the failing direction there is lending one
/// publisher's terms to another's bytes. The failing direction here is the opposite one —
/// silence about a claim that may no longer hold — so two unattributed records are read as one
/// source. Hand-written and bulk-imported records carry no `from:` at all, and reading them
/// as unrelated would make every edition they record invisible to this.
///
/// The resource is compared after trimming, and an empty one is an absent one, so a key
/// written as `resource: ""` does not split an entry's history in two.
fn same_source(a: &CatalogArtifact, b: &CatalogArtifact) -> bool {
    a.from == b.from && resource(a) == resource(b)
}

fn resource(a: &CatalogArtifact) -> Option<&str> {
    a.resource
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
}

/// The latest record in `held` that `new` would be a new version of. The list is chronological.
pub(crate) fn latest_of<'a>(
    held: &'a [CatalogArtifact],
    new: &CatalogArtifact,
) -> Option<&'a CatalogArtifact> {
    held.iter()
        .rev()
        .find(|a| digest(a).is_some() && same_source(a, new))
}

/// Whether `new` says it reads the same as the latest of its source in `held`, directly or
/// through records in `beside` that arrived in the same commit.
///
/// Only the latest. A page that returns to an older text has changed for whoever read the one
/// between. A digest naming anything else is no evidence, and the record supersedes.
fn reads_as_held(
    held: &[CatalogArtifact],
    beside: &[CatalogArtifact],
    new: &CatalogArtifact,
) -> bool {
    let Some(latest) = latest_of(held, new).and_then(digest) else {
        return false;
    };
    let mut at = new;
    // Bounded, since two records written by hand may name each other.
    for _ in 0..=beside.len() {
        let Some(named) = at.same_text_as.as_deref().map(str::trim) else {
            return false;
        };
        if named == latest {
            return true;
        }
        let Some(next) = beside
            .iter()
            .find(|a| digest(a) == Some(named) && same_source(a, new))
        else {
            return false;
        };
        at = next;
    }
    false
}

fn digest(a: &CatalogArtifact) -> Option<&str> {
    a.sha256.as_deref().map(str::trim).filter(|h| !h.is_empty())
}

/// Whether `new` is a new version of something `held` already records.
///
/// A digest already held from the same origin, or by a record with no `from:`, is not new:
/// re-recording one is the no-op [`super::record::append_artifacts`] skips. The same digest
/// held from another origin does not stop it being new here (#1589). A location whose bytes
/// change to equal another location's, such as a Wayback capture's, is still a new edition
/// of that location. A digest from an origin, or a resource at one, that nothing held names a
/// second source rather than a second edition. A record that reads the same as the latest of
/// its source is not a new version of it either (#2838).
pub(crate) fn supersedes(held: &[CatalogArtifact], new: &CatalogArtifact) -> bool {
    supersedes_beside(held, &[], new)
}

/// [`supersedes`], for a record that arrived with others in one commit.
fn supersedes_beside(
    held: &[CatalogArtifact],
    beside: &[CatalogArtifact],
    new: &CatalogArtifact,
) -> bool {
    let Some(h) = digest(new) else {
        return false;
    };
    !held
        .iter()
        .any(|a| digest(a) == Some(h) && (a.from.is_none() || a.from == new.from))
        && latest_of(held, new).is_some()
        && !reads_as_held(held, beside, new)
}

/// Whether `artifacts` hold one edition of one source: a first record, and later ones that each
/// say they read the same as the latest before them. An unpinned quotation of such an entry has
/// one text to mean (#3354).
///
/// Not the same as asking whether anything here supersedes. A second source supersedes nothing,
/// and is still a second text.
pub(crate) fn one_edition(artifacts: &[CatalogArtifact]) -> bool {
    let digested = artifacts.iter().enumerate();
    digested
        .filter(|(_, a)| digest(a).is_some())
        .skip(1)
        .all(|(i, a)| reads_as_held(&artifacts[..i], &[], a))
}

/// Whether an entry holds two digests from one origin, which is the precondition for any of
/// its history being a supersession.
fn has_versions(artifacts: &[CatalogArtifact]) -> bool {
    artifacts
        .iter()
        .enumerate()
        .any(|(i, a)| supersedes(&artifacts[..i], a))
}

/// One commit's view of an entry, oldest first.
#[derive(Debug, Clone)]
pub(crate) struct Revision {
    pub commit: String,
    pub day: i64,
    pub artifacts: Vec<CatalogArtifact>,
    pub locations: Vec<CatalogLocation>,
}

/// A pinned read whose `commit` moved between two revisions of an entry (RFC-0051 §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Move {
    /// The index in the history of the revision that moved it.
    pub at: usize,
    pub repo: Option<String>,
    pub path: String,
    pub from: String,
    pub to: String,
    /// The `symbol` the later revision names, which is the read the move made.
    pub symbol: Option<String>,
    /// The `symbol` the earlier revision named.
    pub from_symbol: Option<String>,
}

impl Move {
    /// The symbol to compare the move at: one only when both revisions name the same one.
    /// A read that narrowed to a symbol, widened to its file or turned to another item is
    /// compared by its file, as a pin without a symbol is.
    pub(crate) fn same_symbol(&self) -> Option<&str> {
        self.symbol
            .as_deref()
            .filter(|_| self.symbol == self.from_symbol)
    }
}

/// Every move of a pinned read's `commit`, oldest first.
///
/// A pin is one read of one file in one repository, so it is matched across revisions by
/// `repo` and path, and by `symbol` among several pins of one file. A later pin that is an
/// earlier pin unchanged moved nothing. Otherwise it takes the earlier pin naming the same
/// symbol, or the one earlier pin of its file when the file had and has exactly one. A pin
/// seen for the first time is a first read and moves nothing, and a pin whose shape lint
/// rejects is not a read at all.
pub(crate) fn pin_moves(history: &[Revision]) -> Vec<Move> {
    type Key = (Option<String>, String);
    type Pins = Vec<(Option<String>, String)>;
    let mut last: HashMap<Key, Pins> = HashMap::new();
    let mut moves = Vec::new();
    for (at, rev) in history.iter().enumerate() {
        let mut now: Vec<(Key, Pins)> = Vec::new();
        for loc in &rev.locations {
            let Ok((commit, path)) = crate::cmd::lint::pins::shape(loc) else {
                continue;
            };
            let key = (loc.repo.clone(), path);
            let pin = (loc.symbol.clone(), commit);
            match now.iter_mut().find(|(k, _)| *k == key) {
                Some((_, pins)) => pins.push(pin),
                None => now.push((key, vec![pin])),
            }
        }
        for (key, pins) in now {
            if let Some(before) = last.get(&key) {
                for pin @ (symbol, commit) in &pins {
                    if before.contains(pin) {
                        continue;
                    }
                    let from = before
                        .iter()
                        .find(|(s, _)| s == symbol)
                        .or_else(|| (before.len() == 1 && pins.len() == 1).then(|| &before[0]));
                    if let Some((from_symbol, from)) = from.filter(|(_, c)| c != commit) {
                        moves.push(Move {
                            at,
                            repo: key.0.clone(),
                            path: key.1.clone(),
                            from: from.clone(),
                            to: commit.clone(),
                            symbol: symbol.clone(),
                            from_symbol: from_symbol.clone(),
                        });
                    }
                }
            }
            last.insert(key, pins);
        }
    }
    moves
}

/// The latest move whose two commits hold different objects, which is the only move that is
/// a new edition: re-dating a read of unchanged code supersedes nothing. A move of a pin
/// naming the same `symbol` on both sides is compared as the catalog clock compares it, so a
/// move across edits elsewhere in the file supersedes nothing either.
///
/// `Err` when some later move could not be compared, because a clone that cannot see a
/// commit has not shown the code is unchanged.
fn latest_changed_move<'a>(
    root: &Path,
    moves: &'a [Move],
    config: &crate::deps::TonpaConfig,
) -> Result<Option<&'a Move>, ()> {
    use crate::cmd::lint::pins::{place, resolve, Lookup, Place, Query};
    type Object = Option<(String, Option<String>)>;
    let mut objects: HashMap<(Option<String>, String, String), Object> = HashMap::new();
    let mut by_repo: HashMap<Option<String>, Vec<&Move>> = HashMap::new();
    for m in moves {
        by_repo.entry(m.repo.clone()).or_default().push(m);
    }
    for (repo, ms) in by_repo {
        let Place::Dir(dir) = place(root, repo.as_deref(), config) else {
            continue;
        };
        let queries: Vec<Query> = ms
            .iter()
            .flat_map(|m| {
                [&m.from, &m.to].map(|c| Query {
                    commit: c.clone(),
                    path: m.path.clone(),
                    contents: m.same_symbol().is_some(),
                })
            })
            .collect();
        let Ok(answers) = resolve(&dir, &queries) else {
            continue;
        };
        for (q, a) in queries.iter().zip(answers) {
            let oid = match a.object {
                Lookup::Found { oid, .. } => Some((oid, a.text)),
                _ => None,
            };
            objects.insert((repo.clone(), q.commit.clone(), q.path.clone()), oid);
        }
    }
    let object = |m: &Move, c: &String| {
        objects
            .get(&(m.repo.clone(), c.clone(), m.path.clone()))
            .cloned()
            .flatten()
    };
    for m in moves.iter().rev() {
        match (object(m, &m.from), object(m, &m.to)) {
            (Some((a, _)), Some((b, _))) if a == b => continue,
            (Some((_, was)), Some((_, now))) => match m.same_symbol() {
                Some(symbol)
                    if !crate::cmd::lint::symbols::compare(
                        &m.path,
                        symbol,
                        was.as_deref(),
                        now.as_deref(),
                    )
                    .due() =>
                {
                    continue
                }
                _ => return Ok(Some(m)),
            },
            _ => return Err(()),
        }
    }
    Ok(None)
}

/// The latest commit that recorded a new version, and the digest it recorded.
///
/// Read against everything held **up to** that commit rather than against its parent alone,
/// so a digest that was removed and later written back is not a new version the second time.
/// When one commit records several new versions the last in list order is named, which is the
/// last one appended.
pub(crate) fn latest_supersession(history: &[Revision]) -> Option<(&Revision, String)> {
    let mut seen: Vec<CatalogArtifact> = Vec::new();
    let mut latest = None;
    for rev in history {
        let mut recorded = None;
        for a in &rev.artifacts {
            if supersedes_beside(&seen, &rev.artifacts, a) {
                recorded = digest(a).map(str::to_string);
            }
        }
        // Appended only after the commit is read in full, so two digests arriving together
        // from one origin are two records of one event and not a version of each other. Kept
        // per origin, as [`supersedes`] reads it: one digest from two origins is two records.
        for a in &rev.artifacts {
            if digest(a).is_some()
                && !seen
                    .iter()
                    .any(|s| digest(s) == digest(a) && s.from == a.from)
            {
                seen.push(a.clone());
            }
        }
        if let Some(d) = recorded {
            latest = Some((rev, d));
        }
    }
    latest
}

/// One commit that touched the catalog.
#[derive(Debug)]
struct CatalogCommit {
    sha: String,
    /// The committer date, in days since the epoch.
    day: i64,
    /// The author date as `YYYY-MM-DD`, empty where git cannot read one.
    authored: String,
}

/// One file changing in one commit of the catalog's history.
#[derive(Debug)]
struct CatalogChange {
    /// The index of the commit in [`CatalogLog::commits`], newest first.
    commit: usize,
    /// The path a rename came from, when this change is one.
    renamed_from: Option<String>,
    /// The blob the commit left at the path; `None` for a deletion.
    blob: Option<String>,
}

/// The catalog's history, read once for every entry (#2218).
///
/// One `git log --raw -M` over the catalog directory, where this used to be one
/// `git log --follow` per entry. That cost was two seconds of every `due` and `cycle` read on a
/// corpus with ninety versioned entries, and it ran in `yidam hook stop` at the end of every turn.
///
/// It also dates every entry ([`Self::dates`]), so one walk answers both the versions and the
/// ages (#2724). [`crate::cmd::lint::ttl::History`] is what a run keeps it in.
#[derive(Debug)]
pub(crate) struct CatalogLog {
    /// Each commit that touched the catalog, newest first.
    commits: Vec<CatalogCommit>,
    /// Each path's changes, newest first, keyed by the path the commit left the file at.
    by_path: HashMap<String, Vec<CatalogChange>>,
}

impl CatalogLog {
    /// The history reachable from `heads`, or why git could not read it.
    pub(crate) fn read(root: &Path, catalog: &str, heads: &[&str]) -> anyhow::Result<Self> {
        // `--relative`, so a path is named from `root` as the entries are (#2826).
        let listing = crate::git::Git::new(root)
            .args([
                "log",
                "--raw",
                "--no-abbrev",
                "-M",
                "--relative",
                "--date=short",
                // `%ad` last: it is empty for a commit whose author date git cannot read.
                "--format=%H %ct %ad",
            ])
            .revs(heads)
            .paths([catalog])
            .nul_fields()?;
        let mut log = Self {
            commits: Vec::new(),
            by_path: HashMap::new(),
        };
        for (commit, (head, changes)) in crate::git::raw_changes(listing).into_iter().enumerate() {
            let mut f = head.split(' ');
            let sha = f.next().unwrap_or_default().to_string();
            let ct: i64 = f.next().and_then(|t| t.parse().ok()).unwrap_or_default();
            log.commits.push(CatalogCommit {
                sha,
                day: ct.div_euclid(86_400),
                authored: f.next().unwrap_or_default().to_string(),
            });
            for c in changes {
                log.by_path.entry(c.path).or_default().push(CatalogChange {
                    commit,
                    // A copy leaves its source in place: the new path's history starts here.
                    renamed_from: c.was.filter(|_| c.status == b'R'),
                    blob: (c.status != b'D').then_some(c.dst),
                });
            }
        }
        Ok(log)
    }

    /// The author date of the last commit to touch each path, as `YYYY-MM-DD`.
    ///
    /// A commit with no readable date dates nothing, and a path in it keeps the date of the
    /// commit before (#2956).
    pub(crate) fn dates(&self) -> HashMap<String, String> {
        self.by_path
            .iter()
            .filter_map(|(path, changes)| {
                let date = changes
                    .iter()
                    .filter_map(|c| self.commits.get(c.commit))
                    .map(|c| c.authored.as_str())
                    .find(|d| !d.is_empty())?;
                Some((path.clone(), date.to_string()))
            })
            .collect()
    }

    /// The commits that touched the entry now at `rel`, oldest first, with the blob each left.
    ///
    /// Walks back from `rel` and, at a rename, carries on from the path it came from, which is
    /// what `--follow` did. A rename into the catalog from outside it reads as the entry's first
    /// commit, because the log reads only the catalog; an entry is never kept anywhere else.
    fn touches(&self, rel: &str) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut path = rel.to_string();
        // Only commits older than the rename that led here, so a path reused after a move
        // does not lend its later history to the entry that left it.
        let mut older_than = None;
        'follow: loop {
            let Some(changes) = self.by_path.get(&path) else {
                break;
            };
            for c in changes {
                if older_than.is_some_and(|o| c.commit <= o) {
                    continue;
                }
                if let Some(blob) = &c.blob {
                    out.push((c.commit, blob.clone()));
                }
                if let Some(from) = &c.renamed_from {
                    path.clone_from(from);
                    older_than = Some(c.commit);
                    continue 'follow;
                }
            }
            break;
        }
        out.reverse();
        out
    }
}

/// Every commit that touched each entry in `rels`, oldest first, with what it held then.
///
/// A rename of the entry does not start its history over ([`CatalogLog::touches`]). A commit
/// that deleted the file contributes nothing rather than an empty set, which would read a
/// later restore as every digest arriving at once. A merge contributes nothing either, as it
/// did under `--follow`: `log` prints no diff for one.
///
/// Every revision of every entry is read in one `cat-file` process. `None` for an entry with a
/// revision git could not return: without it, a version that arrived there reads as one that
/// arrived later, or as none (#3138).
fn histories(root: &Path, log: &CatalogLog, rels: &[String]) -> Vec<Option<Vec<Revision>>> {
    let touches: Vec<Vec<(usize, String)>> = rels.iter().map(|r| log.touches(r)).collect();
    let mut shas: Vec<String> = touches
        .iter()
        .flatten()
        .map(|(_, blob)| blob.clone())
        .collect();
    shas.sort();
    shas.dedup();
    // Asked again, and only then, for what git did return: one lost blob is its entry's to
    // answer for and not the catalog's.
    let (blobs, whole) = match crate::cmd::lint::history::blobs(root, &shas) {
        Ok(blobs) => (blobs, true),
        Err(_) => (crate::cmd::lint::history::read_blobs(root, &shas), false),
    };
    let mut parsed: HashMap<&str, (Vec<CatalogArtifact>, Vec<CatalogLocation>)> = HashMap::new();
    touches
        .iter()
        .map(|t| {
            if !whole && t.iter().any(|(_, blob)| !blobs.contains_key(blob)) {
                return None;
            }
            let revisions = t
                .iter()
                .filter_map(|(at, blob)| {
                    let commit = log.commits.get(*at)?;
                    let (artifacts, locations) = match parsed.get(blob.as_str()) {
                        Some(p) => p.clone(),
                        None => {
                            let fm = parse_frontmatter(blobs.get(blob)?);
                            let p = (
                                fm.artifacts.unwrap_or_default(),
                                fm.location.unwrap_or_default(),
                            );
                            parsed.insert(blob, p.clone());
                            p
                        }
                    };
                    Some(Revision {
                        commit: commit.sha.clone(),
                        day: commit.day,
                        artifacts,
                        locations,
                    })
                })
                .collect();
            Some(revisions)
        })
        .collect()
}

/// One commit changing one path.
struct Change {
    /// The commit's index in [`Touched`].
    commit: usize,
    /// Whether the path came to be here in this commit, by an addition or a rename.
    arrived: bool,
    /// The path a rename came from.
    was: Option<String>,
    /// Whether the change is a reading of the node, as the module's *What discharges it* says.
    read: bool,
}

/// What every commit reachable from HEAD did to the corpus, read once to answer
/// [`Touched::after`] for every entry (#2218). A commit is its index here, which is what the
/// walks below step over.
struct Touched {
    index: HashMap<String, usize>,
    /// Each commit's parents. `None` for a parent named by a commit and not itself in the log,
    /// which is where a shallow clone ends.
    parents: Vec<Option<Vec<usize>>>,
    /// The changes to each path, keyed by the path the commit left. A merge makes none, as `log`
    /// without `-m` prints no diff for one.
    by_path: HashMap<String, Vec<Change>>,
    /// [`Self::parents`] the other way round, built on the first walk that needs it.
    children: OnceCell<Vec<Vec<usize>>>,
    /// [`Self::readings`] of each node asked for, since several entries ask for the same one.
    readings: RefCell<HashMap<String, Rc<[usize]>>>,
    /// [`Self::at_or_after`] for each commit that brought a name here or took it away. One
    /// commit often moves many nodes.
    spans: RefCell<HashMap<usize, Rc<[bool]>>>,
}

impl Touched {
    /// `None` when git refuses.
    fn read(root: &Path) -> Option<Self> {
        let corpus = yidam_corpus_dir(root);
        let listing = crate::git::Git::new(root)
            .args([
                "log",
                "--format=%x00%H%x00%P%x00%s",
                "--name-status",
                "-M",
                "--relative",
                // Every commit, for the walks over parents, with the changes outside the corpus
                // left out. Comparing those was three quarters of this read on a history of
                // 11,879 commits.
                "--full-history",
                "--sparse",
                // `log.follow` applies to one path, and would drop the commits that left it alone.
                "--no-follow",
            ])
            .rev("HEAD")
            .paths([corpus.strip_prefix(root).unwrap_or(&corpus)])
            .nul_fields()
            .ok()?;
        let mut t = Self {
            index: HashMap::new(),
            parents: Vec::new(),
            by_path: HashMap::new(),
            children: OnceCell::new(),
            readings: RefCell::default(),
            spans: RefCell::default(),
        };
        // `--name-status -z` ends a status with a NUL as it ends a path, so what `named_changes`
        // calls paths is each status with the one path or two after it.
        for ([sha, parents, subject], fields) in crate::git::named_changes(listing) {
            let commit = t.intern(&sha);
            let parents = parents.split_whitespace().map(|p| t.intern(p)).collect();
            t.parents[commit] = Some(parents);
            let reading = is_reading(&subject);
            let mut fields = fields.into_iter();
            while let (Some(status), Some(first)) = (fields.next(), fields.next()) {
                let (path, was) = match status.as_bytes().first() {
                    // A deletion leaves nothing to have read.
                    Some(b'D') => continue,
                    Some(b'R') => match fields.next() {
                        Some(to) => (to, Some(first)),
                        None => break,
                    },
                    _ => (first, None),
                };
                let added = status == "A";
                t.by_path.entry(path).or_default().push(Change {
                    commit,
                    arrived: added || was.is_some(),
                    was,
                    read: added || reading,
                });
            }
        }
        Some(t)
    }

    fn intern(&mut self, sha: &str) -> usize {
        if let Some(&at) = self.index.get(sha) {
            return at;
        }
        let at = self.parents.len();
        self.index.insert(sha.to_string(), at);
        self.parents.push(None);
        at
    }

    /// The commits in `<since>..HEAD`, as a mask over the index.
    ///
    /// The range by reachability, as git reads it: a commit merged in after `since` counts
    /// whatever its date. Unlike `log -- <nodes>`, this does not simplify history, so a node
    /// read on a side branch whose change a merge then discarded counts as read.
    ///
    /// `None` when `since` is not in HEAD's history, which the caller reads as *everything owed
    /// is unknown* rather than as *nothing was read*. The second would report every citing
    /// node as owed on a clone that simply cannot see the range.
    fn after(&self, since: &str) -> Option<Vec<bool>> {
        let since = *self.index.get(since)?;
        self.parents[since].as_ref()?;
        let mut after = vec![true; self.parents.len()];
        let mut stack = vec![since];
        while let Some(c) = stack.pop() {
            if std::mem::replace(&mut after[c], false) {
                stack.extend(self.parents[c].iter().flatten());
            }
        }
        Some(after)
    }

    /// The commits that read the node now at `node`, under this name or one it had before.
    ///
    /// A name is held from the commit that brought a node to it until the one that took the node
    /// away, so each is followed with the commit that left it. Of several arrivals at one name the
    /// node's own is the last, or the last on each side of a merge. A change made beside the
    /// rename, on a branch that had not seen it, is a change to the old name and counts there.
    fn readings(&self, node: &str) -> Rc<[usize]> {
        if let Some(known) = self.readings.borrow().get(node) {
            return Rc::clone(known);
        }
        let mut out = Vec::new();
        let mut names: Vec<(&str, Option<usize>)> = vec![(node, None)];
        let mut at = 0;
        while let Some(&(name, left)) = names.get(at) {
            at += 1;
            let gone = left.map(|c| self.span(c));
            let held: Vec<&Change> = self
                .by_path
                .get(name)
                .into_iter()
                .flatten()
                .filter(|c| !gone.as_ref().is_some_and(|g| g[c.commit]))
                .collect();
            let arrivals: Vec<&Change> = held.iter().copied().filter(|c| c.arrived).collect();
            // Added once and never moved here, which is nearly every node: all of it is its own.
            if arrivals.len() <= 1 && arrivals.iter().all(|c| c.was.is_none()) {
                out.extend(held.iter().filter(|c| c.read).map(|c| c.commit));
                continue;
            }
            let own: Vec<(&Change, Rc<[bool]>)> = arrivals
                .iter()
                .map(|c| (*c, self.span(c.commit)))
                .filter(|(c, span)| {
                    let later = |o: &&Change| o.commit != c.commit && span[o.commit];
                    !arrivals.iter().any(later)
                })
                .collect();
            let held_by_it = |c: &&&Change| own.iter().any(|(_, span)| span[c.commit]);
            out.extend(
                held.iter()
                    .filter(held_by_it)
                    .filter(|c| c.read)
                    .map(|c| c.commit),
            );
            for (c, _) in own {
                let before = c.was.as_deref().map(|was| (was, Some(c.commit)));
                names.extend(before.filter(|b| !names.contains(b)));
            }
        }
        let out: Rc<[usize]> = out.into();
        self.readings
            .borrow_mut()
            .insert(node.to_string(), Rc::clone(&out));
        out
    }

    /// Whether some commit in `range` read `node`.
    fn read_in(&self, range: &[bool], node: &str) -> bool {
        self.readings(node).iter().any(|&c| range[c])
    }

    /// The commits at or after one in `range` that read `node`, or `None` when none did.
    fn since_reading(&self, range: &[bool], node: &str) -> Option<Vec<bool>> {
        let readings = self.readings(node);
        let within: Vec<usize> = readings.iter().copied().filter(|&c| range[c]).collect();
        (!within.is_empty()).then(|| self.at_or_after(within))
    }

    /// [`Self::at_or_after`] one commit, kept.
    fn span(&self, commit: usize) -> Rc<[bool]> {
        if let Some(known) = self.spans.borrow().get(&commit) {
            return Rc::clone(known);
        }
        let span: Rc<[bool]> = self.at_or_after(vec![commit]).into();
        self.spans.borrow_mut().insert(commit, Rc::clone(&span));
        span
    }

    /// The commits in `stack` and every one that descends from them, as a mask over the index.
    fn at_or_after(&self, mut stack: Vec<usize>) -> Vec<bool> {
        let children = self.children.get_or_init(|| {
            let mut out = vec![Vec::new(); self.parents.len()];
            for (child, parents) in self.parents.iter().enumerate() {
                for &p in parents.iter().flatten() {
                    out[p].push(child);
                }
            }
            out
        });
        let mut seen = vec![false; self.parents.len()];
        while let Some(c) = stack.pop() {
            if !std::mem::replace(&mut seen[c], true) {
                stack.extend(&children[c]);
            }
        }
        seen
    }
}

/// The nodes citing each catalog entry, keyed by the entry's normalized path.
pub(crate) fn citing_nodes(root: &Path) -> HashMap<PathBuf, Vec<String>> {
    Cites::read(&Corpus::open(root), &[]).by_entry
}

/// What the clocks ask of the corpus's links, from one read of it.
#[derive(Debug, Default)]
pub(crate) struct Cites {
    /// The nodes citing each catalog entry, keyed by the entry's normalized path.
    pub by_entry: HashMap<PathBuf, Vec<String>>,
    /// The nodes resting on each node by a named relationship, sorted. Empty where none is named.
    resting: HashMap<String, Vec<String>>,
    /// Of the relationships named, those no class declares and no link carries. A walk by one
    /// finds nothing, which is not the same as nothing resting there.
    pub unknown: Vec<String>,
}

impl Cites {
    /// Read `corpus`, which the caller opened. `rests_on` is `[due] rests_on`: the relationships
    /// whose author rests on their target. Compared as written, as `unlicensed-edge` compares
    /// them.
    pub(crate) fn read(corpus: &Corpus, rests_on: &[String]) -> Self {
        if !corpus.dir().exists() {
            return Self::default();
        }
        let mut out = Self {
            by_entry: super::audit::draws_on(corpus)
                .into_iter()
                .map(|(k, v)| (k, v.nodes))
                .collect(),
            ..Self::default()
        };
        if rests_on.is_empty() {
            return out;
        }
        let mut known: HashSet<&str> = corpus
            .classes()
            .iter()
            .flat_map(|c| c.edges.iter().map(|e| e.relationship.as_str()))
            .collect();
        let nodes = corpus.nodes();
        for (i, node) in nodes.iter().enumerate() {
            for (edge, to) in corpus.edges().instance_links(i) {
                let Some(rel) = edge.written_as(node).relationship.as_deref() else {
                    continue;
                };
                known.insert(rel);
                if to != i && rests_on.iter().any(|r| r == rel) {
                    out.resting
                        .entry(nodes[to].rel.clone())
                        .or_default()
                        .push(node.rel.clone());
                }
            }
        }
        for v in out.resting.values_mut() {
            v.sort();
            v.dedup();
        }
        out.unknown = rests_on
            .iter()
            .filter(|r| !known.contains(r.as_str()))
            .cloned()
            .collect();
        out
    }

    /// Every node resting on `from`, nearest first, each as the path from `from` to it. `stop`
    /// holds the nodes not to enter.
    fn resting_on<'a>(&'a self, from: &'a str, stop: &HashSet<&str>) -> Vec<Vec<&'a str>> {
        // Each reached node with the position of the one it was reached from.
        let mut order: Vec<(&str, usize)> = vec![(from, 0)];
        let mut seen: HashSet<&str> = HashSet::from([from]);
        let mut queue: VecDeque<usize> = VecDeque::from([0]);
        while let Some(at) = queue.pop_front() {
            for next in self.resting.get(order[at].0).into_iter().flatten() {
                if !stop.contains(next.as_str()) && seen.insert(next) {
                    queue.push_back(order.len());
                    order.push((next, at));
                }
            }
        }
        (1..order.len())
            .map(|i| {
                let mut path = vec![order[i].0];
                let mut at = i;
                while at != 0 {
                    at = order[at].1;
                    path.push(order[at].0);
                }
                path.reverse();
                path
            })
            .collect()
    }
}

/// The nodes resting on one of `citing` and not read since it was, each by its shortest
/// path. `range` is the commits after the version.
fn owed_dependents(
    cites: &Cites,
    touched: &Touched,
    range: &[bool],
    citing: &[String],
) -> Vec<Vec<String>> {
    let stop: HashSet<&str> = citing.iter().map(String::as_str).collect();
    let mut owed: HashMap<&str, Vec<&str>> = HashMap::new();
    for from in citing {
        let paths = cites.resting_on(from, &stop);
        if paths.is_empty() {
            continue;
        }
        let since = touched.since_reading(range, from);
        for path in paths {
            let node = path[path.len() - 1];
            if since.as_ref().is_some_and(|s| touched.read_in(s, node)) {
                continue;
            }
            match owed.get(node) {
                Some(held) if (held.len(), held) <= (path.len(), &path) => {}
                _ => {
                    owed.insert(node, path);
                }
            }
        }
    }
    let mut out: Vec<Vec<String>> = owed
        .into_values()
        .map(|p| p.into_iter().map(str::to_string).collect())
        .collect();
    out.sort_by(|a, b| (a.len(), a.last()).cmp(&(b.len(), b.last())));
    out
}

/// Read every entry in `root`'s catalog.
///
/// `config` is the caller's loaded `tonpa.toml`, not read here: a file that does not load is
/// the caller's error to carry, and read as declaring nothing it left every pin under `repo:`
/// unread (#2009).
///
/// `cites` is [`Cites::read`], handed over rather than walked for here. `yidam due` reads it
/// for its catalog clock too, and the walk is the whole corpus: this is the caller's one read,
/// asked for only when an entry holds a version to compare.
///
/// `history` is the run's one walk of the catalog's log, which its other readers date the
/// entries from.
pub(crate) fn read<'a>(
    root: &Path,
    config: &crate::deps::TonpaConfig,
    history: &crate::cmd::lint::ttl::History,
    cites: impl FnOnce() -> &'a Cites,
) -> Reading {
    let dir = yidam_catalog_dir(root);
    let entries: Vec<(PathBuf, Vec<CatalogArtifact>)> = walk_md_files(&dir)
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n != "README.md"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let fm = parse_frontmatter(&text);
            let held = fm.artifacts.unwrap_or_default();
            let pinned = fm
                .location
                .unwrap_or_default()
                .iter()
                .any(|l| l.is_pinned());
            (has_versions(&held) || pinned).then_some((p, held))
        })
        .collect();

    let mut out = Reading {
        versioned: entries.len(),
        ..Reading::default()
    };
    if entries.is_empty() {
        return out;
    }
    let cites = cites();
    out.unknown.clone_from(&cites.unknown);

    let rel = |p: &Path| crate::paths::slash(p.strip_prefix(root).unwrap_or(p));
    let rels: Vec<String> = entries.iter().map(|(p, _)| rel(p)).collect();
    let Some(log) = history.log(root, &dir) else {
        out.unread = entries.len();
        return out;
    };
    let histories = histories(root, log, &rels);
    // Read on the first entry that needs it, and at most once.
    let mut touched: Option<Option<Touched>> = None;

    for ((path, _), history) in entries.into_iter().zip(histories) {
        let Some(history) = history else {
            out.unread += 1;
            continue;
        };
        // Held in the working tree and in no commit: not yet a version anything was read
        // against, and a `refresh:` commit is what makes it one.
        let digested = latest_supersession(&history).map(|(rev, digest)| {
            let at = history
                .iter()
                .position(|r| std::ptr::eq(r, rev))
                .unwrap_or_default();
            (
                at,
                format!("sha256:{}", digest.get(..12).unwrap_or(&digest)),
            )
        });
        let moves = pin_moves(&history);
        let Ok(moved) = latest_changed_move(root, &moves, config) else {
            out.unread += 1;
            continue;
        };
        let moved = moved.map(|m| {
            let path = match &m.repo {
                Some(r) => format!("{r}:{}", m.path),
                None => m.path.clone(),
            };
            (
                m.at,
                format!("`{path}` at {}", m.to.get(..8).unwrap_or(&m.to)),
            )
        });
        // The later of the two events, so a node read after the last one owes nothing.
        let Some((at, version)) = digested.into_iter().chain(moved).max_by_key(|(at, _)| *at)
        else {
            continue;
        };
        let Some(rev) = history.get(at) else {
            continue;
        };
        // Uncited, and so nothing rests on a citation of it either.
        let Some(nodes) = cites.by_entry.get(&normalize(&path)) else {
            continue;
        };
        if nodes.is_empty() {
            continue;
        }
        let Some((touched, range)) = touched
            .get_or_insert_with(|| Touched::read(root))
            .as_ref()
            .and_then(|t| Some((t, t.after(&rev.commit)?)))
        else {
            out.unread += 1;
            continue;
        };
        let mut owed: Vec<String> = nodes
            .iter()
            .filter(|n| !touched.read_in(&range, n))
            .cloned()
            .collect();
        let dependents = owed_dependents(cites, touched, &range, nodes);
        if owed.is_empty() && dependents.is_empty() {
            continue;
        }
        owed.sort();
        out.superseded.push(Superseded {
            entry: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            version,
            commit: rev.commit.clone(),
            day: rev.day,
            nodes: owed,
            dependents,
        });
    }
    out.superseded.sort_by(|a, b| a.entry.cmp(&b.entry));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::ArtifactOrigin;

    fn rec(sha: &str, from: Option<usize>) -> CatalogArtifact {
        CatalogArtifact {
            sha256: Some(sha.to_string()),
            from: from.map(ArtifactOrigin::Location),
            ..Default::default()
        }
    }

    fn at(sha: &str, from: Option<usize>, resource: &str) -> CatalogArtifact {
        CatalogArtifact {
            resource: Some(resource.to_string()),
            ..rec(sha, from)
        }
    }

    fn rev(commit: &str, artifacts: Vec<CatalogArtifact>) -> Revision {
        Revision {
            commit: commit.to_string(),
            day: 0,
            artifacts,
            locations: Vec::new(),
        }
    }

    #[test]
    fn a_new_digest_from_a_held_origin_is_a_new_version() {
        assert!(supersedes(&[rec("aa", Some(0))], &rec("bb", Some(0))));
    }

    /// A page beside an endpoint: the first fetch of the second is a second source.
    #[test]
    fn a_first_digest_from_another_origin_is_not() {
        assert!(!supersedes(&[rec("aa", Some(0))], &rec("bb", Some(1))));
    }

    #[test]
    fn a_digest_already_held_is_not() {
        assert!(!supersedes(&[rec("aa", Some(0))], &rec("aa", Some(0))));
    }

    /// #1589: a capture equal to its source is recorded under its own location. When the
    /// source later changes to bytes another location already holds, that is still a new
    /// edition of the source.
    #[test]
    fn a_digest_held_only_from_another_origin_is_new_here() {
        let held = [rec("aa", Some(0)), rec("bb", Some(2))];
        assert!(supersedes(&held, &rec("bb", Some(0))));
        assert!(!supersedes(&held, &rec("bb", Some(2))));
        assert!(!supersedes(
            &[rec("bb", None), rec("aa", Some(0))],
            &rec("bb", Some(0))
        ));
    }

    /// The edition is named once, by the commit it arrived in, however often it is re-read.
    #[test]
    fn a_digest_from_another_origin_is_named_by_the_commit_it_arrived_in() {
        let history = [
            rev("c1", vec![rec("aa", Some(0)), rec("bb", Some(2))]),
            rev(
                "c2",
                vec![rec("aa", Some(0)), rec("bb", Some(2)), rec("bb", Some(0))],
            ),
            rev(
                "c3",
                vec![rec("aa", Some(0)), rec("bb", Some(2)), rec("bb", Some(0))],
            ),
        ];
        assert_eq!(latest_supersession(&history).unwrap().0.commit, "c2");
    }

    /// `rec` from location 0, saying it reads the same as `named`.
    fn same(sha: &str, named: &str) -> CatalogArtifact {
        CatalogArtifact {
            same_text_as: Some(named.to_string()),
            ..rec(sha, Some(0))
        }
    }

    /// #2838: the verdict on the record is all this reads, and only one naming the latest
    /// record of the same source counts.
    #[test]
    fn a_record_that_reads_as_the_latest_supersedes_nothing() {
        let (a, b) = (rec("a", Some(0)), rec("b", Some(0)));
        assert!(!supersedes(std::slice::from_ref(&a), &same("n", "a")));
        assert!(supersedes(std::slice::from_ref(&a), &same("n", "gone")));
        // The page returned to an older text, which is news to whoever read `b`.
        assert!(supersedes(&[a.clone(), b.clone()], &same("n", "a")));
        assert!(!supersedes(&[a.clone(), b], &same("n", "b")));
        // Another location's record is no evidence about this one.
        assert!(supersedes(&[a.clone(), rec("c", Some(1))], &same("n", "c")));
        assert!(!has_versions(&[a, same("n", "a"), same("m", "n")]));
    }

    /// One commit may bring several records, as a squash does. Each follows the ones beside it
    /// back to what was held, and two naming each other reach nothing.
    #[test]
    fn records_arriving_together_are_followed_back_to_what_was_held() {
        let a = rec("a", Some(0));
        let chain = vec![a.clone(), same("n", "a"), same("m", "n")];
        let first = rev("c1", vec![a.clone()]);
        assert!(latest_supersession(&[first.clone(), rev("c2", chain.clone())]).is_none());
        let mut changed = chain;
        changed.push(rec("z", Some(0)));
        let history = [first.clone(), rev("c2", changed)];
        let (_, version) = latest_supersession(&history).unwrap();
        assert_eq!(version, "z");
        let circle = [first, rev("c2", vec![a, same("n", "m"), same("m", "n")])];
        assert!(latest_supersession(&circle).is_some());
    }

    #[test]
    fn nothing_held_supersedes_nothing() {
        assert!(!supersedes(&[], &rec("aa", Some(0))));
    }

    /// Hand-written records carry no `from:`, and reading them as unrelated would hide every
    /// edition they record.
    #[test]
    fn two_records_naming_no_origin_are_one_source() {
        assert!(supersedes(&[rec("aa", None)], &rec("bb", None)));
        assert!(!supersedes(&[rec("aa", None)], &rec("bb", Some(0))));
    }

    /// #1432: an API base URL asked a second endpoint, and a download page's next state file.
    /// Each is a second source behind one location, and nothing anyone read has changed.
    #[test]
    fn a_new_resource_at_a_held_origin_is_not() {
        let held = [at("aa", Some(0), "schedule_b?committee_id=C1")];
        assert!(!supersedes(
            &held,
            &at("bb", Some(0), "committee/C1/totals")
        ));
        let held = [
            at("oh", Some(0), "eo_oh.csv"),
            at("va", Some(0), "eo_va.csv"),
        ];
        assert!(!supersedes(&held, &at("de", Some(0), "eo_de.csv")));
    }

    #[test]
    fn a_new_digest_of_a_held_resource_is_a_new_version() {
        let held = [
            at("oh", Some(0), "eo_oh.csv"),
            at("va", Some(0), "eo_va.csv"),
        ];
        assert!(supersedes(&held, &at("oh2", Some(0), "eo_oh.csv")));
        // Trimmed, so a stray space is not a second source.
        assert!(supersedes(&held, &at("oh2", Some(0), " eo_oh.csv ")));
    }

    /// The resource narrows the origin and does not replace it: one file name at two
    /// locations is two sources.
    #[test]
    fn one_resource_at_two_origins_is_two_sources() {
        assert!(!supersedes(
            &[at("aa", Some(0), "x.csv")],
            &at("bb", Some(1), "x.csv")
        ));
    }

    /// An unkeyed record is the location's own bytes, or a resource nobody named; neither says
    /// anything about a keyed one, in either direction. An empty key is no key.
    #[test]
    fn a_keyed_and_an_unkeyed_record_are_two_sources() {
        assert!(!supersedes(
            &[rec("aa", Some(0))],
            &at("bb", Some(0), "x.csv")
        ));
        assert!(!supersedes(
            &[at("aa", Some(0), "x.csv")],
            &rec("bb", Some(0))
        ));
        assert!(supersedes(&[rec("aa", Some(0))], &at("bb", Some(0), "  ")));
    }

    /// The history #1432 reported: Ohio, Virginia and DC, then Delaware, Florida and
    /// Massachusetts in a later commit. Nothing is a new version until Ohio is re-fetched.
    #[test]
    fn files_added_beside_earlier_ones_supersede_nothing() {
        let first = vec![
            at("oh", Some(0), "eo_oh.csv"),
            at("va", Some(0), "eo_va.csv"),
            at("dc", Some(0), "eo_dc.csv"),
        ];
        let mut second = first.clone();
        second.extend([
            at("de", Some(0), "eo_de.csv"),
            at("fl", Some(0), "eo_fl.csv"),
            at("ma", Some(0), "eo_ma.csv"),
        ]);
        let mut third = second.clone();
        third.push(at("oh2", Some(0), "eo_oh.csv"));
        let history = [rev("c1", first), rev("c2", second.clone())];
        assert!(latest_supersession(&history).is_none());
        assert!(!has_versions(&second));
        let history = [rev("c1", second), rev("c2", third.clone())];
        let (r, d) = latest_supersession(&history).unwrap();
        assert_eq!((r.commit.as_str(), d.as_str()), ("c2", "oh2"));
        assert!(has_versions(&third));
    }

    /// A reading sits under its record, so a record gaining one gains no digest.
    #[test]
    fn a_text_reading_is_not_a_version() {
        let mut read = rec("aa", Some(0));
        read.text = Some(crate::parse::TextReading {
            sha256: Some("tt".into()),
            extractor: Some("x".into()),
        });
        let history = [rev("c1", vec![rec("aa", Some(0))]), rev("c2", vec![read])];
        assert!(latest_supersession(&history).is_none());
    }

    /// A first fetch of an entry with two locations records two digests in one commit, and
    /// neither is a version of the other.
    #[test]
    fn two_digests_arriving_together_are_one_event() {
        let history = [rev("c1", vec![rec("aa", None), rec("bb", None)])];
        assert!(latest_supersession(&history).is_none());
    }

    #[test]
    fn the_latest_superseding_commit_is_named() {
        let history = [
            rev("c1", vec![rec("aa", Some(0))]),
            rev("c2", vec![rec("aa", Some(0)), rec("bb", Some(0))]),
            rev("c3", vec![rec("aa", Some(0)), rec("bb", Some(0))]),
            rev(
                "c4",
                vec![rec("aa", Some(0)), rec("bb", Some(0)), rec("cc", Some(0))],
            ),
        ];
        let (r, d) = latest_supersession(&history).unwrap();
        assert_eq!((r.commit.as_str(), d.as_str()), ("c4", "cc"));
    }

    /// Removing a digest and writing it back is not a new version the second time.
    #[test]
    fn a_digest_written_back_is_not_new_again() {
        let history = [
            rev("c1", vec![rec("aa", Some(0))]),
            rev("c2", vec![rec("aa", Some(0)), rec("bb", Some(0))]),
            rev("c3", vec![rec("aa", Some(0))]),
            rev("c4", vec![rec("aa", Some(0)), rec("bb", Some(0))]),
        ];
        assert_eq!(latest_supersession(&history).unwrap().0.commit, "c2");
    }

    fn pin(commit: &str, symbol: Option<&str>) -> CatalogLocation {
        CatalogLocation {
            kind: Some("file".into()),
            value: Some("src/lib.rs".into()),
            commit: Some(commit.into()),
            symbol: symbol.map(str::to_string),
            ..Default::default()
        }
    }

    fn pinned(locations: Vec<CatalogLocation>) -> Revision {
        Revision {
            locations,
            ..rev("c", Vec::new())
        }
    }

    const A: &str = "aaaaaaa";
    const B: &str = "bbbbbbb";
    const C: &str = "ccccccc";

    #[test]
    fn two_symbol_pins_of_one_file_are_two_reads() {
        let both = || pinned(vec![pin(A, Some("load")), pin(B, Some("save"))]);
        assert_eq!(pin_moves(&[both(), both()]), Vec::new());

        let moved = pinned(vec![pin(A, Some("load")), pin(C, Some("save"))]);
        let moves = pin_moves(&[both(), moved]);
        assert_eq!(moves.len(), 1, "{moves:?}");
        assert_eq!((moves[0].from.as_str(), moves[0].to.as_str()), (B, C));
        assert_eq!(moves[0].same_symbol(), Some("save"));
    }

    #[test]
    fn a_move_that_changes_the_symbol_is_compared_by_its_file() {
        for (was, now) in [
            (None, Some("load")),
            (Some("load"), None),
            (Some("load"), Some("save")),
        ] {
            let moves = pin_moves(&[pinned(vec![pin(A, was)]), pinned(vec![pin(B, now)])]);
            assert_eq!(moves.len(), 1, "{was:?} -> {now:?}: {moves:?}");
            assert_eq!(moves[0].same_symbol(), None, "{was:?} -> {now:?}");
        }
        let moves = pin_moves(&[
            pinned(vec![pin(A, Some("load"))]),
            pinned(vec![pin(B, Some("load"))]),
        ]);
        assert_eq!(moves[0].same_symbol(), Some("load"));
    }
}
