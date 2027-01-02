//! `yidam lint --fix`: make the repairs the checks attach to their findings (#2539).
//!
//! A check attaches a repair only where exactly one edit follows from the tree and the edit
//! leaves what the corpus claims unchanged ([`Violation::fix`](super::model::Violation::fix)).
//! This module makes those edits and decides nothing about them.
//!
//! **Planned over the overlay, then written once.** A repair can uncover another: a link that
//! starts to resolve is a line citation nobody could check before. So the plan runs the
//! attaching checks, makes their edits in memory, and runs them again until nothing is left.
//! A second `--fix` therefore changes nothing, and `--dry-run` prints exactly what a run would
//! write, because it is the same plan.
//!
//! **What it leaves alone.** The baseline: an edit that repairs a baselined finding makes that
//! entry stale, which fails the gate. The stale entries are listed, and `lint --bless` is the
//! person's to run, since a bless also accepts every new finding. Commands that repair what an
//! edit cannot are named and not run.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::model::{Check, FixEdit};
use super::{baseline, checks, goals, line_citations, local_citations, pins, questions, Options};
use crate::corpus::Overlay;

/// Whether a check attaches repairs.
fn attaches(id: &str) -> bool {
    [
        &line_citations::DEAD_LINE_CITATION,
        &line_citations::SLID_LINE_CITATION,
        &line_citations::CITATION_LABEL_NOT_CITED,
        &checks::PROPERTY_TYPE,
        &checks::BROKEN_PROSE_LINK,
        &pins::ABBREVIATED,
        &checks::DANGLING_EDGE,
        &checks::REFERENCE_UNRESOLVED,
        &local_citations::UNRESOLVED,
        &questions::QUESTION_CITE_UNRESOLVED,
        &goals::GOAL_NODE_MISSING,
    ]
    .iter()
    .any(|spec| spec.id == id)
}

/// Checks whose findings an existing command settles, or settles in the case it names.
const COMMANDS: &[(&str, &str)] = &[
    (
        "name-not-a-slug",
        "`yidam rename` for a node, `yidam migrate class` for a class",
    ),
    ("quotation-unchecked", "`yidam vault pull`"),
    (
        "catalog-pin-unchecked",
        "`git fetch --unshallow`, in a shallow clone",
    ),
    (
        "domain-article-unverifiable",
        "`git fetch --unshallow`, in a shallow clone",
    ),
    (
        "resolution-scope-unverifiable",
        "`git fetch --unshallow`, in a shallow clone",
    ),
];

/// How many times the attaching checks may be run before the plan is refused. Two rounds is
/// the longest chain known: a path, then the line range behind it.
const ROUNDS: usize = 8;

/// The directories whose files are records, which a later edit would falsify.
const SEALED: [&str; 3] = [
    super::articles::DIR,
    super::scope::RESOLUTIONS,
    super::scope::POSITIONS,
];

/// Drop the repairs in text this repository should not edit.
///
/// - A file in an authorship region: a generator or an upstream writes it. The corpus of a
///   projection is one, declared or not.
/// - A domain article: it is sealed at genesis, and any edit is `domain-article-edited`.
/// - A sangha resolution or position: each is the dated record of what was decided or held, and
///   `PROTOCOL.md` says the original text is never edited. A commitments file and the elector
///   registry are kept current by hand, so a repair there is an ordinary edit.
/// - The body of a REGEN block: `yidam regen` writes it.
///
/// Applied to every run and not only to `--fix`, so a consumer of the JSON report is never
/// offered an edit that `--fix` would refuse.
pub(super) fn withhold(
    all: &mut [Check],
    root: &Path,
    authorship: &crate::authorship::Authorship,
    overlay: &Overlay,
) {
    let mut found = all
        .iter_mut()
        .flat_map(|c| c.violations.iter_mut())
        .filter(|v| !v.fix.is_empty())
        .peekable();
    if found.peek().is_none() {
        return;
    }
    for v in found {
        let theirs = v.fix.iter().any(|e| {
            let under = |dir: &&str| Path::new(&e.path).starts_with(dir);
            authorship.covering(&e.path).is_some()
                || SEALED.iter().any(under)
                || generated(e, &overlay.read(&root.join(&e.path)))
        });
        if theirs {
            v.fix.clear();
        }
    }
}

