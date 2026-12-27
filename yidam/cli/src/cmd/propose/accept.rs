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
//! They are counted by file, where `lint` names a line. An `open:` draft adds lines above such a
//! finding, so its name changes and the finding does not (#2937). A baseline entry that names the
//! old line goes stale, and that is a row of the table and no failure the drafts bring.
//!
//! Undoing is `git reset --keep`, which refuses to discard a local change. The drafts stay on
//! their branch throughout, so nothing this does can lose one.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::decline::Declines;
use super::files::Files;
use super::list::{open, OpenDraft, OpenProposal};
use super::write::{current_branch, git, head, short_of};
use crate::cmd::lint::model::Check;
use crate::cmd::lint::{self, baseline};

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
    let brought = gate.brought(&gate_before);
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
    /// Dated findings that do not fail yet. Only these can fail later with nothing done.
    waiting: Vec<Key>,
    /// Every finding `lint` has.
    said: Vec<Said>,
    files: Files,
}

/// One finding, under the check and the file it is about.
struct Said {
    key: Key,
    /// What `lint` calls it, which can be a line of the file.
    node: String,
    words: String,
    /// Whether the ratchet counts it.
    gates: bool,
}

/// How many of `rows` are `key`.
fn count(rows: &[Key], key: &Key) -> usize {
    rows.iter().filter(|k| *k == key).count()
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

/// What `expire_record` says of the baseline's `expire_after`, where it fails the gate.
fn unargued(diff: &baseline::Diff) -> Option<String> {
    let line = diff.argument.line().filter(|_| diff.argument.fails())?;
    Some(line.trim_start_matches("lint: ").to_string())
}

impl Gate {
    fn read(root: &Path) -> Result<Self> {
        let checks = super::checks(root)?;
        let files = Files::committed(root)?;
        let baseline::Gated { baseline, diff } = baseline::gate(root, &checks)?;
        let mut waiting = Vec::new();
        let mut said = Vec::new();
        for c in &checks {
            for v in &c.violations {
                let key = (c.id.to_string(), files.or_name(&v.node).to_string());
                let gates = c.gates(v);
                if v.age.is_some() && !gates {
                    waiting.push(key.clone());
                }
                said.push(Said {
                    key,
                    node: v.node.clone(),
                    words: v.detail.clone(),
                    gates,
                });
            }
        }
        Ok(Self {
            checks,
            baseline,
            diff,
            waiting,
            said,
            files,
        })
    }

    /// `rows`, each under its file.
    fn by_file(&self, rows: Vec<Key>) -> Vec<Key> {
        let file = |node: String| self.files.or_name(&node).to_string();
        rows.into_iter().map(|(c, node)| (c, file(node))).collect()
    }

    /// What fails now because of the drafts, one line each.
    ///
    /// By count: how many more findings of the pair the baseline does not hold, less those a
    /// clock moved, and those whose entry stands under the line they were on. Never more than the
    /// rise in what fails, so an entry that leaves the baseline with its finding already failing
    /// is not charged a second time.
    fn brought(&self, before: &Self) -> Vec<String> {
        let mut out = Vec::new();
        if unargued(&before.diff).is_none() {
            out.extend(unargued(&self.diff).map(|said| format!("  {said}")));
        }
        let both = |of: fn(&baseline::Diff) -> Vec<Key>| {
            (
                self.by_file(of(&self.diff)),
                before.by_file(of(&before.diff)),
            )
        };
        let (now, then) = both(failing);
        let (new, held) = both(introduced);
        let (stale, stood) = both(|diff| diff.resolved.clone());
        for key in new.iter().collect::<BTreeSet<_>>() {
            let rise = |now: &[Key], then: &[Key]| count(now, key).saturating_sub(count(then, key));
            let escalated = rise(&before.waiting, &self.waiting);
            let brought = rise(&new, &held)
                .min(rise(&now, &then))
                .saturating_sub(escalated + rise(&stale, &stood));
            let lines = self.words(key, before).into_iter().take(brought);
            out.extend(lines.map(|s| format!("  [{}] {} — {}", key.0, s.node, s.words)));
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

    /// `key`'s findings, the ones whose words were not said `before` first.
    fn words(&self, key: &Key, before: &Self) -> Vec<&Said> {
        let mut then: Vec<&str> = before
            .said
            .iter()
            .filter(|s| s.key == *key)
            .map(|s| s.words.as_str())
            .collect();
        let now = self.said.iter().filter(|s| s.gates && s.key == *key);
        let (old, mut new): (Vec<&Said>, Vec<&Said>) = now.partition(|s| {
            let at = then.iter().position(|t| *t == s.words);
            at.map(|i| then.swap_remove(i)).is_some()
        });
        new.extend(old);
        new
    }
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
    out.push_str(&gate_said(&a.gate, &a.tightened));
    out.push_str("Nothing was pushed.\n");
    let _ = write!(
        out,
        "`git reset --keep {}` undoes this. `yidam propose list` shows what is left.",
        a.before
    );
    out
}

/// What the gate says after the drafts, one paragraph for each thing that fails it.
fn gate_said(diff: &baseline::Diff, tightened: &[Key]) -> String {
    if diff.is_clean() {
        return "\nThe gate passes. ".to_string();
    }
    let mut out = String::new();
    let failing = less(failing(diff), tightened);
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
    if !diff.resolved.is_empty() {
        let _ = writeln!(
            out,
            "\nThe gate is red on {} baseline entry(ies) that no longer occur:",
            diff.resolved.len()
        );
        list(&mut out, &diff.resolved);
        out.push_str(match diff.introduced.is_empty() {
            true => "Run `yidam lint --bless` to take them out, and commit the baseline.\n",
            // A blessing takes the whole run, so it is not offered as if it did only this.
            false => {
                "`yidam lint --bless` takes them out. It also accepts each finding above that \
                 the baseline does not hold.\n"
            }
        });
        // Named by its words: its node can have another finding of its check above.
        if !diff.expired.is_empty() {
            out.push_str("It does not clear a finding whose baseline entry expired. Still red:\n");
            for e in &diff.expired {
                let _ = writeln!(out, "  [{}] {} — {}", e.check, e.node, e.detail);
            }
        }
    }
    if let Some(said) = unargued(diff) {
        let _ = writeln!(out, "\nThe gate is red on the baseline's expiry: {said}");
    }
    out.push('\n');
    out
}
