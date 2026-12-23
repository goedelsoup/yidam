//! The loop's ledger of acts: what a round tried, what it did to the gates, and whether it was
//! kept (#2421).
//!
//! A round that undoes its act leaves the tree as it found it, so nothing in the history says
//! the act was tried. `yidam cycle settle` writes that down when the act is settled, and
//! `yidam cycle acts` reads it back in a later session or another clone.
//!
//! # An orphan branch, `yidam/acts`
//!
//! RFC-0055's shape, for its reasons: a plain `git clone` fetches every branch, so the ledger
//! arrives as `origin/yidam/acts`, and the branch shares no ancestor with the baseline, so no
//! reader of the baseline's history reaches it. No reader lists the `yidam/` namespace as
//! inquiry refs either (`tests/suite/cycle_ledger.rs` holds the readers to that).
//!
//! # One file per act
//!
//! Each entry is `acts/<time>-<random>.json`, in one commit. No two writers ever write one path,
//! so the union of two ledgers is always their merge, whether by [`append`], which joins what the
//! remote-tracking branch holds, or by a plain `git merge --allow-unrelated-histories`. A corpus
//! below the top of its repository keeps its own `acts/`, under its own path.
//!
//! # What is stored, and what is not
//!
//! The branch is meant to be pushed, so an entry holds what is safe to publish:
//!
//! - **The argv only where it is one yidam itself hands out** ([`ToolAct`]). Any other argv can
//!   carry a secret or a person's words in any position, so none of its words are kept.
//! - **Gate counts and check names, never a finding's node or its text.**
//! - **The reason as it was written.** It is the one free text, so it is one short line, and the
//!   skill and the reference both say it is published with the branch.
//! - **No identity.** Author and committer are both `yidam cycle`.
//!
//! # Nothing is pushed
//!
//! The CLI prints the push. An `undone` act is a fact about the pipeline: it opens no question
//! and makes no claim.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context as _, Result};

use super::round::{self, Finding, Round};
use super::Blocked;
use crate::cmd::propose::write::{current_branch, git, short_of, TempIndex, ABSENT};
use crate::git::Git;

/// The branch the ledger lives on.
pub const BRANCH: &str = "yidam/acts";

/// The directory every entry is in, below the corpus's own path in its repository.
const DIR: &str = "acts/";

/// The entry's own format. An entry in another is counted and not guessed at.
const FORMAT: u32 = 1;

/// The longest reason an entry takes, in characters.
const REASON_MAX: usize = 200;

/// How many times a write that lost the branch to another writer is tried again.
const ATTEMPTS: u32 = 60;

/// An act `cycle` and `due` hand a tool, as the argv that is the act.
///
/// The roster is why an argv can be stored: these words are yidam's own and hold no value a
/// caller chose. [`crate::cmd::due::Actor::tool`] takes one of these, so an act that carries a
/// value cannot be handed out without deciding here what the ledger keeps of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolAct {
    Run,
    IndexBuild,
    Propose,
}

impl ToolAct {
    const ALL: [Self; 3] = [Self::Run, Self::IndexBuild, Self::Propose];

    pub(crate) const fn argv(self) -> &'static [&'static str] {
        match self {
            Self::Run => &["yidam", "run"],
            Self::IndexBuild => &["yidam", "index", "build"],
            Self::Propose => &["yidam", "propose"],
        }
    }

    /// The act `argv` is, exactly. The program may be named by a path, which is not kept.
    fn named(argv: &[String]) -> Option<Self> {
        let (program, rest) = argv.split_first()?;
        if Path::new(program).file_name()? != "yidam" {
            return None;
        }
        Self::ALL.into_iter().find(|a| a.argv()[1..] == *rest)
    }
}

/// What became of an act.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Its result stands
    Kept,
    /// It ran, and its result was taken back
    Undone,
    /// It did not run, or ran and changed nothing: the command or a rule refused it
    Refused,
}