/// Whether the edit is inside a REGEN block, by the scan its writer uses for this file.
fn generated(e: &FixEdit, text: &str) -> bool {
    let Some(at) = e.offset_in(text) else {
        return false;
    };
    let spans = match e.path.ends_with(".yml") {
        true => yidam_core::markers::node_regen_spans(text),
        false => yidam_core::markers::scan_markers(text).regen,
    };
    spans.iter().any(|s| s.open < at.end && at.start < s.close)
}

/// One repair made: which finding, and its edits.
#[derive(Debug)]
struct Made {
    check: &'static str,
    node: String,
    edits: Vec<FixEdit>,
}

/// A repair not made, and why.
#[derive(Debug)]
struct Skipped {
    check: &'static str,
    node: String,
    why: String,
}

/// One file as it was read and as it will be written.
#[derive(Debug)]
struct Rewrite {
    before: String,
    after: String,
}

#[derive(Debug, Default)]
struct Plan {
    files: BTreeMap<String, Rewrite>,
    made: Vec<Made>,
    skipped: Vec<Skipped>,
}

/// Every repair, made in memory.
fn plan(root: &Path) -> Result<Plan> {
    plan_with(
        |overlay| super::run_entries(root, &Options::default(), overlay, attaches),
        root,
    )
}

/// [`plan`] over any source of findings, so a test can hand it two that collide.
fn plan_with(report: impl Fn(&Overlay) -> Vec<Check>, root: &Path) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut overlay = Overlay::default();
    for _ in 0..ROUNDS {
        // Only the last round's: a repair that collided with another is offered again once
        // that one is made, and is skipped only if it still cannot be.
        plan.skipped.clear();
        let mut accepted: BTreeMap<String, Vec<FixEdit>> = BTreeMap::new();
        let mut progressed = false;
        for check in report(&overlay) {
            for v in check.violations.into_iter().filter(|v| !v.fix.is_empty()) {
                match admit(root, &overlay, &accepted, &v.fix) {
                    Err(why) => plan.skipped.push(Skipped {
                        check: check.id,
                        node: v.node,
                        why,
                    }),
                    Ok(new) => {
                        for e in new {
                            accepted.entry(e.path.clone()).or_default().push(e);
                        }
                        progressed = true;
                        plan.made.push(Made {
                            check: check.id,
                            node: v.node,
                            edits: v.fix,
                        });
                    }
                }
            }
        }
        if !progressed {
            plan.files.retain(|_, f| f.before != f.after);
            return Ok(plan);
        }
        for (path, edits) in accepted {
            let text = overlay.read(&root.join(&path));
            let after = made_together(&text, edits)
                .with_context(|| format!("placing the repairs in {path}"))?;
            overlay.set(root.join(&path), after.clone());
            plan.files
                .entry(path)
                .or_insert_with(|| Rewrite {
                    before: text,
                    after: String::new(),
                })
                .after = after;
        }
    }
    bail!(
        "lint --fix: the repairs did not settle after {ROUNDS} rounds, so nothing was written. \
         This is a defect in a check."
    )
}

/// The edits of one repair that are not already accepted, or why it cannot be made.
///
/// Whole or not at all: a citation repaired in its fragment and not in its label would say two
/// things.
fn admit(
    root: &Path,
    overlay: &Overlay,
    accepted: &BTreeMap<String, Vec<FixEdit>>,
    fix: &[FixEdit],
) -> Result<Vec<FixEdit>, String> {
    let mut new: Vec<FixEdit> = Vec::new();
    for e in fix {
        let text = overlay
            .try_read(&root.join(&e.path))
            .ok_or_else(|| format!("{} could not be read", e.path))?;
        if e.offset_in(&text).is_none() {
            return Err(format!(
                "{}:{} no longer holds `{}`",
                e.path, e.line, e.found
            ));
        }
        let there = accepted.get(&e.path).map_or(&[][..], Vec::as_slice);
        if there.contains(e) || new.contains(e) {
            continue;
        }
        if there
            .iter()
            .chain(&new)
            .any(|o| o.path == e.path && o.line == e.line && touches(o, e))
        {
            return Err(format!(
                "{}:{} another repair edits the same text",
                e.path, e.line
            ));
        }
        new.push(e.clone());
    }
    Ok(new)
}

