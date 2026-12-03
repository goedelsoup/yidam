use super::*;
use crate::corpus::{Aggregate, Cardinality, GroupFault};

// ── what a class declares for the warehouse: metrics and edge bounds ─────────

pub const METRIC_DECLARATION_INVALID: CheckSpec = CheckSpec {
    id: "metric-declaration-invalid",
    title: "Class declares a metric that cannot be computed",
    severity: Severity::Error,
    rationale: "A `metrics:` entry names a `count` of the class's instances, or the `sum`, \
         `avg`, `min` or `max` of one `number` property, optionally split `by` one `string` \
         property. An entry with no name, an aggregate outside the five, an `over` or `by` \
         naming no property of the right type, or a name a property or another metric already \
         has, is a figure nobody can compute or tell apart. Each entry is judged alone, and a \
         reported entry is not exported; the rest of the class is unaffected (RFC-0071).",
};

/// One finding per fault of each `metrics:` entry that fails RFC-0071 §3.
///
/// Reported on the class file, as [`list_declaration_invalid`] reports a declaration. The
/// judgement is [`Class::metric_verdicts`]'s, which every later reader of a metric shares.
pub fn metric_declaration_invalid(classes: &[Class]) -> Check {
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.metric_verdicts().into_iter().flat_map(move |v| {
                let label = v.label();
                v.judgement
                    .err()
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |fault| Violation::new(&c.rel, format!("{label} {fault}")))
            })
        })
        .collect();
    Check::new(&METRIC_DECLARATION_INVALID, violations)
}

/// The units a sum cannot add. Closed and short on purpose (RFC-0071 §3).
const RATIO_UNITS: &[&str] = &["percent", "%", "ratio"];

pub const METRIC_SUMS_A_RATIO: CheckSpec = CheckSpec {
    id: "metric-sums-a-ratio",
    title: "Class declares a sum over a percentage or a ratio",
    severity: Severity::Warn,
    rationale: "A sum of percentages or ratios is almost always a number with no meaning: two \
         regions at 40% are not at 80%. A `sum` metric whose `over` property declares `unit: \
         percent`, `%` or `ratio` is reported; `avg`, `min` and `max` over one are not. A \
         warning, not an error, because a closed list of units can be wrong both ways: it \
         cannot see a ratio declared with no unit, and the metric it reports is still valid \
         and still exported (RFC-0071).",
};

/// A valid `sum` whose `over` property's unit, trimmed and ASCII case-folded, is one of
/// [`RATIO_UNITS`].
///
/// Valid metrics only: an invalid one is already an error, and naming it twice would report
/// one mistake twice.
pub fn metric_sums_a_ratio(classes: &[Class]) -> Check {
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.valid_metrics().into_iter().filter_map(move |m| {
                let over = m
                    .over
                    .as_deref()
                    .filter(|_| m.aggregate == Aggregate::Sum)?;
                let unit = &c.properties.iter().find(|p| p.name == over)?.unit;
                let folded = unit.trim().to_ascii_lowercase();
                RATIO_UNITS.contains(&folded.as_str()).then(|| {
                    Violation::new(
                        &c.rel,
                        format!(
                            "metric `{}` sums `{over}`, whose unit is `{unit}` — a sum of \
                             ratios has no meaning; use `avg`, `min` or `max`, or sum the \
                             counts the ratio is made of",
                            m.name
                        ),
                    )
                })
            })
        })
        .collect();
    Check::new(&METRIC_SUMS_A_RATIO, violations)
}

pub const EDGE_CARDINALITY_INVALID: CheckSpec = CheckSpec {
    id: "edge-cardinality-invalid",
    title: "Class declares an edge bound that cannot be read",
    severity: Severity::Error,
    rationale: "An edge's `cardinality:` is one of `one`, `zero-or-one`, `one-or-more` or \
         `many`, and bounds a group: every entry of one relationship in one direction, \
         whatever its target. A value outside the four, two entries of a group declaring \
         different values, or one declaring a value where another declares none, leaves \
         nothing saying which bound the class meant. Such a group is not checked on instances \
         and not exported with a bound. A declaration with no direction counts as `out` \
         (RFC-0072).",
};

