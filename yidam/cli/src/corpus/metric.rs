//! A class's `metrics:` judged against the class (RFC-0071 §3).
//!
//! The reader keeps each entry as written ([`Class::metrics`]); this is the one place an entry
//! is held to the rules. `metric-declaration-invalid` reports what fails here, and
//! `metric-sums-a-ratio` reads only what passes. A later reader — the export, the graph report,
//! evolution — asks the same two questions of the same function, so no two of them can
//! disagree about which metrics a class declares.

use std::collections::HashSet;
use std::fmt;

use yidam_core::yaml::Value;

use super::Class;

/// One of the five aggregates a metric may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregate {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

impl Aggregate {
    /// The five, in the order RFC-0071 §1 lists them.
    pub const ALL: [Self; 5] = [Self::Count, Self::Sum, Self::Avg, Self::Min, Self::Max];

    /// The aggregate a value spells, exactly as written.
    pub fn parse(written: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == written)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Sum => "sum",
            Self::Avg => "avg",
            Self::Min => "min",
            Self::Max => "max",
        }
    }

    /// `count` counts instances, and every other aggregate reduces one property's values.
    pub fn needs_over(self) -> bool {
        self != Self::Count
    }
}

/// A metric entry that passed every rule of §3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metric {
    pub name: String,
    pub aggregate: Aggregate,
    /// The `number` property reduced. `None` exactly when the aggregate is `count`.
    pub over: Option<String>,
    /// The `string` property the figures are split by, or `None` for one figure.
    pub by: Option<String>,
    /// The entry's `description` as written, when it is a string. §3 does not judge it, and a
    /// value of another shape reads as absent; the export carries it (§5).
    pub description: Option<String>,
}

/// One reason an entry fails §3. An entry may have several.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetricFault {
    NotAMapping,
    /// No `name`, a null one, or one that is empty after trimming.
    NameMissing,
    /// A `name` that is not a string, as written.
    NameNotAString(String),
    /// The `name` an earlier entry already has. The first entry keeps it.
    NameRepeated,
    /// The `name` of one of the class's properties.
    NameIsAProperty,
    AggregateMissing,
    AggregateNotAString(String),
    AggregateUnknown(String),
    /// A `sum`, `avg`, `min` or `max` with no `over`.
    OverMissing(Aggregate),
    /// An `over` on a `count`, which counts instances and reduces no property.
    OverOnCount,
    /// An `over` naming no property of the class, as written.
    OverUndeclared(String),
    /// An `over` naming a property that is not a `number`.
    OverNotNumber {
        property: String,
        ty: String,
    },
    /// A `by` naming no property of the class, as written.
    ByUndeclared(String),
    /// A `by` naming a property that is not a `string`.
    ByNotString {
        property: String,
        ty: String,
    },
    /// A `by` naming the property its `over` names.
    ByIsOver,
}

impl fmt::Display for MetricFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let five = Aggregate::ALL.map(Aggregate::as_str).join("`, `");
        match self {
            Self::NotAMapping => write!(
                f,
                "is not a mapping — write `name:` and `aggregate:`, and `over:` on all but `count`"
            ),
            Self::NameMissing => write!(f, "has no `name`"),
            Self::NameNotAString(v) => write!(f, "has a `name` that is not a string (`{v}`)"),
            Self::NameRepeated => write!(f, "repeats the name of an earlier metric"),
            Self::NameIsAProperty => write!(
                f,
                "has the name of a property of the class — a metric and a column may not share \
                 one"
            ),
            Self::AggregateMissing => write!(f, "has no `aggregate` — write one of `{five}`"),
            Self::AggregateNotAString(v) => write!(
                f,
                "has an `aggregate` that is not a string (`{v}`) — write one of `{five}`"
            ),
            Self::AggregateUnknown(v) => {
                write!(f, "has `aggregate: {v}`, which is not one of `{five}`")
            }
            Self::OverMissing(a) => write!(
                f,
                "is a `{}` with no `over` — name the `number` property it reduces",
                a.as_str()
            ),
            Self::OverOnCount => write!(
                f,
                "is a `count` with an `over` — a count counts instances, so remove `over`"
            ),
            Self::OverUndeclared(v) => {
                write!(f, "has `over: {v}`, which names no property of the class")
            }
            Self::OverNotNumber { property, ty } => write!(
                f,
                "has `over: {property}`, whose type is `{ty}`, not `number`"
            ),
            Self::ByUndeclared(v) => {
                write!(f, "has `by: {v}`, which names no property of the class")
            }
            Self::ByNotString { property, ty } => write!(
                f,
                "has `by: {property}`, whose type is `{ty}`, not `string`"
            ),
            Self::ByIsOver => write!(f, "has the same property as its `by` and its `over`"),
        }
    }
}

