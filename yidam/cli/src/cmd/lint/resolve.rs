//! `yidam lint --resolve`: merge the two sides of a lint baseline git could not (#2607).
//!
//! Two branches that each bless a violation conflict in `.yidam/lint-baseline.yml` when their
//! entries sort side by side. Taking one side and blessing again looks like the way out. It
//! restamps every entry the other side recorded and drops its note, so the debt is forgiven
//! twice. This keeps what both sides recorded.
//!
//! **An entry is kept while its violation occurs**, whichever side recorded it. That is why
//! this is a `lint` flag: only a run of the checks can say. It is also why every other file
//! has to be resolved first. A node still in conflict has no findings, and an entry dropped
//! for that reason would take its `since` with it.
//!
//! **A violation neither side recorded is not written.** The run that follows reports it as
//! introduced, as it would on any other commit.
//!
//! **An entry this machine cannot decide is kept** while what it is about is still there. The
//! merge may run where the vault cache is empty, and no run there can say whether a baselined
//! drift still occurs (#3354).
//!
//! **No clock is started here.** A `since` that names no commit in the merge's history gives way
//! to one that does, and otherwise stays as it was written. `lint` names it, and a blessing is
//! what starts it again (#3270).
//!
//! **What a person wrote is not chosen between.** Two notes are both kept. Where the sides
//! differ on `expire_after`, `expire_record` or the argument block, only that stays in
//! conflict, over entries already merged.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::baseline::{self, Baseline, Entry, RELATIVE};
use super::model::{Check, Subject, Undecided, Violation};
use super::unread;
use crate::conflict;
use crate::git::Git;

/// Puts the conflict back, for somebody who already took one side of it.
const PUT_BACK: &str = "`git checkout -m -- .yidam/lint-baseline.yml`";

/// The conflicted baseline, read before any check runs.
#[derive(Debug)]
pub(super) struct Sides {
    crlf: bool,
    ours: Baseline,
    theirs: Baseline,
    /// The whole file each side committed, where the index still holds them. The file on disk
    /// lacks an entry one side removed and git merged away without a conflict.
    staged: Option<(Baseline, Baseline)>,
    /// The common ancestor's file, where the index holds one.
    base: Option<Baseline>,
}

/// Read both sides, or `None` when the baseline is not in conflict.
///
/// The sides come from the file rather than from the index, so a hunk somebody has already
/// settled by hand stays settled.
pub(super) fn read(root: &Path) -> Result<Option<Sides>> {
    let path = baseline::path(root);
    let unmerged = conflict::unmerged(root)?;
    let stages = unmerged.iter().find(|u| u.rel == RELATIVE);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && stages.is_none() => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {RELATIVE}")),
    };
    let crlf = raw.contains("\r\n");
    let text = raw.replace("\r\n", "\n");
    let hunks = conflict::hunks(&text).map_err(|conflict::Unreadable| {
        anyhow::anyhow!(
            "the conflict markers in {RELATIVE} do not pair up, so it was left as it was. \
             {PUT_BACK} writes them again."
        )
    })?;
    if hunks.is_empty() {
        return match stages {
            None => Ok(None),
            Some(u) if u.blob(2).is_none() || u.blob(3).is_none() => bail!(
                "one side of the merge deleted {RELATIVE}, so there are not two baselines to \
                 merge. It was left as it was. Keep it with `git add` or delete it with \
                 `git rm`, then run `yidam lint`."
            ),
            Some(_) => bail!(
                "{RELATIVE} is unmerged and holds no conflict marker, so it was left as it was. \
                 If it is resolved, `git add` it. If you took one side of it, {PUT_BACK} puts \
                 the conflict back and `yidam lint --resolve` merges both."
            ),
        };
    }

    let others: Vec<String> = unmerged
        .iter()
        .filter(|u| u.rel != RELATIVE)
        .map(|u| format!("  {}", u.rel))
        .collect();
    if !others.is_empty() {
        bail!(
            "these files are still unmerged, and an entry is kept only if its violation occurs \
             in the merged tree:\n{}\n\n  {RELATIVE} was left as it was. Resolve and `git add` \
             these first, then run `yidam lint --resolve` again.",
            others.join("\n")
        );
    }

    let side = |label: &str, pick: fn(&conflict::Hunk) -> &String| -> Result<Baseline> {
        let (text, _) = conflict::replace(&text, &hunks, |_, h| pick(h).clone());
        baseline::refuse_later(root, &text)?;
        let side = Baseline::parse(&text).with_context(|| {
            format!("{label} side of {RELATIVE} does not parse, so it was left as it was")
        })?;
        baseline::refuse_unknown_keys(root, &text)?;
        Ok(side)
    };
    // One that does not parse is left out, and the merge is made from the file alone. One in a
    // later format is refused: a hand-settled file need not say that a side was in it (#3287).
    let blob = |n: u8| -> Result<Option<Baseline>> {
        let Some(blob) = stages.and_then(|u| u.blob(n)) else {
            return Ok(None);
        };
        let Some(text) = Git::new(root).args(["cat-file", "blob", blob]).try_run() else {
            return Ok(None);
        };
        baseline::refuse_later(root, &text)?;
        Ok(Baseline::parse(&text.replace("\r\n", "\n")).ok())
    };
    Ok(Some(Sides {
        crlf,
        ours: side("our", |h| &h.ours)?,
        theirs: side("their", |h| &h.theirs)?,
        staged: blob(2)?.zip(blob(3)?),
        base: blob(1)?,
    }))
}