/// One finding per fault of each edge group [`Class::edge_groups`] finds unbounded.
pub fn edge_cardinality_invalid(classes: &[Class]) -> Check {
    let four = Cardinality::ALL.map(Cardinality::as_str).join("`, `");
    let pairs = |declared: &[(String, Cardinality)]| {
        declared
            .iter()
            .map(|(target, c)| format!("`{}` to `{target}`", c.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.edge_groups().into_iter().flat_map(|g| {
                let group = format!("`{}` ({})", g.relationship, g.direction.as_str());
                g.judgement
                    .err()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|fault| {
                        let detail = match fault {
                            GroupFault::NotAString { target, written } => format!(
                                "{group} to `{target}` declares `cardinality: {written}`, which \
                                 is not a string — write one of `{four}`"
                            ),
                            GroupFault::Unknown { target, written } => format!(
                                "{group} to `{target}` declares `cardinality: {written}`, which \
                                 is not one of `{four}`"
                            ),
                            GroupFault::Disagree(declared) => format!(
                                "{group} declares different bounds: {} — the bound is on the \
                                 relationship and direction, so declare one value on every entry",
                                pairs(&declared)
                            ),
                            GroupFault::PartlyDeclared {
                                declared,
                                undeclared,
                            } => format!(
                                "{group} declares {} and no bound to {} — declare it on every \
                                 entry of the group, or on none",
                                pairs(&declared),
                                undeclared
                                    .iter()
                                    .map(|t| format!("`{t}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                        };
                        Violation::new(&c.rel, detail)
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    Check::new(&EDGE_CARDINALITY_INVALID, violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ont(yaml: &str) -> Vec<Class> {
        vec![Class::parse(".yidam/corpus/case_report.ont.yml", yaml)]
    }

    const PROPERTIES: &str = "properties:\n  \
        - name: cases\n    type: number\n    unit: cases\n  \
        - name: positivity\n    type: number\n    unit: \" Percent \"\n  \
        - name: share\n    type: number\n    unit: ratio\n  \
        - name: pct\n    type: number\n    unit: \"%\"\n  \
        - name: region\n    type: string\n  \
        - name: reported\n    type: date\n";

    fn metrics(entries: &str) -> Vec<String> {
        let check = metric_declaration_invalid(&ont(&format!("{PROPERTIES}metrics:\n{entries}")));
        check.violations.iter().map(|v| v.detail.clone()).collect()
    }

    fn one(entries: &str) -> String {
        let found = metrics(entries);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    }

    #[test]
    fn a_valid_declaration_passes_every_check() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: total_cases\n    aggregate: sum\n    over: cases\n    by: region\n  \
             - name: reports\n    aggregate: count\n  \
             - name: peak_positivity\n    aggregate: max\n    over: positivity\n\
             edges:\n  \
             - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    cardinality: one\n  \
             - relationship: cites\n    target: source\n    direction: out\n"
        );
        let classes = ont(&yaml);
        assert!(metric_declaration_invalid(&classes).violations.is_empty());
        assert!(metric_sums_a_ratio(&classes).violations.is_empty());
        assert!(edge_cardinality_invalid(&classes).violations.is_empty());
    }

    #[test]
    fn each_metric_fault_has_its_own_message() {
        let cases: &[(&str, &str)] = &[
            ("  - reports\n", "metrics[0] is not a mapping"),
            ("  - aggregate: count\n", "metrics[0] has no `name`"),
            (
                "  - name: \" \"\n    aggregate: count\n",
                "metrics[0] has no `name`",
            ),
            (
                "  - name: [a]\n    aggregate: count\n",
                "metrics[0] has a `name` that is not a string",
            ),
            (
                "  - name: cases\n    aggregate: count\n",
                "metric `cases` has the name of a property",
            ),
            ("  - name: m\n", "metric `m` has no `aggregate`"),
            (
                "  - name: m\n    aggregate: {x: 1}\n",
                "metric `m` has an `aggregate` that is not a string",
            ),
            (
                "  - name: m\n    aggregate: median\n",
                "metric `m` has `aggregate: median`, which is not one of",
            ),
            (
                "  - name: m\n    aggregate: avg\n",
                "metric `m` is a `avg` with no `over`",
            ),
            (
                "  - name: m\n    aggregate: count\n    over: cases\n",
                "metric `m` is a `count` with an `over`",
            ),
            (
                "  - name: m\n    aggregate: sum\n    over: deaths\n",
                "metric `m` has `over: deaths`, which names no property",
            ),
            (
                "  - name: m\n    aggregate: sum\n    over: reported\n",
                "metric `m` has `over: reported`, whose type is `date`, not `number`",
            ),
            (
                "  - name: m\n    aggregate: count\n    by: county\n",
                "metric `m` has `by: county`, which names no property",
            ),
            (
                "  - name: m\n    aggregate: count\n    by: reported\n",
                "metric `m` has `by: reported`, whose type is `date`, not `string`",
            ),
        ];
        for (entry, expected) in cases {
            let found = one(entry);
            assert!(found.starts_with(expected), "{entry}: {found}");
        }
    }

    #[test]
    fn a_repeated_name_is_reported_once_on_the_later_entry() {
        let found = metrics(
            "  - name: reports\n    aggregate: count\n  - name: reports\n    aggregate: count\n",
        );
        assert_eq!(
            found,
            vec!["metric `reports` repeats the name of an earlier metric"]
        );
    }

    #[test]
    fn by_equal_to_over_is_its_own_reason() {
        let found = metrics("  - name: m\n    aggregate: sum\n    over: cases\n    by: cases\n");
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(
            found[1],
            "metric `m` has the same property as its `by` and its `over`"
        );
    }

    #[test]
    fn a_sum_over_each_ratio_unit_is_warned_and_folded() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: a\n    aggregate: sum\n    over: positivity\n  \
             - name: b\n    aggregate: sum\n    over: share\n  \
             - name: c\n    aggregate: sum\n    over: pct\n"
        );
        let check = metric_sums_a_ratio(&ont(&yaml));
        assert_eq!(check.severity, Severity::Warn);
        let found: Vec<_> = check.violations.iter().map(|v| v.detail.clone()).collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].starts_with("metric `a` sums `positivity`, whose unit is ` Percent `"));
    }

    #[test]
    fn a_sum_over_a_count_and_an_avg_over_a_ratio_are_not_warned() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: a\n    aggregate: sum\n    over: cases\n  \
             - name: b\n    aggregate: avg\n    over: positivity\n  \
             - name: c\n    aggregate: max\n    over: share\n"
        );
        assert!(metric_sums_a_ratio(&ont(&yaml)).violations.is_empty());
    }

    #[test]
    fn an_invalid_sum_over_a_ratio_is_not_warned_as_well() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  - name: positivity\n    aggregate: sum\n    over: share\n"
        );
        let classes = ont(&yaml);
        assert_eq!(metric_declaration_invalid(&classes).violations.len(), 1);
        assert!(metric_sums_a_ratio(&classes).violations.is_empty());
    }

    fn bounds(edges: &str) -> Vec<String> {
        edge_cardinality_invalid(&ont(&format!("edges:\n{edges}")))
            .violations
            .iter()
            .map(|v| v.detail.clone())
            .collect()
    }

    #[test]
    fn a_bound_outside_the_four_is_reported() {
        assert_eq!(
            bounds("  - relationship: cites\n    target: source\n    cardinality: single\n"),
            vec![
                "`cites` (out) to `source` declares `cardinality: single`, which is not one of \
                 `one`, `zero-or-one`, `one-or-more`, `many`"
            ]
        );
    }

    #[test]
    fn a_bound_that_is_not_a_string_is_reported() {
        let found = bounds("  - relationship: cites\n    target: source\n    cardinality: 1\n");
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains("`cardinality: 1`, which is not a string"),
            "{found:?}"
        );
    }

    #[test]
    fn two_bounds_in_one_group_are_reported() {
        let found = bounds(
            "  - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    cardinality: many\n",
        );
        assert_eq!(
            found,
            vec![
                "`reported-in` (out) declares different bounds: `one` to `region`, `many` to \
                 `country` — the bound is on the relationship and direction, so declare one \
                 value on every entry"
            ]
        );
    }

    #[test]
    fn a_bound_on_some_entries_only_is_reported() {
        let found = bounds(
            "  - relationship: reported-in\n    target: region\n    direction: in\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    direction: in\n",
        );
        assert_eq!(
            found,
            vec![
                "`reported-in` (in) declares `one` to `region` and no bound to `country` — \
                 declare it on every entry of the group, or on none"
            ]
        );
    }

    #[test]
    fn the_two_directions_of_one_relationship_are_two_groups() {
        assert!(bounds(
            "  - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: region\n    direction: in\n    \
             cardinality: many\n",
        )
        .is_empty());
    }
}
