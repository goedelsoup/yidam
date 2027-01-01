//! Article V's node and edge clauses, decided against the tips a resolution said it read.
//!
//! Reachable history selects the records. Each original record supplies the evidence for
//! its settlement, including a legacy split across two commits. Later edits
//! cannot supply new witnesses or retroactively license a question.
//!
//! > A resolution may not introduce nodes, edges, or claims that were not held by at least
//! > one elector.
//!
//! Three objects, and only two of them can be checked. The commentary beside the article
//! says why: *a node and an edge carry an identity of their own — a node id, and a subject,
//! verb and object — so "held by at least one elector" is set membership across the
//! participating tips, and a check may settle it. A claim carries no such identity.* So this
//! module builds the node and edge halves and deliberately not the claim half; the claim
//! clause stays with the synthesizer under Article II, which is where the constitution
//! leaves it.
//!
//! # What the measurement said
//!
//! Against the one derived repository that has run a sangha — 29 resolutions, 70 recorded
//! tips, read-only:
//!
//! - **70 of 70** `ma/<elector>@<hash>` references resolve as commits.
//!   Article III's separate warning checks reachability from the named
//!   elector's available refs. Neither test establishes authorship.
//! - **4** instance files were added by a resolution across the whole history, and **4 of 4**
//!   were held at no tip. That is 4 findings across 3 records: one commit wrote two of the
//!   records, and both of them name the same seated node.
//! - **13** edges were introduced, and **13 of 13** are incident to one of those 4 nodes.
//!   Not one edge was introduced between two nodes that already existed.
//! - **0 renames**, and **0** of the introduced nodes are named under `What remains open`.
//!
//! Count unheld edges with a node violation at either end so the reader sees one
//! finding for the node and its incident edges. A node held at a tip or licensed
//! as an open question has no such finding. Its edges still need their own witnesses.
//!
//! # What the clone can answer, which is not always the question
//!
//! A `ma/*` tip is not necessarily an ancestor of the baseline: transport copies a file, and
//! `adopt` merges the rigpa into the elector's branch rather than the other way round. **15
//! of those 70 tips are not ancestors of HEAD** and resolve only because the `ma/*` branches
//! are in the clone. So the same repository answers differently depending on how it was
//! fetched, and the four shapes were measured rather than reasoned about:
//!
//! | clone | scope-unheld | unverifiable |
//! |---|---:|---:|
//! | full, all refs | **4** | 0 |
//! | `--single-branch`, full history | **4** | 6 |
//! | `--depth 1` | 0 | 29 |
//! | `--depth 5 --no-single-branch` | 0 | 29 |
//!
//! The second row is the one that decides whether this is worth having: an ordinary
//! single-branch CI checkout still finds every one of the four violations, and says out loud
//! which six resolutions it could not judge. The gate is not decorative where it runs.
//!
//! Two rules follow. **A resolution is judged on the whole set of its tips or not at all** —
//! reporting the node clause against the tips that happened to resolve would manufacture an
//! error at the one severity that gates, on evidence known to be partial. And **a resolution
//! that was not judged is reported**, by [`unverifiable`] at [`Severity::Warn`], because a
//! gate that quietly checks nothing is indistinguishable from one that found nothing wrong.
//!
//! The last two rows are also a trap that had to be disarmed. A shallow clone's boundary
//! commit has no parents, so git reports every path in it as *added* — a boundary carrying a
//! resolvable tip would have read as one resolution seating the entire corpus, and the
//! `--depth 5` row is exactly that case: all 104 refs present, every tip resolvable. Records
//! attributed to a boundary commit are dropped and reported as unverifiable instead.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;

use super::history::{blobs, files_at, is_instance};
use super::model::{Check, CheckSpec, Severity, Violation};
use super::unread::said;
use crate::cmd::sangha::{parse_tip, Resolution};
use crate::corpus::resolve_target;

pub(super) const RESOLUTIONS: &str = ".yidam/sangha/resolutions";
pub(super) const POSITIONS: &str = ".yidam/sangha/positions";

/// One node or edge a resolution's commit put into the corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Introduced {
    /// `<class>/<name>` — the node itself, or the subject of the edge.
    pub node: String,
    /// `(relationship, target node id)` for an edge; `None` when this is the node.
    pub edge: Option<(String, String)>,
    /// Whether at least one participating tip held it.
    pub held: bool,
}

/// What one resolution introduced, and what could be read in order to judge it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ScopeAudit {
    /// Repo-relative path of the resolution record.
    pub file: String,
    /// How many tips the record names.
    pub tips: usize,
    /// Original readable citations and their full commit IDs, for Article III.
    resolved_tips: BTreeMap<String, String>,
    /// Malformed tips and tips naming no commit in this clone, verbatim.
    pub unreadable_tips: Vec<String>,
    /// The record is committed and no commit in this clone can be said to have added it.
    ///
    /// A shallow checkout is the case, and it is not exotic: `actions/checkout` fetches one
    /// commit unless a workflow says otherwise. Git *will* name the boundary commit as the
    /// one that added the record — a commit with no parents reads as adding everything in it
    /// — and that attribution is worse than none, so [`audit`] discards it and this is what
    /// is left. Reporting a clean gate instead is the decorative outcome the whole check
    /// exists to avoid.
    pub history_truncated: bool,
    /// A corpus-changing resolve commit without a unique record.
    pub unpaired: Option<String>,
    pub pending_edges: bool,
    /// Why git could not be asked about this record, where it could not (#2703).
    ///
    /// A failed call used to read as an empty answer, and an empty answer is what a draft
    /// nobody has committed gives: the record was passed over and both checks were clean.
    pub unread: Option<String>,
    pub introduced: Vec<Introduced>,
    /// The record's `## What remains open` section, verbatim.
    pub remains_open: String,
}

impl ScopeAudit {
    /// Why the scope clauses were not decided for this resolution, if they were not.
    ///
    /// Partial evidence cannot support a gating error. A record naming no tips is
    /// included deliberately — everything such a resolution introduces is trivially held by
    /// nobody, and reporting that as a scope violation would blame the synthesis for a
    /// malformed record.
    fn unverifiable(&self) -> Option<String> {
        if let Some(why) = &self.unread {
            return Some(format!(
                "git could not be asked what this resolution changed, so nothing here was \
                 checked — {why}"
            ));
        }
        if let Some(sha) = &self.unpaired {
            return Some(format!(
                "`resolve:` commit {sha} changed the corpus without a uniquely associated resolution record"
            ));
        }
        if self.history_truncated {
            return Some(
                "the commit that added this record is not in this clone — a shallow checkout \
                 cannot see what a resolution changed"
                    .to_string(),
            );
        }
        if self.tips == 0 {
            return Some(
                "the record names no `tips:`, so there is nothing to check it against".to_string(),
            );
        }
        if !self.unreadable_tips.is_empty() {
            let (malformed, missing): (Vec<_>, Vec<_>) = self
                .unreadable_tips
                .iter()
                .map(String::as_str)
                .partition(|tip| parse_tip(tip).is_none());
            let mut reasons = Vec::new();
            if !malformed.is_empty() {
                reasons.push(format!(
                    "malformed tip(s), expected `ma/<elector>@<hash>` — {}",
                    malformed.join(", ")
                ));
            }
            if !missing.is_empty() {
                reasons.push(format!(
                    "{} of {} tip(s) name no commit here — {}",
                    missing.len(),
                    self.tips,
                    missing.join(", ")
                ));
            }
            return Some(reasons.join("; "));
        }
        None
    }
}

// ── the checks ────────────────────────────────────────────────────────────────

/// Whether the record's own `What remains open` names this node.
///
/// The one exception the constitution licenses is an open-question node standing for a
/// tension that could not be resolved, and it is held by no elector by construction. The only
/// thing that can license it is the document that declares the tension unresolved, which is
/// why this reads the record and not the node.
///
/// # There *is* a marker now, and it deliberately does not license anything
///
/// This docstring used to say that nothing in the corpus model marks such a node — no class,
/// no field — and offer that as the reason the exception is tied to the record. RFC-0037
/// (#569) made the first half false: `GRAPH.md` declares the marker, a `label` beginning with
/// `?`, and `PROTOCOL.md` step 5 tells a resolution to write it.
///
/// The conclusion survives the premise, which is the useful part. A marker says *this node is
/// an open question*; it cannot say *and this record is why that was allowed*, because it is
/// written by the same commit it would be licensing. Reading it here would let a resolution
/// except itself by titling a node well. So [`crate::claims::is_question_node`] is not
/// consulted.
///
/// # The exception has never fired
///
/// In the one repository that has run this protocol, **30 resolution records carry a
/// `What remains open` section and none of them names a corpus node in it.** Two name a
/// `.yml` at all, and neither is an instance: one is a CI workflow, the other a
/// `.yidam/decisions/` node. That agrees with the module docs above from the other side — 0 of
/// the 4 introduced nodes are named there — and it is why the marker could not be built *for*
/// this check. A gate whose licensing clause has no subject has nothing to be tuned against.
fn excepted(remains_open: &str, node: &str) -> bool {
    names_node(remains_open, node)
}

/// Match a complete node id or corpus path. A stem can be ordinary prose or
/// name nodes in different classes. Keep dots and slashes inside tokens
/// so a longer filename or a path outside the corpus cannot count as a reference.
fn names_node(text: &str, node: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "`*[](){}<>,:;!?\"'“”‘’—|".contains(c))
        .any(|token| {
            let path = token.trim_end_matches('.');
            let path = path.strip_prefix("./").unwrap_or(path);
            // Positions and resolutions are both two levels below .yidam/.
            let id = path
                .strip_prefix("../../corpus/")
                .or_else(|| path.strip_prefix(".yidam/corpus/"))
                .unwrap_or(path);
            id == node || id.strip_suffix(".yml") == Some(node)
        })
}

pub const RESOLUTION_SCOPE_UNHELD: CheckSpec = CheckSpec {
    id: "resolution-scope-unheld",
    title: "Resolution seats a node or edge no elector held",
    severity: Severity::Error,
    rationale: "Article V confines a resolution to what the electors brought to it: it may not \
         introduce nodes, edges or claims that were not held by at least one of them. A node \
         and an edge carry an identity — a node id, and a subject, verb and object — so this \
         is set membership across the tips the record itself names, and there is no state of \
         the world in which the answer is arguable. That is why it gates where the claim \
         clause cannot: a claim has no identity to compare, and the constitution leaves that \
         judgement with the synthesizer rather than delegating it to a checker. The rule this \
         most often catches is the one the commentary states: a class is not its instances, \
         so a resolution that seats the first instances of a class alongside the class it \
         adopts is introducing nodes no elector held.",
};

pub(crate) fn unheld(audits: &[ScopeAudit]) -> Check {
    let mut violations = Vec::new();
    for a in audits {
        // Judged on the whole set of tips or not at all — see the module docs.
        if a.unverifiable().is_some() {
            continue;
        }
        // An edge may precede either endpoint in the diff. Decide which nodes
        // will actually be reported before grouping their incident edges.
        let reported_nodes: HashSet<&str> = a
            .introduced
            .iter()
            .filter(|i| i.edge.is_none() && !i.held && !excepted(&a.remains_open, &i.node))
            .map(|i| i.node.as_str())
            .collect();
        for i in a.introduced.iter().filter(|i| !i.held) {
            match &i.edge {
                None => {
                    if !reported_nodes.contains(i.node.as_str()) {
                        continue;
                    }
                    let incident = a
                        .introduced
                        .iter()
                        .filter(|e| !e.held)
                        .filter_map(|e| e.edge.as_ref().map(|(_, t)| (&e.node, t)))
                        .filter(|(s, t)| *s == &i.node || t.as_str() == i.node)
                        .count();
                    let edges = match incident {
                        0 => String::new(),
                        n => format!(", and {n} edge(s) incident to it"),
                    };
                    violations.push(Violation::new(
                        a.file.clone(),
                        format!(
                            "seats `{}`{edges} — no tip this record names holds that node, \
                             and no participating position names it",
                            i.node
                        ),
                    ));
                }
                Some((relationship, target)) => {
                    if reported_nodes.contains(i.node.as_str())
                        || reported_nodes.contains(target.as_str())
                    {
                        continue;
                    }
                    violations.push(Violation::new(
                        a.file.clone(),
                        format!(
                            "asserts `{} -[{relationship}]-> {target}` — no tip this record names holds that edge",
                            i.node
                        ),
                    ));
                }
            }
        }
    }
    Check::new(&RESOLUTION_SCOPE_UNHELD, violations)
}

pub const RESOLUTION_TIP_UNREACHABLE: CheckSpec = CheckSpec {
    id: "resolution-tip-unreachable",
    title: "Recorded tip is outside the elector branch history",
    severity: Severity::Warn,
    rationale: "Article III asks the resolution to name the tips it read. \
        A readable commit can belong to an unrelated branch. \
        When no available ref for the named elector contains it, check the recorded hash and fetch the branch history. \
        A stale ref or rewritten branch can also explain the mismatch. \
        Scope still uses the recorded commit.",
};

/// Use full ref names. A tag or a local branch named other/ma/one cannot
/// speak for ma/one. A local branch and its tracking refs may differ, so
/// accept a containing history from any of them.
fn elector_refs(root: &Path) -> Result<HashMap<String, BTreeSet<String>>> {
    let listing = git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/heads/ma",
            "refs/remotes",
        ],
    )?;
    let remotes: Vec<_> = git(root, &["remote"])?
        .lines()
        .map(str::to_string)
        .collect();
    let mut refs = HashMap::<String, BTreeSet<String>>::new();
    for line in listing.lines() {
        let Some((name, oid)) = line.split_once(' ') else {
            continue;
        };
        let branch = name
            .strip_prefix("refs/heads/")
            .or_else(|| crate::git::tracked_branch(name.strip_prefix("refs/remotes/")?, &remotes));
        if let Some(branch) = branch.filter(|b| b.starts_with("ma/")) {
            refs.entry(branch.to_string())
                .or_default()
                .insert(oid.to_string());
        }
    }
    Ok(refs)
}

/// Walk the union of one elector's local and tracking histories. Only
/// object IDs read from Git go on stdin. A partial answer cannot establish
/// that a commit is missing, so discard the entire walk on failure.
fn elector_history(root: &Path, heads: &BTreeSet<String>) -> Option<String> {
    let input: String = heads.iter().map(|oid| format!("{oid}\n")).collect();
    let out = crate::git::Git::new(root)
        .args(["rev-list", "--stdin"])
        .stdin(input)
        .output()
        .ok()?;
    if !out.status.success() || !out.stderr.is_empty() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

/// Retain only the cited IDs missing from each branch. There is at most
/// one history in memory at a time, regardless of how many tips it covers.
fn unreachable_commits<'a>(
    audits: &'a [ScopeAudit],
    refs: &HashMap<String, BTreeSet<String>>,
    mut history: impl FnMut(&BTreeSet<String>) -> Option<String>,
) -> HashMap<&'a str, HashSet<&'a str>> {
    let mut pending = HashMap::<&str, HashSet<&str>>::new();
    for (tip, oid) in audits.iter().flat_map(|audit| &audit.resolved_tips) {
        let Some((branch, _)) = parse_tip(tip) else {
            continue;
        };
        if refs.get(branch).is_some_and(|heads| !heads.contains(oid)) {
            pending.entry(branch).or_default().insert(oid);
        }
    }
    pending.retain(|branch, tips| {
        let Some(commits) = history(&refs[*branch]) else {
            return false;
        };
        for oid in commits.lines() {
            tips.remove(oid);
            if tips.is_empty() {
                return false;
            }
        }
        true
    });
    pending
}

/// Reachability is advisory. Never feed the result back into scope evidence.
pub(crate) fn tip_unreachable(root: &Path, audits: &[ScopeAudit]) -> Check {
    let quiet = || Check::new(&RESOLUTION_TIP_UNREACHABLE, Vec::new());
    if audits.iter().all(|a| a.resolved_tips.is_empty())
        || git(root, &["rev-parse", "--is-shallow-repository"])
            .as_deref()
            .ok()
            != Some("false")
    {
        return quiet();
    }
    let Ok(refs) = elector_refs(root) else {
        return quiet();
    };
    let missing = unreachable_commits(audits, &refs, |heads| elector_history(root, heads));
    let mut violations = Vec::new();
    for audit in audits {
        for (tip, oid) in &audit.resolved_tips {
            let Some((branch, _)) = parse_tip(tip) else {
                continue;
            };
            if missing
                .get(branch)
                .is_some_and(|tips| tips.contains(oid.as_str()))
            {
                violations.push(Violation::new(
                    audit.file.clone(),
                    format!(
                        "recorded `{tip}` is outside every available history for `{branch}` — \
                             fetch the elector branch and check the original citation"
                    ),
                ));
            }
        }
    }
    Check::new(&RESOLUTION_TIP_UNREACHABLE, violations)
}

pub const RESOLUTION_SCOPE_UNVERIFIABLE: CheckSpec = CheckSpec {
    id: "resolution-scope-unverifiable",
    title: "Resolution's scope fidelity could not be decided here",
    severity: Severity::Warn,
    rationale:
        "Whether Article V's node and edge clauses can be decided depends on what the clone \
         holds. A `ma/*` tip need not be an ancestor of the baseline — transport copies a \
         file and `adopt` merges the rigpa into the elector's branch, not the reverse — so 15 \
         of the 70 tips measured are reachable only through the `ma/*` branches themselves, \
         which a single-branch checkout does not fetch; and a depth-1 checkout cannot see \
         what a resolution's own commit changed. That makes this a Warn: the record may be \
         sound and the clone merely thin. What it must not do is pass silently. A gate that \
         judges nothing while reporting nothing is indistinguishable from a gate that found \
         nothing wrong, and this check is the difference.",
};

pub(crate) fn unverifiable(audits: &[ScopeAudit]) -> Check {
    let violations = audits
        .iter()
        .filter_map(|a| {
            if a.pending_edges && a.unverifiable().is_none() {
                return Some(Violation::new(
                    a.file.clone(),
                    "invalid YAML prevents checking whether a merge kept resolution edges"
                        .to_string(),
                ));
            }
            let why = a.unverifiable()?;
            Some(Violation::new(
                a.file.clone(),
                format!("{why} — this resolution's scope was not checked"),
            ))
        })
        .collect();
    Check::new(&RESOLUTION_SCOPE_UNVERIFIABLE, violations)
}

// ── reading the repository ────────────────────────────────────────────────────

/// `.yidam/corpus/person/mick.yml` → `person/mick`, by [`crate::corpus::NodeId::written`].
///
/// Tolerant rather than strict because a link target is resolved before it is known to name a
/// node: a target that lands outside the corpus keeps its path, and so cannot be mistaken for
/// a node's id. The rule this replaced stripped `.yidam/corpus` without its `/` and then any
/// leading `/`, so `.yidam/corpusx/a.yml` and `/x/a.yml` both read as node ids (#1637).
fn node_id(path: &str) -> String {
    crate::corpus::NodeId::written(path).into_string()
}

/// The edges a node declares, as `(relationship, resolved target path)`.
/// Keep the exact path until reporting so Git can check the object at the same tip.
///
/// Targets resolve against the declaring file's directory, exactly as the replay and the
/// orphan checks resolve them, so an edge written `../class/x.yml` and one written
/// `class/x.yml` are one edge here too.
fn links_of(path: &str, text: &str) -> BTreeSet<(String, String)> {
    parsed_links(path, text).unwrap_or_default()
}

fn parsed_links(path: &str, text: &str) -> Option<BTreeSet<(String, String)>> {
    let inst: crate::parse::CorpusInstance = yidam_core::yaml::from_str(text).ok()?;
    Some(
        inst.links
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                let target = l.target.as_ref()?;
                let resolved = crate::paths::slash(&resolve_target(Path::new(path), target));
                Some((
                    l.relationship.clone().unwrap_or_else(|| "link".to_string()),
                    resolved,
                ))
            })
            .collect(),
    )
}