/// One entry of the merge, and what each side said of it.
#[derive(Debug, Clone, Default)]
struct Pair {
    ours: Option<Entry>,
    theirs: Option<Entry>,
}

impl Pair {
    fn node(&self) -> &str {
        self.either().map_or("", |e| &e.node)
    }

    fn either(&self) -> Option<&Entry> {
        self.ours.as_ref().or(self.theirs.as_ref())
    }

    fn says(&self, detail: &str) -> bool {
        self.words().any(|w| w == detail)
    }

    fn is_about(&self, subject: &Subject) -> bool {
        self.words().any(|w| subject.is_of(w))
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        let sides = [&self.ours, &self.theirs].into_iter().flatten();
        sides.map(|e| e.detail.as_str())
    }

    /// Take the other side from `other`, where this one lacks it.
    fn absorb(&mut self, other: &mut Self) -> bool {
        if self.ours.is_none() && self.theirs.is_some() && other.theirs.is_none() {
            self.ours = other.ours.take();
        } else if self.theirs.is_none() && self.ours.is_some() && other.ours.is_none() {
            self.theirs = other.theirs.take();
        } else {
            return false;
        }
        true
    }

    /// The one entry the two sides make, with the earlier of their clocks.
    fn merged(&self, detail: Option<&str>, older: &impl Fn(&str, &str) -> bool) -> Entry {
        let since = |e: &Option<Entry>| e.as_ref().and_then(|e| e.since.clone());
        let note = |e: &Option<Entry>| e.as_ref().and_then(|e| e.note.clone());
        let since = match (since(&self.ours), since(&self.theirs)) {
            (Some(a), Some(b)) if a != b && older(&b, &a) => Some(b),
            (a, b) => a.or(b),
        };
        Entry {
            node: self.node().to_string(),
            detail: detail
                .or(self.either().map(|e| e.detail.as_str()))
                .unwrap_or_default()
                .to_string(),
            since,
            note: both_notes(note(&self.ours), note(&self.theirs)),
        }
    }
}

/// Both notes, one after the other. A note whose lines the other already holds adds nothing.
fn both_notes(ours: Option<String>, theirs: Option<String>) -> Option<String> {
    let (Some(a), Some(b)) = (&ours, &theirs) else {
        return ours.or(theirs);
    };
    let holds = |x: &str, y: &str| y.lines().all(|l| x.lines().any(|m| m.trim() == l.trim()));
    Some(if holds(a, b) {
        a.clone()
    } else if holds(b, a) {
        b.clone()
    } else {
        format!("{}\n{}", a.trim_end(), b.trim_end())
    })
}

/// Take the entry of `pool` that is `e`: the same node and message, else the same node.
fn take(pool: &mut Vec<Entry>, e: &Entry, by_node: bool) -> Option<Entry> {
    let at = pool
        .iter()
        .position(|p| p.node == e.node && (by_node || p.detail == e.detail))?;
    Some(pool.remove(at))
}

/// `side`'s entries for one check, and the ones the index holds for it that the file does not.
fn recorded(side: &Baseline, staged: Option<&Baseline>, id: &str) -> Vec<Entry> {
    let of = |b: &Baseline| b.violations.get(id).cloned().unwrap_or_default();
    let mut entries = of(side);
    let mut extra = staged.map(of).unwrap_or_default();
    // The exact matches first, so one worded differently cannot take another's.
    let reworded: Vec<&Entry> = entries
        .iter()
        .filter(|e| take(&mut extra, e, false).is_none())
        .collect();
    for e in reworded {
        take(&mut extra, e, true);
    }
    entries.append(&mut extra);
    entries
}