impl Outcome {
    const fn name(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Undone => "undone",
            Self::Refused => "refused",
        }
    }
}

/// One gate at one reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Gate {
    /// Every finding the gate counts, those the baseline accepts included.
    pub findings: usize,
    /// What the gate would fail on. Zero is a passing gate.
    pub failing: usize,
}

/// The two gates `cycle` composes, at one reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Gates {
    pub lint: Gate,
    pub graph_check: Gate,
}

impl Gates {
    pub(super) fn of(blocked: &[Blocked], findings: &[Finding]) -> Self {
        let gate = |name: &str| Gate {
            findings: findings.iter().filter(|f| f.gate == name).count(),
            failing: blocked.iter().filter(|b| b.gate == name).count(),
        };
        Self {
            lint: gate("lint"),
            graph_check: gate("graph-check"),
        }
    }
}

/// How many findings of one check arrived and left. The check by name, and no node.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MovedCheck {
    pub gate: String,
    pub check: String,
    pub arrived: usize,
    pub left: usize,
}

/// One settled act, as it is stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub format: u32,
    /// When it was settled, in UTC.
    pub at: String,
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    /// The commit it was settled on. `None` before the first one.
    pub commit: Option<String>,
    /// `None` where the argv is not one yidam hands out: see the module's storage rule.
    pub argv: Option<Vec<String>>,
    pub outcome: Outcome,
    pub reason: Option<String>,
    /// The commit [`Self::before`] was read on.
    pub before_commit: Option<String>,
    /// The gates at the last round recorded on the branch. `None` where none was.
    pub before: Option<Gates>,
    /// The gates when the act was settled. `None` where they could not be read.
    pub after: Option<Gates>,
    /// Between the two readings. `None` where either is missing.
    pub moved: Option<Vec<MovedCheck>>,
}

// ── writing ───────────────────────────────────────────────────────────────────

/// What `settle` was asked to record.
#[derive(Debug)]
pub struct Settle {
    pub outcome: Outcome,
    pub reason: Option<String>,
    pub argv: Vec<String>,
}

/// An entry that landed.
#[derive(Debug)]
pub struct Settled {
    pub entry: Entry,
    /// The ledger commit, abbreviated.
    pub commit: String,
    /// Why the gates could not be read, where they could not.
    pub unread: Option<String>,
    pub push: Option<String>,
}

/// The reason as it is stored, or why it is refused.
fn reason(outcome: Outcome, given: Option<&str>) -> Result<Option<String>> {
    let Some(text) = given.map(str::trim).filter(|t| !t.is_empty()) else {
        if outcome == Outcome::Kept {
            return Ok(None);
        }
        bail!(
            "an act that was {} needs `--reason`: it is what tells the next run not to try the \
             same thing again. Nothing was recorded.",
            outcome.name()
        );
    };
    if text.chars().any(char::is_control) {
        bail!(
            "`--reason` is one line in your own words, not a command's output. Nothing was \
             recorded."
        );
    }
    let n = text.chars().count();
    if n > REASON_MAX {
        bail!("`--reason` is {n} characters and the most is {REASON_MAX}. Nothing was recorded.");
    }
    Ok(Some(text.to_string()))
}