/// The `## What remains open` section of a resolution record, verbatim.
fn remains_open(text: &str) -> String {
    let mut lines = text.split_inclusive('\n');
    if !lines.any(|line| line.trim_end() == "## What remains open") {
        return String::new();
    }
    lines
        .take_while(|line| !matches!(line.split_whitespace().next(), Some("#" | "##")))
        .collect()
}

/// Stdout, or why git did not answer (#2703).
///
/// This returned `""` for any failure at all, which collapsed "git could not answer" into "git
/// found nothing". Each caller now gets the failure and [`audit`] decides what it means.
fn git(root: &Path, args: &[&str]) -> Result<String> {
    crate::git::Git::new(root)
        .args(args)
        .run()
        .map_err(|why| said(args.first().copied().unwrap_or_default(), &why))
}

/// Feed `input` to `git <args>` and read stdout, or why git did not answer.
///
/// Nothing is trimmed: each line answers one line of `input`, in order.
///
/// The writer thread this used to own is now the runner's, and for the reason it was written
/// here: a batch large enough to fill the pipe buffer deadlocks against a child that is
/// blocked writing its own answer.
fn git_stdin(root: &Path, args: &[&str], input: &str) -> Result<String> {
    let out = crate::git::Git::new(root)
        .args(args)
        .stdin(input.as_bytes().to_vec())
        .output()
        .map_err(|why| said(args.first().copied().unwrap_or_default(), &why))?;
    if !out.status.success() {
        let heard = anyhow::anyhow!(String::from_utf8_lossy(&out.stderr).into_owned());
        return Err(said(args.first().copied().unwrap_or_default(), &heard));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The evidence travels with the original commit, even across a rewritten rename.
#[derive(Clone)]
struct Settlement {
    survived: Option<Survival>,
    commit: String,
    tips: Vec<String>,
    positions: Vec<String>,
    remains_open: String,
}

struct Settlements {
    audits: Vec<(String, Settlement)>,
    records: HashMap<String, Settlement>,
    unpaired: BTreeSet<String>,
}

pub(super) fn adding_commits(root: &Path) -> Result<HashMap<String, String>> {
    Ok(settlements(root)?
        .records
        .into_iter()
        .map(|(file, first)| (file, first.commit))
        .collect())
}

/// Destination to source, separately for each parent. An endpoint can move
/// relative to one parent and already have its final name in another.
type Renames = HashMap<String, String>;

struct CommitChanges {
    paths: Vec<PathChange>,
    renames: Vec<Renames>,
}

/// A result path changed against every parent. Only prior instances may
/// supply identity, inherited edges or alternate subject paths at the tips.
struct PathChange {
    first: crate::git::RawChange,
    prior: Vec<(usize, String, String)>,
    merge: bool,
}

impl PathChange {
    fn objects(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(self.first.dst.clone())
            .chain(self.prior.iter().map(|(_, _, id)| id.clone()))
    }

    fn added_edges(
        &self,
        texts: &HashMap<String, String>,
        renames: &[Renames],
    ) -> BTreeSet<(String, String)> {
        let mut edges = texts
            .get(&self.first.dst)
            .map(|text| links_of(&self.first.path, text))
            .unwrap_or_default();
        for (parent, path, id) in &self.prior {
            if let Some(text) = texts.get(id) {
                // Resolve relative links at the prior subject path, then
                // compare the target under its name in that same parent.
                let before = links_of(path, text);
                // An unchanged declaration predates the move even if its
                // target was dangling until this settlement.
                edges.retain(|edge| {
                    !before.contains(edge)
                        && !renames[*parent]
                            .get(&edge.1)
                            .is_some_and(|old| before.contains(&(edge.0.clone(), old.clone())))
                });
            }
        }
        edges
    }
}

/// A path omitted from even one parent diff is inherited unchanged. Git can
/// omit a whole empty diff, so count the actual parents in the header.
fn introduced_changes(listing: Vec<String>) -> HashMap<String, CommitChanges> {
    let mut rows = crate::git::raw_changes(listing).into_iter().peekable();
    let mut commits = HashMap::new();
    while let Some((header, changes)) = rows.next() {
        let (sha, parents) = header.split_once(' ').unwrap_or((&header, ""));
        let count = parents.split_whitespace().count().max(1);
        let mut paths = BTreeMap::new();
        let mut removed = HashMap::new();
        let mut comparisons = vec![changes];
        while let Some((_, changes)) = rows.next_if(|(next, _)| next == &header) {
            comparisons.push(changes);
        }
        for (parent, diff) in comparisons.into_iter().enumerate() {
            for c in diff {
                if c.regular_before && (!c.regular_after || c.status == b'R') {
                    removed
                        .entry(c.before().to_string())
                        .or_insert_with(BTreeSet::new)
                        .insert(parent);
                }
                paths
                    .entry(c.path.clone())
                    .or_insert_with(Vec::new)
                    .push((parent, c));
            }
        }
        let mut renames = vec![Renames::new(); count];
        let mut changed = Vec::new();
        for (path, comparisons) in paths {
            // When the destination already existed, a parent may know the
            // same node under its earlier name. For a new destination, a
            // rename can carry identity only if the merge removed the source
            // from every parent. Similarity to an earlier deletion is insufficient.
            // A missing comparison means that parent already holds the result.
            // Its unchanged target may still be referenced by a changed subject.
            let inherited = comparisons.len() != count;
            let absent: BTreeSet<_> = comparisons
                .iter()
                .filter_map(|(parent, c)| (previous_instance(c) != Some(&path)).then_some(*parent))
                .collect();
            let existing = absent.len() < count;
            let prior = comparisons
                .iter()
                .filter_map(|(parent, c)| {
                    let source = previous_instance(c)?;
                    let sources = removed.get(source);
                    if !existing && sources.is_none_or(|parents| parents.len() != count) {
                        return None;
                    }
                    // A rename removes the old path from the result. Every
                    // parent that held it must have lacked the destination,
                    // or that parent distinguished two separate nodes.
                    // Neither end of an edge can cross that distinction.
                    if c.status == b'R' && c.regular_after && is_instance(&path) {
                        if !sources.is_some_and(|parents| parents.is_subset(&absent)) {
                            return None;
                        }
                        renames[*parent].insert(path.clone(), source.to_string());
                    }
                    Some((*parent, source.to_string(), c.src.clone()))
                })
                .collect();
            if inherited {
                continue;
            }
            if let Some((_, first)) = comparisons.into_iter().next() {
                changed.push(PathChange {
                    first,
                    prior,
                    merge: count > 1,
                });
            }
        }
        commits.insert(
            sha.to_string(),
            CommitChanges {
                paths: changed,
                renames,
            },
        );
    }
    commits
}

/// Keep the original identities for auditing, even when comparing a later tree.
type Item = (String, Option<(String, String)>);
type Items = BTreeSet<Item>;

#[derive(Clone, Default)]
struct Survival {
    kept: Items,
    pending: Items,
}

impl Survival {
    fn contains(&self, item: &Item) -> bool {
        self.kept.contains(item) || self.pending.contains(item)
    }
}

/// Compare regular instances only. Git's similarity threshold is the same
/// as the settlement diff's. A copy that leaves the source in place is new.
fn moves_between(root: &Path, from: &str, to: &str) -> Result<Renames> {
    if from == to {
        return Ok(Renames::new());
    }
    let fields = crate::git::Git::new(root)
        .args([
            "diff-tree",
            "-r",
            "-M",
            "--raw",
            "--relative",
            "--no-abbrev",
        ])
        .revs([from, to])
        .nul_fields()
        .map_err(|why| said("diff-tree", &why))?;
    // Two explicit trees produce no commit header.
    let listing = std::iter::once(to.to_string()).chain(fields).collect();
    Ok(crate::git::raw_changes(listing)
        .into_iter()
        .flat_map(|(_, changes)| changes)
        .filter(|c| c.status == b'R' && c.regular_after && is_instance(&c.path))
        .filter_map(|c| Some((previous_instance(&c)?.to_string(), c.path)))
        .collect())
}

fn projected((source, edge): &Item, moves: &Renames) -> Item {
    let rename = |name: &String| moves.get(name).unwrap_or(name).clone();
    (
        rename(source),
        edge.as_ref()
            .map(|(verb, target)| (verb.clone(), rename(target))),
    )
}

/// The source may be present while its YAML cannot answer the edge question.
#[derive(Default)]
struct Snapshot {
    items: Items,
    unreadable: BTreeSet<String>,
}

impl Snapshot {
    fn read(root: &Path, rev: &str, wanted: &Items) -> Result<Self> {
        let paths = wanted.iter().map(|(path, _)| path.clone()).collect();
        let files = regular_files(root, rev, &paths)?;
        let texts = blobs(root, &files.values().cloned().collect::<Vec<_>>())?;
        let mut tree = Self::default();
        for (path, id) in files {
            tree.items.insert((path.clone(), None));
            if let Some(edges) = texts.get(&id).and_then(|text| parsed_links(&path, text)) {
                tree.items
                    .extend(edges.into_iter().map(|edge| (path.clone(), Some(edge))));
            } else {
                tree.unreadable.insert(path);
            }
        }
        Ok(tree)
    }

    fn holds(&self, item: &Item) -> Option<bool> {
        if item.1.is_some() && self.unreadable.contains(&item.0) {
            None
        } else {
            Some(self.items.contains(item))
        }
    }
}

/// For an omitted record require the contribution on its own parent and
/// the result, excluding all other parents. For a restoration, accept only
/// introductions brought back by that commit, excluding every parent.
fn contributions(
    root: &Path,
    from: &str,
    original: &Items,
    owner: Option<&str>,
    result: &str,
    inputs: &[&str],
) -> Result<Survival> {
    let via = owner.unwrap_or(result);
    let before = moves_between(root, from, via)?;
    let during = moves_between(root, via, result)?;
    let at_owner: Items = original.iter().map(|i| projected(i, &before)).collect();
    let at_result: Items = at_owner.iter().map(|i| projected(i, &during)).collect();
    let source = owner
        .map(|rev| Snapshot::read(root, rev, &at_owner))
        .transpose()?;
    let merged = Snapshot::read(root, result, &at_result)?;
    let others = inputs
        .iter()
        .copied()
        .filter(|rev| Some(*rev) != owner)
        .map(|rev| Snapshot::read(root, rev, &at_result))
        .collect::<Result<Vec<_>>>()?;
    let mut selected = Survival::default();
    for item in original {
        let prior = projected(item, &before);
        let current = projected(&prior, &during);
        if source
            .as_ref()
            .is_some_and(|s| s.holds(&prior) == Some(false))
            || others.iter().any(|s| s.holds(&current) == Some(true))
        {
            continue;
        }
        match merged.holds(&current) {
            Some(true) => {
                selected.kept.insert(item.clone());
            }
            None => {
                selected.pending.insert(item.clone());
            }
            Some(false) => {}
        }
    }
    Ok(selected)
}

/// A prose-only settlement has a baseline even though it introduces
/// nothing. Return the full set before deciding whether a draft was rejected.
fn original_items(
    root: &Path,
    first: &Settlement,
    parents: &HashMap<String, String>,
    evidence: &[Settlement],
) -> Result<Items> {
    let mut changes = corpus_changes(root, &BTreeSet::from([first.commit.clone()]))?;
    let Some(mut diff) = changes.remove(&first.commit) else {
        return Ok(Items::new());
    };
    if let [record] = diff.paths.as_slice() {
        if is_record(&record.first.path) && parents.contains_key(&first.commit) {
            let mut candidate = [first.clone()];
            bind_splits(root, &mut candidate, parents, evidence)?;
            let commit = &candidate[0].commit;
            if commit != &first.commit {
                let mut original = corpus_changes(root, &BTreeSet::from([commit.clone()]))?;
                let Some(parent) = original.remove(commit) else {
                    return Ok(Items::new());
                };
                diff = parent;
            }
        }
    }
    diff.paths
        .retain(|p| p.first.regular_after && is_instance(&p.first.path));
    let objects: BTreeSet<_> = diff.paths.iter().flat_map(PathChange::objects).collect();
    let texts = blobs(root, &objects.into_iter().collect::<Vec<_>>())?;
    let mut items = Items::new();
    for path in &diff.paths {
        let name = &path.first.path;
        if path.prior.is_empty() {
            items.insert((name.clone(), None));
        }
        items.extend(
            path.added_edges(&texts, &diff.renames)
                .into_iter()
                .map(|edge| (name.clone(), Some(edge))),
        );
    }
    Ok(items)
}

/// The index into the evidence table identifies a settlement across moves.
/// A deleted record stays auditable at its last name.
#[derive(Clone)]
struct Location {
    survived: Option<Survival>,
    path: String,
    evolution: String,
    live: bool,
}

#[derive(Clone, Default)]
struct RecordHistory {
    by_path: HashMap<String, usize>,
    latest: BTreeMap<usize, Location>,
}

impl RecordHistory {
    fn continued(
        &self,
        path: &str,
        evolution: &str,
        tips: &[String],
        evidence: &[Settlement],
    ) -> Option<usize> {
        // A draft omitted at integration cannot lend its evidence to a
        // new settlement merely because the filename or evolution recurs.
        let matches = |id: usize| {
            let at = &self.latest[&id];
            at.live
                || at.survived.is_none()
                || (at.evolution == evolution && evidence[id].tips == tips)
        };
        self.by_path
            .get(path)
            .copied()
            .filter(|&id| matches(id))
            .or_else(|| {
                self.latest.iter().find_map(|(&id, at)| {
                    (!at.live && at.evolution == evolution && matches(id)).then_some(id)
                })
            })
    }

    /// A side branch can carry a settlement deleted before integration.
    /// Live records omitted at integration need a separate contribution check.
    fn inherit_deleted(&mut self, side: &Self) {
        for (&id, at) in &side.latest {
            if !at.live && !self.latest.contains_key(&id) && !self.by_path.contains_key(&at.path) {
                self.by_path.insert(at.path.clone(), id);
                self.latest.insert(id, at.clone());
            }
        }
    }

    fn incoming(
        &self,
        path: &str,
        evolution: &str,
        result: &Self,
        changes: &[crate::git::RawChange],
    ) -> Option<usize> {
        // Reserve every surviving side path for itself, even if a copy
        // sorts before the original in the merge diff.
        self.latest
            .iter()
            .find_map(|(&id, at)| (at.live && at.path == path).then_some(id))
            .or_else(|| {
                self.latest.iter().find_map(|(&id, at)| {
                    (at.live
                        && at.evolution == evolution
                        && !result.latest.contains_key(&id)
                        && !changes.iter().any(|c| c.regular_after && c.path == at.path))
                    .then_some(id)
                })
            })
    }
}

fn settlement(sha: &str, path: &str, text: &str) -> Settlement {
    let head = crate::cmd::sangha::parse_resolution(text);
    // Older records only identify the question and the electors.
    // Infer their conventional filenames once, before any later move.
    let positions = if head.positions_declared {
        head.positions
    } else {
        let question = crate::cmd::sangha::evolution_of(path, text);
        head.tips
            .iter()
            .filter_map(|tip| seat(tip))
            .map(|name| format!("positions/{name}-{question}.md"))
            .collect()
    };
    Settlement {
        survived: None,
        commit: sha.to_string(),
        tips: head.tips,
        positions,
        remains_open: remains_open(text),
    }
}

/// Start with the first addition of each record, then identify legacy splits.
///
/// The record, not the branch. `rigpa/<evolution>` is the obvious handle and it is the wrong
/// one: of the 29 resolutions measured, the branch tip is the record-adding commit for only
/// 23, has moved past it for 4, and 2 resolutions have no `rigpa/*` branch left at all. The
/// verb is no better a handle — the adding commit says `synthesize:` 25 times and `resolve:`
/// four.
///
/// The *first* add wins. A record deleted and restored is one resolution that happened once.
///
/// **So does a record deleted and restored somewhere else** (#1171). Keyed on path alone, a
/// renamed record was a new record, settled by the commit that renamed it: [`super::lineage`]
/// then told every elector branch cut before the rename that it did not hold the settlement it
/// declared, at Error, and [`audit`] diffed the rename commit and found nothing seated. The
/// identity that survives is the one [`crate::cmd::sangha::evolution_of`] reads. An add whose
/// evolution matches a record that has left the tree continues that record.
///
/// Rename detection cannot do this. `git mv` and a delete plus add are the same commit to git,
/// and `-M` pairs the two halves only while the text stays half the same. It never pairs a
/// delete and an add in separate commits. The evolution is also the thing a settlement is a
/// settlement *of*. A copy made while the original is still in the tree matches nothing that
/// has left, so it is settled by its own commit.
///
/// Shared with [`super::lineage`], which needs the same commit to say which settlements a branch
/// holds. Two readings of *when did this resolution happen* would be two answers.
fn settlements(root: &Path) -> Result<Settlements> {
    let listing = crate::git::Git::new(root)
        .args([
            "log",
            "--reverse",
            "--topo-order",
            "--full-history",
            "--sparse",
            "--diff-merges=first-parent",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            // Named from `root`, as every record's `file` is (#2826).
            "--relative",
            "--format=%H %P",
        ])
        .paths([RESOLUTIONS])
        .nul_fields()
        .map_err(|why| said("log", &why))?;
    // Visit all branches, but apply each commit's actual delta to its first
    // parent's state. --sparse keeps the ancestry through unrelated commits.
    // Move the state along each branch. Only a fork needs a copy.
    let commits = crate::git::raw_changes(listing);
    let wanted = commits
        .iter()
        .flat_map(|(_, changes)| changes)
        .filter(|c| is_record(&c.path) && c.regular_after)
        .map(|c| c.dst.clone())
        .collect::<BTreeSet<_>>();
    let blobs = blobs(root, &wanted.into_iter().collect::<Vec<_>>())?;
    let mut parents = HashMap::new();
    let mut last_child = HashMap::new();
    for (header, changes) in &commits {
        if let Some((sha, parent)) = header.split_once(' ') {
            if !parent.is_empty()
                && !parent.contains(' ')
                && changes.iter().any(|c| is_record(&c.path))
            {
                parents.insert(sha.to_string(), parent.to_string());
            }
            for parent in parent.split_whitespace() {
                last_child.insert(parent, sha);
            }
        }
    }
    let mut history: HashMap<&str, RecordHistory> = HashMap::new();
    let mut evidence = Vec::new();
    let mut head = "";
    for (header, changes) in &commits {
        let (sha, parent_list) = header.split_once(' ').unwrap_or((header, ""));
        let mut inputs = parent_list.split_whitespace().map(|parent| {
            if last_child.get(parent) == Some(&sha) {
                history.remove(parent)
            } else {
                history.get(parent).cloned()
            }
            .unwrap_or_default()
        });
        let mut state = inputs.next().unwrap_or_default();
        let sides: Vec<_> = inputs.collect();
        if changes.iter().any(|c| is_record(&c.path)) || !sides.is_empty() {
            // A shared record already entered the common history. Keep
            // ordinary deletion semantics for it, whichever parent is first.
            let mut candidates = Vec::new();
            if !sides.is_empty() {
                let histories: Vec<_> = std::iter::once(&state).chain(&sides).collect();
                for (owner, history) in parent_list.split_whitespace().zip(&histories) {
                    for (&id, at) in &history.latest {
                        if (at.live || at.survived.is_some())
                            && histories
                                .iter()
                                .filter(|h| h.latest.contains_key(&id))
                                .count()
                                == 1
                        {
                            candidates.push((owner, id, at.clone()));
                        }
                    }
                }
            }
            for side in &sides {
                state.inherit_deleted(side);
            }
            // Handle departures first, even when the new name sorts earlier.
            for c in changes
                .iter()
                .filter(|c| is_record(&c.path) && c.regular_before && !c.regular_after)
            {
                if let Some(at) = state
                    .by_path
                    .get(&c.path)
                    .and_then(|id| state.latest.get_mut(id))
                {
                    at.live = false;
                }
            }
            for c in changes
                .iter()
                .filter(|c| is_record(&c.path) && c.regular_after)
            {
                let text = blobs.get(&c.dst).map_or("", String::as_str);
                let evolution = crate::cmd::sangha::evolution_of(&c.path, text);
                let current = settlement(sha, &c.path, text);
                let id = state
                    .continued(&c.path, &evolution, &current.tips, &evidence)
                    .or_else(|| {
                        sides
                            .iter()
                            .find_map(|side| side.incoming(&c.path, &evolution, &state, changes))
                    })
                    .unwrap_or_else(|| {
                        evidence.push(current);
                        evidence.len() - 1
                    });
                let prior = std::iter::once(&state)
                    .chain(&sides)
                    .find_map(|h| h.latest.get(&id));
                let mut survived = prior.and_then(|loc| loc.survived.clone());
                if let Some(selection) = &mut survived {
                    if prior.is_some_and(|loc| !loc.live) {
                        let first = &evidence[id];
                        let original = original_items(root, first, &parents, &evidence)?;
                        let restored = contributions(
                            root,
                            &first.commit,
                            &original,
                            None,
                            sha,
                            &parent_list.split_whitespace().collect::<Vec<_>>(),
                        )?;
                        selection.kept.extend(restored.kept);
                        selection.pending.extend(restored.pending);
                    }
                }
                state.by_path.insert(c.path.clone(), id);
                state.latest.insert(
                    id,
                    Location {
                        survived,
                        path: c.path.clone(),
                        evolution,
                        live: true,
                    },
                );
            }
            if !sides.is_empty() {
                let revisions: Vec<_> = parent_list.split_whitespace().collect();
                for (owner, id, mut at) in candidates {
                    // A move or copy that kept this identity is already handled.
                    if state.latest.get(&id).is_some_and(|loc| loc.live)
                        || state
                            .by_path
                            .get(&at.path)
                            .is_some_and(|other| *other != id)
                    {
                        continue;
                    }
                    let first = &evidence[id];
                    let mut original = original_items(root, first, &parents, &evidence)?;
                    let no_introductions = original.is_empty();
                    if let Some(earlier) = &at.survived {
                        original.retain(|item| earlier.contains(item));
                    }
                    let items = contributions(
                        root,
                        &first.commit,
                        &original,
                        Some(owner),
                        sha,
                        &revisions,
                    )?;
                    if !no_introductions && items.kept.is_empty() && items.pending.is_empty() {
                        state.latest.remove(&id);
                        state.by_path.retain(|_, known| *known != id);
                    } else {
                        at.live = false;
                        at.survived = Some(items);
                        state.by_path.insert(at.path.clone(), id);
                        state.latest.insert(id, at);
                    }
                }
            }
        }
        // Revisit only undecided edges. Freeze the first readable result
        // so an unrelated later edit cannot rewrite the settlement.
        for (&id, at) in &mut state.latest {
            let Some(selection) = &mut at.survived else {
                continue;
            };
            if !selection.pending.is_empty() {
                let repaired = contributions(
                    root,
                    &evidence[id].commit,
                    &selection.pending,
                    None,
                    sha,
                    &[],
                )?;
                selection.kept.extend(repaired.kept);
                selection.pending = repaired.pending;
            }
        }
        history.insert(sha, state);
        head = sha;
    }
    let result = history.remove(head).unwrap_or_default();
    // Lineage needs the current binding per path. Audit every settlement
    // separately, including older contributions at a subsequently reused path.
    let mut bound = evidence.clone();
    let unpaired = bind_splits(root, &mut bound, &parents, &evidence)?;
    let records = result
        .by_path
        .iter()
        .map(|(path, &id)| (path.clone(), bound[id].clone()))
        .collect();
    let audits = result
        .latest
        .into_iter()
        .map(|(id, at)| {
            let mut first = bound[id].clone();
            first.survived = at.survived;
            (at.path, first)
        })
        .collect();
    Ok(Settlements {
        audits,
        records,
        unpaired,
    })
}

/// The old protocol committed the corpus first, then wrote the record.
/// Accept only a unique, record-only child of an otherwise unrecorded
/// `resolve:`. Never search back through intervening work or reuse a
/// settlement already accounted for by an atomic record. Group by original
/// commit so later moves of a record keep the same association.
fn bind_splits(
    root: &Path,
    records: &mut [Settlement],
    parents: &HashMap<String, String>,
    evidence: &[Settlement],
) -> Result<BTreeSet<String>> {
    // --grep includes the body. Check the subject itself before attributing
    // a resolution to this corpus, especially in a repository with siblings.
    let mut missing: BTreeSet<String> = git(root, &["log", "--grep=^resolve:", "--format=%H %s"])?
        .lines()
        .filter_map(|line| {
            let (sha, subject) = line.split_once(' ')?;
            subject.starts_with("resolve:").then(|| sha.to_string())
        })
        .collect();
    // A rejected draft was recorded on its own branch. It cannot become
    // an unrecorded resolution merely because the merge left it out.
    for first in evidence {
        missing.remove(&first.commit);
    }
    if missing.is_empty() {
        return Ok(missing);
    }

    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut inspect = missing.clone();
    for (child, parent) in parents {
        if missing.contains(parent) {
            children.entry(parent).or_default().push(child);
            inspect.insert(child.clone());
        }
    }
    let diffs = corpus_changes(root, &inspect)?;
    // A clean merge can combine independent edits of the same file. Check
    // introductions with exactly the same edge comparison as a recorded merge.
    let objects: BTreeSet<_> = missing
        .iter()
        .filter_map(|sha| diffs.get(sha))
        .flat_map(|diff| &diff.paths)
        .filter(|p| {
            p.merge && is_instance(&p.first.path) && p.first.regular_after && !p.prior.is_empty()
        })
        .flat_map(PathChange::objects)
        .collect();
    let texts = blobs(root, &objects.into_iter().collect::<Vec<_>>())?;
    let mut paired = HashMap::new();
    missing.retain(|sha| {
        if !diffs.get(sha).is_some_and(|diff| {
            diff.paths.iter().any(|path| {
                let c = &path.first;
                if path.merge {
                    is_instance(&c.path)
                        && c.regular_after
                        && (path.prior.is_empty()
                            || !path.added_edges(&texts, &diff.renames).is_empty())
                } else {
                    c.path.starts_with(".yidam/corpus/") || c.before().starts_with(".yidam/corpus/")
                }
            })
        }) {
            return false;
        }
        let Some([child]) = children.get(sha.as_str()).map(Vec::as_slice) else {
            return true;
        };
        let Some([change]) = diffs.get(*child).map(|diff| diff.paths.as_slice()) else {
            return true;
        };
        let change = &change.first;
        if change.status != b'A'
            || !is_record(&change.path)
            || !records.iter().any(|first| first.commit == *child)
        {
            return true;
        }
        paired.insert(*child, sha.clone());
        false
    });
    for first in records {
        if let Some(parent) = paired.get(first.commit.as_str()) {
            first.commit.clone_from(parent);
        }
    }
    Ok(missing)
}

/// Which of `shas` have no parent — a real genesis, or a shallow clone's boundary.
fn roots_among(root: &Path, shas: &BTreeSet<String>) -> Result<HashSet<String>> {
    if shas.is_empty() {
        return Ok(HashSet::new());
    }
    let mut args: Vec<&str> = vec!["rev-list", "--no-walk", "--parents"];
    args.extend(shas.iter().map(String::as_str));
    Ok(git(root, &args)?
        .lines()
        .filter(|l| l.split_whitespace().count() == 1)
        .map(|l| l.trim().to_string())
        .collect())
}

/// What each of `shas` changed under the corpus, in one subprocess.
///
/// `--stdin` requires full object names, which is why [`adding_commits`] reads
/// `--no-abbrev`. `-M` is passed explicitly rather than relied on: `diff.renames` is a user
/// setting, and a check whose findings depend on the reader's git config is not a check.
///
/// The `path` of each is the one a node id is read from.
fn corpus_changes(root: &Path, shas: &BTreeSet<String>) -> Result<HashMap<String, CommitChanges>> {
    if shas.is_empty() {
        return Ok(HashMap::new());
    }
    let input: String = shas.iter().map(|s| format!("{s}\n")).collect();
    let listing = crate::git::Git::new(root)
        .args([
            "diff-tree",
            "--stdin",
            "--diff-merges=separate",
            "--format=%H %P",
            "-r",
            "-M",
            "--raw",
            "--root",
            "--relative",
        ])
        .stdin(input)
        .nul_fields()
        .map_err(|why| said("diff-tree", &why))?;
    Ok(introduced_changes(listing))
}

/// Resolve every `ma/<elector>@<hash>` tip to a commit, in one subprocess.
///
/// Keyed on the `@<hash>` half rather than on the branch: the branch has moved, and the whole
/// point of recording a hash is that the tip read is the tip named. A record naming no hash
/// at all resolves to nothing, which is the honest answer — there is no commit in it.
fn resolve_tips(root: &Path, tips: &BTreeSet<String>) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    // Git also accepts moving refs and revision expressions. Only an object
    // id (possibly abbreviated) can witness a historical tip.
    let asked: Vec<_> = tips
        .iter()
        .filter_map(|tip| {
            let (_, hash) = parse_tip(tip)?;
            Some((tip, hash.to_ascii_lowercase()))
        })
        .collect();
    if asked.is_empty() {
        return Ok(out);
    }
    let input: String = asked
        .iter()
        .map(|(_, hash)| format!("{hash}^{{commit}}\n"))
        .collect();
    let text = git_stdin(root, &["cat-file", "--batch-check"], &input)?;
    for ((tip, hash), line) in asked.into_iter().zip(text.lines()) {
        if let Some((oid, "commit", _)) = crate::git::object_header(line) {
            if oid.starts_with(&hash) {
                out.insert(tip.clone(), oid.to_string());
            }
        }
    }
    Ok(out)
}

/// Which of `paths` are regular files at each of `revs`. `prefix` is
/// [`crate::git::prefix`].
fn present(
    root: &Path,
    prefix: &str,
    revs: &[String],
    paths: &BTreeSet<String>,
) -> Result<HashSet<(String, String)>> {
    let asked = revs
        .iter()
        .flat_map(|r| paths.iter().map(move |p| (r.clone(), p.clone())))
        .collect();
    present_pairs(root, prefix, asked)
}

fn present_pairs(
    root: &Path,
    prefix: &str,
    mut asked: Vec<(String, String)>,
) -> Result<HashSet<(String, String)>> {
    let mut out = HashSet::new();
    // Each request is a line, so a path holding a newline would be two. It reads as absent.
    asked.retain(|(_, p)| !p.contains('\n'));
    if asked.is_empty() {
        return Ok(out);
    }
    let input: String = asked
        .iter()
        .map(|(r, p)| format!("{r}:{prefix}{p}\n"))
        .collect();
    let text = git_stdin(root, &["cat-file", "--batch-check"], &input)?;
    // Git stores symlink text and regular content as blobs. Limit tree
    // lookups to revisions and paths where cat-file found a candidate.
    let mut candidates: HashMap<String, BTreeSet<String>> = HashMap::new();
    for ((rev, path), line) in asked.into_iter().zip(text.lines()) {
        if let Some((_, "blob", _)) = crate::git::object_header(line) {
            candidates.entry(rev).or_default().insert(path);
        }
    }
    for (rev, paths) in candidates {
        for path in regular_files(root, &rev, &paths)?.into_keys() {
            out.insert((rev.clone(), path));
        }
    }
    Ok(out)
}

fn seat(tip: &str) -> Option<&str> {
    parse_tip(tip)?.0.strip_prefix("ma/")
}

/// A transported copy on another branch is no evidence of what the author
/// held. Use the historical registry to disambiguate overlapping names,
/// including a longer seat name that did not participate in this settlement.
fn participating_positions(
    root: &Path,
    first: &Settlement,
    resolved: &HashMap<String, String>,
    prefix: &str,
) -> Result<Vec<String>> {
    let registries: Vec<_> = first
        .tips
        .iter()
        .filter_map(|tip| resolved.get(tip))
        .map(|rev| format!("{rev}:{prefix}.yidam/sangha/electors.md"))
        .collect();
    let mut names: Vec<String> = first
        .tips
        .iter()
        .filter_map(|tip| seat(tip).map(str::to_string))
        .collect();
    for registry in files_at(root, &registries)?.values() {
        names.extend(
            crate::cmd::sangha::parse_electors(registry)
                .into_iter()
                .filter_map(|row| row.branch.strip_prefix("ma/").map(str::to_string)),
        );
    }
    let mut by_seat: HashMap<String, BTreeSet<String>> = HashMap::new();
    for path in &first.positions {
        let Some(file) = path.strip_prefix("positions/") else {
            continue;
        };
        let Some(stem) = file.strip_suffix(".md") else {
            continue;
        };
        if file.contains(['/', '\\', '\0']) || file == "README.md" {
            continue;
        }
        let (author, question) = crate::cmd::sangha::split_position(stem, &names);
        if !author.is_empty() && !question.is_empty() {
            by_seat
                .entry(author)
                .or_default()
                .insert(format!("{POSITIONS}/{file}"));
        }
    }

    let mut texts = Vec::new();
    for tip in &first.tips {
        if let (Some(rev), Some(paths)) =
            (resolved.get(tip), seat(tip).and_then(|s| by_seat.get(s)))
        {
            texts.extend(position_texts(root, rev, paths)?);
        }
    }
    Ok(texts)
}

/// A literal pathspec can still match descendants of a directory. Keep only
/// exact regular files, including executables, with their blob IDs.
fn regular_files(
    root: &Path,
    rev: &str,
    paths: &BTreeSet<String>,
) -> Result<HashMap<String, String>> {
    let mut files = HashMap::new();
    // Bound the argument list even when many settlements touch different nodes.
    for chunk in paths.iter().collect::<Vec<_>>().chunks(128) {
        let entries = crate::git::Git::new(root)
            .args(["ls-tree", "-r"])
            .rev(rev)
            .paths(chunk)
            .nul_fields()
            .map_err(|why| said("ls-tree", &why))?;
        for entry in entries {
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            if meta.starts_with("100") && paths.contains(path) {
                if let Some(id) = meta.split_whitespace().nth(2) {
                    files.insert(path.to_string(), id.to_string());
                }
            }
        }
    }
    Ok(files)
}

fn position_texts(root: &Path, rev: &str, paths: &BTreeSet<String>) -> Result<Vec<String>> {
    let ids: Vec<_> = regular_files(root, rev, paths)?.into_values().collect();
    Ok(blobs(root, &ids)?
        .into_values()
        .filter(|text| !text.contains('\0'))
        .collect())
}

fn is_record(file: &str) -> bool {
    let path = Path::new(file);
    path.parent() == Some(Path::new(RESOLUTIONS))
        && path.extension().is_some_and(|ext| ext == "md")
        && path.file_name().is_some_and(|name| name != "README.md")
}

/// Match the direct Markdown files read by sangha, but from HEAD. A draft
/// has no corpus diff, and a local deletion must not hide a committed record.
fn committed_records(root: &Path) -> Result<BTreeSet<String>> {
    let entries = crate::git::Git::new(root)
        .args(["ls-tree", "-r", "HEAD"])
        .paths([RESOLUTIONS])
        .nul_fields()
        .map_err(|why| said("ls-tree", &why))?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| {
            let (meta, file) = entry.split_once('\t')?;
            (meta.starts_with("100") && is_record(file)).then(|| file.to_string())
        })
        .collect())
}