/// Pair the entries the sides share. `by_node` also pairs two that word the message
/// differently.
fn pairs(ours: Vec<Entry>, mut theirs: Vec<Entry>, by_node: bool) -> Vec<Pair> {
    let mut out: Vec<Pair> = ours
        .into_iter()
        .map(|e| Pair {
            theirs: take(&mut theirs, &e, false),
            ours: Some(e),
        })
        .collect();
    if by_node {
        for p in out.iter_mut().filter(|p| p.theirs.is_none()) {
            p.theirs = p.ours.as_ref().and_then(|e| take(&mut theirs, e, true));
        }
    }
    out.extend(theirs.into_iter().map(|e| Pair {
        ours: None,
        theirs: Some(e),
    }));
    out
}

/// The merge, before it is written.
#[derive(Debug, Default)]
pub(super) struct Merged {
    violations: BTreeMap<String, Vec<Entry>>,
    /// Entries a side recorded that the merged tree no longer violates.
    dropped: Vec<(String, String)>,
    /// Entries carrying a note from each side.
    both_notes: Vec<(String, String)>,
}

impl Merged {
    fn keep(&mut self, id: &str, pair: &Pair, entry: Entry) {
        let note = |e: &Option<Entry>| e.as_ref().and_then(|e| e.note.clone());
        let (a, b) = (note(&pair.ours), note(&pair.theirs));
        if a.is_some() && b.is_some() && entry.note != a && entry.note != b {
            self.both_notes.push((id.to_string(), entry.node.clone()));
        }
        self.violations
            .entry(id.to_string())
            .or_default()
            .push(entry);
    }

    fn drop_entry(&mut self, id: &str, pair: &Pair) {
        self.dropped.push((id.to_string(), pair.node().to_string()));
    }
}

