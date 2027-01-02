//! `yidam lint --format json` — the report contract's first and largest consumer.
//!
//! The domain types in [`super::model`] are deliberately not `Serialize`. A check carries
//! `&'static str` ids and knows nothing about the baseline; the wire types here carry what
//! a *consumer* needs, which is a superset: whether each violation is inherited debt, and
//! where in the file it sits.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use super::baseline::{self, Baseline, Diff};
use super::model::{Check, SpanScope};
use crate::report::Span;

#[derive(Debug, Serialize)]
pub struct LintReport {
    pub gate: Gate,
    pub checks: Vec<CheckOut>,
}

/// The verdict. This is the part a consumer must not recompute.
#[derive(Debug, Serialize)]
pub struct Gate {
    /// Whether the run agrees with the committed baseline.
    ///
    /// Reflects the gate, not the process exit code: `--warn-only` exits 0 on a failing
    /// gate by design, and a consumer asking "is this corpus in the state it claims" wants
    /// the verdict rather than the invocation's mood.
    ///
    /// Always `false` when [`Gate::baseline_unreadable`] is present. Nothing was compared
    /// against the committed baseline, so the run cannot claim to agree with it; the counts
    /// beside it are against an empty one.
    pub passed: bool,
    /// Error-severity violations absent from the baseline. These fail CI.
    pub new_violations: usize,
    /// Error-severity violations the baseline already records. These do not fail CI —
    /// they are the inherited debt the ratchet exists to hold still.
    pub baselined_violations: usize,
    /// Baseline entries with no corresponding violation. These fail CI too: a baseline
    /// permitted to be wrong drifts, and one that over-lists silently re-permits what it
    /// over-lists.
    pub stale_baseline_entries: Vec<StaleEntry>,
    /// Entries that have outlived the expiry the baseline declares, and so no longer
    /// forgive the violation they list. These fail CI.
    ///
    /// Separate from `new_violations` although both fail: an introduced violation is
    /// something this change did, an expired one is something the repository agreed to
    /// deal with and has not, and a consumer telling somebody they introduced a finding
    /// that has sat in their baseline for two hundred commits would be wrong.
    pub expired_baseline_entries: Vec<ExpiredEntry>,
    /// Entries still in force whose `since` names no commit in this history, after a squash or a
    /// rebase (#3270). They never expire, and `lint --bless` starts their clock again. These fail
    /// nothing, so `passed` can be `true` beside them. Absent when there are none, and in a
    /// shallow clone, which cannot say.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost_baseline_clocks: Vec<LostClock>,
    /// Whether the decision record named by `expire_record` argues `expire_after`
    /// (RFC-0066 §5.2). Absent when the baseline declares no `expire_after` and names no
    /// record — nothing expires, and there is nothing to argue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiry_record: Option<ExpiryRecord>,
    /// This corpus's `[lint] escalate_after`, when it set one (#1584).
    ///
    /// Absent when unset, which is the state where nothing escalates. The per-finding answer
    /// is still [`ViolationOut::severity`]; this says which number decided it, so a consumer
    /// explaining a failed gate need not read `config.toml`. RFC-0028's Erratum 9.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escalate_after: Option<usize>,
    /// The committed baseline could not be read, and this report was computed against an
    /// empty one (#1651).
    ///
    /// Only `lint --warn --format json` emits it: `--warn` exits 0 and reports, so it reports
    /// over what it could read and says what it could not. Every route that gates fails on
    /// such a baseline instead. Absent when the baseline was read, or does not exist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_unreadable: Option<BaselineUnreadable>,
}

#[derive(Debug, Serialize)]
pub struct BaselineUnreadable {
    /// The baseline's path, relative to the report's `root`.
    pub path: String,
    /// Why it could not be read: the YAML parser's message, or the filesystem's.
    pub reason: String,
}

impl LintReport {
    /// This report, as one over a baseline that could not be read and was taken as empty.
    ///
    /// `passed` goes `false`: a run that never saw the committed baseline has no verdict
    /// against it, and `true` would be a claim it cannot make.
    pub fn over_unreadable_baseline(mut self, reason: String) -> Self {
        self.gate.passed = false;
        self.gate.baseline_unreadable = Some(BaselineUnreadable {
            path: super::baseline::RELATIVE.to_string(),
            reason,
        });
        self
    }
}

#[derive(Debug, Serialize)]
pub struct ExpiryRecord {
    /// `argued` | `unargued` | `disagrees` | `not_held`. Every one but the first fails the gate.
    /// `unargued` was a warning before `cli/v0.40.0` (#3356).
    pub state: &'static str,
    /// The record's id, as the baseline names it. Absent when `unargued`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// The `expire_after` the baseline declares. Absent when `not_held` without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expire_after: Option<usize>,
    /// The `expire_after` the record states, when it states one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_states: Option<usize>,
}