/// Record one settled act. Touches no file, index or `HEAD`.
pub(super) fn settle(root: &Path, ask: &Settle, now_secs: u64) -> Result<Settled> {
    let reason = reason(ask.outcome, ask.reason.as_deref())?;
    let branch = current_branch(root).filter(|b| !b.is_empty());
    // A record this binary cannot read is no reading, and costs the entry its `before` alone.
    let last = round::load(root, branch.as_deref()).ok().flatten();
    // An act can break the very files the gates are read through, and that act is the one most
    // worth recording. So a refusal here is part of the entry and never the end of it.
    let (now, unread) = match super::read_gates(root) {
        Ok((blocked, findings)) => (Some((Gates::of(&blocked, &findings), findings)), None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let before = last.as_ref().and_then(|r| r.gates);
    let moved = match (&last, before, &now) {
        (Some(last), Some(_), Some((_, findings))) => Some(moved(&last.findings, findings)),
        _ => None,
    };
    let entry = Entry {
        format: FORMAT,
        at: crate::cmd::export::unix_to_iso(now_secs),
        branch,
        commit: resolve(root, "HEAD"),
        argv: ToolAct::named(&ask.argv)
            .map(|a| a.argv().iter().map(|w| (*w).to_string()).collect()),
        outcome: ask.outcome,
        reason,
        before_commit: before.and(last).map(|r| r.head),
        before,
        after: now.map(|(gates, _)| gates),
        moved,
    };
    let commit = append(root, &entry, now_secs)?;
    Ok(Settled {
        entry,
        commit,
        unread,
        push: push_command(root),
    })
}

/// The checks whose count differs between two readings, by multiset difference.
fn moved(before: &[Finding], after: &[Finding]) -> Vec<MovedCheck> {
    let delta = round::Moved::between(before, after);
    let mut by: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    for f in &delta.arrived {
        by.entry((f.gate.clone(), f.check.clone())).or_default().0 += 1;
    }
    for f in &delta.left {
        by.entry((f.gate.clone(), f.check.clone())).or_default().1 += 1;
    }
    by.into_iter()
        .map(|((gate, check), (arrived, left))| MovedCheck {
            gate,
            check,
            arrived,
            left,
        })
        .collect()
}

/// Commit `entry` to the ledger branch, and return the commit, abbreviated.
///
/// The commit is built through a scratch index and the branch moved by compare-and-swap, so a
/// writer that lost the race reads the winner's tip and builds on it. An entry is never dropped:
/// it lands, or this is an error that says so.
fn append(root: &Path, entry: &Entry, now_secs: u64) -> Result<String> {
    refuse_checked_out(root)?;
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce)
        .map_err(|e| anyhow::anyhow!("the system gave no random bytes ({e})"))?;
    let path = format!(
        "{}{}-{}.json",
        dir(root)?,
        crate::dates::amz_datetime(now_secs),
        hex::encode(nonce)
    );
    let mut body = serde_json::to_string(entry)?;
    body.push('\n');
    let blob = git(root, None, &["hash-object", "-w", "--stdin"], Some(&body))?;
    let argv = entry.argv.as_ref().map(|a| a.join(" "));
    // Without the reason: a subject is read where the entry's own words would look like the log's.
    let message = format!(
        "refresh: an act was {} — {}\n",
        entry.outcome.name(),
        argv.as_deref().unwrap_or("argv withheld")
    );

    let ours = format!("refs/heads/{BRANCH}");
    let mut attempt = 0;
    loop {
        let local = resolve(root, &ours);
        let shared = remote(root).and_then(|r| resolve(root, &tracking(&r)));
        let tip = join(
            root,
            local.as_deref(),
            shared.as_deref(),
            &blob,
            &path,
            &message,
        )?;
        let expected = local.as_deref().unwrap_or(ABSENT);
        match anonymous(root)
            .args(["update-ref", ours.as_str(), tip.as_str(), expected])
            .run()
        {
            Ok(_) => return Ok(short_of(root, &tip)),
            Err(e) => {
                attempt += 1;
                if attempt == ATTEMPTS {
                    return Err(e.context(format!(
                        "{BRANCH} could not be moved in {ATTEMPTS} attempts, so the act was not \
                         recorded. Run the same command again"
                    )));
                }
                // Spread by the nonce, so that writers that collided once do not collide again.
                let spread = u64::from(nonce[attempt as usize % nonce.len()]) % 40;
                std::thread::sleep(std::time::Duration::from_millis(5 + spread));
            }
        }
    }
}

/// The commit that adds `blob` at `path` to everything the local and shared ledgers hold.
///
/// Local first, so the branch only ever moves to a descendant of itself. A shared tip that is
/// already behind it adds nothing, one ahead of it is built on, and one that diverged is merged.
fn join(
    root: &Path,
    local: Option<&str>,
    shared: Option<&str>,
    blob: &str,
    path: &str,
    message: &str,
) -> Result<String> {
    let parents: Vec<&str> = match (local, shared) {
        (Some(l), Some(s)) if is_ancestor(root, s, l) => vec![l],
        (Some(l), Some(s)) if is_ancestor(root, l, s) => vec![s],
        (l, s) => l.into_iter().chain(s).collect(),
    };
    let scratch = TempIndex::new(root, "acts")?;
    let index = Some(scratch.path());
    match parents.first() {
        Some(first) => git(root, index, &["read-tree", first], None)?,
        None => git(root, index, &["read-tree", "--empty"], None)?,
    };
    let mut add = String::new();
    if let Some(other) = parents.get(1) {
        // Entries only, from every corpus in the repository: whatever else a fetched branch
        // holds is not this ledger's to carry on.
        for (at, oid) in listing(root, other, "")? {
            let _ = write!(add, "100644 blob {oid}\t{at}\0");
        }
    }
    let _ = write!(add, "100644 blob {blob}\t{path}\0");
    git(
        root,
        index,
        &["update-index", "-z", "--index-info"],
        Some(&add),
    )?;
    let tree = git(root, index, &["write-tree"], None)?;
    let mut commit = anonymous(root).args(["commit-tree", tree.as_str()]);
    for p in parents {
        commit = commit.args(["-p", p]);
    }
    commit
        .args(["-F", "-"])
        .stdin(message.as_bytes().to_vec())
        .run()
}

/// Git with both identities set to the tool's.
///
/// Every other commit yidam writes names whoever ran it as committer. This one is a log line on a
/// branch meant to be pushed from unattended runs, so it names nobody, and needs no configured
/// identity either.
fn anonymous(root: &Path) -> Git {
    let who = crate::git::author("cycle");
    let (name, email) = who.pair();
    Git::new(root)
        .env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email)
        .env("GIT_COMMITTER_NAME", name)
        .env("GIT_COMMITTER_EMAIL", email)
}

