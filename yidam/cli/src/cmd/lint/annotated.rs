//! `yidam lint --format github` and `--format sarif`: the report, reduced to what a forge
//! renders (#2540).
//!
//! Built from [`json::LintReport`] and nothing else, so an annotation and the JSON cannot
//! disagree about a severity, a line or what the baseline forgives. The rendering is
//! [`crate::annotate`]'s.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use anyhow::{bail, Result};

use super::{baseline, json, Options};
use crate::annotate::{Finding, Level, Placer, Rule, Run};

/// What the gate fails on that no check finds: the baseline and the corpus disagree.
///
/// Named as rules because a job these fail would otherwise be red with nothing annotated.
const BASELINE_STALE: Rule = Rule {
    id: "baseline-stale",
    title: "Baseline entry that no longer occurs",
    rationale: "Fixing a violation is good; leaving it listed is not. A baseline permitted to be \
         wrong drifts, and one that over-lists silently re-permits what it over-lists. \
         `yidam lint --bless` records that it is fixed.",
    level: Level::Error,
};
const BASELINE_EXPIRY_UNARGUED: Rule = Rule {
    id: "baseline-expiry-unargued",
    title: "No decision record argues the baseline's expiry",
    rationale: "`expire_after` is how long this corpus lets a violation stand. The decision \
         record named by `expire_record` has to state the same number, so raising it takes an \
         argument and not an edit.",
    level: Level::Error,
};
const BASELINE_UNREADABLE: Rule = Rule {
    id: "baseline-unreadable",
    title: "The baseline could not be read",
    rationale: "`--warn` reports over what it could read, so every finding here is shown as \
         though nothing were baselined. Without `--warn` this fails the gate.",
    level: Level::Warning,
};
const BASELINE_RULES: [Rule; 3] = [
    BASELINE_STALE,
    BASELINE_EXPIRY_UNARGUED,
    BASELINE_UNREADABLE,
];

/// Run the gate as [`super::lint`] does, up to the point where it would print.
pub(super) fn run(root: Option<&Path>, opts: &Options) -> Result<Run> {
    // Each of these writes a file and prints what it wrote, which is neither format.
    let writes = [
        (opts.bless, "--bless"),
        (opts.init_baseline, "--init-baseline"),
        (opts.fix, "--fix"),
        (opts.resolve, "--resolve"),
    ];
    if let Some((_, flag)) = writes.iter().find(|(set, _)| *set) {
        bail!(
            "`lint --format {}` only reports, and `{flag}` writes. Run them one at a time.",
            opts.format.as_str()
        );
    }
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    super::refuse_unloadable(&root, &crate::config::Config::at(&root))?;
    crate::git::subjects::refuse_unknown_range(&root, opts.range.as_deref())?;

    let all = super::run_checks(&root, opts);
    let (report, d) = super::gated_report(&root, &all, opts.warn_only)?;

    let placer = Placer::new(&root);
    let mut findings = found(&report, &d, &placer);
    findings.extend(disagreements(&report, &d, &placer, opts.warn_only));

    let mut notes: Vec<String> = Vec::new();
    notes.extend(super::escalate_after_line(&all));
    if !opts.warn_only {
        notes.extend(super::carried_lines(&d));
        notes.extend(d.argument.line());
        notes.extend(d.unaged_line());
        notes.extend(d.lost_lines());
    }
    let passed = opts.warn_only || d.is_clean();
    Ok(Run {
        gate: "lint",
        rules: report
            .checks
            .iter()
            .map(|c| Rule {
                id: c.id,
                title: c.title,
                rationale: c.rationale,
                level: Level::of_severity(c.severity),
            })
            .chain(BASELINE_RULES)
            .collect(),
        findings,
        notes,
        verdict: match (opts.warn_only, passed) {
            (true, _) => super::warn_line(all.iter().map(|c| c.violations.len()).sum()),
            (false, true) => super::clean_line(&all),
            (false, false) => super::verdict(&d),
        },
        passed,
    })
}

/// Every violation in the report, placed.
///
/// A violation about history names a commit or a branch, and one about a deleted file names a
/// path that is not here. Neither has a place, and [`Placer::place`] says so for both.
fn found(report: &json::LintReport, d: &baseline::Diff, placer: &Placer) -> Vec<Finding> {
    // One entry each, by the finding it stopped forgiving. By node alone, every finding on it
    // would read as out of time.
    let mut expired: HashMap<(&str, &str, &str), VecDeque<usize>> = HashMap::new();
    for e in &d.expired {
        expired
            .entry((&e.check, &e.node, &e.detail))
            .or_default()
            .push_back(e.commits);
    }
    let mut out = Vec::new();
    for check in &report.checks {
        for v in &check.violations {
            let expired = expired
                .get_mut(&(check.id, v.node.as_str(), v.detail.as_str()))
                .and_then(VecDeque::pop_front);
            let baselined = v.in_baseline && expired.is_none();
            out.push(Finding {
                rule: check.id,
                level: match baselined {
                    true => Level::Notice,
                    false => Level::of_severity(v.severity),
                },
                baselined,
                node: v.node.clone(),
                path: placer.place(super::file_of(&v.node)),
                line: v.span.map(|s| s.line),
                detail: match expired {
                    Some(commits) => format!(
                        "{} (baselined {commits} commit(s) ago, and out of time)",
                        v.detail
                    ),
                    None => v.detail.clone(),
                },
            });
        }
    }
    out
}

/// What the gate says about the baseline itself, on the baseline's own file.
fn disagreements(
    report: &json::LintReport,
    d: &baseline::Diff,
    placer: &Placer,
    warn_only: bool,
) -> Vec<Finding> {
    let on_baseline = |rule: &Rule, detail: String| Finding {
        rule: rule.id,
        // `--warn` fails on none of these.
        level: match warn_only {
            true => Level::Warning,
            false => rule.level,
        },
        baselined: false,
        node: baseline::RELATIVE.to_string(),
        path: placer.place(baseline::RELATIVE),
        line: None,
        detail,
    };
    let mut out: Vec<Finding> = report
        .gate
        .stale_baseline_entries
        .iter()
        .map(|e| {
            on_baseline(
                &BASELINE_STALE,
                format!(
                    "`{}` is listed for {} and no longer occurs",
                    e.check, e.node
                ),
            )
        })
        .collect();
    if d.argument.fails() {
        out.extend(
            d.argument
                .line()
                .map(|said| on_baseline(&BASELINE_EXPIRY_UNARGUED, said)),
        );
    }
    if let Some(u) = &report.gate.baseline_unreadable {
        out.push(on_baseline(&BASELINE_UNREADABLE, u.reason.clone()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_baseline_rules_take_no_checks_id() {
        for rule in BASELINE_RULES {
            assert!(super::super::spec(rule.id).is_none(), "{}", rule.id);
        }
    }
}