fn expiry_record(a: &super::baseline::Argument) -> Option<ExpiryRecord> {
    use super::baseline::Argument as A;
    Some(match a {
        A::Unset => return None,
        A::Argued {
            record,
            expire_after,
        } => ExpiryRecord {
            state: "argued",
            record: Some(record.clone()),
            expire_after: Some(*expire_after),
            record_states: Some(*expire_after),
        },
        A::Unargued { expire_after } => ExpiryRecord {
            state: "unargued",
            record: None,
            expire_after: Some(*expire_after),
            record_states: None,
        },
        A::Disagrees {
            record,
            expire_after,
            states,
        } => ExpiryRecord {
            state: "disagrees",
            record: Some(record.clone()),
            expire_after: Some(*expire_after),
            record_states: *states,
        },
        A::NotHeld {
            record,
            expire_after,
        } => ExpiryRecord {
            state: "not_held",
            record: Some(record.clone()),
            expire_after: *expire_after,
            record_states: None,
        },
    })
}

#[derive(Debug, Serialize)]
pub struct ExpiredEntry {
    pub check: String,
    pub node: String,
    /// Corpus-touching commits it has stood for.
    pub commits: usize,
}

#[derive(Debug, Serialize)]
pub struct LostClock {
    pub check: String,
    pub node: String,
    /// The `since` as the baseline has it.
    pub since: String,
}

#[derive(Debug, Serialize)]
pub struct StaleEntry {
    pub check: String,
    pub node: String,
}

#[derive(Debug, Serialize)]
pub struct CheckOut {
    pub id: &'static str,
    pub title: &'static str,
    /// `error` | `warn` | `info` — the severity the check is *declared* at.
    ///
    /// **Not necessarily the severity of its findings.** A dated finding can escalate past
    /// this on residence time, so a consumer deciding how loudly to render one must read
    /// [`ViolationOut::severity`]. This field says what the check is for; that one says
    /// what happened.
    pub severity: &'static str,
    pub rationale: &'static str,
    /// Whether `[lint] escalate_after` can reach this check's findings at all.
    ///
    /// **The population the threshold applies to, which nothing on the wire stated until
    /// #774.** Escalation needs a threshold *and* a finding carrying an `age`, and only a
    /// few checks date their findings — so most of this array is unreachable by every value
    /// of `escalate_after`, and a corpus weighing whether to arm it had to read the source
    /// to find that out. One did not, and declined the mechanism on a risk that did not
    /// exist for it.
    ///
    /// Read it here rather than inferring it from `violations[].age`: a check that found
    /// nothing this run emits no findings and is still the kind of check that ages. True
    /// here does **not** mean anything escalated — that is `violations[].severity`, and it
    /// also depends on a number this corpus may not have declared.
    pub escalation_eligible: bool,
    pub violations: Vec<ViolationOut>,
}

#[derive(Debug, Serialize)]
pub struct ViolationOut {
    /// The violation's identity, exactly as the baseline compares it. Unchanged by the
    /// presence of `span`.
    pub node: String,
    pub detail: String,
    /// This finding's own severity — the check's, unless residence time escalated it.
    ///
    /// Only `error` gates and only `error` is ever baselined, and after ageing that is a
    /// question about the finding rather than about the check it belongs to.
    pub severity: &'static str,
    /// How long the condition has held. Present only for corpus-state findings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub age: Option<AgeOut>,
    /// Whether the committed baseline already records this violation.
    ///
    /// **Only meaningful when `severity` is `error`.** The baseline records error-severity
    /// violations and nothing else, so a `warn` or `info` violation is always `false` here
    /// — it is not a regression, it simply never gates. A consumer deciding how loudly to
    /// render a finding must read `severity` and this field together.
    pub in_baseline: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// The one correct repair, where the check knows it (#2539): edits to make together.
    ///
    /// Absent on almost every finding, and absence says only that no single edit follows from
    /// the tree. Unlike `span`, this is exact. `lint --fix` makes these same edits.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fix: Vec<FixOut>,
}

/// One replacement inside one line.
#[derive(Debug, Serialize)]
pub struct FixOut {
    /// Repo-relative path of the file to edit.
    pub path: String,
    pub range: FixRange,
    /// What the check read at the range. A consumer that finds other text there is not looking
    /// at what the report was computed from.
    pub found: String,
    pub replacement: String,
}

