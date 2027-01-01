//! `yidam propose accept` — take named drafts onto the current branch, gated (#2537).
//!
//! A cherry-pick with the gate on the end of it, and one promise: **either every named draft
//! lands, or the branch is where it was.** A non-zero exit always means the second.
//!
//! | What it meets | What it does |
//! |---|---|
//! | `.yidam/` uncommitted, or anything staged | refuses before it starts. The gate reads the working tree, and would judge an edit no draft made |
//! | An unstaged edit elsewhere | leaves it alone. git refuses the pick if a draft touches that file |
//! | A conflict | aborts the pick. Resolving one is a person's |
//! | A failure the drafts bring | puts the branch back |
//! | A failure that was already reported | takes the drafts, and says the gate is red on a finding they did not bring |
//! | A failure the drafts bring by changing a threshold | takes the drafts, and says that they brought it |
//! | A baseline entry the drafts made stale | takes the drafts and says to bless |
//! | A finding the drafts moved to another line | takes the drafts, says that it moved, and says what a blessing costs |
//!
//! It says the gate passes only where [`baseline::Diff::is_clean`] does, which is what `lint`
//! exits on (#2845). A stale entry is red there too, and refusing it would refuse a repair.
//!
//! The row before it is not leniency. An `open:` draft records a finding that is failing the gate
//! and does not answer it, so refusing on any red gate would refuse most of what `propose`
//! drafts. A finding that was a warning and has escalated counts as already reported: the
//! clock moved it, and any commit would have.
//!
//! A draft that lowers `[lint] escalate_after` or the baseline's `expire_after` can make a finding
//! fail too. It is taken, since the finding was there before. But the run says that the draft
//! brought the failure, where the finding would not fail under what stood before it (#2890).
//!
//! **Findings are counted, as the ratchet counts them (#2844).** A second finding of one check
//! on one node is a failure the drafts bring, whatever the node already had. A draft that
//! fixes one and adds another leaves the count where it was, and that is not one: `lint` tells
//! two findings of a check on a node apart by nothing, so it does not report the swap either.
//!
//! **A finding whose line moved is the same finding (#2937).** Some checks name `path:line`, and an
//! `open:` draft adds lines above such a finding, so `lint` then calls it by another name. It is
//! followed there where its check, its file and its words are what they were, and the count is
//! made with every name as it is now: the failures from before, and the baseline's entries. A
//! finding with other words is another finding, and one whose entry a draft took out is no
//! longer forgiven, so both are charged. Its words are read without what they measure, such as
//! the length of a file that a draft beside it adds lines to: [`Violation::about`] (#2966).
//!
//! **Where a finding of a file was followed to another line, a swap on a line of that file is not
//! counted (#2966).** Line 9 is then another line than it was. A finding that is gone from it
//! leaves the count, and its entry forgives nothing there. The rule needs a finding that was
//! followed, and not only lines that moved. A draft can add lines above the one finding a file
//! has, remove it, and put another on the line of its old number. Nothing was followed there,
//! so that is a swap like any other, and it is taken.
//!
//! [`Violation::about`]: crate::cmd::lint::model::Violation::about
//!
//! Undoing is `git reset --keep`, which refuses to discard a local change. The drafts stay on
//! their branch throughout, so nothing this does can lose one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::decline::Declines;
use super::files::Files;
use super::list::{open, OpenDraft, OpenProposal};
use super::write::{current_branch, git, head, short_of};
use crate::cmd::lint::model::Check;
use crate::cmd::lint::{self, baseline, baseline::Entry};

/// What the ratchet identifies a finding by: `(check, node)`.
type Key = (String, String);

/// What landed.
#[derive(Debug)]
pub(super) struct Accepted {
    branch: String,
    before: String,
    after: String,
    drafts: Vec<OpenDraft>,
    /// The gate over them. The drafts brought nothing failing in it but [`Self::tightened`].
    gate: baseline::Diff,
    /// The findings failing in it that would not under the thresholds the drafts replaced.
    tightened: Vec<Key>,
    /// The findings the drafts moved to another line.
    moved: Vec<Moved>,
}