/// Refuse while some worktree has the ledger checked out.
///
/// Moving a branch under a worktree leaves its files a commit behind, and the next commit made
/// there would delete the entries it is missing.
fn refuse_checked_out(root: &Path) -> Result<()> {
    let listed = git(root, None, &["worktree", "list", "--porcelain"], None)?;
    let held = format!("branch refs/heads/{BRANCH}");
    let mut at = "";
    for line in listed.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            at = path;
        } else if line == held {
            bail!(
                "{BRANCH} is checked out at {at}, and writing to it there would leave that \
                 worktree behind its branch. Nothing was recorded.\n  \
                 Switch it to another branch, or remove it with `git worktree remove`, then run \
                 this again."
            );
        }
    }
    Ok(())
}

// ── reading ───────────────────────────────────────────────────────────────────

/// The remote the ledger is shared through: `origin`, or the first there is.
fn remote(root: &Path) -> Option<String> {
    let names = git(root, None, &["remote"], None).ok()?;
    let mut names = names.lines().filter(|n| !n.is_empty());
    let first = names.next()?;
    Some(names.find(|n| *n == "origin").unwrap_or(first).to_string())
}

fn tracking(remote: &str) -> String {
    format!("refs/remotes/{remote}/{BRANCH}")
}

/// The push that shares the ledger. `None` where there is no remote.
fn push_command(root: &Path) -> Option<String> {
    remote(root).map(|r| format!("git push {r} {BRANCH}"))
}

/// Whether `refname` is the ledger's, local or remote-tracking, spelled in full.
pub(super) fn is_ledger(refname: &str) -> bool {
    refname
        .strip_prefix("refs/heads/")
        .is_some_and(|b| b == BRANCH)
        || refname
            .strip_prefix("refs/remotes/")
            .and_then(|r| r.strip_suffix(BRANCH))
            .is_some_and(|remote| remote.ends_with('/'))
}

