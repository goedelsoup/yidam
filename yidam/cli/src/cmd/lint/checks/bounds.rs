use super::*;
use crate::cmd::lint::model::SpanScope;
use crate::corpus::{Cardinality, Direction};

// ── an instance's links counted against its class's edge bounds (RFC-0072 §4) ─

pub const EDGE_CARDINALITY_EXCEEDED: CheckSpec = CheckSpec {
    id: "edge-cardinality-exceeded",
    title: "Instance links to more nodes than its class's edge bound allows",
    severity: Severity::Error,
    rationale: "A class that declares `cardinality: one` or `zero-or-one` on a relationship and \
         direction has said each instance reaches at most one node by it. An instance that \
         reaches more than one is making a statement the class rules out, and a warehouse join through \
         that relationship fans out where it was promised it would not. The count is of \
         distinct nodes at the other end that are instances of a declared target class: for \
         `out`, the nodes the instance links to; for `in`, the nodes linking to it. Two links \
         to one node count once (RFC-0072).",
};

pub const EDGE_CARDINALITY_UNMET: CheckSpec = CheckSpec {
    id: "edge-cardinality-unmet",
    title: "Instance links to no node where its class's edge bound requires one",
    severity: Severity::Warn,
    rationale: "A class that declares `cardinality: one` or `one-or-more` on a relationship and \
         direction has said each instance reaches at least one node by it. An instance that \
         reaches none is incomplete rather than false: a corpus is written over time, and a \
         node not yet linked would fail the gate until its links were written. So it warns \
         and does not gate. The count is the one `edge-cardinality-exceeded` makes (RFC-0072).",
};

/// One bounded group of one class, as the count reads it.
struct Bounded<'a> {
    relationship: &'a str,
    direction: Direction,
    bound: Cardinality,
    /// The classes an instance at the other end may belong to, each once and in the order
    /// first declared, or `None` when an entry names no `target:` and so licenses every
    /// class (RFC-0072 §4).
    targets: Option<Vec<&'a str>>,
}

impl Bounded<'_> {
    /// What a node at the other end is called in a message: `` `region` or `country` node``,
    /// or `node` for a group that counts every class.
    fn noun(&self) -> String {
        match &self.targets {
            None => "node".into(),
            Some(ts) => format!(
                "{} node",
                ts.iter()
                    .map(|t| format!("`{t}`"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            ),
        }
    }
}

/// One instance's count through one group whose bound `wanted` selects.
struct Tally<'a> {
    node: usize,
    group: &'a Bounded<'a>,
    /// The distinct nodes at the other end, in corpus order.
    reached: Vec<usize>,
}