/// Merge the sides' entries against the run in `checks`.
///
/// `older(a, b)` is whether commit `a` is the earlier of the two. `corpus_commits` and `unasked`
/// are what they are to [`Baseline::blessed`]: the clock entries are aged on, and the checks this
/// run has no news about.
///
/// A finding takes the entry that [`baseline::pair`] would give it from the merged file: one that
/// quotes it, then one that is about it and ends another way, and else the oldest on its node.
pub(super) fn merge(
    sides: &Sides,
    checks: &[Check],
    corpus_commits: &[String],
    unasked: &[&str],
    older: impl Fn(&str, &str) -> bool,
) -> Merged {
    let mut out = Merged::default();
    let ids: BTreeSet<&String> = [&sides.ours, &sides.theirs]
        .into_iter()
        .chain(sides.staged.iter().flat_map(|(a, b)| [a, b]))
        .flat_map(|b| b.violations.keys())
        .collect();
    for id in ids {
        if unasked.contains(&id.as_str()) {
            carry(&mut out, sides, id, &older);
            continue;
        }
        let ours = recorded(&sides.ours, sides.staged.as_ref().map(|s| &s.0), id);
        let theirs = recorded(&sides.theirs, sides.staged.as_ref().map(|s| &s.1), id);
        // How many times each side says a node trips this check. Past the larger of the two,
        // an occurrence is accepted only by an entry that quotes its message or is about the same
        // thing: anything else could be one the merge introduced.
        let count = |side: &[Entry], node: &str| side.iter().filter(|e| e.node == node).count();
        let nodes: BTreeSet<&str> = ours.iter().chain(&theirs).map(|e| &*e.node).collect();
        let most: BTreeMap<String, usize> = nodes
            .into_iter()
            .map(|n| (n.to_string(), count(&ours, n).max(count(&theirs, n))))
            .collect();

        let mut waiting = pairs(ours, theirs, false);
        baseline::oldest_first(&mut waiting, |p| {
            baseline::age(&p.merged(None, &older), corpus_commits)
        });
        // With its violation, or none where it was not decided.
        let mut kept: Vec<(Pair, Option<&Violation>)> = Vec::new();
        let ran = checks.iter().filter(|c| c.id == id);
        let mut unmatched: Vec<&Violation> = ran
            .flat_map(|c| c.violations.iter().filter(|v| c.gates(v)))
            .collect();
        // Each finding takes its own entry before any takes one about it that ends another way.
        for same in [
            (|p, v| p.says(&v.detail)) as fn(&Pair, &Violation) -> bool,
            |p, v| p.is_about(&v.subject()),
        ] {
            unmatched.retain(|&v| {
                let own = |p: &Pair| p.node() == v.node && same(p, v);
                let at = waiting.iter().position(own);
                kept.extend(at.map(|i| (waiting.remove(i), Some(v))));
                at.is_none()
            });
        }
        // In [`baseline::pair`]'s order, and for its reasons.
        let ran = checks.iter().filter(|c| c.id == id);
        let mut undecided: Vec<&Undecided> = ran.flat_map(|c| &c.undecided).collect();
        let mut keep = |waiting: &mut Vec<Pair>,
                        kept: &mut Vec<(Pair, Option<&Violation>)>,
                        is: &dyn Fn(&Undecided, &Pair) -> bool| {
            undecided.retain(|u| {
                let at = waiting.iter().position(|p| p.node() == u.node && is(u, p));
                kept.extend(at.map(|i| (waiting.remove(i), None)));
                at.is_none()
            });
        };
        for phrase in 0..Undecided::PHRASES {
            keep(&mut waiting, &mut kept, &|u, p| {
                p.words().any(|w| u.is_about(w, phrase))
            });
        }
        for v in unmatched {
            let have = kept.iter().filter(|(p, _)| p.node() == v.node).count();
            if have >= most.get(&v.node).copied().unwrap_or_default() {
                continue;
            }
            if let Some(i) = waiting.iter().position(|p| p.node() == v.node) {
                kept.push((waiting.remove(i), Some(v)));
            }
        }
        keep(&mut waiting, &mut kept, &|_, p| {
            p.words().all(|w| w.trim().is_empty())
        });
        // A side that removed the entry of one that is undecided here could decide it, so it
        // stays removed, as in [`carry`].
        let mut base = sides.base.as_ref().map(|b| b.entries(id).to_vec());
        kept.retain(|(pair, found)| {
            let one_sided = pair.ours.is_none() || pair.theirs.is_none();
            let mut was_there = || {
                let base = pair.either().zip(base.as_mut());
                base.is_some_and(|(e, base)| take(base, e, false).is_some())
            };
            let removed = found.is_none() && one_sided && was_there();
            if removed {
                out.drop_entry(id, pair);
            }
            !removed
        });
        // One violation the sides word differently: the other side's entry is still about it. An
        // entry goes to the finding it is about before it goes to another on its node.
        for about in [true, false] {
            waiting.retain_mut(|left| {
                let absorbed = kept.iter_mut().any(|(p, found)| {
                    let own = || found.is_some_and(|v| left.is_about(&v.subject()));
                    p.node() == left.node() && (!about || own()) && p.absorb(left)
                });
                !absorbed
            });
        }
        for left in &waiting {
            out.drop_entry(id, left);
        }
        for (pair, found) in &kept {
            let detail = found.map(|v| v.detail.as_str());
            out.keep(id, pair, pair.merged(detail, &older));
        }
    }
    for entries in out.violations.values_mut() {
        entries.sort_by(|a, b| a.node.cmp(&b.node));
    }
    out
}

/// Merge one check this run did not ask. Nothing says what still occurs, so an entry the
/// ancestor held and one side removed stays removed: that side did ask.
fn carry(out: &mut Merged, sides: &Sides, id: &str, older: &impl Fn(&str, &str) -> bool) {
    let of = |b: &Baseline| b.violations.get(id).cloned().unwrap_or_default();
    let mut base = sides.base.as_ref().map(of).unwrap_or_default();
    for pair in pairs(of(&sides.ours), of(&sides.theirs), true) {
        let was_there = pair
            .either()
            .is_some_and(|e| take(&mut base, e, true).is_some());
        if was_there && (pair.ours.is_none() || pair.theirs.is_none()) {
            out.drop_entry(id, &pair);
        } else {
            out.keep(id, &pair, pair.merged(None, older));
        }
    }
}

/// `text` for both sides where they agree, and a conflict between them where they do not.
fn agreed(ours: &str, theirs: &str) -> String {
    if ours == theirs {
        ours.to_string()
    } else {
        format!("<<<<<<< ours\n{ours}=======\n{theirs}>>>>>>> theirs\n")
    }
}