/// The tips the ledger is read from here: the local branch, then the remote-tracking one. A
/// fresh clone has only the second.
pub(super) fn tips(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = resolve(root, &format!("refs/heads/{BRANCH}"))
        .into_iter()
        .chain(remote(root).and_then(|r| resolve(root, &tracking(&r))))
        .collect();
    out.dedup();
    out
}

fn resolve(root: &Path, rev: &str) -> Option<String> {
    Git::new(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(format!("{rev}^{{commit}}"))
        .try_run()
        .filter(|s| !s.is_empty())
}

fn is_ancestor(root: &Path, of: &str, tip: &str) -> bool {
    Git::new(root)
        .args(["merge-base", "--is-ancestor"])
        .revs([of, tip])
        .succeeded()
}

/// Where this corpus's entries are in the ledger's tree: its path in the repository, then
/// [`DIR`].
fn dir(root: &Path) -> Result<String> {
    Ok(git(root, None, &["rev-parse", "--show-prefix"], None)? + DIR)
}

/// The entries `tip` holds, by path: this corpus's under `dir`, or every corpus's under `""`.
fn listing(root: &Path, tip: &str, dir: &str) -> Result<BTreeMap<String, String>> {
    let out = Git::new(root)
        .args(["ls-tree", "-r", "-z", "--full-tree"])
        .rev(tip)
        .run()?;
    Ok(out
        .split('\0')
        .filter_map(|row| {
            let (meta, path) = row.split_once('\t')?;
            let oid = meta.strip_prefix("100644 blob ")?;
            let (at, name) = path.rsplit_once('/')?;
            let entry = format!("/{at}/").ends_with("/acts/")
                && (dir.is_empty() || dir.strip_suffix('/') == Some(at))
                && name.ends_with(".json");
            entry.then(|| (path.to_string(), oid.to_string()))
        })
        .collect())
}

/// Each blob's bytes, in the order asked, through one `cat-file`.
fn contents(root: &Path, oids: &[&String]) -> Result<Vec<Vec<u8>>> {
    let ask: String = oids.iter().fold(String::new(), |mut s, o| {
        let _ = writeln!(s, "{o}");
        s
    });
    let out = Git::new(root)
        .args(["cat-file", "--batch"])
        .stdin(ask.into_bytes())
        .output()?;
    let mut rest = out.stdout.as_slice();
    let mut bodies = Vec::with_capacity(oids.len());
    for oid in oids {
        let body = (|| {
            let end = rest.iter().position(|b| *b == b'\n')?;
            let size: usize = std::str::from_utf8(&rest[..end])
                .ok()?
                .strip_prefix(&format!("{oid} blob "))?
                .parse()
                .ok()?;
            let body = rest.get(end + 1..end + 1 + size)?.to_vec();
            rest = rest.get(end + 2 + size..)?;
            Some(body)
        })();
        bodies.push(body.with_context(|| format!("reading {oid} from {BRANCH}"))?);
    }
    Ok(bodies)
}

/// One act in the report.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ActRow {
    #[serde(flatten)]
    pub entry: Entry,
    /// Settled since the last round recorded on this branch in this checkout. `null` where none
    /// was recorded.
    pub since_last: Option<bool>,
    /// Settled on the commit this checkout stands on.
    pub at_head: bool,
    /// The newest entry for its argv, and not kept: the last time this act was tried, it failed.
    /// Always false on an entry whose argv was withheld, which matches no other.
    pub failed_last: bool,
}

/// `yidam cycle acts`: the ledger, newest first.
#[derive(Debug, serde::Serialize)]
pub struct ActsReport {
    pub acts: Vec<ActRow>,
    pub acts_ledger: LedgerState,
}