#[derive(Debug, Serialize)]
pub struct FixRange {
    pub start: FixPosition,
    /// Excluded, and on the same line as `start`.
    pub end: FixPosition,
}

#[derive(Debug, Serialize)]
pub struct FixPosition {
    /// 1-based, as `span.line` is.
    pub line: usize,
    /// 0-based offset into the line in UTF-8 bytes. Named for its unit, because an editor
    /// counts UTF-16 code units and has to convert.
    pub byte: usize,
}

/// How long a corpus-state finding has held.
///
/// Commits rather than days, deliberately: a day count is a function of when the report was
/// run, so the same corpus answers differently tomorrow and no consumer can cache or pin
/// it. A commit count is a function of HEAD. `first_commit` is the full sha of the commit
/// at which the condition began, so a consumer can `git show` it.
#[derive(Debug, Serialize)]
pub struct AgeOut {
    pub first_commit: String,
    /// The `YYYY-MM-DD` of that commit — the same day the text report prints.
    pub first_day: String,
    /// Corpus-touching commits it has held for, counting the one at HEAD.
    pub commits: usize,
}

/// Split a `path:line` node into its parts.
///
/// Three checks encode a line in the identity itself — the prose-link and annotation
/// checks — because a file can trip them many times and the path alone would collapse
/// those into one. That line is exact, so it is the best span available and costs nothing
/// to recover.
///
/// Shared with [`super::suppress_unparsed`], which asks the same question for a different
/// reason — *which file is this finding about?* — and would otherwise leave a second copy of
/// the convention in the module that decides what a finding's identity is.
pub(crate) fn node_line(node: &str) -> Option<(&str, usize)> {
    let (path, line) = node.rsplit_once(':')?;
    Some((path, line.parse().ok()?))
}

/// Best-effort location for a violation. Never part of its identity.
///
/// The search is confined to the half of the file the check declares it is about
/// ([`SpanScope`]), because the two halves spell some of the same keys: a link carrying
/// `claim_tag:` answers a search for the property a *node* was found not to carry, and sends
/// the reader to the one line in the file that makes the finding look wrong (#861). Masking
/// blanks in place, so a line number found in either half is a line number in the original.
pub(crate) fn span_for(root: &Path, node: &str, detail: &str, scope: SpanScope) -> Option<Span> {
    let mask: fn(&str) -> String = match scope {
        SpanScope::Body => crate::claims::mask_links,
        SpanScope::Links => crate::claims::mask_outside_links,
        // Not even a line the node's own name carries: the check said no line is the cause.
        SpanScope::Nowhere => return None,
    };
    if let Some((_, line)) = node_line(node) {
        return Some(Span { line });
    }
    // Otherwise: find the first line naming the thing the detail complains about.
    let needle = detail_needle(detail)?;
    let text = std::fs::read_to_string(root.join(node)).ok()?;
    mask(&text)
        .lines()
        .position(|l| l.contains(needle))
        .map(|i| Span { line: i + 1 })
}

/// The token in a violation's detail that identifies where in the file to look.
///
/// Two conventions across the checks, both honoured: most quote the offending value in
/// backticks, and the older ones append it after a colon (`target does not exist:
/// ../gone.yml`). The colon form matters more than it looks — `dangling-edge` uses it, and
/// a broken edge is the finding an editor most wants to put a squiggle under.
fn detail_needle(detail: &str) -> Option<&str> {
    if let Some(quoted) = detail.split('`').nth(1) {
        if !quoted.is_empty() {
            return Some(quoted);
        }
    }
    let tail = detail.rsplit_once(": ").map(|(_, t)| t.trim())?;
    // A trailing sentence is not a locator; a path-shaped token is.
    if tail.is_empty() || tail.contains(' ') {
        return None;
    }
    Some(tail)
}

/// Which of a check's violations the baseline already records.
///
/// By [`baseline::pair`], which is how the gate pairs them: a node tripping the same check
/// twice against one baseline entry is one debt and one regression, not two of either. Any
/// other accounting here would disagree with the gate it is reporting on. No history is given,
/// because which entry a finding took is not asked, only whether it took one.
fn baselined_flags(check: &Check, held: &Baseline) -> Vec<bool> {
    baseline::pair(check, held.entries(check.id), &[])
        .found
        .into_iter()
        .map(|(_, taken)| taken.is_some())
        .collect()
}

fn fix_out(e: &super::model::FixEdit) -> FixOut {
    let at = |byte| FixPosition { line: e.line, byte };
    FixOut {
        path: e.path.clone(),
        range: FixRange {
            start: at(e.start),
            end: at(e.end),
        },
        found: e.found.clone(),
        replacement: e.replacement.clone(),
    }
}