/// The working tree can name affected records if Git cannot list HEAD.
/// It never supplies evidence for a scope decision.
pub(crate) fn audit(root: &Path, records: &[Resolution]) -> Vec<ScopeAudit> {
    let (mut files, why) = match committed_records(root) {
        Ok(files) => match audit_history(root, &files) {
            Ok(audits) => return audits,
            Err(why) => (files, why),
        },
        Err(why) => (records.iter().map(|r| r.file.clone()).collect(), why),
    };
    let Some(why) = super::unread::reason(root, &why) else {
        return Vec::new();
    };
    // A failed history walk can also hide a resolution with no record.
    if files.is_empty() {
        files.insert(RESOLUTIONS.to_string());
    }
    files
        .into_iter()
        .map(|file| ScopeAudit {
            file,
            unread: Some(why.clone()),
            ..ScopeAudit::default()
        })
        .collect()
}

/// Git pairs files by similarity, including drafts and class definitions.
/// Only a previous instance can carry its identity and edges through a move.
/// An incoming file needs witnesses at its destination, just like an addition.
fn previous_instance(change: &crate::git::RawChange) -> Option<&str> {
    let path = change.before();
    (change.regular_before && is_instance(path)).then_some(path)
}

fn audit_history(root: &Path, head: &BTreeSet<String>) -> Result<Vec<ScopeAudit>> {
    let Settlements {
        audits: mut adds,
        unpaired,
        ..
    } = settlements(root)?;
    let mut out: Vec<_> = unpaired
        .into_iter()
        .map(|sha| ScopeAudit {
            file: RESOLUTIONS.to_string(),
            unpaired: Some(sha),
            ..ScopeAudit::default()
        })
        .collect();
    // Keep HEAD paths with no visible addition for the truncated-history warning.
    let mut unseen = head.clone();
    if !adds.is_empty() && git(root, &["rev-parse", "--is-shallow-repository"])? == "true" {
        let roots = roots_among(
            root,
            &adds.iter().map(|(_, first)| first.commit.clone()).collect(),
        )?;
        adds.retain(|(file, first)| {
            if roots.contains(&first.commit) {
                unseen.insert(file.clone());
                false
            } else {
                true
            }
        });
    }
    for (file, _) in &adds {
        unseen.remove(file);
    }
    out.extend(unseen.into_iter().map(|file| ScopeAudit {
        file,
        history_truncated: true,
        ..ScopeAudit::default()
    }));
    adds.sort_by(|a, b| a.0.cmp(&b.0));
    let shas: BTreeSet<String> = adds.iter().map(|(_, first)| first.commit.clone()).collect();
    let changes = corpus_changes(root, &shas)?;
    let all_tips = adds
        .iter()
        .flat_map(|(_, first)| first.tips.iter().cloned())
        .collect();
    let resolved = resolve_tips(root, &all_tips)?;
    let prefix = crate::git::prefix(root);

    // Batch the reads across settlements to avoid spawning Git per file per tip.
    let mut want_paths: BTreeSet<String> = BTreeSet::new();
    let mut want_blobs: BTreeSet<String> = BTreeSet::new();
    for sha in &shas {
        let Some(diff) = changes.get(sha) else {
            continue;
        };
        for path in &diff.paths {
            let c = &path.first;
            if !is_instance(&c.path) || !c.regular_after {
                continue;
            }
            // A tip can already use the settlement name even when every
            // parent used an earlier one.
            want_paths.insert(c.path.clone());
            want_paths.extend(
                diff.renames
                    .iter()
                    .filter_map(|names| names.get(&c.path))
                    .cloned(),
            );
            want_blobs.extend(path.objects());
        }
    }
    let live_tips: Vec<String> = resolved.values().cloned().collect();
    let at_tip = present(root, &prefix, &live_tips, &want_paths)?;
    // Read source content once and collect the targets named at each tip,
    // including unchanged nodes outside the settlement diff.
    let tip_blobs: Vec<String> = at_tip
        .iter()
        .map(|(r, p)| format!("{r}:{prefix}{p}"))
        .collect();
    let blobs = blobs(root, &want_blobs.into_iter().collect::<Vec<_>>())?;
    let sources = files_at(root, &tip_blobs)?;
    let mut tip_edges = HashMap::new();
    let mut targets = BTreeSet::new();
    for (rev, path) in &at_tip {
        if let Some(text) = sources.get(&format!("{rev}:{prefix}{path}")) {
            let edges = links_of(path, text);
            for (_, target) in &edges {
                if is_instance(target) {
                    targets.insert((rev.clone(), target.clone()));
                }
            }
            tip_edges.insert((rev.clone(), path.clone()), edges);
        }
    }
    // A tip that already holds both names may mean two different nodes.
    // Check destination freshness before accepting an old-name witness.
    for (_, first) in &adds {
        let Some(diff) = changes.get(&first.commit) else {
            continue;
        };
        for rev in first.tips.iter().filter_map(|tip| resolved.get(tip)) {
            for (new, old) in diff.renames.iter().flatten() {
                if targets.contains(&(rev.clone(), old.clone())) {
                    targets.insert((rev.clone(), new.clone()));
                }
            }
        }
    }
    let endpoints = present_pairs(root, &prefix, targets.into_iter().collect())?;

    for (file, first) in &adds {
        let sha = &first.commit;
        let mut audit = ScopeAudit {
            file: file.clone(),
            pending_edges: first
                .survived
                .as_ref()
                .is_some_and(|s| !s.pending.is_empty()),
            tips: first.tips.len(),
            resolved_tips: first
                .tips
                .iter()
                .filter_map(|tip| Some((tip.clone(), resolved.get(tip)?.clone())))
                .collect(),
            unreadable_tips: first
                .tips
                .iter()
                .filter(|t| !resolved.contains_key(*t))
                .cloned()
                .collect(),
            remains_open: first.remains_open.clone(),
            ..ScopeAudit::default()
        };
        let tips: Vec<String> = first
            .tips
            .iter()
            .filter_map(|t| resolved.get(t).cloned())
            .collect();
        let Some(diff) = changes.get(sha) else {
            out.push(audit);
            continue;
        };
        let mut positions = None;
        for path in &diff.paths {
            let c = &path.first;
            if !is_instance(&c.path) || !c.regular_after {
                continue;
            }
            let id = node_id(&c.path);
            let kept = |edge| {
                first
                    .survived
                    .as_ref()
                    .is_none_or(|items| items.kept.contains(&(c.path.clone(), edge)))
            };
            if path.prior.is_empty() && kept(None) {
                let mut held = tips
                    .iter()
                    .any(|t| at_tip.contains(&(t.clone(), c.path.clone())));
                if !held && audit.unreadable_tips.is_empty() && !first.positions.is_empty() {
                    // Read participating files at most once per settlement, and only
                    // when a new node needs a witness from prose.
                    if positions.is_none() {
                        positions = Some(participating_positions(root, first, &resolved, &prefix)?);
                    }
                    held = positions.iter().flatten().any(|text| names_node(text, &id));
                }
                audit.introduced.push(Introduced {
                    node: id.clone(),
                    edge: None,
                    held,
                });
            }
            for edge in path.added_edges(&blobs, &diff.renames) {
                if !kept(Some(edge.clone())) {
                    continue;
                }
                let held = tips.iter().any(|t| {
                    diff.renames.iter().any(|names| {
                        // If both subjects exist, only the destination can
                        // speak for itself, even when it declares no links.
                        let subject = if at_tip.contains(&(t.clone(), c.path.clone())) {
                            &c.path
                        } else if let Some(old) = names.get(&c.path) {
                            old
                        } else {
                            return false;
                        };
                        let Some(edges) = tip_edges.get(&(t.clone(), subject.clone())) else {
                            return false;
                        };
                        // Check the endpoint at the same tip under the name
                        // actually used by this elector.
                        if !is_instance(&edge.1) || endpoints.contains(&(t.clone(), edge.1.clone()))
                        {
                            return edges.contains(&edge);
                        }
                        names.get(&edge.1).is_some_and(|old| {
                            endpoints.contains(&(t.clone(), old.clone()))
                                && edges.contains(&(edge.0.clone(), old.clone()))
                        })
                    })
                });
                audit.introduced.push(Introduced {
                    node: id.clone(),
                    edge: Some((edge.0.clone(), node_id(&edge.1))),
                    held,
                });
            }
        }
        out.push(audit);
    }
    Ok(out)
}