/// What the ledger is, beside its entries.
#[derive(Debug, serde::Serialize)]
pub struct LedgerState {
    pub branch: &'static str,
    /// Whether any ledger is here, local or remote-tracking. `false` is not *nothing was tried*:
    /// a single-branch clone holds no ledger however many entries the remote has.
    pub present: bool,
    /// Entries this binary could not read, in another format or damaged. In no other count.
    pub unread: usize,
    /// Entries the remote-tracking branch does not hold.
    pub unpushed: usize,
    /// The push that shares them. `null` where there is no remote.
    pub push: Option<String>,
}

/// Read the ledger as this checkout sees it: the local branch and the remote-tracking one,
/// together.
pub(super) fn report(root: &Path) -> Result<ActsReport> {
    let dir = dir(root)?;
    let tips = tips(root);
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    for tip in &tips {
        paths.extend(listing(root, tip, &dir)?);
    }
    let shared = match remote(root).and_then(|r| resolve(root, &tracking(&r))) {
        Some(tip) => listing(root, &tip, &dir)?,
        None => BTreeMap::new(),
    };
    // What the last round had already seen. A tip that is gone hides nothing: its entries read
    // as new, which is the direction that shows a failure twice and not never.
    let seen: Option<BTreeSet<String>> = round::load(root, current_branch(root).as_deref())
        .ok()
        .flatten()
        .map(|last: Round| {
            last.acts
                .iter()
                .filter_map(|tip| listing(root, tip, &dir).ok())
                .flat_map(BTreeMap::into_keys)
                .collect()
        });
    let head = resolve(root, "HEAD");

    let oids: Vec<&String> = paths.values().collect();
    let mut read: Vec<(&String, Entry)> = Vec::new();
    let mut unread = 0;
    for (path, body) in paths.keys().zip(contents(root, &oids)?) {
        match serde_json::from_slice::<Entry>(&body) {
            Ok(e) if e.format == FORMAT => read.push((path, e)),
            _ => unread += 1,
        }
    }
    read.sort_by(|a, b| (&b.1.at, b.0).cmp(&(&a.1.at, a.0)));

    let mut newest: BTreeSet<Vec<String>> = BTreeSet::new();
    let acts = read
        .into_iter()
        .map(|(path, entry)| ActRow {
            since_last: seen.as_ref().map(|s| !s.contains(path)),
            at_head: entry.commit.is_some() && entry.commit == head,
            failed_last: entry.argv.clone().is_some_and(|a| newest.insert(a))
                && entry.outcome != Outcome::Kept,
            entry,
        })
        .collect();
    Ok(ActsReport {
        acts,
        acts_ledger: LedgerState {
            branch: BRANCH,
            present: !tips.is_empty(),
            unread,
            unpushed: paths.keys().filter(|p| !shared.contains_key(*p)).count(),
            push: push_command(root),
        },
    })
}

// ── text ──────────────────────────────────────────────────────────────────────

/// How many acts the text report lists before it counts the rest.
const SHOWN: usize = 20;

/// `text` with nothing a terminal would obey. An entry can come from another clone, so what the
/// writer here refuses is not refused there.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn argv_text(entry: &Entry) -> String {
    match &entry.argv {
        Some(argv) => plain(&argv.join(" ")),
        None => "(argv withheld)".to_string(),
    }
}

/// What the gates did: `lint 0 → 2 failing (3 → 5 found) · graph-check …`.
fn gates_text(entry: &Entry) -> String {
    let Some(after) = entry.after else {
        return "the gates could not be read".to_string();
    };
    let one = |name: &str, before: Option<Gate>, after: Gate| match before {
        Some(b) => format!(
            "{name} {} → {} failing ({} → {} found)",
            b.failing, after.failing, b.findings, after.findings
        ),
        None => format!(
            "{name} {} failing ({} found)",
            after.failing, after.findings
        ),
    };
    let mut out = format!(
        "{} · {}",
        one("lint", entry.before.map(|b| b.lint), after.lint),
        one(
            "graph-check",
            entry.before.map(|b| b.graph_check),
            after.graph_check
        )
    );
    if entry.before.is_none() {
        out.push_str(", with no round to compare against");
    }
    for m in entry.moved.iter().flatten() {
        let check = plain(&m.check);
        if m.arrived > 0 {
            let _ = write!(out, " · +{} {check}", m.arrived);
        }
        if m.left > 0 {
            let _ = write!(out, " · -{} {check}", m.left);
        }
    }
    out
}