pub(super) fn accept(root: &Path, names: &[String]) -> Result<Accepted> {
    crate::projection::refuse_if_projection(root, "propose accept")?;
    crate::paths::require_yidam_repo(root)?;
    let branch = require_ready(root)?;
    let proposals = open(root, &Declines::default())?;
    let drafts = named(&proposals, names, &branch)?;
    let gate_before = Gate::read(root)?;
    let (before, before_short) = head(root)?;

    pick(root, &proposals, &drafts, &before)
        .with_context(|| format!("nothing was taken: `{branch}` is at {before_short}"))?;

    let tip = head(root)?.0;
    let failed = |lines: &str| {
        format!(
            "these drafts would fail the gate:\n{lines}\n\n  Nothing was taken: `{branch}` was \
             put back to {before_short}, and the drafts still stand on their branch."
        )
    };
    // Put back either way. A gate that could not be read gave no verdict on the drafts.
    let gate = match Gate::read(root) {
        Ok(gate) => gate,
        Err(e) => {
            put_back(root, &branch, &before, &tip)?;
            bail!(failed(&format!("the gate could not be read: {e:#}")));
        }
    };
    let moved = gate.moved(&gate_before);
    let brought = gate.brought(&gate_before, &moved);
    if !brought.is_empty() {
        put_back(root, &branch, &before, &tip)?;
        return Err(crate::report::GateFailed::saying(failed(&brought.join("\n"))).into());
    }
    let tightened = gate.tightened(root, &gate_before);
    Ok(Accepted {
        branch,
        before: before_short,
        after: short_of(root, &tip),
        drafts,
        gate: gate.diff,
        tightened,
        moved,
    })
}

/// The branch the drafts would land on, once nothing in the checkout stands in the way.
fn require_ready(root: &Path) -> Result<String> {
    let Some(branch) = current_branch(root) else {
        bail!(
            "HEAD is detached, so there is no branch to take a draft onto. Nothing was changed.\n  {}",
            match crate::git::base_branch(root).map(|b| (crate::worktree::holding(root, &b), b)) {
                Some((Some(at), base)) => format!(
                    "{base} is checked out at {}; run `yidam propose accept` there.",
                    at.display()
                ),
                Some((None, base)) =>
                    format!("`git switch {base}` first, then run this again."),
                None => "`git switch <branch>` first, then run this again.".to_string(),
            }
        );
    };
    if let Some(what) = in_progress(root)? {
        bail!(
            "git is in the middle of another operation here ({what} exists). Finish or abort it \
             first. Nothing was changed."
        );
    }
    let corpus = git(root, None, &["status", "--porcelain", "--", ".yidam"], None)?;
    let staged = git(root, None, &["diff", "--cached", "--name-status"], None)?;
    if !corpus.is_empty() || !staged.is_empty() {
        let files: BTreeSet<&str> = corpus
            .lines()
            .chain(staged.lines())
            .map(str::trim)
            .collect();
        bail!(
            "`.yidam/` has uncommitted changes, or something is staged, and the gate would judge \
             those with the drafts:\n  {}\n\n  Commit or stash them first. Nothing was changed.",
            files.into_iter().collect::<Vec<_>>().join("\n  ")
        );
    }
    Ok(branch)
}

