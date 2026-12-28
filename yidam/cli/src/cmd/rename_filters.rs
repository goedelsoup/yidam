//! What a migration does to a goal's `anchored:` query beyond the names of its classes (#2887).
//!
//! A step of a query filters on a property, and a hop names a relationship. A migration that
//! renames, moves, removes or retypes one leaves the query rejected, or running and matching
//! nothing. [`Change::reads`] says which, for one query.
//!
//! # What is rewritten
//!
//! A renamed property and a renamed value, where the step names the class. The query then selects
//! exactly the nodes it did. A `*` step is at any class, and another class may declare a property
//! of the same name, so its filter is the author's to say. So is an operand that is not one whole
//! value: `~low` may have been written for the values that begin with it.
//!
//! A query is rewritten whole or not at all. One with a step this cannot answer for is left as it
//! is and named.

use super::query::exec::pred_holds_over;
use super::query::lang::{self, Dir, Op, Pred, Query, Step};

/// What a migration changes that a filter or a hop may name.
pub(crate) enum Change<'a> {
    /// A property of one class has a new name.
    Property {
        class: &'a str,
        old: &'a str,
        new: &'a str,
    },
    /// A value of a property's closed set has a new spelling.
    Value {
        class: &'a str,
        property: &'a str,
        from: &'a str,
        to: &'a str,
        /// The set as it was, and the property's declared type.
        set: Vec<String>,
        declared: String,
    },
    /// Whatever the filter meant, `what` happened to the property, and no rewrite says it again.
    Lost {
        class: &'a str,
        property: &'a str,
        what: String,
    },
    /// `what` happened to an edge that `class` authors.
    Edge {
        class: &'a str,
        relationship: &'a str,
        /// The classes its links land on. An empty one is any class.
        targets: Vec<String>,
        links: Links,
        what: String,
    },
    /// The instances of a class are not the ones they were, which `what` says.
    Class { class: &'a str, what: String },
}

/// Which links of a changed edge a query has to follow to be affected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Links {
    /// Each one the class authors, wherever a query says it lands.
    All,
    /// Those that land on a target. Others by the same relationship stay.
    Landing,
    /// Those a query names a target of. The links stay and their target is another class, so a
    /// `*` there still reads them.
    Named,
}

/// What a change does to one query.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    /// It names nothing that changed, or it was not a query to begin with.
    Same,
    Rewritten(String),
    /// It is affected, and this says how. The query is the author's to correct.
    Left(String),
}