/// Every instance's distinct-node count through each group of its class that declares a
/// bound `wanted` accepts, in node order and then group order.
///
/// Only a group [`Class::edge_groups`] judges `Ok(Some(_))` is counted: one it reports is
/// `edge-cardinality-invalid`'s finding and is not reported again, and one with no bound is
/// unchecked. A group whose `relationship` is empty is not counted either: it names no
/// relationship a link could be read against.
///
/// Of two class files of one name, the one read is the one [`classes_by_name`] reads, the
/// last, whatever it declares, so these checks and `edge-target-class` judge one declaration
/// (#2027).
///
/// The links are indexed once, by authoring node and relationship and by receiving node and
/// relationship, so the count is linear in the links and never pairs instances.
fn tally<'a>(
    nodes: &'a [Node],
    edges: &Edges,
    classes: &'a [Class],
    wanted: fn(Cardinality) -> bool,
    each: &mut dyn FnMut(Tally<'_>),
) {
    let bounded: HashMap<&str, Vec<Bounded<'a>>> = classes_by_name(classes)
        .into_iter()
        .map(|(name, c)| {
            let groups = c
                .edge_groups()
                .into_iter()
                .filter(|g| !g.relationship.is_empty())
                .filter_map(|g| {
                    let bound = g.judgement.ok().flatten().filter(|b| wanted(*b))?;
                    // Two entries may name one target, differing only in `description:`; it
                    // is one class at the other end (#2028).
                    let targets = (!g.entries.iter().any(|e| e.target.is_empty())).then(|| {
                        let mut ts: Vec<&str> = Vec::new();
                        for e in &g.entries {
                            if !ts.contains(&e.target.as_str()) {
                                ts.push(e.target.as_str());
                            }
                        }
                        ts
                    });
                    Some(Bounded {
                        relationship: g.relationship,
                        direction: g.direction,
                        bound,
                        targets,
                    })
                })
                .collect::<Vec<_>>();
            (name, groups)
        })
        .filter(|(_, groups)| !groups.is_empty())
        .collect();
    if bounded.is_empty() {
        return;
    }
    let counted: HashSet<&str> = bounded.values().flatten().map(|b| b.relationship).collect();

    // (node, relationship) → the distinct nodes it links to, and the distinct nodes linking
    // to it. A set, so a second link to one node, or a self-link read from both ends, is one.
    let mut out: HashMap<(usize, &str), BTreeSet<usize>> = HashMap::new();
    let mut into: HashMap<(usize, &str), BTreeSet<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        for (edge, t) in edges.instance_links(i) {
            let rel = edge
                .written_as(n)
                .relationship
                .as_deref()
                .unwrap_or_default();
            if !counted.contains(rel) {
                continue;
            }
            out.entry((i, rel)).or_default().insert(t);
            into.entry((t, rel)).or_default().insert(i);
        }
    }

    let class_names: Vec<String> = nodes.iter().map(class_of).collect();
    let none = BTreeSet::new();
    for (i, name) in class_names.iter().enumerate() {
        let Some(groups) = bounded.get(name.as_str()) else {
            continue;
        };
        for group in groups {
            let index = match group.direction {
                Direction::Out => &out,
                Direction::In => &into,
            };
            let reached = index
                .get(&(i, group.relationship))
                .unwrap_or(&none)
                .iter()
                .copied()
                .filter(|&t| {
                    group
                        .targets
                        .as_ref()
                        .is_none_or(|ts| ts.contains(&class_names[t].as_str()))
                })
                .collect();
            each(Tally {
                node: i,
                group,
                reached,
            });
        }
    }
}

/// A finding located where its cause is written.
///
/// Both checks span the `links:` block, which is right for an `out` group: the links counted
/// are the instance's own. An `in` group counts links other nodes author, and the reported
/// node's own links of that relationship are not among them, so an `in` finding carries no
/// span rather than one on an unrelated outgoing link (#2026).
fn located(direction: Direction, v: Violation) -> Violation {
    match direction {
        Direction::Out => v,
        Direction::In => v.spanning(SpanScope::Nowhere),
    }
}

/// An instance reaching more than one distinct node through a `one` or `zero-or-one` group.
pub fn edge_cardinality_exceeded(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let mut violations = Vec::new();
    tally(
        nodes,
        edges,
        classes,
        |b| matches!(b, Cardinality::One | Cardinality::ZeroOrOne),
        &mut |t| {
            if t.reached.len() <= 1 {
                return;
            }
            let g = t.group;
            let reached = t
                .reached
                .iter()
                .map(|&r| format!("`{}`", nodes[r].rel))
                .collect::<Vec<_>>()
                .join(", ");
            let count = t.reached.len();
            let noun = g.noun();
            let how = match g.direction {
                Direction::Out => format!("this instance links to {count} by it, each a {noun}"),
                Direction::In => format!("{count} link to this instance by it, each a {noun}"),
            };
            violations.push(located(
                g.direction,
                Violation::new(
                    &nodes[t.node].rel,
                    format!(
                        "`{}` ({}) is bounded `{}`, and {how}: {reached}",
                        g.relationship,
                        g.direction.as_str(),
                        g.bound.as_str(),
                    ),
                ),
            ));
        },
    );
    Check::new(&EDGE_CARDINALITY_EXCEEDED, violations).spanning_links()
}

