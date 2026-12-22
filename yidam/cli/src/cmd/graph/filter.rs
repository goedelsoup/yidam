//! Which links a neighbourhood walk may follow: `yidam neighbors --in`, `--out` and `--rel` (#2543).
//!
//! The unfiltered walk answers *what is around this node*. What rests on a node is another
//! question, and past one hop the flood cannot answer it: it returns to siblings through the
//! class file they share, so at depth 3 it holds most of a small corpus. A filter is asked of
//! every link at every hop, so `--in --rel supported-by` is the dependents and nothing else.
//!
//! **The caller names the relationships.** The ontology declares names and directions and says
//! nowhere which of them carry support, so there is no default set to offer.
//!
//! # A name the corpus does not know
//!
//! RFC-0018 turned these flags down once because *an unrecognised `--relationship` can only
//! return empty*. So a name is judged before the walk, by `query`'s rule: it is a `warn` note
//! naming the near miss, and a refusal where every class closed its vocabulary with
//! `edge_policy: exhaustive`. The one difference is what makes a name known. `query` walks
//! links to nodes and this walk also follows a link to a class file, so a name some followed
//! link carries is known here whether or not a class declares it: `instance-of` is.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::GraphReport;
use crate::cmd::query::check::{code, diagnostic_code, level, near_miss};
use crate::cmd::query::check::{DiagnosticCode, Level, Rejection};
use crate::cmd::query::lang::Dir;
use crate::corpus::{Class, EdgePolicy};

/// The links a walk may follow. The default follows every link both ways.
#[derive(Debug, Clone, Default)]
pub struct WalkFilter {
    /// `None` is both directions.
    pub direction: Option<Dir>,
    /// Empty is every relationship; several are alternatives at each hop.
    pub relationships: Vec<String>,
}

impl WalkFilter {
    /// `direction` is a [`super::Neighbor`]'s: `in` or `out`.
    pub(crate) fn admits(&self, direction: &str, relationship: &str) -> bool {
        self.direction.is_none_or(|d| word(d) == direction)
            && (self.relationships.is_empty()
                || self.relationships.iter().any(|r| r == relationship))
    }

    fn is_flood(&self) -> bool {
        self.direction.is_none() && self.relationships.is_empty()
    }
}

fn word(direction: Dir) -> &'static str {
    match direction {
        Dir::In => "in",
        Dir::Out => "out",
    }
}

/// What a filtered report says it followed. An unfiltered report has none.
#[derive(serde::Serialize)]
pub struct FilterRow {
    /// `in`, `out`, or null when only relationships were named.
    pub direction: Option<&'static str>,
    pub relationships: Vec<String>,
    /// One per name no class declares and no followed link carries.
    pub diagnostics: Vec<Note>,
}

/// `query`'s diagnostic without its `step`, since a walk has none.
#[derive(serde::Serialize)]
pub struct Note {
    pub level: Level,
    pub code: DiagnosticCode,
    pub message: String,
}

impl FilterRow {
    /// `, inbound by supported-by or cites`: the clause the count line ends with.
    pub(crate) fn clause(&self) -> String {
        let mut words = Vec::new();
        match self.direction {
            Some("in") => words.push("inbound".to_string()),
            Some(_) => words.push("outbound".to_string()),
            None => {}
        }
        if !self.relationships.is_empty() {
            words.push(format!("by {}", self.relationships.join(" or ")));
        }
        format!(", {}", words.join(" "))
    }
}