/// What §3 says of one entry of `metrics:`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetricVerdict {
    /// The entry's position in `metrics:`, from 0.
    pub index: usize,
    /// The entry's `name` when it is a non-empty string, as written.
    pub name: Option<String>,
    pub judgement: Result<Metric, Vec<MetricFault>>,
}

impl MetricVerdict {
    /// How a finding names the entry: by its name where it has one, else by its position.
    pub fn label(&self) -> String {
        match &self.name {
            Some(n) => format!("metric `{n}`"),
            None => format!("metrics[{}]", self.index),
        }
    }
}

/// A scalar as written, for a message. A mapping or a list is written as flow YAML would.
fn written(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

/// A key's value, with a null read as absent.
fn key<'a>(entry: &'a yidam_core::yaml::Mapping, k: &str) -> Option<&'a Value> {
    entry.get(k).filter(|v| !v.is_null())
}

/// An `over:` or `by:` read for §3: absent, a string naming a property, or a value of another
/// shape, which can name no property and is reported as one that does not.
enum Reference {
    Absent,
    Named(String),
    Unnamable(String),
}

fn reference(entry: &yidam_core::yaml::Mapping, k: &str) -> Reference {
    match key(entry, k) {
        None => Reference::Absent,
        Some(Value::String(s)) if s.trim().is_empty() => Reference::Absent,
        Some(Value::String(s)) => Reference::Named(s.clone()),
        Some(other) => Reference::Unnamable(written(other)),
    }
}