/// The edits of one finding's repair, or `None` where `--fix` would not make them in the text
/// `overlay` holds now.
///
/// What the language server asks before it offers a repair. The findings it holds are from its
/// last lint, and a file nobody has open can have changed on disk since.
pub(crate) fn offered(root: &Path, overlay: &Overlay, fix: &[FixEdit]) -> Option<Vec<FixEdit>> {
    // A buffer never saved has no file to resolve, and is nobody else's.
    let ours = |e: &FixEdit| inside(root, &e.path).unwrap_or(true);
    let edits = admit(root, overlay, &BTreeMap::new(), fix).ok()?;
    (!edits.is_empty() && edits.iter().all(ours)).then_some(edits)
}

/// Whether `file` is in this repository once links are followed. One that leads out of it is
/// somebody else's.
fn inside(root: &Path, file: &str) -> std::io::Result<bool> {
    Ok(std::fs::canonicalize(root.join(file))?.starts_with(std::fs::canonicalize(root)?))
}

/// Whether two edits of one line share a byte or start at the same one.
fn touches(a: &FixEdit, b: &FixEdit) -> bool {
    a.start == b.start || (a.start < b.end && b.start < a.end)
}

/// `edits`, which do not overlap, all made in `text`.
pub(super) fn made_together(text: &str, mut edits: Vec<FixEdit>) -> Option<String> {
    // Last first, so each edit's offsets are still the ones it was measured at.
    edits.sort_by_key(|e| std::cmp::Reverse((e.line, e.start)));
    edits
        .iter()
        .try_fold(text.to_string(), |text, e| e.made_in(&text))
}

/// Write every planned file that still holds what was read, and drop the ones that do not.
///
/// Each text is written whole beside its target and renamed over it, so an interrupted run
/// leaves a file as it was or as it should be.
fn write(root: &Path, plan: &mut Plan) -> Result<()> {
    let mut left: BTreeMap<String, String> = BTreeMap::new();
    for (file, f) in &plan.files {
        let path = root.join(file);
        let why = match std::fs::read_to_string(&path) {
            Ok(now) if now == f.before => {
                if inside(root, file).with_context(|| format!("resolving {file}"))? {
                    crate::whole_file::write_whole(&path, &f.after)
                        .with_context(|| format!("writing {file}"))?;
                    continue;
                }
                format!("{file} is outside this repository")
            }
            Ok(_) => format!("{file} changed while it was being repaired"),
            Err(e) => format!("{file} could not be read: {e}"),
        };
        left.insert(file.clone(), why);
    }
    plan.files.retain(|file, _| !left.contains_key(file));
    let (made, dropped) = std::mem::take(&mut plan.made)
        .into_iter()
        .partition(|m| m.edits.iter().all(|e| !left.contains_key(&e.path)));
    plan.made = made;
    let dropped: Vec<Made> = dropped;
    plan.skipped.extend(dropped.into_iter().map(|m| {
        Skipped {
            check: m.check,
            node: m.node,
            why: m
                .edits
                .iter()
                .find_map(|e| left.get(&e.path))
                .cloned()
                .unwrap_or_default(),
        }
    }));
    Ok(())
}

/// `lint --fix`: make the repairs and return the checks run again over the result. `None`
/// under `--dry-run`, which writes nothing and has nothing to gate on.
///
/// `before` is this run's report, taken before anything was edited. It is what tells a
/// baseline entry these edits made stale from one that already was.
pub(super) fn run(root: &Path, opts: &Options, before: Vec<Check>) -> Result<Option<Vec<Check>>> {
    if opts.dry_run && opts.format.is_json() {
        bail!(
            "`lint --fix --dry-run` prints a diff. For JSON, `yidam lint --format json` carries \
             every repair in each finding's `fix`."
        );
    }
    // Read before anything is written, so a baseline that does not load fails a run that has
    // changed nothing. `--warn` takes an unreadable one as empty, as it does without `--fix`, and
    // says so: no entry is then reported stale.
    let gate = |all: &[Check]| -> Result<(baseline::Gated, Option<String>)> {
        Ok(match opts.warn_only {
            true => baseline::gate_or_empty(root, all),
            false => (baseline::gate(root, all)?, None),
        })
    };
    if opts.dry_run {
        let plan = plan(root)?;
        print!("{}", diff(&plan));
        crate::stderr::log_text!("{}", summary(&plan, "would fix"));
        return Ok(None);
    }
    let (was, unread) = gate(&before)?;
    if let Some(why) = unread {
        crate::stderr::log_line!("{} was not compared: {why}", baseline::RELATIVE);
    }
    let mut plan = plan(root)?;
    write(root, &mut plan)?;
    let after = match plan.files.is_empty() {
        true => before,
        false => super::run_checks(root, opts),
    };
    let mut said = summary(&plan, "fixed");
    let mut earlier = was.diff.resolved;
    let made_stale: Vec<(String, String)> = gate(&after)?
        .0
        .diff
        .resolved
        .into_iter()
        .filter(|entry| match earlier.iter().position(|e| e == entry) {
            Some(i) => {
                earlier.remove(i);
                false
            }
            None => true,
        })
        .collect();
    said.push_str(&stale_note(&made_stale));
    said.push_str(&commands(&after));
    // The JSON report is stdout's whole content.
    match opts.format.is_json() {
        true => crate::stderr::log_text!("{said}"),
        false => print!("{said}"),
    }
    Ok(Some(after))
}