pub(super) fn render_settled(s: &Settled) -> String {
    let mut out = format!(
        "{} — {}\n  {}\n",
        s.entry.outcome.name(),
        argv_text(&s.entry),
        gates_text(&s.entry)
    );
    if let Some(why) = &s.unread {
        let _ = writeln!(out, "  ({why})");
    }
    if s.entry.argv.is_none() {
        out.push_str(
            "  This argv is not one `yidam cycle` hands out, so none of its words were stored.\n",
        );
    }
    let _ = write!(
        out,
        "Recorded on {BRANCH} at {}. Nothing was pushed.",
        s.commit
    );
    match &s.push {
        Some(push) => {
            let _ = write!(out, "\nTo keep it past this checkout: {push}");
        }
        None => out.push_str("\nThis repository has no remote, so the ledger is here alone."),
    }
    out
}

fn row(out: &mut String, r: &ActRow) {
    let e = &r.entry;
    let on = e.branch.as_deref().map_or("a detached HEAD".into(), plain);
    let commit = e.commit.as_deref().unwrap_or("no commit");
    let _ = writeln!(
        out,
        "  {}  {:<7}  {}  on {on} at {}{}",
        plain(&e.at),
        e.outcome.name(),
        argv_text(e),
        plain(commit.get(..8).unwrap_or(commit)),
        if r.at_head { " (this commit)" } else { "" }
    );
    if let Some(why) = &e.reason {
        let _ = writeln!(out, "      {}", plain(why));
    }
    let _ = writeln!(out, "      {}", gates_text(e));
}

pub(super) fn render(r: &ActsReport) -> String {
    let l = &r.acts_ledger;
    if !l.present {
        return format!(
            "No ledger of acts is here: this clone holds no {BRANCH} branch.\n\
             That is not the same as nothing having been tried. A single-branch clone does not \
             fetch it, and an\nunpushed ledger is in the clone that wrote it. `yidam cycle \
             settle` writes the first entry."
        );
    }
    let mut out = format!("yidam cycle acts — {} act(s) on {BRANCH}\n", r.acts.len());
    let mut section = |title: &str, rows: Vec<&ActRow>| {
        if rows.is_empty() {
            return;
        }
        let _ = writeln!(out, "\n{title}");
        for r in rows.iter().take(SHOWN) {
            row(&mut out, r);
        }
        if rows.len() > SHOWN {
            let _ = writeln!(out, "  …and {} more — `--format json`", rows.len() - SHOWN);
        }
    };
    section(
        "failed the last time it was tried",
        r.acts.iter().filter(|a| a.failed_last).collect(),
    );
    section(
        "since the last round",
        r.acts
            .iter()
            .filter(|a| a.since_last == Some(true))
            .collect(),
    );
    let (title, rest): (_, Vec<&ActRow>) = if r.acts.iter().any(|a| a.since_last.is_some()) {
        (
            "before the last round",
            r.acts
                .iter()
                .filter(|a| a.since_last == Some(false))
                .collect(),
        )
    } else {
        (
            "every act (no round is recorded on this branch, so none is marked as since it)",
            r.acts.iter().collect(),
        )
    };
    section(title, rest);
    if l.unread > 0 {
        let _ = writeln!(
            out,
            "\n{} entry(ies) could not be read, and are in no list above.",
            l.unread
        );
    }
    match (&l.push, l.unpushed) {
        (_, 0) => {}
        (Some(push), n) => {
            let _ = writeln!(out, "\n{n} act(s) are not on the remote yet: {push}");
        }
        (None, n) => {
            let _ = writeln!(
                out,
                "\n{n} act(s) are in this clone alone: it has no remote."
            );
        }
    }
    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests;
