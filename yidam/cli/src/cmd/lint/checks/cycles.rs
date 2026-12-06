use super::*;
use crate::corpus::Direction;

// ── a loop over a relationship its class declares loop-free (RFC-0089 §3) ──────

pub const EDGE_CYCLE: CheckSpec = CheckSpec {
    id: "edge-cycle",
    title: "Nodes reach one another through a relationship declared acyclic",
    severity: Severity::Error,
    rationale: "A class that declares `acyclic: true` on a relationship has said that following \
         it never comes back: a prerequisite nobody can start, an amendment with no current \
         wording or a part that contains itself is what a loop means there. The links walked \
         are those written by an instance whose class declares the relationship `out` acyclic, \
         or reaching one whose class declares it `in` acyclic. Each set of nodes that reach \
         one another is reported once, on the node whose path sorts first, naming every node \
         and one loop; a node linking to itself is a set of one (RFC-0089).",
};

/// The relationships each class declares loop-free, in one direction.
type Declared<'a> = HashMap<&'a str, HashSet<&'a str>>;

/// Which relationships each class declares acyclic, `out` and `in` apart.
///
/// A group is acyclic when any of its entries says `acyclic: true`: the bound is on a path,
/// and a path may cross the group's targets (RFC-0089 §1). Of two class files of one name,
/// the one read is the one [`classes_by_name`] reads, as `bounds.rs` reads it.
fn declared(classes: &[Class]) -> (Declared<'_>, Declared<'_>) {
    let mut out: Declared<'_> = HashMap::new();
    let mut into: Declared<'_> = HashMap::new();
    for (name, c) in classes_by_name(classes) {
        for g in c.edge_groups() {
            if g.relationship.is_empty() || !g.entries.iter().any(|e| e.declares_acyclic()) {
                continue;
            }
            let side = match g.direction {
                Direction::Out => &mut out,
                Direction::In => &mut into,
            };
            side.entry(name).or_default().insert(g.relationship);
        }
    }
    (out, into)
}