impl Class {
    /// Every entry of `metrics:`, judged against this class, in declaration order.
    ///
    /// A malformed entry costs only itself. A repeated name is the fault of the later entry,
    /// so the first one stays valid. Names are compared as written; only the emptiness of a
    /// `name` is judged after trimming.
    pub fn metric_verdicts(&self) -> Vec<MetricVerdict> {
        let types = |name: &str| {
            self.properties
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.r#type.as_str())
        };
        let mut seen: HashSet<String> = HashSet::new();
        self.metrics
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let Value::Mapping(entry) = entry else {
                    return MetricVerdict {
                        index,
                        name: None,
                        judgement: Err(vec![MetricFault::NotAMapping]),
                    };
                };
                let mut faults = vec![];

                let name = match key(entry, "name") {
                    Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
                    None | Some(Value::String(_)) => {
                        faults.push(MetricFault::NameMissing);
                        None
                    }
                    Some(other) => {
                        faults.push(MetricFault::NameNotAString(written(other)));
                        None
                    }
                };
                if let Some(n) = &name {
                    if !seen.insert(n.clone()) {
                        faults.push(MetricFault::NameRepeated);
                    }
                    if types(n).is_some() {
                        faults.push(MetricFault::NameIsAProperty);
                    }
                }

                let aggregate = match key(entry, "aggregate") {
                    None => {
                        faults.push(MetricFault::AggregateMissing);
                        None
                    }
                    Some(Value::String(s)) => {
                        let parsed = Aggregate::parse(s);
                        if parsed.is_none() {
                            faults.push(MetricFault::AggregateUnknown(s.clone()));
                        }
                        parsed
                    }
                    Some(other) => {
                        faults.push(MetricFault::AggregateNotAString(written(other)));
                        None
                    }
                };

                let over = reference(entry, "over");
                match (aggregate, &over) {
                    (Some(a), Reference::Absent) if a.needs_over() => {
                        faults.push(MetricFault::OverMissing(a))
                    }
                    (Some(Aggregate::Count), Reference::Named(_) | Reference::Unnamable(_)) => {
                        faults.push(MetricFault::OverOnCount)
                    }
                    _ => {}
                }
                match &over {
                    Reference::Absent => {}
                    Reference::Unnamable(v) => faults.push(MetricFault::OverUndeclared(v.clone())),
                    Reference::Named(p) => match types(p) {
                        None => faults.push(MetricFault::OverUndeclared(p.clone())),
                        Some("number") => {}
                        Some(ty) => faults.push(MetricFault::OverNotNumber {
                            property: p.clone(),
                            ty: ty.to_string(),
                        }),
                    },
                }

                let by = reference(entry, "by");
                match &by {
                    Reference::Absent => {}
                    Reference::Unnamable(v) => faults.push(MetricFault::ByUndeclared(v.clone())),
                    Reference::Named(p) => match types(p) {
                        None => faults.push(MetricFault::ByUndeclared(p.clone())),
                        Some("string") => {}
                        Some(ty) => faults.push(MetricFault::ByNotString {
                            property: p.clone(),
                            ty: ty.to_string(),
                        }),
                    },
                }
                if let (Reference::Named(o), Reference::Named(b)) = (&over, &by) {
                    if o == b {
                        faults.push(MetricFault::ByIsOver);
                    }
                }

                let judgement = match (faults.is_empty(), name.clone(), aggregate) {
                    (true, Some(name), Some(aggregate)) => Ok(Metric {
                        name,
                        aggregate,
                        over: match over {
                            Reference::Named(p) => Some(p),
                            _ => None,
                        },
                        by: match by {
                            Reference::Named(p) => Some(p),
                            _ => None,
                        },
                        description: match key(entry, "description") {
                            Some(Value::String(s)) => Some(s.clone()),
                            _ => None,
                        },
                    }),
                    _ => Err(faults),
                };
                MetricVerdict {
                    index,
                    name,
                    judgement,
                }
            })
            .collect()
    }

    /// The metrics that pass §3, in declaration order: what a consumer may export or count on.
    pub fn valid_metrics(&self) -> Vec<Metric> {
        self.metric_verdicts()
            .into_iter()
            .filter_map(|v| v.judgement.ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROPERTIES: &str = "properties:\n  \
        - name: cases\n    type: number\n    unit: cases\n  \
        - name: positivity\n    type: number\n    unit: percent\n  \
        - name: region\n    type: string\n  \
        - name: reported\n    type: date\n";

    fn class(metrics: &str) -> Class {
        Class::parse(
            ".yidam/corpus/case_report.ont.yml",
            format!("{PROPERTIES}metrics:\n{metrics}"),
        )
    }

    /// The faults of the only entry.
    fn faults(metrics: &str) -> Vec<MetricFault> {
        let c = class(metrics);
        assert!(c.malformed.is_none(), "{:?}", c.malformed);
        let verdicts = c.metric_verdicts();
        assert_eq!(verdicts.len(), 1, "{verdicts:?}");
        verdicts[0].judgement.clone().err().unwrap_or_default()
    }

    #[test]
    fn the_rfc_example_is_valid_whole() {
        let c = class(
            "  - name: total_cases\n    aggregate: sum\n    over: cases\n    by: region\n    \
             description: Reported cases, summed per region.\n  \
             - name: reports\n    aggregate: count\n  \
             - name: peak_positivity\n    aggregate: max\n    over: positivity\n",
        );
        assert_eq!(
            c.valid_metrics(),
            vec![
                Metric {
                    name: "total_cases".into(),
                    aggregate: Aggregate::Sum,
                    over: Some("cases".into()),
                    by: Some("region".into()),
                    description: Some("Reported cases, summed per region.".into()),
                },
                Metric {
                    name: "reports".into(),
                    aggregate: Aggregate::Count,
                    over: None,
                    by: None,
                    description: None,
                },
                Metric {
                    name: "peak_positivity".into(),
                    aggregate: Aggregate::Max,
                    over: Some("positivity".into()),
                    by: None,
                    description: None,
                },
            ]
        );
    }

    #[test]
    fn each_aggregate_is_read_by_its_own_spelling_only() {
        for a in Aggregate::ALL {
            assert_eq!(Aggregate::parse(a.as_str()), Some(a));
        }
        assert_eq!(Aggregate::parse("Sum"), None);
        assert_eq!(Aggregate::parse(" sum"), None);
    }

    #[test]
    fn an_entry_that_is_not_a_mapping_is_reported_alone() {
        let c = class("  - total_cases\n  - name: reports\n    aggregate: count\n");
        let v = c.metric_verdicts();
        assert_eq!(v[0].judgement, Err(vec![MetricFault::NotAMapping]));
        assert_eq!(v[0].label(), "metrics[0]");
        assert!(v[1].judgement.is_ok(), "the next entry is unaffected");
    }

    #[test]
    fn a_name_missing_null_or_blank_is_missing() {
        for entry in [
            "  - aggregate: count\n",
            "  - name:\n    aggregate: count\n",
            "  - name: \"  \"\n    aggregate: count\n",
        ] {
            assert_eq!(faults(entry), vec![MetricFault::NameMissing], "{entry}");
        }
    }

    #[test]
    fn a_name_that_is_not_a_string_is_its_own_reason() {
        assert_eq!(
            faults("  - name: [a, b]\n    aggregate: count\n"),
            vec![MetricFault::NameNotAString("[\"a\",\"b\"]".into())]
        );
        assert_eq!(
            faults("  - name: 7\n    aggregate: count\n"),
            vec![MetricFault::NameNotAString("7".into())]
        );
    }

    #[test]
    fn a_repeated_name_is_the_later_entrys_fault() {
        let c = class(
            "  - name: reports\n    aggregate: count\n  - name: reports\n    aggregate: count\n",
        );
        let v = c.metric_verdicts();
        assert!(v[0].judgement.is_ok());
        assert_eq!(v[1].judgement, Err(vec![MetricFault::NameRepeated]));
        assert_eq!(c.valid_metrics().len(), 1);
    }

    #[test]
    fn a_name_a_property_has_is_refused() {
        assert_eq!(
            faults("  - name: cases\n    aggregate: count\n"),
            vec![MetricFault::NameIsAProperty]
        );
    }

    #[test]
    fn the_aggregate_is_required_a_string_and_one_of_five() {
        assert_eq!(faults("  - name: m\n"), vec![MetricFault::AggregateMissing]);
        assert_eq!(
            faults("  - name: m\n    aggregate: 3\n"),
            vec![MetricFault::AggregateNotAString("3".into())]
        );
        assert_eq!(
            faults("  - name: m\n    aggregate: median\n    over: cases\n"),
            vec![MetricFault::AggregateUnknown("median".into())]
        );
    }

    #[test]
    fn over_is_required_off_count_and_forbidden_on_it() {
        for a in ["sum", "avg", "min", "max"] {
            assert_eq!(
                faults(&format!("  - name: m\n    aggregate: {a}\n")),
                vec![MetricFault::OverMissing(Aggregate::parse(a).unwrap())]
            );
        }
        assert_eq!(
            faults("  - name: m\n    aggregate: count\n    over: cases\n"),
            vec![MetricFault::OverOnCount]
        );
    }

    #[test]
    fn over_names_a_number_property_of_the_class() {
        assert_eq!(
            faults("  - name: m\n    aggregate: sum\n    over: deaths\n"),
            vec![MetricFault::OverUndeclared("deaths".into())]
        );
        assert_eq!(
            faults("  - name: m\n    aggregate: sum\n    over: reported\n"),
            vec![MetricFault::OverNotNumber {
                property: "reported".into(),
                ty: "date".into()
            }]
        );
        assert_eq!(
            faults("  - name: m\n    aggregate: sum\n    over: [cases]\n"),
            vec![MetricFault::OverUndeclared("[\"cases\"]".into())]
        );
    }

    #[test]
    fn by_names_a_string_property_other_than_over() {
        assert_eq!(
            faults("  - name: m\n    aggregate: count\n    by: county\n"),
            vec![MetricFault::ByUndeclared("county".into())]
        );
        assert_eq!(
            faults("  - name: m\n    aggregate: max\n    over: cases\n    by: positivity\n"),
            vec![MetricFault::ByNotString {
                property: "positivity".into(),
                ty: "number".into()
            }]
        );
        // `by` equal to `over` is its own reason, beside the type fault it also has.
        assert_eq!(
            faults("  - name: m\n    aggregate: sum\n    over: cases\n    by: cases\n"),
            vec![
                MetricFault::ByNotString {
                    property: "cases".into(),
                    ty: "number".into()
                },
                MetricFault::ByIsOver
            ]
        );
    }

    #[test]
    fn a_count_may_be_split_by() {
        assert_eq!(
            faults("  - name: m\n    aggregate: count\n    by: region\n"),
            vec![]
        );
    }

    #[test]
    fn metrics_that_are_not_a_list_read_as_none_and_the_class_still_parses() {
        let c = Class::parse(
            ".yidam/corpus/case_report.ont.yml",
            format!("{PROPERTIES}metrics: total_cases\n"),
        );
        assert!(c.malformed.is_none());
        assert!(c.metrics.is_empty());
        assert_eq!(
            c.properties.len(),
            4,
            "the rest of the class reads as it did"
        );
    }
}