/// Judge `filter` against the corpus: what the report says of it, or the refusal.
///
/// `None` for the flood, so a report nobody filtered is the report it always was.
pub(crate) fn judge(
    filter: &WalkFilter,
    graph: &GraphReport,
    classes: &[Class],
) -> Result<Option<FilterRow>, Rejection> {
    if filter.is_flood() {
        return Ok(None);
    }
    let known: BTreeSet<&str> = classes
        .iter()
        .flat_map(|c| c.edges.iter().map(|e| e.relationship.as_str()))
        .chain(
            graph
                .nodes
                .iter()
                .flat_map(|n| &n.links)
                .filter(|l| !l.resolved.is_empty())
                .map(|l| l.relationship.as_str()),
        )
        .collect();
    let unknown = || {
        filter
            .relationships
            .iter()
            .filter(|r| !known.contains(r.as_str()))
    };
    // A class with no `edges:` has closed nothing, whatever policy it states; `query`'s
    // `licence` reads it the same way.
    let closed = !classes.is_empty()
        && classes
            .iter()
            .all(|c| !c.edges.is_empty() && c.edge_policy == EdgePolicy::Exhaustive);
    if let Some(name) = unknown().next().filter(|_| closed) {
        return Err(Rejection {
            step: None,
            code: code::UNLICENSED_HOP,
            message: format!(
                "{}; every class's vocabulary is `exhaustive`",
                unknown_name(name, &known, graph)
            ),
        });
    }
    Ok(Some(FilterRow {
        direction: filter.direction.map(word),
        relationships: filter.relationships.clone(),
        diagnostics: unknown()
            .map(|name| Note {
                level: level::WARN,
                code: diagnostic_code::UNDECLARED_RELATIONSHIP,
                message: unknown_name(name, &known, graph),
            })
            .collect(),
    }))
}

/// Why `name` finds nothing: no class declares it and no followed link carries it, then the
/// near miss, then the classes that write it on links out of the corpus.
fn unknown_name(name: &str, known: &BTreeSet<&str>, graph: &GraphReport) -> String {
    let mut out =
        format!("`{name}` is declared by no class, and no link in this corpus carries it");
    let leaving: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter(|n| n.links.iter().any(|l| l.relationship == name))
        .map(|n| n.class.as_str())
        .collect();
    if !leaving.is_empty() {
        out = format!(
            "`{name}` is declared by no class, and {} writes it only on links that leave the \
             corpus, which this walk does not follow",
            leaving.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    if let Some(near) = near_miss(name, known.iter().copied()) {
        let _ = write!(out, "; `{near}` differs by one character");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{walk, Neighbor};
    use super::*;

    fn edges(list: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
        list.iter()
            .map(|(f, t, r)| (f.to_string(), t.to_string(), r.to_string()))
            .collect()
    }

    fn filter(direction: Option<Dir>, relationships: &[&str]) -> WalkFilter {
        WalkFilter {
            direction,
            relationships: relationships.iter().map(|r| r.to_string()).collect(),
        }
    }

    fn reached(found: &[Neighbor]) -> Vec<(&str, usize)> {
        found.iter().map(|n| (n.id.as_str(), n.depth)).collect()
    }

    /// `c` rests on `b` rests on `a`. `b` also points out at `x` and is cited by `y`, so a
    /// filter asked only of the first hop reaches both from `b`.
    #[test]
    fn a_filter_is_asked_at_every_hop() {
        let e = edges(&[
            ("b", "a", "rests-on"),
            ("c", "b", "rests-on"),
            ("b", "x", "rests-on"),
            ("y", "b", "mentions"),
        ]);
        assert_eq!(
            reached(&walk(&e, "a", 5, &filter(Some(Dir::In), &["rests-on"]))),
            [("b", 1), ("c", 2)]
        );
        assert_eq!(
            reached(&walk(&e, "c", 5, &filter(Some(Dir::Out), &[]))),
            [("b", 1), ("a", 2), ("x", 2)]
        );
        assert_eq!(
            reached(&walk(&e, "a", 5, &filter(None, &["rests-on"]))),
            [("b", 1), ("x", 2), ("c", 2)]
        );
    }

    #[test]
    fn several_relationships_are_alternatives_at_each_hop() {
        let e = edges(&[("b", "a", "rests-on"), ("c", "b", "mentions")]);
        let both = filter(Some(Dir::In), &["rests-on", "mentions"]);
        assert_eq!(reached(&walk(&e, "a", 5, &both)), [("b", 1), ("c", 2)]);
    }

    /// A cycle back to the start ends the walk, and a node two ways in is listed once, at
    /// the shorter.
    #[test]
    fn a_filtered_cycle_ends_and_each_node_is_listed_once() {
        let e = edges(&[
            ("b", "a", "r"),
            ("c", "b", "r"),
            ("a", "c", "r"),
            ("c", "a", "r"),
        ]);
        assert_eq!(
            reached(&walk(&e, "a", 50, &filter(Some(Dir::In), &["r"]))),
            [("b", 1), ("c", 1)]
        );
    }
}