impl Change<'_> {
    pub(crate) fn reads(&self, query: &str) -> Reading {
        let Ok(parsed) = lang::parse(query) else {
            return Reading::Same;
        };
        match self {
            Self::Edge { .. } => {
                return self.hops(&parsed).map_or(Reading::Same, Reading::Left);
            }
            Self::Class { class, what } => {
                return match parsed.steps.iter().any(|s| s.class == *class) {
                    true => Reading::Left(format!("it has a step at `{class}`, {what}")),
                    false => Reading::Same,
                };
            }
            _ => {}
        }
        let mut changed = false;
        for step in &parsed.steps {
            for pred in step.filter.iter().filter(|p| p.degree.is_none()) {
                match self.pred(step, pred) {
                    Ok(None) => {}
                    Ok(Some(_)) => changed = true,
                    Err(why) => return Reading::Left(why),
                }
            }
        }
        if !changed {
            return Reading::Same;
        }
        let to = |step: &Step, pred: &Pred| self.pred(step, pred).ok().flatten();
        match (lang::rewrite_filters(query, to), self) {
            (Some(new), _) => Reading::Rewritten(new),
            (None, Self::Property { new, .. }) => {
                Reading::Left(format!("no query can filter on a property named `{new}`"))
            }
            (None, _) => Reading::Left("its filter cannot be rewritten in place".to_string()),
        }
    }

    /// What one predicate on a property becomes, none where nothing changes for it, or why it
    /// cannot be said.
    fn pred(&self, step: &Step, pred: &Pred) -> Result<Option<Pred>, String> {
        let (class, property) = match self {
            Self::Property { class, old, .. } => (*class, *old),
            Self::Value {
                class, property, ..
            }
            | Self::Lost {
                class, property, ..
            } => (*class, *property),
            Self::Edge { .. } | Self::Class { .. } => return Ok(None),
        };
        let any = step.class == "*";
        if pred.prop != property || !(any || step.class == class) {
            return Ok(None);
        }
        let filter = pred.spelled();
        let anywhere =
            || format!("`*[{filter}]` is at any class, and only `{class}.{property}` changed");
        match self {
            Self::Property { .. } if any => Err(anywhere()),
            Self::Property { new, .. } => Ok(Some(Pred {
                prop: new.to_string(),
                ..pred.clone()
            })),
            Self::Value {
                from,
                to,
                set,
                declared,
                ..
            } => {
                let holds =
                    |p: &Pred, v: &str| pred_holds_over(&[v.to_string()], p, Some(declared));
                let renamed = |v: &String| if v == from { to.to_string() } else { v.clone() };
                // Whether `p`, asked of the set as it will be, answers as `pred` does now.
                let same = |p: &Pred| set.iter().all(|v| holds(pred, v) == holds(p, &renamed(v)));
                let whole = pred.value == *from && matches!(pred.op, Op::Eq | Op::Ne);
                if pred.op == Op::Absent || (!whole && same(pred)) {
                    return Ok(None);
                }
                if any {
                    return Err(anywhere());
                }
                let new = Pred {
                    value: to.to_string(),
                    ..pred.clone()
                };
                match pred.value == *from && same(&new) {
                    true => Ok(Some(new)),
                    false => Err(format!(
                        "`{class}[{filter}]` does not select the same values with `{from}` \
                         renamed to `{to}`"
                    )),
                }
            }
            Self::Lost { what, .. } => {
                let at = &step.class;
                Err(format!(
                    "`{at}[{filter}]` filters on `{class}.{property}`, which {what}"
                ))
            }
            Self::Edge { .. } | Self::Class { .. } => Ok(None),
        }
    }

    /// The first hop or count of links that a change to an edge reaches, and what changed.
    fn hops(&self, query: &Query) -> Option<String> {
        let Self::Edge {
            class,
            relationship,
            targets,
            links,
            what,
        } = self
        else {
            return None;
        };
        // An edge that declares no target lands on any class.
        let lands = |s: &Step| match s.class.as_str() {
            "*" => *links != Links::Named,
            class => targets.iter().any(|t| t.is_empty() || t == class),
        };
        let authors = |s: &Step| s.class == *class || s.class == "*";
        let hop = query.hops.iter().enumerate().find_map(|(i, hop)| {
            let (left, right) = query.ends(i);
            let (author, landing) = match hop.direction {
                Dir::Out => (left, right),
                Dir::In => (right, left),
            };
            let moved = hop.relationship == *relationship
                && authors(author)
                && ((*links == Links::All && author.class == *class) || lands(landing));
            moved.then(|| hop.spelled())
        });
        let count = || {
            query.steps.iter().find_map(|step| {
                let moved = |p: &&Pred| {
                    p.prop == *relationship
                        && match p.degree {
                            Some(Dir::Out) => *links != Links::Named && authors(step),
                            Some(Dir::In) => lands(step),
                            None => false,
                        }
                };
                let pred = step.filter.iter().find(moved)?;
                Some(format!("{}[{}]", step.class, pred.spelled()))
            })
        };
        let named = hop.or_else(count)?;
        Some(format!("`{named}` follows `{relationship}`, which {what}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewritten(change: &Change, cases: &[(&str, &str)]) {
        for (query, want) in cases {
            let got = change.reads(query);
            assert_eq!(got, Reading::Rewritten(want.to_string()), "{query}");
        }
    }

    fn same(change: &Change, queries: &[&str]) {
        for query in queries {
            assert_eq!(change.reads(query), Reading::Same, "{query}");
        }
    }

    fn left(change: &Change, queries: &[&str]) {
        for query in queries {
            let got = change.reads(query);
            assert!(matches!(got, Reading::Left(_)), "{query}: {got:?}");
        }
    }

    #[test]
    fn a_property_is_renamed_at_the_steps_of_its_class_only() {
        let change = Change::Property {
            class: "gage",
            old: "units",
            new: "unit",
        };
        rewritten(
            &change,
            &[
                ("gage[units=\"a, units=b\"]", "gage[unit=\"a, units=b\"]"),
                (
                    "gage[ units!=x , x=units,units? ]",
                    "gage[ unit!=x , x=units,unit? ]",
                ),
                (
                    "reach[units=x]  -units[units=a]->  gage~\"units\"[units>=?1] <-r- *[x=1]",
                    "reach[units=x]  -units[units=a]->  gage~\"units\"[unit>=?1] <-r- *[x=1]",
                ),
            ],
        );
        same(
            &change,
            &[
                "gage",
                "reach[units=x]",
                "gage[#units=1]",
                "gage[unitsx=1]",
                "gage[[",
                "*",
            ],
        );
        left(&change, &["*[units=x]", "gage[units=x] -r-> *[units=x]"]);
        let change = Change::Property {
            class: "gage",
            old: "units",
            new: "the units",
        };
        left(&change, &["gage[units=x]"]);
    }

    fn value<'a>(from: &'a str, to: &'a str, set: &[&str]) -> Change<'a> {
        Change::Value {
            class: "gage",
            property: "band",
            from,
            to,
            set: set.iter().map(|v| v.to_string()).collect(),
            declared: "string".to_string(),
        }
    }

    #[test]
    fn a_value_is_renamed_where_the_filter_selects_what_it_did() {
        let change = value("low flow", "low", &["low flow", "high"]);
        rewritten(
            &change,
            &[
                ("gage[band=\"low flow\"]", "gage[band=\"low\"]"),
                ("gage[band=low flow]", "gage[band=low]"),
                (
                    "gage[band!=?\"low flow\", x=1]",
                    "gage[band!=?\"low\", x=1]",
                ),
                ("gage[band~\"low flow\"]", "gage[band~\"low\"]"),
            ],
        );
        same(
            &change,
            &[
                "gage[band=high]",
                "gage[band~low]",
                "gage[band?]",
                "reach[band=low flow]",
                "*[band=high]",
            ],
        );
        left(&change, &["gage[band~flow]", "*[band=low flow]"]);
        rewritten(
            &value("a", r#"say "x\y", so"#, &["a"]),
            &[("gage[band=a]", r#"gage[band="say \"x\\y\", so"]"#)],
        );
    }

    /// `=a` reads `a-b` too, at the precision written, so the whole set has to agree.
    #[test]
    fn a_value_another_one_extends_is_left() {
        left(&value("a", "c", &["a", "a-b"]), &["gage[band=a]"]);
        left(&value("a", "c", &["a", "c-b"]), &["gage[band=a]"]);
        rewritten(
            &value("a", "a-1", &["a", "b"]),
            &[("gage[band=a]", "gage[band=a-1]")],
        );
    }

    #[test]
    fn a_moved_edge_is_named_where_a_query_follows_it() {
        let change = Change::Edge {
            class: "reach",
            relationship: "gaged",
            targets: vec!["gage".into()],
            links: Links::All,
            what: "moved from `reach` to `river`".into(),
        };
        left(
            &change,
            &[
                "reach -gaged-> gage",
                "gage <-gaged- reach",
                "* -gaged-> gage",
                "gage[#^gaged=1]",
                "reach[#gaged=0]",
            ],
        );
        same(
            &change,
            &[
                "gage -gaged-> reach",
                "weir -gaged-> gage",
                "* -gaged-> weir",
                "reach[gaged=1]",
                "weir[#gaged=1]",
            ],
        );
    }

    /// An edge that declares no target lands on any class, as the query's own check reads it.
    #[test]
    fn a_moved_edge_with_no_target_lands_anywhere() {
        let change = Change::Edge {
            class: "reach",
            relationship: "gaged",
            targets: vec![String::new()],
            links: Links::All,
            what: "moved from `reach` to `river`".into(),
        };
        left(&change, &["* -gaged-> gage", "gage[#^gaged=1]"]);
        same(&change, &["weir -gaged-> gage", "gage[#gaged=1]"]);
    }

    /// One target of several is gone, so a query is affected where it can land there.
    #[test]
    fn an_edge_removed_at_one_target_is_named_where_a_query_lands_on_it() {
        let change = Change::Edge {
            class: "reach",
            relationship: "gaged",
            targets: vec!["gage".into()],
            links: Links::Landing,
            what: "was removed from `reach`".into(),
        };
        left(
            &change,
            &[
                "reach -gaged-> gage",
                "reach -gaged-> *",
                "* -gaged-> gage",
                "reach[#gaged=1]",
                "gage[#^gaged=1]",
            ],
        );
        same(
            &change,
            &["reach -gaged-> weir", "weir[#^gaged=1]", "weir[#gaged=1]"],
        );
    }

    /// The links stay, so only a query that names the old target is wrong.
    #[test]
    fn a_retargeted_edge_is_named_where_a_query_names_the_old_target() {
        let change = Change::Edge {
            class: "reach",
            relationship: "gaged",
            targets: vec!["gage".into()],
            links: Links::Named,
            what: "now targets `weir`".into(),
        };
        left(
            &change,
            &["reach -gaged-> gage", "gage <-gaged- *", "gage[#^gaged=1]"],
        );
        same(
            &change,
            &[
                "reach -gaged-> *",
                "reach -gaged-> weir",
                "reach[#gaged=1]",
                "*[#^gaged=1]",
                "weir -gaged-> gage",
            ],
        );
    }

    #[test]
    fn a_class_with_other_instances_is_named_at_its_steps_only() {
        let change = Change::Class {
            class: "gage",
            what: "which was merged into `station`".into(),
        };
        left(&change, &["gage", "reach -r-> gage[units=x]"]);
        same(&change, &["*", "reach[gage=1]", "reach~\"gage\"", "gages"]);
    }
}
