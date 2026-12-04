//! A class's edge bounds judged against each other (RFC-0072 §3).
//!
//! A bound is on a group: every entry of one relationship in one direction, whatever its
//! target. This is the one place the groups are formed and their bound decided.
//! `edge-cardinality-invalid` reports a group that has none. A later reader — the instance
//! checks, the export, the graph report — counts against [`EdgeGroup::judgement`] and never
//! re-derives it, so a group the class check reports is one nothing else checks or exports.

use yidam_core::yaml::Value;

use super::{Class, ClassEdge};

/// How many nodes each instance of the declaring class links to through one group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cardinality {
    One,
    ZeroOrOne,
    OneOrMore,
    Many,
}

impl Cardinality {
    /// The four, in the order RFC-0072 §1 lists them.
    pub const ALL: [Self; 4] = [Self::One, Self::ZeroOrOne, Self::OneOrMore, Self::Many];

    /// The bound a value spells, exactly as written.
    pub fn parse(written: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == written)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::ZeroOrOne => "zero-or-one",
            Self::OneOrMore => "one-or-more",
            Self::Many => "many",
        }
    }
}

/// Which end's links a group counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Out,
    In,
}

impl Direction {
    /// `in` exactly is `In`. Anything else, absence included, is `Out`, as `edge_tables` in
    /// `warehouse/contract.rs` and the LSP read it (RFC-0072 §1).
    pub fn of(edge: &ClassEdge) -> Self {
        match edge.direction.as_deref() {
            Some("in") => Self::In,
            _ => Self::Out,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Out => "out",
            Self::In => "in",
        }
    }
}

/// One reason a group has no bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupFault {
    /// An entry's `cardinality:` is not a string. The target, and the value as written.
    NotAString { target: String, written: String },
    /// An entry's `cardinality:` is a string that is not one of the four.
    Unknown { target: String, written: String },
    /// The entries declare more than one value. Each declaring entry's target and value.
    Disagree(Vec<(String, Cardinality)>),
    /// Some entries declare a value and some do not. The targets of the ones that do not.
    PartlyDeclared {
        declared: Vec<(String, Cardinality)>,
        undeclared: Vec<String>,
    },
}

/// Every entry of one relationship in one direction, and the bound they agree on.
pub struct EdgeGroup<'a> {
    pub relationship: &'a str,
    pub direction: Direction,
    /// The group's entries, in declaration order.
    pub entries: Vec<&'a ClassEdge>,
    /// The bound, `Ok(None)` when no entry declares one, or why there is none.
    ///
    /// An entry whose value cannot be read is reported alone: whether the rest agree with a
    /// value nobody can read is not a question with an answer.
    pub judgement: Result<Option<Cardinality>, Vec<GroupFault>>,
}

/// A value as written, for a message.
fn written(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

impl Class {
    /// This class's edges grouped by relationship and direction, in order of first
    /// declaration, each with its bound judged.
    pub fn edge_groups(&self) -> Vec<EdgeGroup<'_>> {
        let mut groups: Vec<EdgeGroup<'_>> = vec![];
        for edge in &self.edges {
            let direction = Direction::of(edge);
            match groups
                .iter_mut()
                .find(|g| g.relationship == edge.relationship && g.direction == direction)
            {
                Some(g) => g.entries.push(edge),
                None => groups.push(EdgeGroup {
                    relationship: &edge.relationship,
                    direction,
                    entries: vec![edge],
                    judgement: Ok(None),
                }),
            }
        }
        for g in &mut groups {
            g.judgement = judge(&g.entries);
        }
        groups
    }
}