/// The two keys a person writes about the clock, as the file spells them.
fn clock(b: &Baseline) -> String {
    let mut out = String::new();
    if let Some(n) = b.expire_after {
        let _ = writeln!(out, "expire_after: {n}");
    }
    if let Some(record) = &b.expire_record {
        let quoted = serde_json::Value::from(record.as_str());
        let _ = writeln!(out, "expire_record: {quoted}");
    }
    out
}

/// The merged file, and what is still in conflict in it.
fn render(sides: &Sides, merged: &Merged) -> Result<(String, Vec<&'static str>)> {
    let (ours, theirs) = (&sides.ours, &sides.theirs);
    let mut left = Vec::new();
    if ours.expire_after != theirs.expire_after {
        left.push("`expire_after`");
    }
    if ours.expire_record != theirs.expire_record {
        left.push("`expire_record`");
    }
    let settled = left.is_empty();
    if ours.argument != theirs.argument {
        left.push("the argument block");
    }
    let body = Baseline {
        expire_after: ours.expire_after.filter(|_| settled),
        expire_record: ours.expire_record.clone().filter(|_| settled),
        violations: merged.violations.clone(),
        argument: agreed(&ours.argument, &theirs.argument)
            + &if settled {
                String::new()
            } else {
                agreed(&clock(ours), &clock(theirs))
            },
        ..Baseline::default()
    };
    let text = body.text()?;
    Ok((
        if sides.crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        },
        left,
    ))
}

/// Whether commit `a` came before commit `b`. By ancestry, and by commit date where the two are
/// on different branches. A commit this clone does not hold is never the earlier one, because
/// its clock cannot be read.
fn older(root: &Path, a: &str, b: &str) -> bool {
    let time = |sha: &str| -> Option<i64> {
        Git::new(root)
            .args(["log", "-1", "--format=%ct"])
            .rev(sha)
            .try_run()?
            .parse()
            .ok()
    };
    let ancestor = |x: &str, y: &str| {
        Git::new(root)
            .args(["merge-base", "--is-ancestor"])
            .revs([x, y])
            .succeeded()
    };
    match (time(a), time(b)) {
        (Some(_), None) => true,
        (None, _) => false,
        (Some(at), Some(bt)) => ancestor(a, b) || (!ancestor(b, a) && at < bt),
    }
}

/// Write the merge and say what became of it. `Err` where a person still has to choose.
pub(super) fn write(root: &Path, sides: &Sides, checks: &[Check]) -> Result<String> {
    let corpus_commits = unread::asked(root, super::history::read_corpus_commits(root))
        .with_context(|| {
            format!("{RELATIVE} was left as it was: git could not be asked how old its entries are")
        })?;
    let staged = sides.staged.iter().flat_map(|(a, b)| [a, b]);
    let held = [&sides.ours, &sides.theirs].into_iter().chain(staged);
    let lost = baseline::lost_clocks(root, held, &corpus_commits);
    let merged = merge(
        sides,
        checks,
        &corpus_commits,
        &super::unasked(checks),
        // The clock of one that is gone cannot be read, so it is never the earlier. This clone can
        // still hold such a commit, which a rebase here leaves behind.
        |a, b| match (lost.contains(a), lost.contains(b)) {
            (false, true) => true,
            (true, false) => false,
            _ => older(root, a, b),
        },
    );
    let (text, left) = render(sides, &merged)?;
    crate::whole_file::write_whole(&baseline::path(root), &text)
        .with_context(|| format!("writing {RELATIVE}"))?;

    let count: usize = merged.violations.values().map(Vec::len).sum();
    let mut said =
        format!("lint --resolve: merged both sides of {RELATIVE}, {count} entry(ies) kept\n");
    let mut list = |what: &str, entries: &[(String, String)]| {
        if !entries.is_empty() {
            let _ = writeln!(said, "{} {what}:", entries.len());
        }
        for (check, node) in entries {
            let _ = writeln!(said, "  [{check}] {node}");
        }
    };
    list("dropped, because they no longer occur", &merged.dropped);
    list("carrying a note from each side", &merged.both_notes);
    if left.is_empty() {
        let _ = writeln!(
            said,
            "Nothing was staged: `git add {RELATIVE}` once it is right, then finish the merge."
        );
        return Ok(said);
    }
    bail!(
        "{said}\nThe sides disagree on {}, which a person wrote, so that is still in conflict. \
         Keep one side of it in {RELATIVE}, delete the markers, and run `yidam lint`.",
        left.join(" and ")
    )
}

#[cfg(test)]
mod tests;