/// The state file of a merge, pick, revert or rebase somebody has not finished.
fn in_progress(root: &Path) -> Result<Option<&'static str>> {
    for name in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "sequencer",
        "rebase-merge",
        "rebase-apply",
    ] {
        let path = git(root, None, &["rev-parse", "--git-path", name], None)?;
        if root.join(path).exists() {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

/// The drafts `names` picks out, in the order their branches hold them.
///
/// That order and not the caller's: drafts on one file build on one another.
fn named(proposals: &[OpenProposal], names: &[String], onto: &str) -> Result<Vec<OpenDraft>> {
    let all = || {
        proposals
            .iter()
            .flat_map(|p| p.drafts.iter().map(move |d| (p, d)))
    };
    let mut wanted = BTreeSet::new();
    for name in names {
        // A branch name is refused rather than read as its tip, which is one draft of several.
        let hex = name.len() >= 4 && name.bytes().all(|b| b.is_ascii_hexdigit());
        let lower = name.to_ascii_lowercase();
        let found: BTreeSet<&str> = all()
            .filter(|(_, d)| hex && d.sha.starts_with(&lower))
            .map(|(_, d)| d.sha.as_str())
            .collect();
        let sha = match found.len() {
            1 => *found.first().context("one draft was found")?,
            0 => bail!(
                "`{name}` is not a draft on any open proposal. `yidam propose list` names each \
                 one by its commit. Nothing was changed."
            ),
            n => bail!("`{name}` names {n} drafts; give more of the sha. Nothing was changed."),
        };
        wanted.insert(sha.to_string());
    }
    let mut out: Vec<OpenDraft> = Vec::new();
    for (p, d) in all().filter(|(_, d)| wanted.contains(&d.sha)) {
        if d.taken {
            bail!(
                "{} is already on `{onto}`: {}. Nothing was changed.",
                d.commit,
                d.subject
            );
        }
        // A seat's position is held on `ma/<seat>`, by whoever answers for the seat.
        if p.branch.starts_with("propose/elector/") {
            bail!(
                "{} is an elector's position, which is taken onto its own `ma/` branch as the \
                 commit's message says (`git show {}`). Nothing was changed.",
                d.commit,
                d.commit
            );
        }
        if !out.iter().any(|seen| seen.sha == d.sha) {
            out.push(d.clone());
        }
    }
    Ok(out)
}

/// Cherry-pick every draft, or leave the branch at `before`.
fn pick(root: &Path, proposals: &[OpenProposal], drafts: &[OpenDraft], before: &str) -> Result<()> {
    let out = crate::git::Git::new(root)
        .arg("cherry-pick")
        .args(drafts.iter().map(|d| &d.sha))
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    // Read before the abort, which clears all three.
    let stopped = git(root, None, &["rev-parse", "CHERRY_PICK_HEAD"], None).ok();
    let stopped = drafts.iter().find(|d| Some(&d.sha) == stopped.as_ref());
    let conflicts = git(
        root,
        None,
        &["diff", "--name-only", "--diff-filter=U"],
        None,
    )?;
    let empty = git(root, None, &["diff", "--cached", "--quiet"], None).is_ok();
    // `require_ready` found no pick in progress, so one that stands now is this one.
    if in_progress(root)?.is_some() {
        git(root, None, &["cherry-pick", "--abort"], None).context(
            "the pick stopped and could not be aborted, so it is still in progress. `git status` \
             shows it, and `git cherry-pick --abort` ends it",
        )?;
    }
    let now = head(root)?.0;
    if now != before {
        bail!(
            "the pick stopped and left the branch at {now}. `git reset --keep {before}` puts it \
             back"
        );
    }
    match stopped {
        Some(d) if !conflicts.is_empty() => bail!(
            "{} ({}: {}) conflicts in {}.{}",
            d.commit,
            d.verb,
            d.subject,
            conflicts.lines().collect::<Vec<_>>().join(", "),
            builds_on(proposals, drafts, d),
        ),
        Some(d) if empty => bail!(
            "{} ({}: {}) changes nothing here: the branch already holds it",
            d.commit,
            d.verb,
            d.subject
        ),
        _ => bail!(
            "git would not pick them:\n{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

/// The earlier drafts on `d`'s branch that write a file `d` writes and were not named.
fn builds_on(proposals: &[OpenProposal], named: &[OpenDraft], d: &OpenDraft) -> String {
    let earlier: Vec<&str> = proposals
        .iter()
        .find(|p| p.drafts.iter().any(|x| x.sha == d.sha))
        .into_iter()
        .flat_map(|p| p.drafts.iter().take_while(|x| x.sha != d.sha))
        .filter(|x| !x.taken && !named.iter().any(|n| n.sha == x.sha))
        .filter(|x| x.paths.iter().any(|path| d.paths.contains(path)))
        .map(|x| x.commit.as_str())
        .collect();
    if earlier.is_empty() {
        return String::new();
    }
    format!(
        " It was drafted on top of {}, which writes the same file and was not named.",
        earlier.join(", ")
    )
}

fn put_back(root: &Path, branch: &str, before: &str, tip: &str) -> Result<()> {
    let undo = format!("`git reset --keep {before}` undoes them");
    if head(root)?.0 != tip {
        bail!("the drafts fail the gate, but `{branch}` moved while it was read. {undo}");
    }
    git(root, None, &["reset", "--keep", before], None).with_context(|| {
        format!("the drafts fail the gate and are still on `{branch}`, at {tip}. {undo}")
    })?;
    Ok(())
}

/// The gate at one moment.
struct Gate {
    checks: Vec<Check>,
    baseline: baseline::Baseline,
    /// What `lint` gates on, read by the function it reads it with.
    diff: baseline::Diff,
    /// The corpus's history, which the baseline's clock is read against.
    commits: Vec<String>,
    files: Files,
    /// Every finding `lint` has.
    said: Vec<Said>,
}

/// One finding, and how the gate takes it.
struct Said {
    key: Key,
    words: String,
    /// The words without what they measure: what tells it from another under its name.
    about: String,
    stands: Stands,
}

#[derive(Clone, PartialEq)]
enum Stands {
    /// A warning no clock moves.
    Warns,
    /// Dated, and not failing yet. Only this one can fail later with nothing done.
    Waits,
    /// In the baseline, and forgiven.
    Held(Entry),
    /// In the baseline, and out of time.
    Expired(Entry),
    Introduced,
}

impl Stands {
    fn fails(&self) -> bool {
        matches!(self, Self::Expired(_) | Self::Introduced)
    }

    fn gates(&self) -> bool {
        !matches!(self, Self::Warns | Self::Waits)
    }

    fn entry(&self) -> Option<&Entry> {
        match self {
            Self::Held(e) | Self::Expired(e) => Some(e),
            Self::Warns | Self::Waits | Self::Introduced => None,
        }
    }
}

/// One finding the drafts moved to another line of its file.
#[derive(Debug)]
struct Moved {
    check: String,
    from: String,
    to: String,
    /// Where it was in [`Gate::said`] before the drafts.
    at: usize,
    /// The baseline entry that was its own.
    entry: Option<Entry>,
    /// Whether it fails now.
    fails: bool,
}

/// Every finding of `checks`, judged under `baseline`.
fn judged(checks: &[Check], baseline: &baseline::Baseline, commits: &[String]) -> Vec<Said> {
    let mut out = Vec::new();
    for c in checks {
        for (v, taken) in baseline::pair(c, baseline.entries(c.id), commits).found {
            let stands = match taken.map(|(_, e)| e.clone()) {
                Some(e) if baseline.out_of_time(&e, commits).is_some() => Stands::Expired(e),
                Some(e) => Stands::Held(e),
                None if c.gates(v) => Stands::Introduced,
                None if v.age.is_some() => Stands::Waits,
                None => Stands::Warns,
            };
            out.push(Said {
                key: (c.id.to_string(), v.node.clone()),
                words: v.detail.clone(),
                about: v.about().to_string(),
                stands,
            });
        }
    }
    out
}

/// The places in `rows` of each finding that `others` does not have under the same name.
fn unmatched(rows: &[Said], others: &[Said]) -> Vec<usize> {
    let mut held: BTreeMap<(&Key, &str), usize> = BTreeMap::new();
    for s in others {
        *held.entry((&s.key, &s.about)).or_default() += 1;
    }
    let rows = rows.iter().enumerate();
    rows.filter(|(_, s)| match held.get_mut(&(&s.key, s.about.as_str())) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => true,
    })
    .map(|(at, _)| at)
    .collect()
}

fn introduced(diff: &baseline::Diff) -> Vec<Key> {
    let rows = diff.introduced.iter();
    rows.map(|i| (i.check.clone(), i.node.clone())).collect()
}

/// `rows` without one of each of `taken`.
fn less(mut rows: Vec<Key>, taken: &[Key]) -> Vec<Key> {
    for key in taken {
        if let Some(at) = rows.iter().position(|k| k == key) {
            rows.remove(at);
        }
    }
    rows
}

/// Each finding failing the gate: introduced, or in the baseline and out of time.
fn failing(diff: &baseline::Diff) -> Vec<Key> {
    let expired = diff.expired.iter();
    let expired = expired.map(|e| (e.check.clone(), e.node.clone()));
    let mut out: Vec<Key> = introduced(diff).into_iter().chain(expired).collect();
    out.sort();
    out
}

/// What is wrong with the baseline's `expire_after`, where no decision record argues it.
fn unargued(diff: &baseline::Diff) -> Option<String> {
    let line = diff.argument.line().filter(|_| diff.argument.fails())?;
    Some(line.trim_start_matches("lint: ").to_string())
}

impl Gate {
    fn read(root: &Path) -> Result<Self> {
        let checks = super::checks(root)?;
        let files = Files::committed(root)?;
        let baseline::Gated { baseline, diff } = baseline::gate(root, &checks)?;
        // Read as none, no baselined entry has an age, and one past its limit passes the gate.
        let commits = lint::unread::asked(root, lint::history::read_corpus_commits(root))
            .context("git could not be asked for the corpus's commits")?;
        let said = judged(&checks, &baseline, &commits);
        Ok(Self {
            checks,
            baseline,
            diff,
            commits,
            files,
            said,
        })
    }

    /// The findings that were on another line `before`: one check, one file and about the
    /// same thing, under a name that was not there.
    fn moved(&self, before: &Self) -> Vec<Moved> {
        let mut came = unmatched(&self.said, &before.said);
        let mut out = Vec::new();
        for at in unmatched(&before.said, &self.said) {
            let was = &before.said[at];
            let (check, from) = &was.key;
            let Some(file) = before.files.of(from) else {
                continue;
            };
            let same = |now: &Said| {
                now.key.0 == *check
                    && now.about == was.about
                    && self.files.of(&now.key.1) == Some(file)
            };
            let Some(i) = came.iter().position(|i| same(&self.said[*i])) else {
                continue;
            };
            let now = &self.said[came.remove(i)];
            out.push(Moved {
                check: check.clone(),
                from: from.clone(),
                to: now.key.1.clone(),
                at,
                entry: was.stands.entry().cloned(),
                fails: now.stands.fails(),
            });
        }
        out
    }

    /// The places in [`Gate::said`] `before` of each finding that is gone from a line of a file
    /// in which another was followed to a new line.
    fn gone(&self, before: &Self, moved: &[Moved]) -> BTreeSet<usize> {
        let file = |node: &str| before.files.of(node).map(str::to_string);
        let shifted: BTreeSet<Option<String>> = moved.iter().map(|m| file(&m.from)).collect();
        let followed: BTreeSet<usize> = moved.iter().map(|m| m.at).collect();
        let left = unmatched(&before.said, &self.said).into_iter();
        left.filter(|at| {
            let node = &before.said[*at].key.1;
            let of = file(node);
            // Where the name is the file, no line is in it to have moved.
            !followed.contains(at) && of.as_deref() != Some(node) && shifted.contains(&of)
        })
        .collect()
    }

    /// This baseline with the entry of each finding in `moved` under the line it is on now, and
    /// without the entry of each in `gone`. An entry the drafts took out or changed is not put
    /// back.
    fn following(&self, moved: &[Moved], gone: &[&Said]) -> baseline::Baseline {
        let mut out = self.baseline.clone();
        // Placed in the baseline as it stood: one finding can move onto the line another left.
        let mut taken: BTreeSet<(&str, usize)> = BTreeSet::new();
        for m in moved {
            let held = self.baseline.entries(&m.check).iter().enumerate();
            let mut own = held.filter(|(i, e)| {
                Some(*e) == m.entry.as_ref() && !taken.contains(&(m.check.as_str(), *i))
            });
            let Some((i, _)) = own.next() else {
                continue;
            };
            if let Some(e) = out.violations.get_mut(&m.check).and_then(|v| v.get_mut(i)) {
                e.node.clone_from(&m.to);
            }
            taken.insert((&m.check, i));
        }
        let mut spent: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for s in gone {
            let check = s.key.0.as_str();
            let mut held = self.baseline.entries(check).iter().enumerate();
            let own =
                held.find(|(i, e)| Some(*e) == s.stands.entry() && !taken.contains(&(check, *i)));
            if let Some((i, _)) = own {
                taken.insert((check, i));
                spent.entry(check).or_default().insert(i);
            }
        }
        for (check, at) in spent {
            if let Some(entries) = out.violations.get_mut(check) {
                let mut i = 0..;
                entries.retain(|_| i.next().is_none_or(|i| !at.contains(&i)));
            }
        }
        out
    }

    /// What fails now because of the drafts, one line each.
    ///
    /// By count, with every finding under the name it has now: how many more findings of the pair
    /// the baseline does not hold, less those a clock moved. Never more than the rise in what
    /// fails, so an entry that leaves the baseline with its finding already failing is not
    /// charged a second time.
    fn brought(&self, before: &Self, moved: &[Moved]) -> Vec<String> {
        let mut out = Vec::new();
        if unargued(&before.diff).is_none() {
            out.extend(unargued(&self.diff).map(|said| format!("  {said}")));
        }
        let gone = self.gone(before, moved);
        let left: Vec<&Said> = gone.iter().map(|at| &before.said[*at]).collect();
        let said = judged(&self.checks, &self.following(moved, &left), &self.commits);
        let mut then: Vec<(Key, &Said)> = before.said.iter().map(|s| (s.key.clone(), s)).collect();
        for m in moved {
            then[m.at].0 .1.clone_from(&m.to);
        }
        let mut at = 0..;
        then.retain(|_| at.next().is_none_or(|at| !gone.contains(&at)));
        let now: Vec<(Key, &Said)> = said.iter().map(|s| (s.key.clone(), s)).collect();
        let introduced = |s: &Stands| *s == Stands::Introduced;
        let waits = |s: &Stands| *s == Stands::Waits;
        let keys = now.iter().filter(|(_, s)| introduced(&s.stands));
        for key in keys.map(|(key, _)| key).collect::<BTreeSet<_>>() {
            let count = |rows: &[(Key, &Said)], of: &dyn Fn(&Stands) -> bool| {
                let rows = rows.iter().filter(|(k, s)| k == key && of(&s.stands));
                rows.count()
            };
            let rise =
                |of: &dyn Fn(&Stands) -> bool| count(&now, of).saturating_sub(count(&then, of));
            let escalated = count(&then, &waits).saturating_sub(count(&now, &waits));
            let brought = rise(&introduced)
                .min(rise(&Stands::fails))
                .saturating_sub(escalated);
            let gating = now.iter().filter(|(k, s)| k == key && s.stands.gates());
            let were = then.iter().filter(|(k, _)| k == key);
            let lines = new_first(gating.map(|r| r.1).collect(), were.map(|r| r.1).collect());
            let (check, node) = key;
            let lines = lines.into_iter().take(brought);
            out.extend(lines.map(|s| format!("  [{check}] {node} — {}", s.words)));
        }
        out
    }

    /// The findings failing now that would not under the thresholds and the baseline that stood
    /// `before`: the same findings at the same commit, judged by those.
    fn tightened(&self, root: &Path, before: &Self) -> Vec<Key> {
        let limit = lint::escalate_after(&before.checks);
        let checks = self.checks.iter().cloned();
        let checks: Vec<Check> = checks.map(|c| c.escalating_after(limit)).collect();
        let then = baseline::judge(root, &checks, before.baseline.clone()).diff;
        less(failing(&self.diff), &failing(&then))
    }
}

/// `now`, those about nothing in `then` first.
fn new_first<'a>(now: Vec<&'a Said>, mut then: Vec<&Said>) -> Vec<&'a Said> {
    let (old, mut new): (Vec<_>, Vec<_>) = now.into_iter().partition(|s| {
        let at = then.iter().position(|t| t.about == s.about);
        at.map(|i| then.swap_remove(i)).is_some()
    });
    new.extend(old);
    new
}

pub(super) fn render(a: &Accepted) -> String {
    let mut out = format!(
        "Took {} draft(s) onto `{}`, {}..{}:\n",
        a.drafts.len(),
        a.branch,
        a.before,
        a.after
    );
    for d in &a.drafts {
        let _ = writeln!(out, "  {}: {}", d.verb, d.subject);
    }
    out.push_str(&gate_said(&a.gate, &a.tightened, &a.moved));
    out.push_str("Nothing was pushed.\n");
    let _ = write!(
        out,
        "`git reset --keep {}` undoes this. `yidam propose list` shows what is left.",
        a.before
    );
    out
}

/// What the gate says after the drafts, one paragraph for each thing that fails it.
fn gate_said(diff: &baseline::Diff, tightened: &[Key], moved: &[Moved]) -> String {
    if diff.is_clean() {
        return "\nThe gate passes. ".to_string();
    }
    let mut out = String::new();
    let mut failing = less(failing(diff), tightened);
    let mut lines = Vec::new();
    // How many findings a blessing would accept because their entry is under another line.
    let mut unheld = 0;
    for m in moved.iter().filter(|m| m.fails) {
        let key = (m.check.clone(), m.to.clone());
        if let Some(at) = failing.iter().position(|k| *k == key) {
            failing.remove(at);
            unheld += usize::from(m.entry.is_some());
            lines.push(format!("  [{}] {} (was {})", m.check, m.to, m.from));
        }
    }
    // Its finding still occurs, under the name just given.
    let left: Vec<Key> = match unheld {
        0 => Vec::new(),
        _ => {
            let held = moved.iter().filter(|m| m.entry.is_some());
            held.map(|m| (m.check.clone(), m.from.clone())).collect()
        }
    };
    let stale = less(diff.resolved.clone(), &left);
    let list = |out: &mut String, keys: &[Key]| {
        for (check, node) in keys {
            let _ = writeln!(out, "  [{check}] {node}");
        }
    };
    if !failing.is_empty() {
        let _ = writeln!(
            out,
            "\nThe gate is red on {} finding(s) these drafts did not bring:",
            failing.len()
        );
        list(&mut out, &failing);
    }
    if !tightened.is_empty() {
        let _ = writeln!(
            out,
            "\nThe gate is red on {} finding(s) these drafts brought, by changing `[lint] \
             escalate_after` or the baseline's expiry:",
            tightened.len()
        );
        list(&mut out, tightened);
    }
    if !lines.is_empty() {
        let _ = writeln!(
            out,
            "\nThe gate is red on {} finding(s) these drafts moved to another line:\n{}",
            lines.len(),
            lines.join("\n")
        );
    }
    if unheld > 0 {
        let _ = writeln!(
            out,
            "The baseline holds {unheld} of them under the old line. `yidam lint --bless` records \
             the new one, but\nit matches an entry by its line, so the finding loses its `note` and \
             its `since` starts again."
        );
    }
    if !stale.is_empty() {
        let _ = writeln!(
            out,
            "\nThe gate is red on {} baseline entry(ies) that no longer occur:",
            stale.len()
        );
        list(&mut out, &stale);
        if diff.introduced.is_empty() {
            out.push_str("Run `yidam lint --bless` to take them out, and commit the baseline.\n");
        } else {
            out.push_str("`yidam lint --bless` takes them out.\n");
        }
    }
    // A blessing takes the whole run, so it is not offered as if it did only this.
    if !diff.resolved.is_empty() && diff.introduced.len() > unheld {
        out.push_str("It also accepts each finding above that the baseline does not hold.\n");
    }
    // Named by its words: its node can have another finding of its check above.
    if !diff.resolved.is_empty() && !diff.expired.is_empty() {
        out.push_str("It does not clear a finding whose baseline entry expired. Still red:\n");
        for e in &diff.expired {
            let _ = writeln!(out, "  [{}] {} — {}", e.check, e.node, e.detail);
        }
    }
    if let Some(said) = unargued(diff) {
        let _ = writeln!(out, "\nThe gate is red on the baseline's expiry: {said}");
    }
    out.push('\n');
    out
}