fn judge(entries: &[&ClassEdge]) -> Result<Option<Cardinality>, Vec<GroupFault>> {
    let mut unreadable = vec![];
    let mut declared: Vec<(String, Cardinality)> = vec![];
    let mut undeclared = vec![];
    for e in entries {
        let target = e.target.clone();
        match &e.cardinality {
            None => undeclared.push(target),
            Some(Value::String(s)) => match Cardinality::parse(s) {
                Some(c) => declared.push((target, c)),
                None => unreadable.push(GroupFault::Unknown {
                    target,
                    written: s.clone(),
                }),
            },
            Some(other) => unreadable.push(GroupFault::NotAString {
                target,
                written: written(other),
            }),
        }
    }
    if !unreadable.is_empty() {
        return Err(unreadable);
    }
    let Some((_, first)) = declared.first().cloned() else {
        return Ok(None);
    };
    let mut faults = vec![];
    if declared.iter().any(|(_, c)| *c != first) {
        faults.push(GroupFault::Disagree(declared.clone()));
    }
    if !undeclared.is_empty() {
        faults.push(GroupFault::PartlyDeclared {
            declared,
            undeclared,
        });
    }
    if faults.is_empty() {
        Ok(Some(first))
    } else {
        Err(faults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(edges: &str) -> Class {
        let c = Class::parse(
            ".yidam/corpus/case_report.ont.yml",
            format!("edges:\n{edges}"),
        );
        assert!(c.malformed.is_none(), "{:?}", c.malformed);
        c
    }

    fn edge(rel: &str, target: &str, direction: &str, cardinality: &str) -> String {
        let direction = if direction.is_empty() {
            String::new()
        } else {
            format!("    direction: {direction}\n")
        };
        let cardinality = if cardinality.is_empty() {
            String::new()
        } else {
            format!("    cardinality: {cardinality}\n")
        };
        format!("  - relationship: {rel}\n    target: {target}\n{direction}{cardinality}")
    }

    #[test]
    fn each_bound_is_read_by_its_own_spelling_only() {
        for c in Cardinality::ALL {
            assert_eq!(Cardinality::parse(c.as_str()), Some(c));
        }
        assert_eq!(Cardinality::parse("One"), None);
        assert_eq!(Cardinality::parse("exactly-one"), None);
    }

    #[test]
    fn the_rfc_example_has_two_groups_each_bounded() {
        let c = class(&format!(
            "{}{}",
            edge("reported-in", "region", "out", "one"),
            edge("cites", "source", "out", "one-or-more")
        ));
        let g = c.edge_groups();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].judgement, Ok(Some(Cardinality::One)));
        assert_eq!(g[1].judgement, Ok(Some(Cardinality::OneOrMore)));
    }

    #[test]
    fn a_group_with_no_bound_is_unchecked_not_faulty() {
        let c = class(&edge("cites", "source", "out", ""));
        assert_eq!(c.edge_groups()[0].judgement, Ok(None));
        let c = class(&edge("cites", "source", "out", "null"));
        assert_eq!(c.edge_groups()[0].judgement, Ok(None), "null is absent");
    }

    #[test]
    fn the_entries_of_one_relationship_and_direction_are_one_group() {
        let c = class(&format!(
            "{}{}{}",
            edge("reported-in", "region", "out", "one"),
            edge("reported-in", "country", "", "one"),
            edge("reported-in", "region", "in", "many"),
        ));
        let g = c.edge_groups();
        assert_eq!(
            g.len(),
            2,
            "no direction is `out`, and `in` is its own group"
        );
        assert_eq!(g[0].entries.len(), 2);
        assert_eq!(g[0].judgement, Ok(Some(Cardinality::One)));
        assert_eq!(g[1].direction, Direction::In);
        assert_eq!(g[1].judgement, Ok(Some(Cardinality::Many)));
    }

    #[test]
    fn a_direction_other_than_in_is_out() {
        let c = class(&edge("cites", "source", "sideways", "one"));
        assert_eq!(c.edge_groups()[0].direction, Direction::Out);
    }

    #[test]
    fn a_value_outside_the_four_or_not_a_string_is_reported_alone() {
        let c = class(&format!(
            "{}{}",
            edge("cites", "source", "out", "single"),
            edge("cites", "report", "out", "1"),
        ));
        assert_eq!(
            c.edge_groups()[0].judgement,
            Err(vec![
                GroupFault::Unknown {
                    target: "source".into(),
                    written: "single".into()
                },
                GroupFault::NotAString {
                    target: "report".into(),
                    written: "1".into()
                },
            ])
        );
    }

    #[test]
    fn two_values_in_one_group_disagree() {
        let c = class(&format!(
            "{}{}",
            edge("reported-in", "region", "out", "one"),
            edge("reported-in", "country", "out", "many"),
        ));
        assert_eq!(
            c.edge_groups()[0].judgement,
            Err(vec![GroupFault::Disagree(vec![
                ("region".into(), Cardinality::One),
                ("country".into(), Cardinality::Many),
            ])])
        );
    }

    #[test]
    fn a_value_on_some_entries_only_is_partly_declared() {
        let c = class(&format!(
            "{}{}",
            edge("reported-in", "region", "out", "one"),
            edge("reported-in", "country", "out", ""),
        ));
        assert_eq!(
            c.edge_groups()[0].judgement,
            Err(vec![GroupFault::PartlyDeclared {
                declared: vec![("region".into(), Cardinality::One)],
                undeclared: vec!["country".into()],
            }])
        );
    }

    #[test]
    fn a_cardinality_of_the_wrong_shape_does_not_fail_the_class() {
        let c = class(&edge("cites", "source", "out", "[one, many]"));
        assert_eq!(c.edges.len(), 1);
        assert!(matches!(
            c.edge_groups()[0].judgement,
            Err(ref f) if matches!(f[0], GroupFault::NotAString { .. })
        ));
    }
}