pub fn build(root: &Path, all: &[Check], baseline: &Baseline, d: &Diff) -> LintReport {
    let mut flags: BTreeMap<&str, Vec<bool>> = BTreeMap::new();
    for check in all {
        flags.insert(check.id, baselined_flags(check, baseline));
    }

    let baselined_violations: usize = flags.values().flatten().filter(|b| **b).count();

    let checks = all
        .iter()
        .map(|check| {
            let f = &flags[check.id];
            CheckOut {
                id: check.id,
                title: check.title,
                severity: check.severity.as_str(),
                rationale: check.rationale,
                escalation_eligible: check.escalation_eligible,
                violations: check
                    .violations
                    .iter()
                    .enumerate()
                    .map(|(i, v)| ViolationOut {
                        node: v.node.clone(),
                        detail: v.detail.clone(),
                        severity: check.severity_of(v).as_str(),
                        age: v.age.as_ref().map(|a| AgeOut {
                            first_commit: a.sha.clone(),
                            first_day: crate::cmd::export::unix_to_iso(a.ts as u64)
                                .split('T')
                                .next()
                                .unwrap_or_default()
                                .to_string(),
                            commits: a.commits,
                        }),
                        in_baseline: f[i],
                        span: span_for(
                            root,
                            &v.node,
                            // Not the whole detail: a finding can go on to say where the node
                            // it misses is now, and no line of this file holds that.
                            v.about(),
                            v.span_scope.unwrap_or(check.span_scope),
                        ),
                        fix: v.fix.iter().map(fix_out).collect(),
                    })
                    .collect(),
            }
        })
        .collect();

    LintReport {
        gate: Gate {
            passed: d.is_clean(),
            new_violations: d.introduced.len(),
            baselined_violations,
            stale_baseline_entries: d
                .resolved
                .iter()
                .map(|(check, node)| StaleEntry {
                    check: check.clone(),
                    node: node.clone(),
                })
                .collect(),
            expired_baseline_entries: d
                .expired
                .iter()
                .map(|e| ExpiredEntry {
                    check: e.check.clone(),
                    node: e.node.clone(),
                    commits: e.commits,
                })
                .collect(),
            lost_baseline_clocks: d
                .lost
                .iter()
                .map(|l| LostClock {
                    check: l.check.clone(),
                    node: l.node.clone(),
                    since: l.since.clone(),
                })
                .collect(),
            expiry_record: expiry_record(&d.argument),
            escalate_after: super::escalate_after(all),
            baseline_unreadable: None,
        },
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::super::baseline::Entry;
    use super::super::model::{Severity, Violation};
    use super::*;

    fn err_check(id: &'static str, nodes: &[&str]) -> Check {
        Check::unregistered(
            id,
            "T",
            Severity::Error,
            "R",
            nodes
                .iter()
                .map(|n| Violation::new(*n, "`x` broke"))
                .collect(),
        )
    }

    fn baseline_with(id: &str, nodes: &[&str]) -> Baseline {
        let mut b = Baseline::default();
        b.violations.insert(
            id.to_string(),
            nodes
                .iter()
                .map(|n| Entry {
                    node: n.to_string(),
                    detail: String::new(),
                    since: None,
                    note: None,
                })
                .collect(),
        );
        b
    }

    #[test]
    fn in_baseline_is_per_violation_not_per_check() {
        let c = err_check("dangling-edge", &["a.yml", "b.yml"]);
        let b = baseline_with("dangling-edge", &["a.yml"]);
        assert_eq!(baselined_flags(&c, &b), vec![true, false]);
    }

    /// The finding the baseline quotes is the one it holds, wherever it stands in the run.
    #[test]
    fn the_quoted_finding_is_the_baselined_one() {
        let mut c = err_check("dangling-edge", &["a.yml", "a.yml"]);
        c.violations[0].detail = "new".into();
        let mut b = baseline_with("dangling-edge", &["a.yml"]);
        b.violations.get_mut("dangling-edge").unwrap()[0].detail = "`x` broke".into();
        assert_eq!(baselined_flags(&c, &b), vec![false, true]);
    }

    /// The same accounting the gate uses: two occurrences against one entry is one debt
    /// and one regression.
    #[test]
    fn duplicates_are_matched_as_a_multiset() {
        let c = err_check("orphan-in", &["a.yml", "a.yml"]);
        let b = baseline_with("orphan-in", &["a.yml"]);
        assert_eq!(baselined_flags(&c, &b), vec![true, false]);
    }

    /// The baseline records error severity and nothing else, so a warn violation can
    /// never be in it — and must not be reported as a regression on that account.
    #[test]
    fn warn_violations_are_never_baselined() {
        let c = Check::unregistered(
            "class-asserts-purpose",
            "T",
            Severity::Warn,
            "R",
            vec![Violation::new("a.yml", "x")],
        );
        let b = baseline_with("class-asserts-purpose", &["a.yml"]);
        assert_eq!(baselined_flags(&c, &b), vec![false]);
    }

    #[test]
    fn a_line_bearing_node_yields_an_exact_span() {
        assert_eq!(node_line("docs/x.md:14"), Some(("docs/x.md", 14)));
        assert_eq!(node_line("a.yml"), None);
        // A hash is not a path:line.
        assert_eq!(node_line("deadbeef"), None);
    }

    #[test]
    fn span_falls_back_to_searching_for_the_quoted_token() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("n.yml"),
            "class: c\nlabel: L\nlinks:\n  - target: ../gone.yml\n",
        )
        .unwrap();
        let s = span_for(
            tmp.path(),
            "n.yml",
            "`../gone.yml` does not resolve",
            SpanScope::Links,
        );
        assert_eq!(s, Some(Span { line: 4 }));
    }

    /// The node file both halves of which spell `claim_tag` — the shape #857 made
    /// reachable. A finding about the node's own properties must not be anchored in the
    /// graph, and a finding about the edge must still be anchored there.
    #[test]
    fn a_scope_keeps_the_two_halves_of_a_node_apart() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("n.yml"),
            "class: c\nlabel: L\nproperties:\n  datum: navd88\nlinks:\n               - target: ../other.yml\n    claim_tag: \"[open]\"\n",
        )
        .unwrap();
        let detail = "`claim_tag` is declared by `c.ont.yml` and this instance does not carry it";
        // Body: the only line naming it is the link's, and that one is not an answer.
        assert_eq!(span_for(tmp.path(), "n.yml", detail, SpanScope::Body), None);
        // Links: the same token, asked about by an edge check, is exactly that line.
        assert_eq!(
            span_for(
                tmp.path(),
                "n.yml",
                "`claim_tag` is unreadable",
                SpanScope::Links
            ),
            Some(Span { line: 7 })
        );
    }

    /// The body search is not blinded by the mask: a property the node does carry is still
    /// located, and located at its own line rather than at a link that repeats the key.
    #[test]
    fn the_body_search_still_sees_the_body() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("n.yml"),
            "class: c\nlinks:\n  - target: ../o.yml\n    datum: navd88\nproperties:\n               datum: navd88\n",
        )
        .unwrap();
        assert_eq!(
            span_for(
                tmp.path(),
                "n.yml",
                "`datum` is declared `date`",
                SpanScope::Body
            ),
            Some(Span { line: 6 })
        );
    }

    /// `dangling-edge` names its target after a colon rather than in backticks.
    #[test]
    fn the_colon_convention_locates_a_broken_edge() {
        assert_eq!(
            detail_needle("target does not exist: ../gone.yml"),
            Some("../gone.yml")
        );
        // Backticks still win when both are present.
        assert_eq!(detail_needle("`a.yml` missing: whatever"), Some("a.yml"));
        // A prose tail is not a locator.
        assert_eq!(detail_needle("this is: a whole sentence"), None);
        assert_eq!(detail_needle("no locator here"), None);
    }

    /// `Nowhere` is no span even where the token is present, and even on a node naming a line.
    #[test]
    fn nowhere_is_no_span() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("n.yml"),
            "class: c\nlinks:\n  - target: o.yml\n    relationship: follows\n",
        )
        .unwrap();
        let detail = "`follows` (in) is bounded `one`";
        assert_eq!(
            span_for(tmp.path(), "n.yml", detail, SpanScope::Links),
            Some(Span { line: 4 })
        );
        assert_eq!(
            span_for(tmp.path(), "n.yml", detail, SpanScope::Nowhere),
            None
        );
        assert_eq!(
            span_for(tmp.path(), "docs/x.md:14", detail, SpanScope::Nowhere),
            None
        );
    }

    #[test]
    fn span_is_absent_rather_than_guessed() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            span_for(tmp.path(), "missing.yml", "`x` broke", SpanScope::Body),
            None
        );
        std::fs::write(tmp.path().join("n.yml"), "nothing relevant\n").unwrap();
        assert_eq!(
            span_for(tmp.path(), "n.yml", "`absent` broke", SpanScope::Body),
            None
        );
    }
}