/// The group's checks, one field per spec and named for it, so the roster reaches each
/// by the name of what it reports rather than by its place in a list (#1630).
pub(crate) struct Checks {
    pub(crate) resolution_scope_unheld: Check,
    pub(crate) resolution_scope_unverifiable: Check,
}

/// Both checks, so the two readings of one audit stay in one place.
pub(crate) fn checks(audits: &[ScopeAudit]) -> Checks {
    Checks {
        resolution_scope_unheld: unheld(audits),
        resolution_scope_unverifiable: unverifiable(audits),
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    // ── the pure readings ─────────────────────────────────────────────────────

    fn seated(node: &str, held: bool) -> Introduced {
        Introduced {
            node: node.to_string(),
            edge: None,
            held,
        }
    }

    fn asserted(node: &str, rel: &str, target: &str, held: bool) -> Introduced {
        Introduced {
            node: node.to_string(),
            edge: Some((rel.to_string(), target.to_string())),
            held,
        }
    }

    fn audit(introduced: Vec<Introduced>) -> ScopeAudit {
        ScopeAudit {
            file: "r.md".into(),
            tips: 2,
            resolved_tips: BTreeMap::new(),
            unreadable_tips: Vec::new(),
            history_truncated: false,
            unpaired: None,
            pending_edges: false,
            unread: None,
            introduced,
            remains_open: String::new(),
        }
    }

    #[test]
    fn a_node_no_tip_held_is_reported() {
        let c = unheld(&[audit(vec![seated("concept/c", false)])]);
        assert_eq!(c.violations.len(), 1);
        assert!(c.violations[0].detail.contains("concept/c"), "{c:?}");
        assert_eq!(c.severity, Severity::Error);
    }

    #[test]
    fn a_node_a_tip_held_is_not() {
        assert!(unheld(&[audit(vec![seated("concept/c", true)])]).passed());
    }

    /// The rule the constitution's commentary states, and the one the measured corpus broke
    /// three times: a position arguing that a class should exist does not hold the instances
    /// of it, so the instances are the finding and the class is not.
    #[test]
    fn edges_incident_to_a_reported_node_are_counted_and_not_repeated() {
        let c = unheld(&[audit(vec![
            seated("districting-plan/plan-2025", false),
            asserted("districting-plan/plan-2025", "advances", "policy/x", false),
            asserted(
                "org/commission",
                "adopts",
                "districting-plan/plan-2025",
                false,
            ),
        ])]);
        assert_eq!(c.violations.len(), 1, "one node, not three findings: {c:?}");
        assert!(
            c.violations[0].detail.contains("2 edge(s) incident to it"),
            "{}",
            c.violations[0].detail
        );
    }

    #[test]
    fn holding_a_new_node_does_not_hold_its_edges() {
        let c = unheld(&[audit(vec![
            asserted("concept/a", "requires", "concept/new", false),
            seated("concept/new", true),
            asserted("concept/new", "requires", "concept/b", false),
            asserted("concept/new", "cites", "concept/b", true),
        ])]);
        assert_eq!(c.violations.len(), 2, "{c:?}");
        for edge in [
            "concept/a -[requires]-> concept/new",
            "concept/new -[requires]-> concept/b",
        ] {
            assert!(
                c.violations.iter().any(|v| v.detail.contains(edge)),
                "{c:?}"
            );
        }
    }

    #[test]
    fn an_open_question_licenses_only_the_node() {
        let mut a = audit(vec![
            seated("question/why", false),
            asserted("concept/a", "asks", "question/why", false),
            asserted("question/why", "requires", "concept/b", false),
        ]);
        a.remains_open = "See `question/why`.".into();
        let c = unheld(&[a]);
        assert_eq!(c.violations.len(), 2, "{c:?}");
        for edge in [
            "concept/a -[asks]-> question/why",
            "question/why -[requires]-> concept/b",
        ] {
            assert!(
                c.violations.iter().any(|v| v.detail.contains(edge)),
                "{c:?}"
            );
        }
    }

    /// The arm that has never fired in a real corpus. Every one of the 13 edges a resolution
    /// has ever introduced touched a node that same resolution seated; an edge asserted
    /// *between two nodes that were already there* is the purest form of the thing Article V
    /// forbids, and nothing but a test makes it happen.
    #[test]
    fn an_edge_between_two_nodes_that_already_existed_is_its_own_finding() {
        let c = unheld(&[audit(vec![asserted(
            "person/mick",
            "chairs",
            "org/commission",
            false,
        )])]);
        assert_eq!(c.violations.len(), 1, "{c:?}");
        assert!(
            c.violations[0]
                .detail
                .contains("`person/mick -[chairs]-> org/commission`"),
            "{}",
            c.violations[0].detail
        );
    }

    #[test]
    fn an_edge_a_tip_held_is_not_reported() {
        assert!(unheld(&[audit(vec![asserted(
            "person/mick",
            "chairs",
            "org/commission",
            true
        )])])
        .passed());
    }

    /// The one exception the article licenses, and the only thing that can license it: the
    /// record saying the question is still open.
    #[test]
    fn a_node_the_record_leaves_open_is_excepted() {
        let mut a = audit(vec![seated("question/who-appoints", false)]);
        a.remains_open =
            "\nWhether the presiding officer appoints the body — `question/who-appoints`.\n".into();
        assert!(unheld(&[a]).passed());
    }

    #[test]
    fn prose_and_bare_stems_do_not_identify_a_question() {
        assert!(!excepted("Still unclear.", "concept/c"));
        assert!(!excepted("See `why`.", "concept/why"));
    }

    #[test]
    fn a_question_reference_must_match_the_whole_id() {
        for other in [
            "other/why",
            "preconcept/why",
            "concept/why-now",
            "concept/why_2",
            "concept/why2",
            "concept/whyé",
            "concept/why.yml.bak",
            "concept/why/more",
            ".yidam/decisions/concept/why.yml",
            "https://example.org/concept/why",
        ] {
            assert!(!excepted(other, "concept/why"), "{other}");
        }
    }

    #[test]
    fn exact_question_references_survive_markdown_and_punctuation() {
        for reference in [
            "concept/why",
            "See concept/why.",
            "See concept/why.yml.",
            "(`concept/why`),",
            "See .yidam/corpus/concept/why.yml.",
            "[why](../../corpus/concept/why.yml)",
            "concept/why-now, then concept/why!",
        ] {
            assert!(excepted(reference, "concept/why"), "{reference}");
        }
    }

    #[test]
    fn a_heading_prefix_or_the_next_section_cannot_license_a_question() {
        for record in [
            "\n## What remains open elsewhere\nconcept/why",
            "\n## What remains open\n##\tNotes\nconcept/why",
            "\n## What remains open\n## Notes\nconcept/why",
            "\n## What remains open\nNothing.\n# Appendix\nconcept/why",
        ] {
            assert!(!excepted(&remains_open(record), "concept/why"), "{record}");
        }
    }

    #[test]
    fn the_exception_reads_only_what_remains_open() {
        let mut a = audit(vec![seated("question/who-appoints", false)]);
        // Named under the wrong heading: `What was resolved` describes a settled past, and a
        // node named there is not a tension left open.
        a.remains_open = String::new();
        assert_eq!(unheld(&[a]).violations.len(), 1);
    }

    /// Partial evidence at the severity that gates is worse than none. A resolution whose
    /// tips cannot all be read is not judged here at all — its sibling says so.
    #[test]
    fn a_resolution_with_an_unreadable_tip_is_not_judged() {
        let mut a = audit(vec![seated("concept/c", false)]);
        a.unreadable_tips = vec!["ma/one@abc1234".into()];
        assert!(unheld(&[a.clone()]).passed());
        let c = unverifiable(&[a]);
        assert_eq!(c.violations.len(), 1);
        assert_eq!(c.severity, Severity::Warn);
        assert!(c.violations[0].detail.contains("ma/one@abc1234"), "{c:?}");
    }

    /// A record naming no tips at all holds nothing against anything. Everything such a
    /// resolution introduced is trivially unheld, and reporting that as a scope violation
    /// would blame the synthesis for a malformed record.
    #[test]
    fn a_record_naming_no_tips_is_unverifiable_rather_than_in_breach() {
        let mut a = audit(vec![seated("concept/c", false)]);
        a.tips = 0;
        assert!(unheld(&[a.clone()]).passed());
        let c = unverifiable(&[a]);
        assert_eq!(c.violations.len(), 1);
        assert!(c.violations[0].detail.contains("names no `tips:`"), "{c:?}");
    }

    /// The reason a thin clone must say which reason. A shallow checkout cannot see what a
    /// resolution changed, and a check that reported nothing there would be indistinguishable
    /// from one that found nothing wrong.
    #[test]
    fn a_record_whose_commit_is_outside_the_clone_is_unverifiable() {
        let mut a = audit(vec![seated("concept/c", false)]);
        a.history_truncated = true;
        assert!(unheld(&[a.clone()]).passed());
        let c = unverifiable(&[a]);
        assert_eq!(c.violations.len(), 1);
        assert!(
            c.violations[0].detail.contains("not in this clone"),
            "{c:?}"
        );
    }

    #[test]
    fn a_resolution_whose_tips_all_read_reports_nothing_unreadable() {
        assert!(unverifiable(&[audit(vec![seated("concept/c", false)])]).passed());
    }

    #[test]
    fn a_repository_with_no_resolutions_reports_nothing() {
        assert!(unheld(&[]).passed());
        assert!(unverifiable(&[]).passed());
    }

    // ── parsing ───────────────────────────────────────────────────────────────

    #[test]
    fn a_node_id_is_its_path_under_the_corpus() {
        assert_eq!(node_id(".yidam/corpus/person/mick.yml"), "person/mick");
        assert_eq!(node_id(".yidam/corpus/person/sub/x.yml"), "person/sub/x");
    }

    /// A path outside the corpus keeps its spelling, so it cannot collide with a node's id.
    #[test]
    fn a_path_outside_the_corpus_is_not_a_node_id() {
        assert_eq!(
            node_id(".yidam/corpusx/person/mick.yml"),
            ".yidam/corpusx/person/mick"
        );
        assert_eq!(node_id("/person/mick.yml"), "/person/mick");
        assert_eq!(node_id(".yidam/catalog/c.md"), ".yidam/catalog/c.md");
    }

    /// Resolved against the declaring file's directory, exactly as the replay and the orphan
    /// checks resolve them — so `../class/x.yml` and `class/x.yml` are one edge here too, and
    /// an edge cannot read as introduced merely because somebody rewrote its path.
    ///
    /// The sibling target is the half that pins the resolution: `../band/napalm.yml` reduces
    /// to the same string with or without the declaring directory, so an edge written that
    /// way proves nothing about whether the directory was consulted at all.
    #[test]
    fn edge_targets_resolve_relative_to_the_declaring_node() {
        let l = links_of(
            ".yidam/corpus/person/mick.yml",
            "class: person\nlinks:\n  - target: ../band/napalm.yml\n    relationship: plays-in\n\
             \x20 - target: keith.yml\n    relationship: plays-with\n",
        );
        assert!(
            l.contains(&("plays-in".into(), ".yidam/corpus/band/napalm.yml".into())),
            "{l:?}"
        );
        assert!(
            l.contains(&("plays-with".into(), ".yidam/corpus/person/keith.yml".into())),
            "{l:?}"
        );
    }

    /// One edge, written two ways. A tip that declared `../concept/b.yml` and a resolution
    /// that writes `b.yml` are saying the same thing, and a check that read the strings would
    /// report the second as introduced.
    #[test]
    fn an_edge_rewritten_relatively_is_the_same_edge() {
        let a = links_of(
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlinks:\n  - target: ../concept/b.yml\n    relationship: rests-on\n",
        );
        let b = links_of(
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlinks:\n  - target: b.yml\n    relationship: rests-on\n",
        );
        assert_eq!(a, b, "the same edge, spelled two ways");
    }

    #[test]
    fn an_unparseable_node_declares_no_edges() {
        assert!(links_of(".yidam/corpus/a/b.yml", "\tnot: [valid").is_empty());
    }

    #[test]
    fn what_remains_open_is_read_to_the_next_heading() {
        let text = "---\nevolution: e\n---\n\n## What was resolved\n\nA thing.\n\n\
                    ## What remains open\n\nWhether `concept/x` belongs.\n\n## Notes\n\nOther.\n";
        let open = remains_open(text);
        assert!(open.contains("concept/x"), "{open:?}");
        assert!(!open.contains("Other"), "{open:?}");
        assert!(!open.contains("A thing"), "{open:?}");
    }

    #[test]
    fn a_record_with_no_open_section_excepts_nothing() {
        assert_eq!(remains_open("## What was resolved\n\nAll of it.\n"), "");
    }

    // ── against a repository ──────────────────────────────────────────────────

    use crate::git::fixture::{commit, git, write};

    fn head(dir: &Path) -> String {
        crate::git::fixture::git_out(dir, &["rev-parse", "--short", "HEAD"])
    }

    /// A repository holding two nodes, with `ma/one` parked at a tip that holds them.
    fn repo() -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        write(root, ".yidam/corpus/concept/a.yml", "class: concept\n");
        write(root, ".yidam/corpus/concept/b.yml", "class: concept\n");
        commit(root, "establish: a and b");
        git(root, &["branch", "ma/one"]);
        let tip = head(root);
        (tmp, tip)
    }

    fn record(tips: &[String], open: &str) -> String {
        let list: String = tips.iter().map(|t| format!("  - {t}\n")).collect();
        format!(
            "---\nevolution: e\ndate: 2026-01-02\ntips:\n{list}---\n\n\
             ## What was resolved\n\nSomething.\n\n## What remains open\n\n{open}\n"
        )
    }

    fn run(root: &Path) -> Checks {
        let data = crate::cmd::sangha::sangha_data(root);
        checks(&audit_repo(root, &data.resolutions))
    }

    // Named apart from the test helper `audit` above, which builds one by hand.
    fn audit_repo(root: &Path, records: &[Resolution]) -> Vec<ScopeAudit> {
        super::audit(root, records)
    }

    const E_RECORD: &str = ".yidam/sangha/resolutions/e.md";
    const OTHER_RECORD: &str = ".yidam/sangha/resolutions/other.md";
    const X_NODE: &str = ".yidam/corpus/concept/x.yml";
    const Y_NODE: &str = ".yidam/corpus/concept/y.yml";
    const X_TEXT: &str = "class: concept\nlabel: an instance with enough common text to detect a rename\nsummary: the second line also survives the move\n";
    const X_LINK: &str = "links:\n  - target: b.yml\n    relationship: asks\n";

    const A_NODE: &str = ".yidam/corpus/concept/a.yml";

    fn incoming_link(target: &str, verb: &str) -> String {
        format!("{X_TEXT}links:\n  - target: {target}\n    relationship: {verb}\n")
    }

    fn settle_incoming(root: &Path, tip: &str) -> Checks {
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        checks
    }

    #[test]
    fn incoming_rename_repairs_a_nested_cross_class_link_without_new_evidence() {
        let (tmp, tip) = repo();
        let root = tmp.path().join("nested");
        write(&root, X_NODE, X_TEXT);
        write(&root, A_NODE, &incoming_link("../concept/x.yml", "asks"));
        commit(&root, "establish: a refers to x");
        git(&root, &["config", "diff.renames", "false"]);
        git(&root, &["rm", X_NODE]);
        write(&root, ".yidam/corpus/other/y.yml", X_TEXT);
        write(&root, A_NODE, &incoming_link("../other/y.yml", "asks"));
        let checks = settle_incoming(&root, &tip);
        assert!(
            checks.resolution_scope_unheld.passed(),
            "{:?}",
            checks.resolution_scope_unheld
        );
    }

    #[test]
    fn incoming_rename_transports_both_endpoints_and_self_links() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, X_NODE, &incoming_link("x.yml", "asks"));
        write(root, A_NODE, &incoming_link("x.yml", "rests-on"));
        commit(root, "establish: a and x refer to x");
        git(root, &["mv", X_NODE, Y_NODE]);
        let moved = ".yidam/corpus/concept/moved.yml";
        git(root, &["mv", A_NODE, moved]);
        write(root, Y_NODE, &incoming_link("y.yml", "asks"));
        write(root, moved, &incoming_link("y.yml", "rests-on"));
        let checks = settle_incoming(root, &tip);
        assert!(
            checks.resolution_scope_unheld.passed(),
            "{:?}",
            checks.resolution_scope_unheld
        );
    }

    #[test]
    fn incoming_rename_still_checks_a_changed_relationship() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, X_NODE, X_TEXT);
        write(root, A_NODE, &incoming_link("x.yml", "asks"));
        commit(root, "establish: a asks x");
        git(root, &["mv", X_NODE, Y_NODE]);
        write(root, A_NODE, &incoming_link("y.yml", "rests-on"));
        let found = settle_incoming(root, &tip)
            .resolution_scope_unheld
            .violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0]
            .detail
            .contains("concept/a -[rests-on]-> concept/y"));
    }

    #[test]
    fn incoming_rename_requires_the_old_target_at_the_declaring_tip() {
        for held in [true, false] {
            let (tmp, _) = repo();
            let root = tmp.path();
            git(root, &["switch", "ma/one"]);
            write(root, A_NODE, &incoming_link("x.yml", "asks"));
            if held {
                write(root, X_NODE, X_TEXT);
            }
            commit(root, "open: declare the edge");
            let tip = head(root);
            git(root, &["switch", "main"]);
            write(root, X_NODE, X_TEXT);
            commit(root, "establish: x without the edge");
            git(root, &["mv", X_NODE, Y_NODE]);
            write(root, A_NODE, &incoming_link("y.yml", "asks"));
            let found = settle_incoming(root, &tip)
                .resolution_scope_unheld
                .violations;
            assert_eq!(found.len(), usize::from(!held), "{found:?}");
        }
    }

    #[test]
    fn incoming_rename_inherited_from_one_parent_needs_no_second_record() {
        for (base, other) in [("main", "side"), ("side", "main")] {
            let (tmp, _) = repo();
            let root = tmp.path();
            write(root, X_NODE, X_TEXT);
            commit(root, "establish: x");
            git(root, &["switch", "-c", "side"]);
            git(root, &["mv", X_NODE, Y_NODE]);
            commit(root, "rename: x to y");
            git(root, &["switch", "main"]);
            write(root, A_NODE, &incoming_link("x.yml", "asks"));
            commit(root, "revise: link to x");
            git(root, &["switch", base]);
            git(root, &["merge", "--no-ff", "--no-commit", other]);
            write(root, A_NODE, &incoming_link("y.yml", "asks"));
            commit(root, "resolve: repair the incoming link");
            let warnings = run(root).resolution_scope_unverifiable.violations;
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }

    #[test]
    fn incoming_rename_cannot_transport_a_link_to_a_draft() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, "draft.yml", X_TEXT);
        write(root, A_NODE, &incoming_link("../../../draft.yml", "asks"));
        commit(root, "revise: refer to draft");
        git(root, &["mv", "draft.yml", Y_NODE]);
        write(root, A_NODE, &incoming_link("y.yml", "asks"));
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "See `concept/y`."),
        );
        commit(root, "resolve: e");
        let found = run(root).resolution_scope_unheld.violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].detail.contains("concept/a -[asks]-> concept/y"));
    }

    #[test]
    fn incoming_rename_keeps_distinct_nodes_at_the_tip_separate() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "ma/one"]);
        write(root, A_NODE, &incoming_link("x.yml", "asks"));
        write(root, X_NODE, X_TEXT);
        write(root, Y_NODE, "class: concept\nlabel: distinct\n");
        commit(root, "open: the elector distinguishes x and y");
        let tip = head(root);
        git(root, &["switch", "main"]);
        write(root, X_NODE, X_TEXT);
        commit(root, "establish: x");
        git(root, &["mv", X_NODE, Y_NODE]);
        write(root, A_NODE, &incoming_link("y.yml", "asks"));
        let found = settle_incoming(root, &tip)
            .resolution_scope_unheld
            .violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].detail.contains("concept/a -[asks]-> concept/y"));
    }

    #[test]
    fn incoming_rename_cannot_rewrite_the_other_parents_edge() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, X_NODE, X_TEXT);
        commit(root, "establish: x");
        git(root, &["switch", "-c", "side"]);
        write(root, Y_NODE, X_TEXT);
        write(root, A_NODE, &incoming_link("x.yml", "asks"));
        commit(root, "establish: y beside x and a link only to x");
        git(root, &["switch", "main"]);
        merge_ours(root);
        git(root, &["mv", X_NODE, Y_NODE]);
        write(root, A_NODE, &incoming_link("y.yml", "asks"));
        // Relative to main this looks like a rename. Relative to side the
        // target already existed and the relationship really changed.
        let found = settle_incoming(root, &tip)
            .resolution_scope_unheld
            .violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].detail.contains("concept/a -[asks]-> concept/y"));
    }

    #[test]
    fn incoming_rename_cannot_collapse_targets_that_coexisted_in_any_parent() {
        for edit_target in [false, true] {
            let (tmp, _) = repo();
            let root = tmp.path();
            write(root, X_NODE, X_TEXT);
            write(root, A_NODE, &incoming_link("x.yml", "asks"));
            commit(root, "establish: a asks x");
            let tip = head(root);
            git(root, &["branch", "-f", "ma/one", &tip]);
            git(root, &["switch", "-c", "side"]);
            write(root, Y_NODE, X_TEXT);
            commit(root, "establish: y beside x");
            git(root, &["switch", "main"]);
            git(root, &["merge", "--no-ff", "--no-commit", "side"]);
            git(root, &["rm", X_NODE]);
            if edit_target {
                write(root, Y_NODE, &format!("{X_TEXT}extra: revised\n"));
            }
            write(root, A_NODE, &incoming_link("y.yml", "asks"));
            let found = settle_incoming(root, &tip)
                .resolution_scope_unheld
                .violations;
            let diff = crate::git::fixture::git_out(
                root,
                &["diff-tree", "-r", "-M", "--name-status", "HEAD^1", "HEAD"],
            );
            assert!(
                diff.lines()
                    .any(|line| line.starts_with('R') && line.ends_with(Y_NODE)),
                "{diff}"
            );
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].detail.contains("concept/a -[asks]-> concept/y"));
        }
    }

    #[test]
    fn incoming_rename_summary_edit_does_not_introduce_a_previously_dangling_link() {
        for edit_summary in [false, true] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            write(root, X_NODE, X_TEXT);
            let link = incoming_link("y.yml", "asks");
            write(root, A_NODE, &link);
            commit(root, "revise: a already names the future target");
            git(root, &["mv", X_NODE, Y_NODE]);
            if edit_summary {
                write(
                    root,
                    A_NODE,
                    &link.replace("the second line also survives the move", "revised"),
                );
            }
            let checks = settle_incoming(root, &tip);
            assert!(
                checks.resolution_scope_unheld.passed(),
                "{:?}",
                checks.resolution_scope_unheld
            );
        }
    }

    /// Characterize the limit of Git similarity. A shared template can make
    /// a replacement look like a move even when the subject changed entirely.
    #[test]
    fn incoming_rename_similarity_can_pair_unrelated_instances() {
        for shared_template in [true, false] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            let template = "class: concept\nkind: site\nstatus: published item\n";
            write(
                root,
                X_NODE,
                &format!("{template}label: North Bridge\nsummary: spans a river\n"),
            );
            write(root, A_NODE, &incoming_link("x.yml", "asks"));
            commit(root, "establish: a asks about a bridge");
            git(root, &["rm", X_NODE]);
            let header = if shared_template {
                template
            } else {
                "class: concept\n"
            };
            write(
                root,
                Y_NODE,
                &format!("{header}label: Old Mill\nsummary: grinds grain\n"),
            );
            write(root, A_NODE, &incoming_link("y.yml", "asks"));
            let found = settle_incoming(root, &tip)
                .resolution_scope_unheld
                .violations;
            let diff = crate::git::fixture::git_out(
                root,
                &["diff-tree", "-r", "-M", "--name-status", "HEAD^", "HEAD"],
            );
            let paired = diff
                .lines()
                .any(|line| line.starts_with('R') && line.ends_with(Y_NODE));
            assert_eq!(paired, shared_template, "{diff}");
            if paired {
                assert!(found.is_empty(), "{found:?}");
            } else {
                assert_eq!(found.len(), 1, "{found:?}");
                assert!(found[0].detail.contains("1 edge(s)"));
            }
        }
    }

    fn assert_subject_rename(root: &Path, parent: &str) {
        let diff = crate::git::fixture::git_out(
            root,
            &["diff-tree", "-r", "-M", "--name-status", parent, "HEAD"],
        );
        assert!(
            diff.lines()
                .any(|line| line.starts_with('R')
                    && line.ends_with(&format!("\t{X_NODE}\t{Y_NODE}"))),
            "{diff}"
        );
    }

    #[test]
    fn outgoing_rename_keeps_subjects_distinct_if_any_parent_held_both() {
        for reverse in [false, true] {
            let (tmp, _) = repo();
            let root = tmp.path();
            let linked = format!("{X_TEXT}{X_LINK}");
            write(root, X_NODE, &linked);
            commit(root, "establish: x asks b");
            let tip = head(root);
            git(root, &["branch", "-f", "ma/one", &tip]);
            git(root, &["switch", "-c", "side"]);
            write(root, Y_NODE, X_TEXT);
            commit(root, "establish: y beside x");
            git(root, &["switch", "main"]);
            write(root, "main.md", "main");
            commit(root, "revise: main");
            let (other, parent) = if reverse {
                git(root, &["switch", "side"]);
                ("main", "HEAD^2")
            } else {
                ("side", "HEAD^1")
            };
            git(root, &["merge", "--no-ff", "--no-commit", other]);
            git(root, &["rm", X_NODE]);
            write(root, Y_NODE, &linked);
            let found = settle_incoming(root, &tip)
                .resolution_scope_unheld
                .violations;
            assert_subject_rename(root, parent);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].detail.contains("concept/y -[asks]-> concept/b"));
        }
    }

    fn outgoing_witness(old: Option<&str>, new: Option<&str>) -> Check {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, X_NODE, X_TEXT);
        commit(root, "establish: x");
        git(root, &["switch", "ma/one"]);
        if let Some(text) = old {
            write(root, X_NODE, text);
        }
        if let Some(text) = new {
            write(root, Y_NODE, text);
        }
        commit(root, "establish: elector position");
        let tip = head(root);
        git(root, &["switch", "main"]);
        git(root, &["mv", X_NODE, Y_NODE]);
        write(root, Y_NODE, &format!("{X_TEXT}{X_LINK}"));
        let check = settle_incoming(root, &tip).resolution_scope_unheld;
        assert_subject_rename(root, "HEAD^1");
        check
    }

    #[test]
    fn outgoing_rename_cannot_borrow_an_edge_from_a_distinct_subject_at_the_tip() {
        let linked = format!("{X_TEXT}{X_LINK}");
        let found = outgoing_witness(Some(&linked), Some(X_TEXT)).violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].detail.contains("concept/y -[asks]-> concept/b"));
    }

    #[test]
    fn outgoing_rename_accepts_an_exact_subject_at_the_tip() {
        let linked = format!("{X_TEXT}{X_LINK}");
        for old in [None, Some(X_TEXT)] {
            let check = outgoing_witness(old, Some(&linked));
            assert!(check.passed(), "{check:?}");
        }
    }

    #[test]
    fn outgoing_rename_accepts_the_old_subject_only_with_the_same_relationship() {
        let check = outgoing_witness(Some(&format!("{X_TEXT}{X_LINK}")), None);
        assert!(check.passed(), "{check:?}");
        let changed = outgoing_witness(Some(&incoming_link("b.yml", "answers")), None);
        assert_eq!(changed.violations.len(), 1, "{changed:?}");
    }

    fn merge_ours(root: &Path) {
        git(
            root,
            &["merge", "--no-ff", "-s", "ours", "--no-commit", "side"],
        );
    }

    #[test]
    fn merge_review_similarity_to_a_deleted_node_cannot_supply_a_node_or_edge() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, X_NODE, &format!("{X_TEXT}{X_LINK}"));
        commit(root, "establish: x");
        git(root, &["branch", "side"]);
        git(root, &["rm", X_NODE]);
        commit(root, "withdraw: x");
        git(root, &["switch", "side"]);
        write(root, "side.md", "side");
        commit(root, "revise: side");
        git(root, &["switch", "main"]);
        merge_ours(root);
        write(root, Y_NODE, &format!("{X_TEXT}{X_LINK}extra: new\n"));
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let diff = crate::git::fixture::git_out(
            root,
            &["diff-tree", "-r", "-M", "--name-status", "HEAD^2", "HEAD"],
        );
        assert!(
            diff.lines()
                .any(|l| l.starts_with('R') && l.ends_with(Y_NODE)),
            "{diff}"
        );
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let found = checks.resolution_scope_unheld.violations;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].detail.contains("seats `concept/y`") && found[0].detail.contains("1 edge(s)")
        );
    }

    #[test]
    fn merge_review_elector_can_hold_an_edge_at_the_other_parent_path() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, X_NODE, X_TEXT);
        commit(root, "establish: x");
        git(root, &["switch", "-c", "side"]);
        git(root, &["mv", X_NODE, Y_NODE]);
        commit(root, "rename: x to y");
        git(root, &["switch", "ma/one"]);
        write(root, X_NODE, &format!("{X_TEXT}{X_LINK}"));
        commit(root, "revise: hold an edge on x");
        let tip = head(root);
        git(root, &["switch", "main"]);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
        write(root, Y_NODE, &format!("{X_TEXT}{X_LINK}"));
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(
            checks.resolution_scope_unheld.passed(),
            "{:?}",
            checks.resolution_scope_unheld
        );
    }

    #[test]
    fn merge_review_clean_auto_merge_of_the_same_node_needs_no_second_record() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        let base = "class: concept\nlabel: before\nfirst: 1\nsecond: 2\nthird: 3\nsummary: old\n";
        write(root, a, base);
        commit(root, "revise: prepare a");
        git(root, &["switch", "-c", "side"]);
        write(root, a, &base.replace("old", "new"));
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");
        let original = full_head(root);
        git(root, &["switch", "main"]);
        write(root, a, &base.replace("before", "after"));
        commit(root, "revise: change label");
        git(root, &["merge", "--no-ff", "-m", "resolve: e", "side"]);
        assert_eq!(adding_commits(root).unwrap().get(E_RECORD), Some(&original));
        assert!(run(root).resolution_scope_unverifiable.passed());
    }

    #[test]
    fn merge_review_move_of_a_record_unique_to_main_keeps_its_settlement() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "-c", "side"]);
        write(root, "side.md", "side");
        commit(root, "revise: side");
        git(root, &["switch", "main"]);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");
        let original = full_head(root);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
        git(root, &["mv", E_RECORD, OTHER_RECORD]);
        write(root, Y_NODE, X_TEXT);
        commit(root, "rename: move record during integration");
        assert_eq!(
            adding_commits(root).unwrap().get(OTHER_RECORD),
            Some(&original)
        );
        assert!(run(root).resolution_scope_unheld.passed());
    }

    fn provenance(root: &Path) -> Check {
        tip_unreachable(root, &audit_repo(root, &[]))
    }

    #[test]
    fn tip_provenance_batches_history_by_elector() {
        let refs = HashMap::from([
            (
                "ma/one".to_string(),
                BTreeSet::from(["aaaa".to_string(), "bbbb".to_string()]),
            ),
            ("ma/two".to_string(), BTreeSet::from(["cccc".to_string()])),
            ("ma/three".to_string(), BTreeSet::from(["dddd".to_string()])),
        ]);
        let mut audits = Vec::new();
        for i in 0..70 {
            let mut a = audit(vec![]);
            let hash = format!("{i:04}");
            for branch in ["ma/one", "ma/two", "ma/missing"] {
                a.resolved_tips
                    .insert(format!("{branch}@{hash}"), hash.clone());
            }
            a.resolved_tips
                .insert("ma/three@dddd".into(), "dddd".into());
            audits.push(a);
        }
        let mut calls = 0;
        let missing = unreachable_commits(&audits, &refs, |heads| {
            calls += 1;
            if heads == &refs["ma/two"] {
                return None;
            }
            assert_eq!(heads, &refs["ma/one"]);
            Some((0..69).map(|i| format!("{i:04}\n")).collect())
        });
        assert_eq!(calls, 2);
        assert_eq!(
            missing,
            HashMap::from([("ma/one", HashSet::from(["0069"]))])
        );
    }

    #[test]
    fn tip_provenance_warns_without_disabling_the_scope_gate() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-c", "draft"]);
        write(root, X_NODE, X_TEXT);
        commit(root, "establish: draft x");
        let tip = head(root);
        git(root, &["switch", "main"]);
        write(root, X_NODE, X_TEXT);
        write(root, Y_NODE, X_TEXT);
        let citation = format!("ma/one@{tip}");
        write(
            root,
            E_RECORD,
            &record(&[citation.clone(), citation.clone()], "Nothing."),
        );
        commit(root, "resolve: e");
        let warning = provenance(root);
        assert_eq!(warning.severity, Severity::Warn);
        assert_eq!(warning.violations.len(), 1);
        assert_eq!(warning.violations[0].node, E_RECORD);
        assert!(warning.violations[0].detail.contains(&citation));
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let errors = checks.resolution_scope_unheld.violations;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].detail.contains("concept/y"));
        // Rewriting and then deleting the record cannot replace the original reference.
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{}", head(root))], "Nothing."),
        );
        commit(root, "revise: change citation");
        assert_eq!(provenance(root).violations, warning.violations);
        git(root, &["rm", E_RECORD]);
        commit(root, "withdraw: remove record");
        assert_eq!(provenance(root).violations, warning.violations);
        // An elector can advance after the review, including through a merge.
        git(root, &["switch", "ma/one"]);
        commit(root, "revise: independent work");
        git(root, &["merge", "--no-ff", "-m", "adopt: draft", "draft"]);
        git(root, &["switch", "main"]);
        assert!(provenance(root).passed());
    }

    #[test]
    fn tip_provenance_requires_an_exact_local_or_tracking_ref() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let branch = "ma/team/two";
        let citation = format!("{branch}@{tip}");
        let nested = root.join("nested");
        write(&nested, E_RECORD, &record(&[citation], "Nothing."));
        commit(root, "resolve: e");
        git(root, &["switch", "--orphan", "unrelated"]);
        commit(root, "establish: other history");
        git(root, &["switch", "main"]);
        git(root, &["tag", branch, "unrelated"]);
        git(root, &["branch", "other/ma/team/two", "unrelated"]);
        git(root, &["branch", "ma/team/twos", "unrelated"]);
        assert!(provenance(&nested).passed());
        git(root, &["remote", "add", "team/upstream", "."]);
        let remote = "refs/remotes/team/upstream/ma/team/two";
        git(root, &["update-ref", remote, "unrelated"]);
        assert_eq!(provenance(&nested).violations.len(), 1);
        git(root, &["branch", branch, &tip]);
        assert!(provenance(&nested).passed());
        git(root, &["update-ref", "refs/heads/ma/team/two", "unrelated"]);
        assert_eq!(provenance(&nested).violations.len(), 1);
        // Only the tracking history contains the tip, below its head.
        git(root, &["update-ref", remote, "main"]);
        assert!(provenance(&nested).passed());
    }

    #[test]
    fn tip_provenance_missing_ref_does_not_hide_single_branch_errors() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, X_NODE, X_TEXT);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let clone = tempfile::tempdir().unwrap();
        let url = format!("file://{}", root.display());
        git(
            clone.path(),
            &["clone", "--single-branch", "--branch", "main", &url, "."],
        );
        assert!(provenance(clone.path()).passed());
        let checks = run(clone.path());
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn tip_provenance_git_failure_is_not_a_negative_ancestry_answer() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "ma/one"]);
        commit(root, "revise: advance");
        git(root, &["switch", "main"]);
        write(root, X_NODE, X_TEXT);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        crate::git::fixture::lose(root, "ma/one");
        assert!(provenance(root).passed());
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn tip_provenance_skips_unreadable_tips_and_shallow_history() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "ma/one"]);
        commit(root, "revise: one");
        commit(root, "revise: two");
        git(root, &["switch", "main"]);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let clone = tempfile::tempdir().unwrap();
        let url = format!("file://{}", root.display());
        git(
            clone.path(),
            &[
                "clone",
                "--depth",
                "2",
                "--no-single-branch",
                "--branch",
                "main",
                &url,
                ".",
            ],
        );
        assert!(run(clone.path()).resolution_scope_unverifiable.passed());
        assert!(provenance(clone.path()).passed());
        write(
            root,
            OTHER_RECORD,
            &record(&["ma/one@bad".into(), "ma/one@0000000".into()], "Nothing."),
        );
        commit(root, "resolve: unreadable");
        assert!(!run(root).resolution_scope_unverifiable.passed());
        assert!(provenance(root).passed());
    }

    #[test]
    fn omitted_prose_record_retains_its_original_baseline() {
        for split in [false, true] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            git(root, &["branch", "side"]);
            write(root, A_NODE, X_TEXT);
            let text = record(&[format!("ma/one@{tip}")], "Nothing.");
            if !split {
                write(root, E_RECORD, &text);
            }
            commit(root, "resolve: e");
            let original = full_head(root);
            if split {
                write(root, E_RECORD, &text);
                commit(root, "revise: record");
            }
            git(root, &["switch", "side"]);
            commit(root, "revise: other work");
            git(root, &["switch", "main"]);
            merge_ours(root);
            git(root, &["rm", E_RECORD]);
            commit(root, "revise: integrate");
            assert!(run(root).resolution_scope_unverifiable.passed());
            write(root, E_RECORD, &text);
            commit(root, "revise: restore");
            assert_eq!(adding_commits(root).unwrap().get(E_RECORD), Some(&original));
        }
    }

    fn integrate_part(root: &Path, tip: &str) -> String {
        git(root, &["switch", "-c", "side"]);
        write(root, X_NODE, X_TEXT);
        write(root, Y_NODE, X_TEXT);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let original = full_head(root);
        git(root, &["switch", "main"]);
        merge_ours(root);
        write(root, X_NODE, X_TEXT);
        commit(root, "revise: keep x");
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
        original
    }

    #[test]
    fn omitted_second_merge_rechecks_each_contribution() {
        for mode in ["reject", "independent", "accept"] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            git(root, &["branch", "release"]);
            integrate_part(root, &tip);
            git(root, &["switch", "release"]);
            if mode == "independent" {
                write(root, X_NODE, X_TEXT);
                commit(root, "establish: independent x");
            }
            git(
                root,
                &["merge", "--no-ff", "--no-commit", "-s", "ours", "main"],
            );
            if mode == "accept" {
                write(root, X_NODE, X_TEXT);
            }
            commit(root, "revise: release");
            assert_eq!(
                audit_repo(root, &[]).len(),
                usize::from(mode == "accept"),
                "{mode}"
            );
        }
    }

    #[test]
    fn omitted_new_settlement_does_not_replace_or_borrow_the_draft() {
        for path in [E_RECORD, OTHER_RECORD] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            integrate_part(root, &tip);
            let later = head(root);
            write(
                root,
                path,
                &record(&[format!("ma/one@{later}")], "Nothing."),
            );
            write(root, Y_NODE, X_TEXT);
            commit(root, "resolve: e");
            assert_eq!(
                adding_commits(root).unwrap().get(path),
                Some(&full_head(root))
            );
            let audits = audit_repo(root, &[]);
            assert_eq!(audits.len(), 2, "{audits:?}");
            assert_eq!(unheld(&audits).violations.len(), 2);
            assert!(audits
                .iter()
                .any(|a| a.introduced.iter().any(|i| i.node == "concept/y")));
        }
    }

    #[test]
    fn omitted_restoration_rechecks_reintroduced_items() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let original = integrate_part(root, &tip);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        write(root, Y_NODE, X_TEXT);
        commit(root, "synthesize: restore e and y");
        assert_eq!(adding_commits(root).unwrap().get(E_RECORD), Some(&original));
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 2);
    }

    #[test]
    fn omitted_rename_follows_the_node_and_both_edge_endpoints() {
        for during in [false, true] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            git(root, &["switch", "-c", "side"]);
            write(root, X_NODE, &format!("{X_TEXT}{X_LINK}"));
            write(root, A_NODE, &incoming_link("x.yml", "sees"));
            write(
                root,
                E_RECORD,
                &record(&[format!("ma/one@{tip}")], "Nothing."),
            );
            commit(root, "resolve: e");
            if during {
                git(root, &["switch", "main"]);
                git(root, &["merge", "--no-ff", "--no-commit", "side"]);
            }
            git(root, &["mv", X_NODE, Y_NODE]);
            write(root, A_NODE, &incoming_link("y.yml", "sees"));
            if !during {
                commit(root, "rename: move x");
                git(root, &["switch", "main"]);
                git(root, &["merge", "--no-ff", "--no-commit", "side"]);
            }
            std::fs::remove_file(root.join(E_RECORD)).unwrap();
            commit(root, "revise: integrate");
            let audits = audit_repo(root, &[]);
            assert_eq!(audits.len(), 1);
            assert_eq!(audits[0].introduced.len(), 3, "{audits:?}");
            assert_eq!(unheld(&audits).violations.len(), 1);
        }
    }

    #[test]
    fn omitted_invalid_yaml_defers_edge_until_repair() {
        for kept in [true, false] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            git(root, &["switch", "-c", "side"]);
            let linked = incoming_link("b.yml", "asks");
            write(root, A_NODE, &linked);
            write(
                root,
                E_RECORD,
                &record(&[format!("ma/one@{tip}")], "Nothing."),
            );
            commit(root, "resolve: e");
            git(root, &["switch", "main"]);
            merge_ours(root);
            write(root, A_NODE, "links: [");
            commit(root, "revise: incomplete merge");
            let checks = run(root);
            assert!(checks.resolution_scope_unheld.passed());
            assert!(!checks.resolution_scope_unverifiable.passed());
            write(root, A_NODE, if kept { &linked } else { X_TEXT });
            commit(root, "revise: repair");
            let checks = run(root);
            assert!(checks.resolution_scope_unverifiable.passed());
            assert_eq!(
                checks.resolution_scope_unheld.violations.len(),
                usize::from(kept)
            );
        }
    }

    #[test]
    fn omitted_record_only_keeps_the_contributions_unique_to_its_parent() {
        for reverse in [false, true] {
            for keep in ["node", "edge", "neither", "already-held", "different-verb"] {
                let (tmp, tip) = repo();
                let root = tmp.path();
                let text = record(&[format!("ma/one@{tip}")], "Nothing.");
                let edge = incoming_link("b.yml", "asks");
                git(root, &["switch", "-c", "side"]);
                write(root, X_NODE, X_TEXT);
                write(root, A_NODE, &edge);
                write(root, E_RECORD, &text);
                commit(root, "resolve: e");
                let settled = full_head(root);
                git(root, &["switch", "main"]);
                if keep == "already-held" {
                    write(root, X_NODE, X_TEXT);
                    write(root, A_NODE, &edge);
                }
                commit(root, "establish: independent baseline");
                let other = if reverse {
                    git(root, &["switch", "side"]);
                    "main"
                } else {
                    "side"
                };
                git(root, &["merge", "--no-ff", "--no-commit", other]);
                std::fs::remove_file(root.join(E_RECORD)).unwrap();
                if !matches!(keep, "node" | "already-held") {
                    std::fs::remove_file(root.join(X_NODE)).unwrap();
                }
                if matches!(keep, "node" | "neither") {
                    write(root, A_NODE, "class: concept\n");
                } else if keep == "different-verb" {
                    write(root, A_NODE, &incoming_link("b.yml", "avoids"));
                } else {
                    write(root, A_NODE, &incoming_link("./b.yml", "asks"));
                }
                commit(root, "revise: integrate selected changes");
                let audits = audit_repo(root, &[]);
                let survives = matches!(keep, "node" | "edge");
                assert_eq!(
                    audits.len(),
                    usize::from(survives),
                    "{keep} reverse={reverse}: {audits:?}"
                );
                if survives {
                    assert_eq!(audits[0].introduced.len(), 1);
                    assert_eq!(audits[0].introduced[0].edge.is_some(), keep == "edge");
                    assert_eq!(unheld(&audits).violations.len(), 1);
                }
                write(root, E_RECORD, &text);
                commit(root, "revise: supply the record");
                let expected = if survives { settled } else { full_head(root) };
                assert_eq!(adding_commits(root).unwrap().get(E_RECORD), Some(&expected));
                assert_eq!(
                    run(root).resolution_scope_unheld.violations.len(),
                    usize::from(survives)
                );
            }
        }
    }

    #[test]
    fn omitted_record_keeps_a_nested_split_settlement_through_an_octopus_merge() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        git(root, &["switch", "-c", "side"]);
        write(&nested, X_NODE, X_TEXT);
        write(&nested, Y_NODE, X_TEXT);
        commit(root, "resolve: e");
        let settled = full_head(root);
        write(
            &nested,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "revise: record");
        git(root, &["switch", "-c", "third", "main"]);
        write(&nested, Y_NODE, X_TEXT);
        commit(root, "establish: y independently");
        git(root, &["switch", "main"]);
        git(
            root,
            &[
                "merge",
                "--no-ff",
                "--no-commit",
                "-s",
                "ours",
                "side",
                "third",
            ],
        );
        write(&nested, X_NODE, X_TEXT);
        write(&nested, Y_NODE, X_TEXT);
        commit(root, "resolve: integrate");
        assert_eq!(
            adding_commits(&nested).unwrap().get(E_RECORD),
            Some(&settled)
        );
        let audits = audit_repo(&nested, &[]);
        assert_eq!(audits.len(), 1, "{audits:?}");
        assert_eq!(audits[0].introduced.len(), 1);
        assert_eq!(audits[0].introduced[0].node, "concept/x");
    }

    #[test]
    fn merge_review_rejected_draft_cannot_settle_a_later_record() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "-c", "side"]);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "See `concept/y`."),
        );
        write(root, X_NODE, X_TEXT);
        commit(root, "synthesize: draft");
        git(root, &["switch", "main"]);
        merge_ours(root);
        commit(root, "revise: reject draft");
        assert!(run(root).resolution_scope_unheld.passed());
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        write(root, Y_NODE, X_TEXT);
        commit(root, "resolve: e");
        assert_eq!(
            adding_commits(root).unwrap().get(E_RECORD),
            Some(&full_head(root))
        );
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(checks.resolution_scope_unheld.violations[0]
            .detail
            .contains("concept/y"));
    }

    #[test]
    fn merge_review_rejected_deletion_cannot_turn_a_copy_into_a_move() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        write(root, E_RECORD, &text);
        commit(root, "synthesize: e");
        git(root, &["switch", "-c", "side"]);
        git(root, &["rm", E_RECORD]);
        commit(root, "retire: remove record");
        git(root, &["switch", "main"]);
        merge_ours(root);
        commit(root, "revise: keep record");
        write(root, OTHER_RECORD, &text);
        write(root, Y_NODE, X_TEXT);
        commit(root, "resolve: copy");
        assert_eq!(
            adding_commits(root).unwrap().get(OTHER_RECORD),
            Some(&full_head(root))
        );
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn merge_review_inherited_record_does_not_license_a_new_edge() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "-c", "side"]);
        write(
            root,
            E_RECORD,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");
        git(root, &["switch", "main"]);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
        write(
            root,
            ".yidam/corpus/concept/a.yml",
            &format!("class: concept\n{X_LINK}"),
        );
        commit(root, "resolve: add an edge");
        let warnings = run(root).resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].detail.contains(&full_head(root)));
    }

    #[test]
    fn merge_review_incoming_record_and_a_copy_have_distinct_settlements() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        git(root, &["switch", "-c", "side"]);
        write(root, OTHER_RECORD, &text);
        commit(root, "synthesize: e");
        let original = full_head(root);
        git(root, &["switch", "main"]);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
        write(root, E_RECORD, &text);
        write(root, Y_NODE, X_TEXT);
        commit(root, "resolve: independent copy");
        let adds = adding_commits(root).unwrap();
        assert_eq!(adds.get(OTHER_RECORD), Some(&original));
        assert_eq!(adds.get(E_RECORD), Some(&full_head(root)));
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
    }

    fn begin_merge(root: &Path, base: &str) {
        git(root, &["switch", "-q", "-c", "side"]);
        write(root, "side.md", "Side work");
        commit(root, "revise: side work");
        git(root, &["switch", "-q", base]);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
    }

    #[test]
    fn merge_settlement_reports_only_the_node_and_edge_neither_parent_held() {
        use std::fmt::Write as _;

        let (tmp, tip) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        let file = ".yidam/sangha/resolutions/e.md";
        let links = |verbs: &[&str]| {
            let mut text = String::from("class: concept\nlinks:\n");
            for verb in verbs {
                let _ = writeln!(text, "  - target: b.yml\n    relationship: {verb}");
            }
            text
        };
        git(root, &["switch", "-q", "-c", "side"]);
        write(root, a, &links(&["asks"]));
        write(root, ".yidam/corpus/concept/right.yml", "class: concept\n");
        commit(root, "revise: right parent");
        git(root, &["switch", "-q", "main"]);
        write(root, a, &links(&["rests-on"]));
        write(root, ".yidam/corpus/concept/left.yml", "class: concept\n");
        commit(root, "revise: left parent");
        // Resolve the divergent versions of a explicitly, without invoking a merge driver.
        git(root, &["merge", "-s", "ours", "--no-commit", "side"]);
        write(root, a, &links(&["asks", "rests-on", "extends"]));
        write(root, ".yidam/corpus/concept/right.yml", "class: concept\n");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(
            checks.resolution_scope_unverifiable.passed(),
            "{:?}",
            checks.resolution_scope_unverifiable
        );
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings
            .iter()
            .any(|v| v.detail.contains("concept/a -[extends]-> concept/b")));
        assert!(findings
            .iter()
            .any(|v| v.detail.contains("seats `concept/c`")));
        assert_eq!(
            adding_commits(root).unwrap().get(file),
            Some(&full_head(root))
        );
    }

    #[test]
    fn merge_settlement_survives_record_deletion_in_a_nested_corpus() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        let file = ".yidam/sangha/resolutions/e.md";
        begin_merge(root, "main");
        write(&nested, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            &nested,
            file,
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        write(root, ".yidam/corpus/concept/outer.yml", "class: concept\n");
        commit(root, "synthesize: e");
        std::fs::remove_file(nested.join(file)).unwrap();
        commit(root, "retire: remove the record");

        let checks = run(&nested);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("seats `concept/c`"));
    }

    #[test]
    fn merge_settlement_without_a_record_warns_until_its_unique_split_child() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        begin_merge(root, "main");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "resolve: e");
        let merge = full_head(root);
        let warnings = run(root).resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].detail.contains(&merge));

        let file = ".yidam/sangha/resolutions/e.md";
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "record: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
        assert_eq!(adding_commits(root).unwrap().get(file), Some(&merge));
    }

    #[test]
    fn merge_settlement_inherited_from_a_side_branch_stays_at_its_original_commit() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        git(root, &["switch", "-q", "-c", "side"]);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "resolve: e");
        let original = full_head(root);
        git(root, &["switch", "-q", "main"]);
        git(root, &["merge", "--no-ff", "--no-commit", "side"]);
        commit(root, "resolve: integrate existing work");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
        assert_eq!(adding_commits(root).unwrap().get(file), Some(&original));
    }

    #[test]
    fn merge_settlement_deleted_before_integration_still_has_reachable_evidence() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        git(root, &["switch", "-q", "-c", "work"]);
        begin_merge(root, "work");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "synthesize: e");
        std::fs::remove_file(root.join(file)).unwrap();
        commit(root, "retire: delete before integration");
        git(root, &["switch", "-q", "main"]);
        git(root, &["merge", "--no-ff", "--no-commit", "work"]);
        commit(root, "revise: integrate the settlement");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn merge_settlement_counts_a_third_parent_and_keeps_its_existing_node() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "-c", "second"]);
        write(root, "second.md", "Second");
        commit(root, "revise: second parent");
        git(root, &["switch", "-q", "-c", "third", "main"]);
        let d = ".yidam/corpus/concept/d.yml";
        write(root, d, "class: concept\n");
        commit(root, "establish: third parent holds d");
        git(root, &["switch", "-q", "main"]);
        write(root, "first.md", "First");
        commit(root, "revise: first parent");
        git(
            root,
            &["merge", "--no-ff", "--no-commit", "second", "third"],
        );
        write(root, d, "class: concept\nlabel: D\n");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("seats `concept/c`"));
    }

    /// The whole check, end to end, on the case the measured corpus produced three times.
    #[test]
    fn a_resolution_seating_a_node_no_tip_holds_is_caught() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unreadable,
        } = run(root);
        assert!(unreadable.passed(), "{unreadable:?}");
        assert_eq!(unheld.violations.len(), 1, "{unheld:?}");
        assert!(
            unheld.violations[0].detail.contains("concept/c"),
            "{}",
            unheld.violations[0].detail
        );
    }

    /// The same resolution, against a tip that already holds the node. This is the arm that
    /// makes the check a check rather than "did a resolution add a file".
    #[test]
    fn a_node_standing_at_the_tip_is_held() {
        let (tmp, _) = repo();
        let root = tmp.path();
        // The elector authors it on their own branch; the tip recorded is that commit.
        git(root, &["switch", "-q", "ma/one"]);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "open: c, on my own branch");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);

        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert!(unheld.passed(), "{unheld:?}");
    }

    fn position_record(tips: &[String], positions: &str) -> String {
        record(tips, "Nothing.").replace("tips:", &format!("positions:{positions}\ntips:"))
    }

    #[test]
    fn only_the_original_record_can_select_position_witnesses() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "ma/one"]);
        write(
            root,
            &format!("{POSITIONS}/one-reading.md"),
            "See concept/listed.",
        );
        write(
            root,
            &format!("{POSITIONS}/one-e.md"),
            "See concept/unlisted.",
        );
        write(
            root,
            &format!("{POSITIONS}/README.md"),
            "See concept/example.",
        );
        commit(root, "open: record positions");
        let tips = [format!("ma/one@{}", head(root))];
        git(root, &["switch", "-q", "main"]);
        for node in ["listed", "unlisted", "example"] {
            write(
                root,
                &format!(".yidam/corpus/concept/{node}.yml"),
                "class: concept\n",
            );
        }
        let file = ".yidam/sangha/resolutions/e.md";
        write(
            root,
            file,
            &position_record(&tips, " positions/one-reading.md"),
        );
        commit(root, "resolve: e");
        write(root, file, &position_record(&tips, " positions/one-e.md"));
        commit(root, "revise: change the reading list");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 2, "{findings:?}");
        for id in ["concept/unlisted", "concept/example"] {
            assert!(findings.iter().any(|v| v.detail.contains(id)), "{id}");
        }
    }

    #[test]
    fn a_transported_position_cannot_witness_for_its_author() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "-c", "ma/one-two"]);
        write(
            root,
            &format!("{POSITIONS}/one-two-e.md"),
            "See concept/original.",
        );
        commit(root, "open: the longer seat name");
        let author = head(root);
        git(root, &["switch", "-q", "ma/one"]);
        write(
            root,
            &format!("{POSITIONS}/one-two-e.md"),
            "See concept/copy.",
        );
        write(root, &format!("{POSITIONS}/one-e.md"), "See concept/mine.");
        commit(root, "open: hold a different revision");
        let other = head(root);
        git(root, &["switch", "-q", "main"]);
        for node in ["original", "copy", "mine"] {
            write(
                root,
                &format!(".yidam/corpus/concept/{node}.yml"),
                "class: concept\n",
            );
        }
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &position_record(
                &[format!("ma/one@{other}"), format!("ma/one-two@{author}")],
                "\n  - positions/one-e.md\n  - positions/one-two-e.md",
            ),
        );
        commit(root, "resolve: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("concept/copy"));
    }

    #[test]
    fn an_explicit_list_cannot_select_non_positions_or_a_nonparticipant() {
        let (tmp, _) = repo();
        let root = tmp.path().join("nested");
        let registry = ".yidam/sangha/electors.md";
        write(
            &root,
            registry,
            "| Name | Branch |\n| --- | --- |\n| one | ma/one |\n| one-two | ma/one-two |\n",
        );
        let files = [
            "README.md",
            "one-two-e.md",
            "one-e.txt",
            "sub/one-e.md",
            "one-e.md/notes.md",
            "one-other.md",
        ];
        for name in files {
            write(&root, &format!("{POSITIONS}/{name}"), "See concept/c.");
        }
        commit(&root, "open: files beside the positions");
        let tip = head(&root);
        let list = "
  - positions/README.md
  - positions/one-two-e.md
  - positions/one-e.txt
  - positions/sub/one-e.md
  - positions/one-e.md
  - positions/one-*.md
  - positions/../positions/one-other.md";
        write(&root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            &root,
            ".yidam/sangha/resolutions/e.md",
            &position_record(&[format!("ma/one@{tip}")], list),
        );
        write(&root, registry, "| one | ma/one |\n");
        commit(&root, "resolve: e");
        let checks = run(&root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn legacy_positions_are_specific_to_the_elector_and_evolution() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, &format!("{POSITIONS}/one-old.md"), "See concept/c.");
        write(root, &format!("{POSITIONS}/two-e.md"), "See concept/c.");
        commit(root, "open: other positions");
        let tip = head(root);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn an_empty_position_list_does_not_enable_legacy_matching() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, &format!("{POSITIONS}/one-e.md"), "See concept/c.");
        commit(root, "open: a position");
        let tip = head(root);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &position_record(&[format!("ma/one@{tip}")], ""),
        );
        commit(root, "resolve: e");
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn a_missing_position_blob_is_not_evidence_against_a_node() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/positions/one-e.md";
        git(root, &["switch", "-q", "ma/one"]);
        write(root, file, "See concept/c.");
        commit(root, "open: a position");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &position_record(&[format!("ma/one@{tip}")], " positions/one-e.md"),
        );
        commit(root, "resolve: e");
        crate::git::fixture::lose(root, &format!("{tip}:{file}"));
        let checks = run(root);
        assert!(checks.resolution_scope_unheld.passed());
        let warnings = checks.resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].detail.contains("cat-file"));
    }

    /// Held in prose. An elector who argued for a node without committing the file held it in
    /// every sense Article V means, and requiring the file would read "held by an elector" as
    /// "already built by an elector".
    #[test]
    fn a_node_only_named_in_a_position_is_held() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "ma/one"]);
        write(
            root,
            ".yidam/sangha/positions/one-e.md",
            "The corpus is short a node for `concept/c`, and it should have one.\n",
        );
        commit(root, "open: my position on e");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);

        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert!(unheld.passed(), "{unheld:?}");
    }

    #[test]
    fn incidental_position_prose_cannot_witness_a_new_node() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "ma/one"]);
        write(root, ".yidam/sangha/positions/one-e.md", "Still unclear.\n");
        commit(root, "open: my position on e");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);

        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("`concept/c`"));
    }

    fn named_in_a_position(root: &Path, rev: &str, node: &str) -> Result<bool> {
        let paths = BTreeSet::from([format!("{POSITIONS}/one-e.md")]);
        Ok(position_texts(root, rev, &paths)?
            .iter()
            .any(|text| names_node(text, node)))
    }

    #[test]
    fn a_position_must_name_the_complete_node() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(
            root,
            ".yidam/sangha/positions/one-e.md",
            "See concept/why-now, question/where, preconcept/when, and `how`.\n",
        );
        commit(root, "open: distinguish similar names");
        for id in [
            "concept/why",
            "concept/where",
            "concept/when",
            "concept/how",
        ] {
            assert!(!named_in_a_position(root, "HEAD", id).unwrap(), "{id}");
        }
    }

    #[test]
    fn a_nested_position_witness_comes_from_the_named_tip_and_corpus() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        let position = ".yidam/sangha/positions/one-e.md";
        write(root, position, "See concept/outside.\n");
        write(
            &nested,
            position,
            "See concept/why-now.\nConsider concept/why.\n[Where](../../corpus/concept/where.yml)\n",
        );
        commit(root, "open: name two nodes in the nested position");
        let tip = head(root);
        write(&nested, position, "See concept/later.\n");
        commit(root, "revise: change the position after the tip");
        for id in ["concept/why", "concept/where"] {
            assert!(named_in_a_position(&nested, &tip, id).unwrap(), "{id}");
        }
        for id in ["concept/outside", "concept/later", "concept/wh"] {
            assert!(!named_in_a_position(&nested, &tip, id).unwrap(), "{id}");
        }
    }

    #[test]
    fn a_split_resolution_uses_the_parent_diff_and_the_first_record() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, ".yidam/corpus/concept/q.yml", "class: concept\n");
        commit(root, "resolve: which concepts belong");
        let settled = full_head(root);
        write(
            root,
            file,
            &record(&[format!("ma/one@{tip}")], "See `concept/q`."),
        );
        commit(root, "revise: record the settlement");
        // Later edits can neither supply witnesses nor change the open question.
        write(
            root,
            file,
            &record(&[format!("ma/one@{settled}")], "Nothing."),
        );
        commit(root, "revise: edit the record");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("`concept/c`"));
        assert_eq!(adding_commits(root).unwrap().get(file), Some(&settled));
    }

    #[test]
    fn a_resolve_without_a_record_is_unverifiable_even_before_the_first_record() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "resolve: unrecorded");
        let checks = run(root);
        assert!(checks.resolution_scope_unheld.passed());
        let warnings = checks.resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].detail.contains(&head(root)));
    }

    #[test]
    fn a_split_resolution_needs_one_unambiguous_record() {
        for case in ["intervening", "multiple", "mixed"] {
            let (tmp, tip) = repo();
            let root = tmp.path();
            write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
            commit(root, "resolve: which concepts belong");
            let unresolved = head(root);
            if case == "intervening" {
                write(root, "notes.md", "A later change.");
                commit(root, "revise: notes");
            }
            let text = record(&[format!("ma/one@{tip}")], "Nothing.");
            write(root, ".yidam/sangha/resolutions/e.md", &text);
            if case == "multiple" {
                write(root, ".yidam/sangha/resolutions/other.md", &text);
            }
            if case == "mixed" {
                write(
                    root,
                    ".yidam/corpus/concept/a.yml",
                    "class: concept\nlabel: A\n",
                );
            }
            commit(root, "revise: add the record");
            let checks = run(root);
            assert!(checks.resolution_scope_unheld.passed(), "{case}");
            let warnings = checks.resolution_scope_unverifiable.violations;
            assert_eq!(warnings.len(), 1, "{case}: {warnings:?}");
            assert!(warnings[0].detail.contains(&unresolved));
        }
    }

    #[test]
    fn a_nested_split_resolution_uses_only_its_own_corpus() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        write(root, ".yidam/corpus/concept/other.yml", "class: concept\n");
        write(&nested, "notes.md", "Outside the corpus.");
        commit(root, "resolve: outside the nested corpus");
        write(&nested, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "resolve: nested settlement");
        write(
            &nested,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "revise: record it");
        let checks = run(&nested);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn a_record_only_resolution_cannot_borrow_an_already_recorded_parent() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, ".yidam/sangha/resolutions/e.md", &text);
        commit(root, "resolve: e");
        write(
            root,
            ".yidam/sangha/resolutions/f.md",
            &text.replace("evolution: e", "evolution: f"),
        );
        commit(root, "resolve: f");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
    }

    #[test]
    fn a_split_resolution_at_the_shallow_boundary_is_unverifiable() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "resolve: e");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "revise: record it");
        let thin = tempfile::TempDir::new().unwrap();
        let url = format!("file://{}", root.display());
        git(
            thin.path(),
            &[
                "clone",
                "-q",
                "--depth",
                "2",
                "--no-single-branch",
                "--branch",
                "main",
                &url,
                ".",
            ],
        );
        let checks = run(thin.path());
        assert!(checks.resolution_scope_unheld.passed());
        let warnings = checks.resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].detail.contains("not in this clone"));
    }

    #[test]
    fn quoting_resolve_in_a_message_cannot_settle_a_later_record() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(
            root,
            "revise: explain the verb\n\nresolve: a sample subject",
        );
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unheld.passed());
        assert!(checks.resolution_scope_unverifiable.passed());
    }

    const RESTS_ON_C: &str =
        "class: concept\nlinks:\n  - target: c.yml\n    relationship: rests-on\n";

    #[test]
    fn same_tip_edge_cannot_combine_a_dangling_link_with_another_seats_target() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        let c = ".yidam/corpus/concept/c.yml";
        git(root, &["switch", "-q", "ma/one"]);
        write(root, a, RESTS_ON_C);
        commit(root, "revise: declare an edge without its target");
        let one = head(root);
        git(root, &["switch", "-q", "-c", "ma/two", "main"]);
        write(root, c, "class: concept\n");
        write(root, a, &RESTS_ON_C.replace("rests-on", "asks"));
        commit(
            root,
            "establish: hold both nodes with a different relationship",
        );
        let two = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, a, RESTS_ON_C);
        write(root, c, "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(
                &[format!("ma/one@{one}"), format!("ma/two@{two}")],
                "Nothing.",
            ),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]
            .detail
            .contains("concept/a -[rests-on]-> concept/c"));
    }

    #[test]
    fn same_tip_edge_needs_its_unchanged_target_in_the_nested_corpus() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        let a = ".yidam/corpus/concept/a.yml";
        let c = ".yidam/corpus/concept/c.yml";
        write(&nested, a, "class: concept\n");
        write(&nested, c, "class: concept\n");
        commit(root, "establish: nested nodes");
        git(root, &["switch", "-q", "ma/one"]);
        write(root, c, "class: concept\n");
        write(&nested, a, RESTS_ON_C);
        commit(root, "revise: only the outer corpus holds the target");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(&nested, a, RESTS_ON_C);
        write(
            &nested,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(&nested);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]
            .detail
            .contains("concept/a -[rests-on]-> concept/c"));
    }

    #[test]
    fn same_tip_edge_requires_the_exact_target_path_before_displaying_its_id() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "establish: c");
        git(root, &["switch", "-q", "ma/one"]);
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, a, &RESTS_ON_C.replace("c.yml", "c"));
        commit(
            root,
            "revise: link to a different path with the same display id",
        );
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, a, RESTS_ON_C);
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]
            .detail
            .contains("concept/a -[rests-on]-> concept/c"));
    }

    #[test]
    fn same_tip_edge_accepts_one_complete_witness_with_an_equivalent_relative_path() {
        let (tmp, one) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "establish: c");
        git(root, &["switch", "-q", "-c", "ma/two"]);
        write(root, a, &RESTS_ON_C.replace("c.yml", "../concept/c.yml"));
        commit(root, "revise: hold the complete edge");
        let two = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, a, RESTS_ON_C);
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(
                &[format!("ma/one@{one}"), format!("ma/two@{two}")],
                "Nothing.",
            ),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(checks.resolution_scope_unheld.passed());
    }

    /// A tip held the source, and the record licenses the question as a new
    /// target. Neither fact witnesses the relationship between them.
    #[test]
    fn a_resolution_must_witness_an_edge_between_two_allowed_additions() {
        let (tmp, _) = repo();
        let root = tmp.path();
        git(root, &["switch", "-q", "ma/one"]);
        write(root, ".yidam/corpus/concept/source.yml", "class: concept\n");
        commit(root, "open: source at the participating tip");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(
            root,
            ".yidam/corpus/concept/source.yml",
            "class: concept\nlinks:\n  - target: why.yml\n    relationship: asks\n",
        );
        write(
            root,
            ".yidam/corpus/concept/why.yml",
            "class: concept\nlabel: \"? Why\"\n",
        );
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "See `concept/why`."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let c = checks.resolution_scope_unheld;
        assert_eq!(c.violations.len(), 1, "{c:?}");
        assert!(
            c.violations[0]
                .detail
                .contains("`concept/source -[asks]-> concept/why`"),
            "{c:?}"
        );
    }

    /// The never-fired arm, end to end: an edge asserted between two nodes that were already
    /// in the corpus, which no tip declared.
    #[test]
    fn an_edge_asserted_between_standing_nodes_is_caught() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(
            root,
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlinks:\n  - target: ../concept/b.yml\n    relationship: rests-on\n",
        );
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert_eq!(unheld.violations.len(), 1, "{unheld:?}");
        assert!(
            unheld.violations[0]
                .detail
                .contains("`concept/a -[rests-on]-> concept/b`"),
            "{}",
            unheld.violations[0].detail
        );
    }

    #[test]
    fn a_tip_that_names_no_commit_is_reported_and_stops_the_audit() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[String::from("ma/one@deadbee")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unreadable,
        } = run(root);
        assert!(
            unheld.passed(),
            "partial evidence must not gate: {unheld:?}"
        );
        assert_eq!(unreadable.violations.len(), 1, "{unreadable:?}");
    }

    /// A record written and not yet committed has no tree to diff against, and drafting one
    /// is the ordinary state of a resolution in progress.
    #[test]
    fn an_uncommitted_record_is_not_audited() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unreadable,
        } = run(root);
        assert!(unheld.passed(), "{unheld:?}");
        assert!(unreadable.passed(), "{unreadable:?}");
    }

    #[cfg(unix)]
    #[test]
    fn regular_corpus_node_cannot_be_witnessed_by_a_symlink_at_the_tip() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let c = ".yidam/corpus/concept/c.yml";
        git(root, &["switch", "-q", "ma/one"]);
        std::os::unix::fs::symlink("a.yml", root.join(c)).unwrap();
        commit(root, "open: link c to a");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, c, "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("seats `concept/c`"));
    }

    #[cfg(unix)]
    #[test]
    fn regular_corpus_edge_cannot_come_from_a_symlink_whose_text_parses_as_yaml() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let a = ".yidam/corpus/concept/a.yml";
        let text = "class: concept\nlinks:\n  - target: b.yml\n    relationship: asks\n";
        git(root, &["switch", "-q", "ma/one"]);
        std::fs::remove_file(root.join(a)).unwrap();
        std::os::unix::fs::symlink(text, root.join(a)).unwrap();
        commit(root, "open: link text happens to declare an edge");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, a, text);
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("concept/a -[asks]-> concept/b"));
    }

    #[cfg(unix)]
    #[test]
    fn regular_corpus_file_replacing_a_symlink_introduces_a_node_and_its_edge() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let c = ".yidam/corpus/concept/c.yml";
        let text = "class: concept\nlinks:\n  - target: b.yml\n    relationship: asks\n";
        std::os::unix::fs::symlink(text, root.join(c)).unwrap();
        commit(root, "revise: store a symlink");
        std::fs::remove_file(root.join(c)).unwrap();
        write(root, c, text);
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("seats `concept/c`"));
        assert!(findings[0].detail.contains("1 edge(s)"));
    }

    #[cfg(unix)]
    #[test]
    fn regular_corpus_audit_skips_a_symlink_added_by_the_settlement() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        std::os::unix::fs::symlink("a.yml", root.join(".yidam/corpus/concept/c.yml")).unwrap();
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(checks.resolution_scope_unheld.passed());
    }

    #[cfg(unix)]
    #[test]
    fn regular_corpus_executable_in_a_nested_repository_witnesses_a_node() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, _) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        let c = ".yidam/corpus/concept/c[1].yml";
        git(root, &["switch", "-q", "ma/one"]);
        write(&nested, c, "class: concept\n");
        std::fs::set_permissions(nested.join(c), std::fs::Permissions::from_mode(0o755)).unwrap();
        commit(root, "open: hold a regular executable");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(&nested, c, "class: concept\n");
        write(
            &nested,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "resolve: e");

        let checks = run(&nested);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(checks.resolution_scope_unheld.passed());
    }

    /// The same bytes cross into the graph. Confirm that Git really paired
    /// the paths, since a delete plus an add already exercises the node check.
    fn settle_move(root: &Path, source: &str, tip: &str, open: &str) -> Checks {
        let dest = ".yidam/corpus/concept/c.yml";
        git(root, &["branch", "-f", "ma/one", tip]);
        git(root, &["mv", source, dest]);
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], open),
        );
        commit(root, "resolve: bring c into the corpus");
        let diff = crate::git::fixture::git_out(
            root,
            &[
                "diff-tree",
                "-r",
                "-M",
                "--name-status",
                "--relative",
                "HEAD^",
                "HEAD",
            ],
        );
        let rename = format!("R100\t{source}\t{dest}");
        assert!(diff.lines().any(|line| line == rename), "{diff}");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        checks
    }

    #[test]
    fn a_rename_from_outside_the_corpus_introduces_a_node() {
        let (tmp, _) = repo();
        let root = tmp.path();
        write(root, "draft.yml", "class: concept\nlabel: C\n");
        commit(root, "revise: draft outside the corpus");
        // Even a tip containing the draft did not hold concept/c.
        let checks = settle_move(root, "draft.yml", &head(root), "Nothing.");
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].detail.contains("`concept/c`"));
    }

    #[test]
    fn a_renamed_non_instance_cannot_supply_an_existing_edge() {
        let (tmp, _) = repo();
        let root = tmp.path().join("nested");
        let draft = ".yidam/corpus/concept/draft.txt";
        write(&root, ".yidam/corpus/concept/b.yml", "class: concept\n");
        write(
            &root,
            draft,
            "class: concept\nlinks:\n  - target: b.yml\n    relationship: asks\n",
        );
        commit(&root, "revise: draft beside the instances");
        // Same directory, same target spelling. Only the question is licensed.
        let checks = settle_move(&root, draft, &head(&root), "See `concept/c`.");
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0]
            .detail
            .contains("`concept/c -[asks]-> concept/b`"));
    }

    #[test]
    fn a_rename_into_the_corpus_can_be_witnessed_at_the_destination() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let text = "class: concept\nlinks:\n  - target: b.yml\n    relationship: asks\n";
        git(root, &["switch", "-q", "ma/one"]);
        write(root, ".yidam/corpus/concept/c.yml", text);
        commit(root, "open: hold c and its edge");
        let tip = head(root);
        git(root, &["switch", "-q", "main"]);
        write(root, "draft.yml", text);
        commit(root, "revise: prepare a draft");
        let checks = settle_move(root, "draft.yml", &tip, "Nothing.");
        assert!(
            checks.resolution_scope_unheld.passed(),
            "{:?}",
            checks.resolution_scope_unheld
        );
    }

    /// Renaming a node is not seating one, and whether git says so depends on `diff.renames`
    /// — a user setting. A check whose findings turn on the reader's git config is not a
    /// check, which is why `-M` is passed rather than relied on.
    #[test]
    fn a_renamed_node_is_not_a_seated_one() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        // The condition that would otherwise hide this: rename detection off by config.
        git(root, &["config", "diff.renames", "false"]);
        git(
            root,
            &[
                "mv",
                ".yidam/corpus/concept/a.yml",
                ".yidam/corpus/concept/a-renamed.yml",
            ],
        );
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "rename: a becomes a-renamed");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert!(unheld.passed(), "{unheld:?}");
    }

    #[test]
    fn editing_or_hiding_the_record_cannot_erase_a_scope_finding() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        let tips = [format!("ma/one@{tip}")];
        write(root, ".yidam/corpus/concept/extra.yml", "class: concept\n");
        write(root, file, &record(&tips, "Nothing."));
        commit(root, "resolve: e");
        let original = run(root).resolution_scope_unheld.violations;
        assert_eq!(original.len(), 1);
        let check = || {
            let checks = run(root);
            assert!(checks.resolution_scope_unverifiable.passed());
            assert_eq!(checks.resolution_scope_unheld.violations, original);
        };

        write(root, file, &record(&tips, "See `concept/extra`."));
        check();
        commit(root, "revise: add a question after settlement");
        check();
        std::fs::remove_file(root.join(file)).unwrap();
        check();
    }

    #[test]
    fn later_tips_cannot_supply_a_missing_witness_or_make_one_unreadable() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        write(root, ".yidam/corpus/concept/extra.yml", "class: concept\n");
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "resolve: e");
        // The settlement itself contains the node. Substituting it for the
        // elector's original tip would let the resolution witness itself.
        for later in [head(root), "deadbeef".to_string()] {
            write(
                root,
                file,
                &record(&[format!("ma/one@{later}")], "Nothing."),
            );
            commit(root, "revise: change the recorded tip");
            let checks = run(root);
            assert!(checks.resolution_scope_unverifiable.passed());
            assert_eq!(checks.resolution_scope_unheld.violations.len(), 1);
        }
    }

    #[test]
    fn a_replacement_tip_cannot_repair_an_unreadable_settlement_in_a_subdirectory() {
        let (tmp, tip) = repo();
        let root = &tmp.path().join("nested");
        let file = ".yidam/sangha/resolutions/e.md";
        write(root, ".yidam/corpus/concept/extra.yml", "class: concept\n");
        write(root, file, &record(&["ma/one@deadbeef".into()], "Nothing."));
        write(root, ".yidam/sangha/resolutions/README.md", "Index");
        write(root, ".yidam/sangha/resolutions/notes/draft.md", "Notes");
        commit(root, "resolve: e");
        write(root, file, &record(&[format!("ma/one@{tip}")], "Nothing."));
        commit(root, "revise: replace the missing tip");

        let checks = run(root);
        assert!(checks.resolution_scope_unheld.passed());
        let warnings = checks.resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].node, file);
        assert!(warnings[0].detail.contains("ma/one@deadbeef"));
    }

    #[test]
    fn participating_tip_diagnostic_separates_malformed_and_missing() {
        let mut a = audit(vec![]);
        a.unreadable_tips = vec!["ma/one@HEAD".into(), "ma/two@deadbee".into()];
        let why = a.unverifiable().unwrap();
        assert!(
            why.contains("malformed") && why.contains("ma/one@HEAD"),
            "{why}"
        );
        assert!(
            why.contains("1 of 2 tip(s) name no commit here — ma/two@deadbee"),
            "{why}"
        );
    }

    #[test]
    fn participating_tip_requires_one_elector_and_one_object_id() {
        let (tmp, _) = repo();
        let tip = crate::git::fixture::git_out(tmp.path(), &["rev-parse", "HEAD"]);
        let short = format!("ma/team-one@{}", tip[..10].to_ascii_uppercase());
        let full = format!("ma/one@{tip}");
        let mut tips = BTreeSet::from([short.clone(), full.clone()]);
        for prefix in [
            "",
            "@",
            "draft/unrelated@",
            "ma/@",
            "ma/one@draft@",
            "ma/one@@",
            "ma/one @",
            "ma/../one@",
            "ma/one..two@",
            "ma//one@",
            "ma/one~1@",
            "ma/one.lock@",
        ] {
            tips.insert(format!("{prefix}{tip}"));
        }
        let resolved = resolve_tips(tmp.path(), &tips).unwrap();
        assert_eq!(resolved, HashMap::from([(short, tip.clone()), (full, tip)]));
    }

    #[test]
    fn malformed_participating_tips_never_witness_nodes_or_edges() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        git(root, &["switch", "-c", "draft/unrelated"]);
        let linked = format!("{X_TEXT}{X_LINK}");
        write(root, X_NODE, &linked);
        commit(root, "establish: only the draft holds x and its edge");
        let draft = head(root);
        git(root, &["switch", "main"]);
        let valid = format!("ma/one@{tip}");
        let bad = format!("ma/one@draft@{draft}");
        write(root, X_NODE, &linked);
        write(
            root,
            E_RECORD,
            &record(&[valid.clone(), bad.clone()], "Nothing."),
        );
        commit(root, "resolve: e");

        let check = || {
            let audits = audit_repo(root, &[]);
            assert_eq!(audits.len(), 1);
            let a = &audits[0];
            assert_eq!(a.unreadable_tips, std::slice::from_ref(&bad));
            assert_eq!(a.introduced.len(), 2);
            assert!(a.introduced.iter().all(|i| !i.held), "{a:?}");
            let warnings = unverifiable(&audits).violations;
            assert_eq!(warnings.len(), 1);
            assert!(warnings[0].detail.contains("malformed"), "{warnings:?}");
            assert!(warnings[0].detail.contains(&bad));
            assert!(unheld(&audits).passed());
        };
        check();
        write(root, E_RECORD, &record(&[valid], "Nothing."));
        commit(root, "revise: drop the malformed tip");
        check();
        git(root, &["rm", E_RECORD]);
        commit(root, "withdraw: remove the record");
        check();
    }

    #[test]
    fn a_symbolic_tip_cannot_follow_the_checkout() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        write(root, file, &record(&["ma/one@HEAD".into()], "Nothing."));
        commit(root, "resolve: e");
        let checks = run(root);
        assert_eq!(checks.resolution_scope_unverifiable.violations.len(), 1);
        assert!(checks.resolution_scope_unheld.passed());
    }

    #[test]
    fn removing_an_original_question_exception_does_not_create_a_violation() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        let tips = [format!("ma/one@{tip}")];
        write(root, ".yidam/corpus/concept/why.yml", "class: concept\n");
        write(root, file, &record(&tips, "See `concept/why`."));
        commit(root, "resolve: e");
        write(root, file, &record(&tips, "Nothing."));
        commit(root, "close: answer the earlier question");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert!(checks.resolution_scope_unheld.passed());
    }

    #[test]
    fn committed_deletion_preserves_node_and_edge_findings_after_an_edit() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        let tips = [format!("ma/one@{tip}")];
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlinks:\n  - target: ../concept/b.yml\n    relationship: rests-on\n",
        );
        write(root, file, &record(&tips, "Nothing."));
        commit(root, "resolve: e");
        let original = run(root).resolution_scope_unheld.violations;
        assert_eq!(original.len(), 2, "{original:?}");
        write(root, file, &record(&tips, "See `concept/c`."));
        commit(root, "revise: add a late exception");
        std::fs::remove_file(root.join(file)).unwrap();
        commit(root, "retire: remove the last record");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        assert_eq!(checks.resolution_scope_unheld.violations, original);
    }

    #[test]
    fn committed_deletion_keeps_one_warning_for_a_moved_split_record() {
        let (tmp, _) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        let moved = ".yidam/sangha/resolutions/dated-e.md";
        let text = record(&["ma/one@deadbee".into()], "Nothing.");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        commit(root, "resolve: e");
        write(root, file, &text);
        commit(root, "record: e");
        git(root, &["mv", file, moved]);
        commit(root, "rename: date the record");
        let warnings = run(root).resolution_scope_unverifiable.violations;
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].detail.contains("deadbee"));
        std::fs::remove_file(root.join(moved)).unwrap();
        commit(root, "retire: remove the moved record");
        assert_eq!(run(root).resolution_scope_unverifiable.violations, warnings);
        write(root, file, &text);
        commit(root, "record: restore the original name");
        assert_eq!(run(root).resolution_scope_unverifiable.violations.len(), 1);
    }

    #[test]
    fn committed_deletion_keeps_independent_records_from_one_commit() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let file = ".yidam/sangha/resolutions/e.md";
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, file, &text);
        write(root, ".yidam/sangha/resolutions/copy.md", &text);
        commit(root, "synthesize: two independent records");
        let original = run(root).resolution_scope_unheld.violations;
        assert_eq!(original.len(), 2);
        std::fs::remove_file(root.join(file)).unwrap();
        commit(root, "retire: one record");
        assert_eq!(run(root).resolution_scope_unheld.violations, original);
        std::fs::remove_file(root.join(".yidam/sangha/resolutions/copy.md")).unwrap();
        commit(root, "retire: the other record");
        assert_eq!(run(root).resolution_scope_unheld.violations, original);
    }

    #[test]
    fn committed_deletion_in_a_nested_corpus_only_tracks_direct_records() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let nested = root.join("nested");
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        let dir = ".yidam/sangha/resolutions";
        write(&nested, ".yidam/corpus/concept/c.yml", "class: concept\n");
        for path in ["README.md", "draft/e.md", "e.txt", "e.md"] {
            write(&nested, &format!("{dir}/{path}"), &text);
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("e.md", nested.join(dir).join("link.md")).unwrap();
        commit(root, "synthesize: nested settlement");
        git(root, &["rm", "-r", "nested/.yidam/sangha/resolutions"]);
        commit(root, "retire: nested records");
        let checks = run(&nested);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].node, format!("{dir}/e.md"));
    }

    /// A record deleted and restored is one resolution that happened once, and the commit
    /// that matters is the one that performed it. Reading the newest add would diff a commit
    /// that touched no corpus file and find nothing at all.
    #[test]
    fn a_record_deleted_and_restored_is_audited_at_the_commit_that_settled_it() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        let text = record(&[format!("ma/one@{tip}")], "Nothing.");
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(root, ".yidam/sangha/resolutions/e.md", &text);
        commit(root, "synthesize: e");

        std::fs::remove_file(root.join(".yidam/sangha/resolutions/e.md")).unwrap();
        commit(root, "retire: the record, briefly");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "See `concept/c`."),
        );
        commit(root, "record: restored");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert_eq!(unheld.violations.len(), 1, "{unheld:?}");
        assert!(unheld.violations[0].detail.contains("concept/c"));
    }

    /// The hazard this closes, end to end. A shallow clone's boundary commit has no parents,
    /// so git reports every path in it as *added* — and a boundary that also happens to carry
    /// a resolvable tip would read as one resolution seating the whole corpus. The right
    /// answer is not silence and it is certainly not a flood: it is that the clone cannot
    /// answer the question.
    #[test]
    fn a_shallow_clone_says_so_rather_than_seating_the_whole_corpus() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        let thin = tempfile::TempDir::new().unwrap();
        let url = format!("file://{}", root.display());
        git(
            thin.path(),
            &[
                "clone",
                "-q",
                "--depth",
                "1",
                "--no-single-branch",
                "--branch",
                "main",
                &url,
                ".",
            ],
        );
        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unverifiable,
        } = run(thin.path());
        assert!(unheld.passed(), "{unheld:?}");
        assert_eq!(unverifiable.violations.len(), 1, "{unverifiable:?}");
        assert!(
            unverifiable.violations[0]
                .detail
                .contains("not in this clone"),
            "{}",
            unverifiable.violations[0].detail
        );
    }

    #[test]
    fn a_settlement_licenses_only_the_question_it_names() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        for id in [
            "concept/c",
            "concept/why",
            "question/why",
            "concept/why-now",
        ] {
            write(
                root,
                &format!(".yidam/corpus/{id}.yml"),
                "label: \"? Why\"\n",
            );
        }
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(
                &[format!("ma/one@{tip}")],
                "Unclear. See `question/why` and `concept/why-now`.",
            ),
        );
        commit(root, "resolve: e");
        let checks = run(root);
        assert!(checks.resolution_scope_unverifiable.passed());
        let findings = checks.resolution_scope_unheld.violations;
        assert_eq!(findings.len(), 2, "{findings:?}");
        for id in ["concept/c", "concept/why"] {
            assert!(
                findings
                    .iter()
                    .any(|v| v.detail.contains(&format!("`{id}`"))),
                "{findings:?}"
            );
        }
    }

    /// A node the record itself leaves open, through the whole pipeline.
    #[test]
    fn an_open_question_node_the_record_names_is_excepted_end_to_end() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(
                &[format!("ma/one@{tip}")],
                "Whether `concept/c` belongs at all — neither elector would say.",
            ),
        );
        commit(root, "synthesize: e");

        let Checks {
            resolution_scope_unheld: unheld,
            ..
        } = run(root);
        assert!(unheld.passed(), "{unheld:?}");
    }

    // ── a record that moves (#1171) ───────────────────────────────────────────

    fn full_head(dir: &Path) -> String {
        crate::git::fixture::git_out(dir, &["rev-parse", "HEAD"])
    }

    /// **The finding a rename used to erase.** The record is renamed as a delete plus an add,
    /// and its text is rewritten on the way, so `-M` would not pair the two halves either. Keyed
    /// on path, the audit diffed the rename commit, found nothing seated, and passed.
    #[test]
    fn a_record_renamed_by_delete_plus_add_is_still_audited_against_its_settlement() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(
            root,
            ".yidam/corpus/concept/seated-unheld.yml",
            "class: concept\n",
        );
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");

        std::fs::remove_file(root.join(".yidam/sangha/resolutions/e.md")).unwrap();
        write(
            root,
            ".yidam/sangha/resolutions/2026-01-02-e.md",
            &record(
                &[format!("ma/one@{tip}")],
                "A later exception for `concept/seated-unheld` cannot change the original finding.",
            ),
        );
        commit(root, "chore: date-prefix the resolution records");

        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unreadable,
        } = run(root);
        assert!(unreadable.passed(), "{unreadable:?}");
        assert_eq!(unheld.violations.len(), 1, "{unheld:?}");
        assert!(
            unheld.violations[0]
                .detail
                .contains("concept/seated-unheld"),
            "{}",
            unheld.violations[0].detail
        );
    }

    /// The four shapes, against the commit each record must be settled by.
    #[test]
    fn a_record_keeps_its_settlement_through_every_shape_of_move() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let dir = ".yidam/sangha/resolutions";
        let body = |evo: &str| format!("---\nevolution: {evo}\ntips:\n  - ma/one@0\n---\n");

        write(root, &format!("{dir}/a.md"), &body("a"));
        write(root, &format!("{dir}/b.md"), &body("b"));
        write(root, &format!("{dir}/c.md"), &body("c"));
        write(root, &format!("{dir}/d.md"), &body("d"));
        commit(root, "synthesize: a, b, c and d");
        let settled = full_head(root);

        // `git mv`.
        git(
            root,
            &["mv", &format!("{dir}/a.md"), &format!("{dir}/a-moved.md")],
        );
        // Delete plus add in one commit, with the text rewritten.
        std::fs::remove_file(root.join(format!("{dir}/b.md"))).unwrap();
        write(
            root,
            &format!("{dir}/b-moved.md"),
            &format!(
                "{}\n## What was resolved\n\nEntirely new prose.\n",
                body("b")
            ),
        );
        // Copied, with the original left standing.
        write(root, &format!("{dir}/d-copy.md"), &body("d"));
        commit(root, "chore: move things");
        let moved = full_head(root);

        // Delete in one commit and add in the next.
        std::fs::remove_file(root.join(format!("{dir}/c.md"))).unwrap();
        commit(root, "chore: drop c");
        write(root, &format!("{dir}/c-restored.md"), &body("c"));
        commit(root, "chore: restore c elsewhere");

        let adds = adding_commits(root).unwrap();
        for moved_record in ["a-moved", "b-moved", "c-restored"] {
            assert_eq!(
                adds.get(&format!("{dir}/{moved_record}.md")),
                Some(&settled),
                "{moved_record}: {adds:?}"
            );
        }
        // A copy continues nothing: `d.md` never left the tree.
        assert_eq!(
            adds.get(&format!("{dir}/d-copy.md")),
            Some(&moved),
            "{adds:?}"
        );
    }

    /// `cat-file` reads one request to a line, so a path that holds a newline is not asked for.
    /// Asked for, it would shift each later answer onto the wrong path.
    #[cfg(unix)]
    #[test]
    fn a_path_holding_a_newline_is_absent_and_shifts_no_other() {
        use crate::git::fixture::{commit, init, write};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        for (path, text) in [("a\nb.yml", "odd"), ("c.yml", "c"), ("d.yml", "d")] {
            write(root, path, text);
        }
        commit(root, "genesis: three files");
        let paths = ["a\nb.yml", "c.yml", "d.yml", "gone.yml"].map(str::to_string);
        let found = present(root, "", &["HEAD".to_string()], &paths.into()).unwrap();
        let held = ["c.yml", "d.yml"].map(|p| ("HEAD".to_string(), p.to_string()));
        assert_eq!(found, held.into());
    }

    // ── a git call that fails (#2703) ─────────────────────────────────────────

    /// A resolution that seats a node no tip holds, in a repository whose history git can
    /// no longer read. Every reading came back empty, the record read as a draft nobody had
    /// committed, and both checks passed.
    #[test]
    fn a_history_git_cannot_read_is_not_a_clean_one() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");
        assert_eq!(run(root).resolution_scope_unheld.violations.len(), 1);

        crate::git::fixture::lose_head_tree(root);
        let Checks {
            resolution_scope_unheld: unheld,
            resolution_scope_unverifiable: unreadable,
        } = run(root);
        assert!(
            unheld.passed(),
            "nothing was read, so nothing is shown: {unheld:?}"
        );
        assert_eq!(unreadable.violations.len(), 1, "{unreadable:?}");
        let v = &unreadable.violations[0];
        assert_eq!(v.node, ".yidam/sangha/resolutions/e.md");
        assert!(v.detail.contains("git could not be asked"), "{}", v.detail);
        assert!(
            v.detail.contains("git ls-tree"),
            "names the call: {}",
            v.detail
        );
        assert!(!v.detail.contains('\n'), "one line: {:?}", v.detail);
    }

    /// Outside a repository, and before the first commit, every record is a draft. That is
    /// not a failure and it is reported as nothing, as it was.
    #[test]
    fn a_directory_with_no_history_is_silent() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&["ma/one@0000000".to_string()], "Nothing."),
        );
        let records = crate::cmd::sangha::sangha_data(root).resolutions;
        assert_eq!(records.len(), 1);
        assert!(audit_repo(root, &records).is_empty(), "no repository");

        crate::git::fixture::init(root);
        assert!(audit_repo(root, &records).is_empty(), "no commit yet");
    }

    /// The wrappers say that git failed. Each returned `""` here.
    #[test]
    fn a_failed_call_is_an_error_and_an_empty_answer_is_not() {
        let outside = tempfile::TempDir::new().unwrap();
        assert!(super::git(outside.path(), &["rev-parse", "HEAD"]).is_err());
        assert!(git_stdin(outside.path(), &["cat-file", "--batch-check"], "HEAD\n").is_err());
        assert!(adding_commits(outside.path()).is_err());

        let (tmp, _) = repo();
        let root = tmp.path();
        assert_eq!(adding_commits(root).unwrap(), HashMap::new());
        // `cat-file` answers `missing` for a name it does not know, and exits zero.
        let answer = git_stdin(root, &["cat-file", "--batch-check"], "nowhere\n").unwrap();
        assert_eq!(answer, "nowhere missing\n");
        // A missing position is an empty answer. An unknown commit is a failure.
        assert!(!named_in_a_position(root, "HEAD", "concept/a").unwrap());
        assert!(named_in_a_position(root, "nowhere", "concept/a").is_err());
    }

    /// `lint` runs in the thin clones a CI runner makes. No git call fails in one, so none
    /// is reported as a failure: the record is unverifiable for the reason it always was.
    #[test]
    fn a_thin_clone_is_not_a_failed_call() {
        let (tmp, tip) = repo();
        let root = tmp.path();
        write(root, ".yidam/corpus/concept/c.yml", "class: concept\n");
        write(
            root,
            ".yidam/sangha/resolutions/e.md",
            &record(&[format!("ma/one@{tip}")], "Nothing."),
        );
        commit(root, "synthesize: e");
        let url = format!("file://{}", root.display());

        for shape in [
            &["--depth", "1"][..],
            &["--depth", "1", "--no-single-branch"],
            &["--single-branch"],
        ] {
            let thin = tempfile::TempDir::new().unwrap();
            let mut args = vec!["clone", "-q", "--branch", "main"];
            args.extend_from_slice(shape);
            args.extend_from_slice(&[&url, "."]);
            git(thin.path(), &args);
            let records = crate::cmd::sangha::sangha_data(thin.path()).resolutions;
            let audits = audit_repo(thin.path(), &records);
            assert_eq!(audits.len(), 1, "{shape:?}");
            assert_eq!(audits[0].unread, None, "{shape:?}");
        }
    }
}