/// An instance reaching no node through a `one` or `one-or-more` group.
pub fn edge_cardinality_unmet(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let mut violations = Vec::new();
    tally(
        nodes,
        edges,
        classes,
        |b| matches!(b, Cardinality::One | Cardinality::OneOrMore),
        &mut |t| {
            if !t.reached.is_empty() {
                return;
            }
            let g = t.group;
            let how = match g.direction {
                Direction::Out => format!("this instance links to no {}", g.noun()),
                Direction::In => format!("no {} links to this instance", g.noun()),
            };
            violations.push(located(
                g.direction,
                Violation::new(
                    &nodes[t.node].rel,
                    format!(
                        "`{}` ({}) is bounded `{}`, and {how} by it",
                        g.relationship,
                        g.direction.as_str(),
                        g.bound.as_str(),
                    ),
                ),
            ));
        },
    );
    Check::new(&EDGE_CARDINALITY_UNMET, violations).spanning_links()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::lint::testkit::*;

    /// An instance of the class its directory names, linking `(relationship, target)` for each
    /// pair, `target` relative to the instance's file.
    fn inst(rel: &str, links: &[(&str, &str)]) -> Node {
        let class = rel.split('/').nth(2).unwrap();
        let body = links
            .iter()
            .map(|(r, t)| format!("  - target: {t}\n    relationship: {r}\n"))
            .collect::<String>();
        node(rel, &format!("class: {class}\nlinks:\n{body}"))
    }

    /// The nodes every case links into: two regions, a country and a source.
    fn others() -> Vec<Node> {
        vec![
            inst(".yidam/corpus/region/north.yml", &[]),
            inst(".yidam/corpus/region/south.yml", &[]),
            inst(".yidam/corpus/country/fr.yml", &[]),
            inst(".yidam/corpus/source/s1.yml", &[]),
        ]
    }

    /// `report` declaring `edges`, `region` declaring `region_edges`, and the classes the
    /// others belong to declaring nothing.
    fn classes(edges: &str, region_edges: &str) -> Vec<Class> {
        vec![
            class_from("report", &format!("edges:\n{edges}")),
            class_from("region", &format!("edges:\n{region_edges}")),
            class_from("country", "edges: []\n"),
            class_from("source", "edges: []\n"),
        ]
    }

    /// One edge entry; an empty argument leaves its key out.
    fn edge(rel: &str, target: &str, direction: &str, cardinality: &str) -> String {
        let keys = [
            ("target", target),
            ("direction", direction),
            ("cardinality", cardinality),
        ];
        let rest: String = keys
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("    {k}: {v}\n"))
            .collect();
        format!("  - relationship: {rel}\n{rest}")
    }

    /// What each check finds, as `(node, detail)`.
    type Found = Vec<(String, String)>;

    fn run(nodes: Vec<Node>, classes: &[Class]) -> (Found, Found) {
        let mut nodes = nodes;
        nodes.extend(others());
        let edges = edges_of(&nodes);
        let found = |c: Check| {
            c.violations
                .into_iter()
                .map(|v| (v.node, v.detail))
                .collect::<Vec<_>>()
        };
        (
            found(edge_cardinality_exceeded(&nodes, &edges, classes)),
            found(edge_cardinality_unmet(&nodes, &edges, classes)),
        )
    }

    /// A report linking `reported-in` to each target, under one `reported-in` entry to
    /// `region` bounded `bound`.
    fn reported_in(bound: &str, targets: &[&str]) -> (Found, Found) {
        let links: Vec<_> = targets.iter().map(|t| ("reported-in", *t)).collect();
        run(
            vec![inst(".yidam/corpus/report/a.yml", &links)],
            &classes(&edge("reported-in", "region", "out", bound), "  []\n"),
        )
    }

    const NORTH: &str = "../region/north.yml";
    const SOUTH: &str = "../region/south.yml";
    const FR: &str = "../country/fr.yml";

    #[test]
    fn the_two_checks_are_an_error_and_a_warning() {
        assert_eq!(EDGE_CARDINALITY_EXCEEDED.severity, Severity::Error);
        assert_eq!(EDGE_CARDINALITY_UNMET.severity, Severity::Warn);
    }

    #[test]
    fn one_is_exceeded_by_two_unmet_by_none_and_satisfied_by_one() {
        let (exceeded, unmet) = reported_in("one", &[NORTH, SOUTH]);
        assert_eq!(
            exceeded,
            vec![(
                ".yidam/corpus/report/a.yml".to_string(),
                "`reported-in` (out) is bounded `one`, and this instance links to 2 by it, each \
                 a `region` node: `.yidam/corpus/region/north.yml`, \
                 `.yidam/corpus/region/south.yml`"
                    .to_string()
            )]
        );
        assert!(unmet.is_empty());

        let (exceeded, unmet) = reported_in("one", &[]);
        assert!(exceeded.is_empty());
        assert_eq!(
            unmet,
            vec![(
                ".yidam/corpus/report/a.yml".to_string(),
                "`reported-in` (out) is bounded `one`, and this instance links to no `region` \
                 node by it"
                    .to_string()
            )]
        );

        assert_eq!(reported_in("one", &[NORTH]), (vec![], vec![]));
    }

    #[test]
    fn zero_or_one_is_exceeded_by_two_and_never_unmet() {
        assert_eq!(reported_in("zero-or-one", &[NORTH, SOUTH]).0.len(), 1);
        assert_eq!(reported_in("zero-or-one", &[NORTH]), (vec![], vec![]));
        assert_eq!(reported_in("zero-or-one", &[]), (vec![], vec![]));
    }

    #[test]
    fn one_or_more_is_unmet_by_none_and_never_exceeded() {
        assert_eq!(reported_in("one-or-more", &[]).1.len(), 1);
        assert_eq!(reported_in("one-or-more", &[NORTH]), (vec![], vec![]));
        assert_eq!(
            reported_in("one-or-more", &[NORTH, SOUTH]),
            (vec![], vec![])
        );
    }

    #[test]
    fn many_is_never_checked() {
        assert_eq!(reported_in("many", &[]), (vec![], vec![]));
        assert_eq!(reported_in("many", &[NORTH, SOUTH]), (vec![], vec![]));
    }

    /// Two links to one node are one node reached, not two.
    #[test]
    fn two_links_to_one_node_count_once() {
        assert_eq!(reported_in("one", &[NORTH, NORTH]), (vec![], vec![]));
        assert_eq!(
            reported_in("one", &[NORTH, NORTH, SOUTH]).0[0].1,
            "`reported-in` (out) is bounded `one`, and this instance links to 2 by it, each a \
             `region` node: `.yidam/corpus/region/north.yml`, `.yidam/corpus/region/south.yml`"
        );
    }

    /// A self-link reaches one node, the instance itself, read from either end.
    #[test]
    fn a_self_link_counts_as_one_node_from_both_ends() {
        let classes = classes(
            &format!(
                "{}{}",
                edge("follows", "report", "out", "one"),
                edge("follows", "report", "in", "one"),
            ),
            "  []\n",
        );
        let alone = inst(".yidam/corpus/report/a.yml", &[("follows", "a.yml")]);
        assert_eq!(run(vec![alone], &classes), (vec![], vec![]));
        let twice = inst(
            ".yidam/corpus/report/a.yml",
            &[("follows", "a.yml"), ("follows", "./a.yml")],
        );
        assert_eq!(run(vec![twice], &classes), (vec![], vec![]));
        // …and it is a node like any other: beside `b`, `a` reaches two, and `b` is reached
        // by two.
        let (exceeded, _) = run(
            vec![
                inst(
                    ".yidam/corpus/report/a.yml",
                    &[("follows", "a.yml"), ("follows", "b.yml")],
                ),
                inst(".yidam/corpus/report/b.yml", &[("follows", "b.yml")]),
            ],
            &classes,
        );
        assert_eq!(exceeded.len(), 2, "{exceeded:?}");
        assert_eq!(exceeded[0].0, ".yidam/corpus/report/a.yml");
        assert!(exceeded[0].1.starts_with("`follows` (out)"), "{exceeded:?}");
        assert_eq!(exceeded[1].0, ".yidam/corpus/report/b.yml");
        assert!(exceeded[1].1.starts_with("`follows` (in)"), "{exceeded:?}");
    }

    /// A link to an instance of a class the group does not target is `edge-target-class`'s
    /// finding, and is not counted again here, toward an excess or toward a floor.
    #[test]
    fn only_instances_of_a_target_class_are_counted() {
        assert_eq!(reported_in("one", &[NORTH, FR]), (vec![], vec![]));
        assert_eq!(
            reported_in("one", &[FR]).1.len(),
            1,
            "a country meets no floor"
        );
    }

    /// The bound is on the group: `one` over `region` and `country` is one node, of either.
    #[test]
    fn a_group_of_several_targets_is_bounded_together() {
        let classes = classes(
            &format!(
                "{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "country", "out", "one"),
            ),
            "  []\n",
        );
        let report = |links: &[(&str, &str)]| inst(".yidam/corpus/report/a.yml", links);
        let (exceeded, _) = run(
            vec![report(&[("reported-in", NORTH), ("reported-in", FR)])],
            &classes,
        );
        assert_eq!(exceeded.len(), 1);
        assert!(
            exceeded[0].1.contains("each a `region` or `country` node"),
            "{exceeded:?}"
        );
        assert_eq!(
            run(vec![report(&[("reported-in", FR)])], &classes),
            (vec![], vec![])
        );
    }

    /// An entry with no `target:` licenses every class, so its group counts every instance.
    #[test]
    fn an_entry_with_no_target_counts_links_to_every_instance() {
        let classes = classes(&edge("reported-in", "", "out", "zero-or-one"), "  []\n");
        let (exceeded, _) = run(
            vec![inst(
                ".yidam/corpus/report/a.yml",
                &[("reported-in", NORTH), ("reported-in", FR)],
            )],
            &classes,
        );
        assert_eq!(exceeded.len(), 1);
        assert!(
            exceeded[0].1.contains("links to 2 by it, each a node:"),
            "{exceeded:?}"
        );
    }

    /// Only links between instances: the class file is a citation, and a link to nothing is
    /// `dangling-edge`'s.
    #[test]
    fn a_link_to_no_instance_is_not_counted() {
        let (_, unmet) = reported_in("one", &["../region.ont.yml", "../region/gone.yml"]);
        assert_eq!(unmet.len(), 1);
    }

    /// An `in` group counts the links arriving at the declaring class's instances, from
    /// instances of its target.
    #[test]
    fn an_in_group_counts_the_links_arriving() {
        let classes = classes("  []\n", &edge("reported-in", "report", "in", "one"));
        let reports = vec![
            inst(".yidam/corpus/report/a.yml", &[("reported-in", NORTH)]),
            inst(".yidam/corpus/report/b.yml", &[("reported-in", NORTH)]),
        ];
        let (exceeded, unmet) = run(reports, &classes);
        assert_eq!(
            exceeded,
            vec![(
                ".yidam/corpus/region/north.yml".to_string(),
                "`reported-in` (in) is bounded `one`, and 2 link to this instance by it, each a \
                 `report` node: `.yidam/corpus/report/a.yml`, `.yidam/corpus/report/b.yml`"
                    .to_string()
            )]
        );
        assert_eq!(
            unmet,
            vec![(
                ".yidam/corpus/region/south.yml".to_string(),
                "`reported-in` (in) is bounded `one`, and no `report` node links to this \
                 instance by it"
                    .to_string()
            )]
        );
    }

    /// The other half of direction: an `out` group does not count what arrives. No region
    /// authors a `reported-in`, so two reports pointing at `north` do not meet its floor.
    #[test]
    fn an_out_group_does_not_count_the_links_arriving() {
        let classes = classes(
            "  []\n",
            &edge("reported-in", "report", "out", "one-or-more"),
        );
        let reports = vec![
            inst(".yidam/corpus/report/a.yml", &[("reported-in", NORTH)]),
            inst(".yidam/corpus/report/b.yml", &[("reported-in", NORTH)]),
        ];
        let (_, unmet) = run(reports, &classes);
        let nodes: Vec<_> = unmet.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            nodes,
            [
                ".yidam/corpus/region/north.yml",
                ".yidam/corpus/region/south.yml"
            ]
        );
    }

    /// A declaration with no `direction` counts as `out` (RFC-0072 §1).
    #[test]
    fn an_entry_with_no_direction_counts_as_out() {
        let (exceeded, _) = run(
            vec![inst(
                ".yidam/corpus/report/a.yml",
                &[("reported-in", NORTH), ("reported-in", SOUTH)],
            )],
            &classes(&edge("reported-in", "region", "", "one"), "  []\n"),
        );
        assert_eq!(exceeded.len(), 1);
        assert!(exceeded[0].1.starts_with("`reported-in` (out)"));
    }

    /// A group `edge-cardinality-invalid` reports is not counted, so one mistake is reported
    /// once; a group declaring no bound is unchecked.
    #[test]
    fn a_group_with_no_valid_bound_is_silent() {
        let two = || {
            vec![inst(
                ".yidam/corpus/report/a.yml",
                &[("reported-in", NORTH), ("reported-in", SOUTH)],
            )]
        };
        let none = || vec![inst(".yidam/corpus/report/a.yml", &[])];
        for edges in [
            // disagreeing
            format!(
                "{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "region", "out", "many"),
            ),
            // partly declared
            format!(
                "{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "country", "out", ""),
            ),
            // outside the four, beside a valid entry
            format!(
                "{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "country", "out", "single"),
            ),
            // unbounded
            edge("reported-in", "region", "out", ""),
        ] {
            let classes = classes(&edges, "  []\n");
            assert_eq!(run(two(), &classes), (vec![], vec![]), "{edges}");
            assert_eq!(run(none(), &classes), (vec![], vec![]), "{edges}");
        }
    }

    /// A target two entries of one group both name is one class at the other end, and the
    /// message names it once (#2028). The entries may differ only in `description:`.
    #[test]
    fn a_target_declared_twice_is_named_once() {
        let twice = classes(
            &format!(
                "{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "region", "out", "one"),
            ),
            "  []\n",
        );
        let report = |links: &[(&str, &str)]| inst(".yidam/corpus/report/a.yml", links);
        let (exceeded, _) = run(
            vec![report(&[("reported-in", NORTH), ("reported-in", SOUTH)])],
            &twice,
        );
        assert_eq!(
            exceeded[0].1,
            "`reported-in` (out) is bounded `one`, and this instance links to 2 by it, each a \
             `region` node: `.yidam/corpus/region/north.yml`, `.yidam/corpus/region/south.yml`"
        );
        let (_, unmet) = run(vec![report(&[])], &twice);
        assert_eq!(
            unmet[0].1,
            "`reported-in` (out) is bounded `one`, and this instance links to no `region` node \
             by it"
        );
        // The first declaration's order is kept when a later entry repeats an earlier one.
        let repeated = classes(
            &format!(
                "{}{}{}",
                edge("reported-in", "region", "out", "one"),
                edge("reported-in", "country", "out", "one"),
                edge("reported-in", "region", "out", "one"),
            ),
            "  []\n",
        );
        let (_, unmet) = run(vec![report(&[])], &repeated);
        assert!(
            unmet[0].1.contains("no `region` or `country` node by it"),
            "{unmet:?}"
        );
    }

    /// Two class files of one name are read as `classes_by_name` reads them, the last of the
    /// name, so the count and `edge-target-class` judge one declaration (#2027). Whether the
    /// last one declares a bound does not decide which one is read.
    #[test]
    fn a_duplicated_class_name_reads_the_last_class_of_that_name() {
        let two = || {
            vec![inst(
                ".yidam/corpus/report/a.yml",
                &[("reported-in", NORTH), ("reported-in", SOUTH)],
            )]
        };
        let unbounded = || Class::parse(".yidam/corpus/old/report.ont.yml", "edges: []\n");
        // The bounded `report` first, an unbounded one after: the later one is read.
        let mut later_unbounded = classes(&edge("reported-in", "region", "out", "one"), "  []\n");
        later_unbounded.push(unbounded());
        assert_eq!(
            classes_by_name(&later_unbounded)["report"].rel,
            ".yidam/corpus/old/report.ont.yml"
        );
        assert_eq!(run(two(), &later_unbounded), (vec![], vec![]));
        // The other order: the bounded one is last, and it is the one counted.
        let mut later_bounded = classes(&edge("reported-in", "region", "out", "one"), "  []\n");
        later_bounded.insert(0, unbounded());
        assert_eq!(run(two(), &later_bounded).0.len(), 1);
    }

    /// An `in` finding is reported on the receiving node, and the links it counts are written
    /// in other files. No line of the receiving file is its cause, so it carries no span, even
    /// where that file writes an outgoing link of the same relationship (#2026). An `out`
    /// finding is still located in the instance's own `links:` block.
    #[test]
    fn an_in_finding_carries_no_span() {
        let into = classes(&edge("follows", "report", "in", "zero-or-one"), "  []\n");
        let nodes = vec![
            inst(
                ".yidam/corpus/report/first.yml",
                &[("follows", "second.yml")],
            ),
            inst(
                ".yidam/corpus/report/second.yml",
                &[("follows", "third.yml")],
            ),
            inst(
                ".yidam/corpus/report/third.yml",
                &[("follows", "second.yml")],
            ),
        ];
        assert_eq!(
            spans(nodes, &into),
            vec![(".yidam/corpus/report/second.yml".to_string(), None)]
        );

        // The same for `edge-cardinality-unmet`: `east` is reached by no report, and the
        // `reported-in` link it writes itself is not what is missing.
        let floor = classes("  []\n", &edge("reported-in", "report", "in", "one"));
        let nodes = vec![
            inst(".yidam/corpus/report/a.yml", &[("reported-in", NORTH)]),
            inst(".yidam/corpus/report/b.yml", &[("reported-in", SOUTH)]),
            inst(
                ".yidam/corpus/region/east.yml",
                &[("reported-in", "../report/a.yml")],
            ),
        ];
        assert_eq!(
            spans(nodes, &floor),
            vec![(".yidam/corpus/region/east.yml".to_string(), None)]
        );

        let out = classes(&edge("reported-in", "region", "out", "one"), "  []\n");
        let nodes = vec![inst(
            ".yidam/corpus/report/a.yml",
            &[("reported-in", NORTH), ("reported-in", SOUTH)],
        )];
        assert_eq!(
            spans(nodes, &out),
            vec![(".yidam/corpus/report/a.yml".to_string(), Some(4))]
        );
    }

    /// Each finding of both checks and the line the JSON report locates it at, with every
    /// node written to disk so the report's span search reads what the check read.
    fn spans(nodes: Vec<Node>, classes: &[Class]) -> Vec<(String, Option<usize>)> {
        let mut nodes = nodes;
        nodes.extend(others());
        let tmp = tempfile::tempdir().unwrap();
        for n in &nodes {
            let path = tmp.path().join(&n.rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &n.text).unwrap();
        }
        let edges = edges_of(&nodes);
        let checks = [
            edge_cardinality_exceeded(&nodes, &edges, classes),
            edge_cardinality_unmet(&nodes, &edges, classes),
        ];
        let report = crate::cmd::lint::json::build(
            tmp.path(),
            &checks,
            &crate::cmd::lint::baseline::Baseline::default(),
            &crate::cmd::lint::baseline::Diff::default(),
        );
        report
            .checks
            .into_iter()
            .flat_map(|c| c.violations)
            .map(|v| (v.node, v.span.map(|s| s.line)))
            .collect()
    }

    /// Each relationship is counted on its own: a link by another relationship to a target
    /// of the group neither exceeds nor meets its bound.
    #[test]
    fn a_link_by_another_relationship_is_not_counted() {
        let classes = classes(&edge("reported-in", "region", "out", "one"), "  []\n");
        let (exceeded, unmet) = run(
            vec![inst(
                ".yidam/corpus/report/a.yml",
                &[("reported-in", NORTH), ("mentions", SOUTH)],
            )],
            &classes,
        );
        assert!(exceeded.is_empty() && unmet.is_empty());
        let (_, unmet) = run(
            vec![inst(".yidam/corpus/report/a.yml", &[("mentions", SOUTH)])],
            &classes,
        );
        assert_eq!(unmet.len(), 1);
    }
}