fn summary(plan: &Plan, verb: &str) -> String {
    let mut out = String::new();
    if plan.made.is_empty() {
        out.push_str("lint --fix: nothing to fix\n");
    } else {
        let _ = writeln!(
            out,
            "lint --fix: {verb} {} finding(s) in {} file(s)",
            plan.made.len(),
            plan.files.len()
        );
    }
    for m in &plan.made {
        for e in &m.edits {
            let _ = writeln!(
                out,
                "  [{}] {}:{}: `{}` → `{}`",
                m.check, e.path, e.line, e.found, e.replacement
            );
        }
    }
    if !plan.skipped.is_empty() {
        let _ = writeln!(out, "lint --fix: skipped {}", plan.skipped.len());
        for s in &plan.skipped {
            let _ = writeln!(out, "  [{}] {}: {}", s.check, s.node, s.why);
        }
    }
    out
}

fn stale_note(stale: &[(String, String)]) -> String {
    if stale.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "lint --fix: {} baseline entry(ies) no longer occur and are now stale\n",
        stale.len()
    );
    for (check, node) in stale {
        let _ = writeln!(out, "  [{check}] {node}");
    }
    out.push_str(
        "  the baseline was not changed. Remove these entries, or run `yidam lint --bless`, \
         which also accepts every new error below\n",
    );
    out
}

/// The commands that settle what is left, each named once.
fn commands(all: &[Check]) -> String {
    let mut out = String::new();
    for (id, command) in COMMANDS {
        let Some(check) = all.iter().find(|c| c.id == *id && !c.passed()) else {
            continue;
        };
        if out.is_empty() {
            out.push_str("lint --fix: a command settles these, and was not run\n");
        }
        let _ = writeln!(
            out,
            "  [{id}] {} finding(s): {command}",
            check.violations.len()
        );
    }
    out
}

/// The plan as a unified diff `git apply` accepts.
///
/// An edit never adds or removes a line, so the two texts line up one to one and no search for
/// a common subsequence is needed.
fn diff(plan: &Plan) -> String {
    const CONTEXT: usize = 3;
    let mut out = String::new();
    for (file, f) in &plan.files {
        let old: Vec<&str> = f.before.split_inclusive('\n').collect();
        let new: Vec<&str> = f.after.split_inclusive('\n').collect();
        let _ = write!(out, "--- a/{file}\n+++ b/{file}\n");
        let mut hunks: Vec<std::ops::Range<usize>> = Vec::new();
        for i in (0..old.len()).filter(|&i| old[i] != new[i]) {
            let around = i.saturating_sub(CONTEXT)..(i + CONTEXT + 1).min(old.len());
            match hunks.last_mut() {
                Some(h) if around.start <= h.end => h.end = around.end,
                _ => hunks.push(around),
            }
        }
        for h in hunks {
            let (at, n) = (h.start + 1, h.len());
            let _ = writeln!(out, "@@ -{at},{n} +{at},{n} @@");
            let mut i = h.start;
            while i < h.end {
                if old[i] == new[i] {
                    push_line(&mut out, ' ', old[i]);
                    i += 1;
                    continue;
                }
                let changed = i..(i..h.end).find(|&j| old[j] == new[j]).unwrap_or(h.end);
                old[changed.clone()]
                    .iter()
                    .for_each(|l| push_line(&mut out, '-', l));
                new[changed.clone()]
                    .iter()
                    .for_each(|l| push_line(&mut out, '+', l));
                i = changed.end;
            }
        }
    }
    out
}

fn push_line(out: &mut String, sign: char, line: &str) {
    out.push(sign);
    out.push_str(line);
    if !line.ends_with('\n') {
        out.push_str("\n\\ No newline at end of file\n");
    }
}

#[cfg(test)]
mod tests;