/// The strongly connected components of one relationship's links, each as its members.
///
/// Tarjan's algorithm, iterative so a long chain cannot exhaust the stack. `succ` holds
/// each node's distinct successors; a node absent from it has none.
fn components(n: usize, succ: &BTreeMap<usize, Vec<usize>>) -> Vec<Vec<usize>> {
    const NONE: &[usize] = &[];
    let next = |v: usize| succ.get(&v).map_or(NONE, Vec::as_slice);
    let mut index: Vec<Option<usize>> = vec![None; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut counter = 0usize;
    let mut found = Vec::new();

    for &start in succ.keys() {
        if index[start].is_some() {
            continue;
        }
        // (node, how many of its successors have been looked at)
        let mut call: Vec<(usize, usize)> = Vec::new();
        index[start] = Some(counter);
        low[start] = counter;
        counter += 1;
        stack.push(start);
        on_stack[start] = true;
        call.push((start, 0));
        while let Some(&(v, pos)) = call.last() {
            if let Some(&w) = next(v).get(pos) {
                if let Some(top) = call.last_mut() {
                    top.1 += 1;
                }
                match index[w] {
                    None => {
                        index[w] = Some(counter);
                        low[w] = counter;
                        counter += 1;
                        stack.push(w);
                        on_stack[w] = true;
                        call.push((w, 0));
                    }
                    Some(iw) if on_stack[w] => low[v] = low[v].min(iw),
                    Some(_) => {}
                }
                continue;
            }
            call.pop();
            if let Some(&(u, _)) = call.last() {
                low[u] = low[u].min(low[v]);
            }
            if Some(low[v]) == index[v] {
                let mut members = Vec::new();
                while let Some(w) = stack.pop() {
                    on_stack[w] = false;
                    members.push(w);
                    if w == v {
                        break;
                    }
                }
                found.push(members);
            }
        }
    }
    found
}

/// One shortest loop from `anchor` back to it, through `members` only: breadth first, each
/// node's successors taken in path order so the loop named does not depend on corpus order.
fn shortest_loop(
    anchor: usize,
    members: &HashSet<usize>,
    succ: &BTreeMap<usize, Vec<usize>>,
    nodes: &[Node],
) -> Vec<usize> {
    let ordered = |v: usize| {
        let mut ws: Vec<usize> = succ
            .get(&v)
            .into_iter()
            .flatten()
            .copied()
            .filter(|w| members.contains(w))
            .collect();
        ws.sort_by(|a, b| nodes[*a].rel.cmp(&nodes[*b].rel));
        ws
    };
    let mut parent: HashMap<usize, usize> = HashMap::new();
    let mut queue = std::collections::VecDeque::from([anchor]);
    while let Some(v) = queue.pop_front() {
        for w in ordered(v) {
            if w == anchor {
                let mut path = vec![v];
                let mut at = v;
                while at != anchor {
                    at = parent[&at];
                    path.push(at);
                }
                path.reverse();
                path.push(anchor);
                return path;
            }
            if let std::collections::hash_map::Entry::Vacant(e) = parent.entry(w) {
                e.insert(v);
                queue.push_back(w);
            }
        }
    }
    // A component of two or more nodes, or one with a self-link, always closes a loop through
    // each of its members; this is reached by neither.
    vec![anchor]
}

/// Every set of nodes that reach one another through a relationship declared acyclic.
pub fn edge_cycle(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let (out, into) = declared(classes);
    if out.is_empty() && into.is_empty() {
        return Check::new(&EDGE_CYCLE, vec![]).spanning_links();
    }
    let class_names: Vec<String> = nodes.iter().map(class_of).collect();
    let covers = |side: &Declared<'_>, class: &str, rel: &str| {
        side.get(class).is_some_and(|rels| rels.contains(rel))
    };

    // relationship → node → its distinct successors by it, over the covered links only.
    let mut graphs: BTreeMap<&str, BTreeMap<usize, Vec<usize>>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        for (edge, t) in edges.instance_links(i) {
            let rel = edge
                .written_as(n)
                .relationship
                .as_deref()
                .unwrap_or_default();
            if rel.is_empty()
                || !(covers(&out, &class_names[i], rel) || covers(&into, &class_names[t], rel))
            {
                continue;
            }
            // The key is the declared spelling's, so it outlives this borrow of the node.
            let Some(rel) = out
                .values()
                .chain(into.values())
                .find_map(|rels| rels.get(rel).copied())
            else {
                continue;
            };
            let succ = graphs.entry(rel).or_default().entry(i).or_default();
            if !succ.contains(&t) {
                succ.push(t);
            }
        }
    }

    let mut violations = Vec::new();
    for (rel, succ) in &graphs {
        for members in components(nodes.len(), succ) {
            let looped = members.len() > 1
                || succ
                    .get(&members[0])
                    .is_some_and(|ws| ws.contains(&members[0]));
            if !looped {
                continue;
            }
            let mut sorted = members.clone();
            sorted.sort_by(|a, b| nodes[*a].rel.cmp(&nodes[*b].rel));
            let anchor = sorted[0];
            let name = |v: &usize| format!("`{}`", nodes[*v].rel);
            let detail = if sorted.len() == 1 {
                format!(
                    "`{rel}` is declared acyclic, and {} links to itself by it",
                    name(&anchor)
                )
            } else {
                let set: HashSet<usize> = members.iter().copied().collect();
                let path = shortest_loop(anchor, &set, succ, nodes);
                format!(
                    "`{rel}` is declared acyclic, and {} nodes reach one another by it: {}. \
                     One loop: {}",
                    sorted.len(),
                    sorted.iter().map(name).collect::<Vec<_>>().join(", "),
                    path.iter().map(name).collect::<Vec<_>>().join(" → "),
                )
            };
            violations.push((nodes[anchor].rel.clone(), detail));
        }
    }
    // One finding per component, in node path order and then by message, so the report
    // reads the same however the corpus was walked.
    violations.sort();
    let violations = violations
        .into_iter()
        .map(|(node, detail)| Violation::new(&node, detail))
        .collect();
    Check::new(&EDGE_CYCLE, violations).spanning_links()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::lint::testkit::*;

    /// A node of the class its directory names, linking `(relationship, target)` for each
    /// pair, `target` relative to the node's file.
    fn inst(rel: &str, links: &[(&str, &str)]) -> Node {
        let class = rel.split('/').nth(2).unwrap();
        let body = links
            .iter()
            .map(|(r, t)| format!("  - target: {t}\n    relationship: {r}\n"))
            .collect::<String>();
        node(rel, &format!("class: {class}\nlinks:\n{body}"))
    }

    fn unit(name: &str, requires: &[&str]) -> Node {
        let targets: Vec<String> = requires.iter().map(|t| format!("{t}.yml")).collect();
        let links: Vec<_> = targets.iter().map(|t| ("requires", t.as_str())).collect();
        inst(&format!(".yidam/corpus/unit/{name}.yml"), &links)
    }

    /// `unit` declaring `requires` to itself, with `extra` appended to the entry.
    fn units(extra: &str) -> Vec<Class> {
        vec![class_from(
            "unit",
            &format!("edges:\n  - relationship: requires\n    target: unit\n{extra}"),
        )]
    }

    const ACYCLIC: &str = "    direction: out\n    acyclic: true\n";

    fn found(nodes: &[Node], classes: &[Class]) -> Vec<(String, String)> {
        edge_cycle(nodes, &edges_of(nodes), classes)
            .violations
            .into_iter()
            .map(|v| (v.node, v.detail))
            .collect()
    }

    fn path(name: &str) -> String {
        format!(".yidam/corpus/unit/{name}.yml")
    }

    #[test]
    fn the_check_is_an_error() {
        assert_eq!(EDGE_CYCLE.severity, Severity::Error);
    }

    #[test]
    fn a_loop_of_three_is_one_finding_naming_all_three() {
        let nodes = [unit("a", &["b"]), unit("b", &["c"]), unit("c", &["a"])];
        let found = found(&nodes, &units(ACYCLIC));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, path("a"));
        assert_eq!(
            found[0].1,
            format!(
                "`requires` is declared acyclic, and 3 nodes reach one another by it: `{a}`, \
                 `{b}`, `{c}`. One loop: `{a}` → `{b}` → `{c}` → `{a}`",
                a = path("a"),
                b = path("b"),
                c = path("c"),
            )
        );
    }

    #[test]
    fn the_same_loop_over_an_undeclared_edge_is_not_checked() {
        let nodes = [unit("a", &["b"]), unit("b", &["c"]), unit("c", &["a"])];
        for extra in [
            "",
            "    acyclic: false\n",
            "    acyclic: \"true\"\n",
            "    acyclic: yes please\n",
        ] {
            assert!(found(&nodes, &units(extra)).is_empty(), "{extra}");
        }
    }

    #[test]
    fn a_self_link_is_a_cycle_of_one() {
        let nodes = [unit("a", &["a"]), unit("b", &["a"])];
        assert_eq!(
            found(&nodes, &units(ACYCLIC)),
            [(
                path("a"),
                format!(
                    "`requires` is declared acyclic, and `{}` links to itself by it",
                    path("a")
                )
            )]
        );
    }

    #[test]
    fn a_chain_is_not_a_loop() {
        let nodes = [unit("a", &["b", "c"]), unit("b", &["c"]), unit("c", &[])];
        assert!(found(&nodes, &units(ACYCLIC)).is_empty());
    }

    #[test]
    fn two_separate_loops_are_two_findings() {
        let nodes = [
            unit("a", &["b"]),
            unit("b", &["a"]),
            unit("c", &["d"]),
            unit("d", &["c"]),
        ];
        let anchors: Vec<_> = found(&nodes, &units(ACYCLIC))
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(anchors, [path("a"), path("c")]);
    }

    /// Two loops through one node are one tangle, untangled once.
    #[test]
    fn a_figure_eight_is_one_finding() {
        let nodes = [unit("a", &["b", "c"]), unit("b", &["a"]), unit("c", &["a"])];
        let found = found(&nodes, &units(ACYCLIC));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].1.contains("3 nodes"), "{}", found[0].1);
        assert!(
            found[0].1.ends_with(&format!(
                "`{a}` → `{b}` → `{a}`",
                a = path("a"),
                b = path("b")
            )),
            "the shortest loop, first by path: {}",
            found[0].1
        );
    }

    #[test]
    fn the_anchor_and_the_message_do_not_depend_on_corpus_order() {
        let mut nodes = vec![unit("c", &["a"]), unit("b", &["c"]), unit("a", &["b"])];
        let first = found(&nodes, &units(ACYCLIC));
        nodes.reverse();
        assert_eq!(found(&nodes, &units(ACYCLIC)), first);
        nodes.swap(0, 1);
        assert_eq!(found(&nodes, &units(ACYCLIC)), first);
        assert_eq!(first[0].0, path("a"));
    }

    #[test]
    fn one_entry_of_a_group_declares_the_whole_relationship() {
        let classes = vec![class_from(
            "unit",
            "edges:\n  - relationship: requires\n    target: unit\n    acyclic: true\n  \
             - relationship: requires\n    target: course\n",
        )];
        let nodes = [unit("a", &["b"]), unit("b", &["a"])];
        assert_eq!(found(&nodes, &classes).len(), 1);
    }

    /// An `in` declaration covers the links other nodes write into its instances.
    #[test]
    fn an_in_declaration_covers_the_links_that_reach_its_instances() {
        let classes = vec![class_from(
            "part",
            "edges:\n  - relationship: part-of\n    target: part\n    direction: in\n    \
                 acyclic: true\n",
        )];
        let nodes = [
            inst(".yidam/corpus/part/wheel.yml", &[("part-of", "axle.yml")]),
            inst(".yidam/corpus/part/axle.yml", &[("part-of", "wheel.yml")]),
        ];
        let found = found(&nodes, &classes);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, ".yidam/corpus/part/axle.yml");
    }

    /// A loop across classes is walked when each of its links is covered.
    #[test]
    fn a_loop_across_two_classes_is_walked_where_each_link_is_covered() {
        let declares = |target: &str| {
            format!(
                "edges:\n  - relationship: depends-on\n    target: {target}\n    acyclic: true\n"
            )
        };
        let nodes = [
            inst(
                ".yidam/corpus/service/api.yml",
                &[("depends-on", "../store/db.yml")],
            ),
            inst(
                ".yidam/corpus/store/db.yml",
                &[("depends-on", "../service/api.yml")],
            ),
        ];
        let both = vec![
            class_from("service", &declares("store")),
            class_from("store", &declares("service")),
        ];
        assert_eq!(found(&nodes, &both).len(), 1);
        // One side's links alone close no loop.
        let one = vec![
            class_from("service", &declares("store")),
            class_from(
                "store",
                "edges:\n  - relationship: depends-on\n    target: service\n",
            ),
        ];
        assert!(found(&nodes, &one).is_empty());
    }

    /// Only the declared relationship is walked: a loop through another one is not this
    /// check's.
    #[test]
    fn a_loop_through_another_relationship_is_not_walked() {
        let nodes = [
            inst(".yidam/corpus/unit/a.yml", &[("requires", "b.yml")]),
            inst(".yidam/corpus/unit/b.yml", &[("see-also", "a.yml")]),
        ];
        let classes = vec![class_from(
            "unit",
            "edges:\n  - relationship: requires\n    target: unit\n    acyclic: true\n  \
             - relationship: see-also\n    target: unit\n",
        )];
        assert!(found(&nodes, &classes).is_empty());
    }
}
