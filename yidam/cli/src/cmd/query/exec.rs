//! Executing a checked query over the resolved graph.
//!
//! # One resolver, one answer
//!
//! `cmd/graph.rs` states the rule this inherits: *"A consumer resolving edges itself would be
//! re-deriving it — and would disagree with the gate about which edges are broken, silently,
//! in the direction of 'looks fine here'."* So the edge set here is
//! [`crate::corpus::Edges::instance_links`] — the gate's own — and not a second walk. It
//! arrives resolved: since #925 the caller holds a [`crate::corpus::Edges`] and this function
//! is handed it, where it used to rebuild a path map of the whole corpus per query.
//!
//! That is deliberately **narrower** than what `neighbors` reports. `graph.rs` keeps a link
//! whose target resolves inside the corpus but names no file, because an editor wants to see
//! a broken edge. A query cannot walk an edge to a file that is not there, and
//! `instance_links` drops exactly those, along with the `instance-of` link to the class file
//! and citations into the catalog. RFC-0018 picks the narrower reader on purpose rather than
//! by accident.
//!
//! # `nodes_read` is not process I/O
//!
//! The executor loads the whole corpus to resolve edges and always will. An agent consuming
//! the result does not. `nodes_read` counts the nodes whose content was *evaluated by a
//! predicate, tested for a hop's class, or returned in the projection* — the agent's cost,
//! which is the only one the benchmark's arms can be compared on.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::check::Checked;
use super::lang::{Dir, Op, Pred, Query, Step};
use crate::cmd::lint::checks::class_of;
use crate::corpus::{written_links, Edges, Node};

/// What an arm of the query cost, in the units #264 compares on.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Cost {
    /// Path length asked for. **Not `hops`**: `graph.rs:277-282` reserves that name for hops
    /// actually taken, having already had this collision once in one report.
    pub steps: usize,
    pub edges_walked: usize,
    pub nodes_read: usize,
    pub chars: usize,
    pub tokens: usize,
    pub corpus_nodes: usize,
}

/// One node, projected.
pub type Row = BTreeMap<String, serde_json::Value>;

pub struct Outcome {
    pub matched: Vec<String>,
    pub cost: Cost,
    /// How many nodes satisfied each step, in order. `reached[0]` is the entry set and the
    /// last entry is `matched.len()`.
    ///
    /// Kept for the sake of the **first zero**. An empty answer has a place where it became
    /// empty, and that place is the only thing a diagnosis of the absence can be derived
    /// from (#283) — without it, "no results" is one fact about a whole path and there is
    /// nothing to say about it that is not a guess.
    pub reached: Vec<usize>,
    /// Edges followed *into* each step, in order.
    ///
    /// Indexed to line up with [`Self::reached`] rather than with `hops`, which is one
    /// shorter: `followed[0]` is always 0, because the entry step is not reached by an edge.
    /// It separates the two ways a hop comes back empty — no edge of that relationship left
    /// the set at all, or edges were followed and nothing they landed on satisfied the step.
    pub followed: Vec<usize>,
    /// The links into each step that its hop's own filter turned away, in order (RFC-0097).
    ///
    /// Indexed as [`Self::followed`] is, and not counted there: a link whose qualifier did not
    /// match was read and not walked. It is what tells *no such link leaves here* from *the
    /// links are there and none is `pending`*.
    pub turned_away: Vec<usize>,
}

/// Whether one link satisfies a hop's filter, every predicate of it (RFC-0097).
///
/// The rule for absence is [`pred_holds_over`]'s, and a value is read as [`scalars`] reads a
/// property. Equality is not: a qualifier's values are a closed list, so `=` is exact. A
/// property's `=` also matches a prefix that ends at a `-`, which on `status` would let
/// `approved` match `approved-with-conditions`, a different value of the same list.
fn link_holds(link: Option<&yidam_core::yaml::Value>, filter: &[Pred]) -> bool {
    filter.iter().all(|pred| {
        let values = link
            .and_then(|l| l.get(pred.prop.as_str()))
            .map(scalars)
            .unwrap_or_default();
        if values.is_empty() {
            return pred.op == Op::Absent || pred.or_absent;
        }
        match pred.op {
            Op::Eq => values.contains(&pred.value),
            Op::Ne => !values.contains(&pred.value),
            // `Absent` of a link that carries one, and the operators the parser refuses.
            _ => false,
        }
    })
}

/// The corpus-relative id of a node — `class/name.yml`, as `corpus-index` reports it.
///
/// The corpus directory comes off the front as a string, with the directory as an argument,
/// and a node not under it keeps its whole path. The form is [`crate::corpus::NodePath`].
pub fn id_of(node: &Node, corpus_dir: &str) -> String {
    let under_corpus = node
        .rel
        .strip_prefix(&format!("{corpus_dir}/"))
        .unwrap_or(&node.rel);
    crate::corpus::NodePath::under_corpus(under_corpus).into_string()
}

/// A node's values for one property, as the evaluator reads them — see [`scalars`].
///
/// For `retrieve --where`'s keyword arm, which evaluates the same predicate over the same
/// file `query` reads, and must read it the same way (#1029).
pub(crate) fn node_scalars(node: &Node, name: &str) -> Vec<String> {
    property(node, name).map(scalars).unwrap_or_default()
}

fn property<'a>(node: &'a Node, name: &str) -> Option<&'a yidam_core::yaml::Value> {
    node.inst
        .properties
        .as_ref()?
        .get(yidam_core::yaml::Value::String(name.to_string()))
}

/// A property value as text, for comparison.
///
/// A sequence is *not* flattened into one string: `claim_tag: [open]` is legal YAML that the
/// claim counter reads as one claim per element, and `property_type_violation` accepts it.
/// A predicate matches if **any** element matches, so the caller gets the elements.
fn scalars(value: &yidam_core::yaml::Value) -> Vec<String> {
    match value {
        yidam_core::yaml::Value::Sequence(items) => items.iter().flat_map(scalars).collect(),
        yidam_core::yaml::Value::String(s) => vec![s.clone()],
        yidam_core::yaml::Value::Bool(b) => vec![b.to_string()],
        yidam_core::yaml::Value::Number(n) => vec![n.to_string()],
        yidam_core::yaml::Value::Null => vec![],
        _ => vec![],
    }
}

/// A property value as a row carries it.
///
/// A scalar, or a list of scalars, is one string — the elements joined with `, `. A value
/// holding a mapping is carried as written, as `show --select` carries it: a `quotation`
/// (RFC-0046) or a `list` of records (RFC-0050). [`scalars`] has nothing to read out of one,
/// so joining it printed an empty string.
fn projected(value: &yidam_core::yaml::Value) -> serde_json::Value {
    fn holds_mapping(value: &yidam_core::yaml::Value) -> bool {
        match value {
            yidam_core::yaml::Value::Mapping(_) => true,
            yidam_core::yaml::Value::Sequence(items) => items.iter().any(holds_mapping),
            _ => false,
        }
    }
    if holds_mapping(value) {
        // A mapping keyed by something JSON cannot spell is the one value left out.
        serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::String(scalars(value).join(", "))
    }
}

/// Order two numbers, or `None` if either is not one.
///
/// Exact, with no precision rule: `7` and `7.0` denote the same point, where `1893` denotes
/// an interval — which is why [`crate::cmd::lint::checks::compare_dates`] has one and this does not (RFC-0040). The
/// reader is `numeric_value`, the gate's own, for `iso_date_parts`'s reason.
fn compare_numbers(left: &str, right: &str) -> Option<std::cmp::Ordering> {
    crate::cmd::lint::checks::numeric_value(left)?
        .partial_cmp(&crate::cmd::lint::checks::numeric_value(right)?)
}

/// Whether one predicate holds of one node, given the property's declared type.
///
/// The node's half of [`pred_holds_over`]: read the property off the YAML, and hand its
/// scalars to the rule. Split (#1029) so that `retrieve --where` can ask the same question of
/// an index row, whose values arrive as JSON rather than YAML — one rule for both surfaces,
/// which is what makes a `query` and a `retrieve --where` over the same predicate agree row
/// for row rather than agreeing today.
fn pred_holds(node: &Node, pred: &Pred, declared: Option<&str>) -> bool {
    let values = property(node, &pred.prop).map(scalars).unwrap_or_default();
    pred_holds_over(&values, pred, declared)
}

/// Whether one predicate holds of a property's values, given the property's declared type.
///
/// **An absent property never matches, for any operator including `!=`** — unless the
/// predicate wrote `?`. A reach with no `claim_tag` is not in `reach[claim_tag!=maybe]`. The
/// alternative — three-valued logic everywhere — buys nothing here and makes `!=` mean two
/// different things depending on the corpus. [`Pred::or_absent`] is the same escape hatch
/// asked for one predicate at a time, where a reader can see it.
///
/// `declared` is what the check read off the ontology, and it decides how `=` and the
/// orderings read the value: numerically on a `number`, by date on a `date`, and as text
/// otherwise — including when the check recorded nothing, which is every rule that existed
/// before `number` did. The value itself is never sniffed: `7` is a legal `string`.
///
/// `values` are the property's scalars as text, however they were stored — a sequence
/// contributes one entry per element, and an empty list is the absence condition. Text and
/// not YAML, because the two callers hold the value in two formats and neither format is
/// what the rule is about: `1893` compares the same whether it came off a corpus file or out
/// of an index column.
pub(crate) fn pred_holds_over(values: &[String], pred: &Pred, declared: Option<&str>) -> bool {
    // **Absence is one condition and not two.** A property the node omits, one written
    // `null`, and one written as an empty list all carry no value, and the rule above already
    // treated the three identically by falling out of this same guard. `?` and `prop?` read
    // that condition rather than a second, narrower one that would disagree with it.
    if values.is_empty() {
        return pred.op == Op::Absent || pred.or_absent;
    }
    if pred.op == Op::Absent {
        return false;
    }
    let wanted = pred.value.to_lowercase();
    let numeric = declared == Some("number");
    // `check` has already established that the property is declared with an order and that
    // the operand belongs to it. The *stored* value is a separate question: `property-type`
    // reports a malformed date or a quoted number and does not gate, so a query has to
    // survive meeting one. It does not order — comparing prose against a date is not a
    // comparison, and guessing an answer for it would be the undercount's louder twin.
    let compare = |v: &str| match numeric {
        true => compare_numbers(v, &pred.value),
        false => crate::cmd::lint::checks::compare_dates(v, &pred.value),
    };
    let matches_one = |v: &String| match pred.op {
        // `=` on a `number` is numeric, so `7.0 = 7` holds and the three operators stay
        // trichotomous — a stored value that is not a number equals nothing. `=` on a
        // `date` compares at the precision written, so `observed_on=2026-08` matches every
        // day in that month. Textual prefix on a `-` boundary is exactly that and needs no
        // date parsing; on text it is the same rule and does no harm, since no other
        // declared type puts a `-` boundary in a value's spelling by design.
        Op::Eq if numeric => compare_numbers(v, &pred.value) == Some(std::cmp::Ordering::Equal),
        Op::Eq => {
            v == &pred.value
                || v.strip_prefix(&pred.value)
                    .is_some_and(|r| r.starts_with('-'))
        }
        // `!=` is the complement of `=` on the same reading, so on a `number` a stored value
        // that is not a number is unequal to every operand — as it is textually.
        Op::Ne if numeric => compare_numbers(v, &pred.value) != Some(std::cmp::Ordering::Equal),
        Op::Ne => v != &pred.value,
        Op::Contains => v.to_lowercase().contains(&wanted),
        Op::Lt | Op::Le | Op::Gt | Op::Ge => match compare(v) {
            None => false,
            Some(ord) => match pred.op {
                Op::Lt => ord.is_lt(),
                Op::Le => ord.is_le(),
                Op::Gt => ord.is_gt(),
                _ => ord.is_ge(),
            },
        },
        // Unreachable: guarded above, where the node does carry a value. Answered rather than
        // panicked, because a wrong arm here should return a wrong row and not a crashed query.
        Op::Absent => false,
    };
    match pred.op {
        // Any element may satisfy `=`, `~` or an ordering; `!=` has to hold of all of them,
        // or `claim_tag: [open, verified]` would satisfy `claim_tag != open`.
        Op::Ne => values.iter().all(matches_one),
        _ => values.iter().any(matches_one),
    }
}

/// The scalars of a property as an index row carries it — see [`crate::cmd::embed::EmbedRecord::properties`].
///
/// The JSON twin of [`scalars`], and deliberately the same shape of answer: a list contributes
/// one entry per element, a number its shortest spelling, and anything else nothing. `null`
/// contributes nothing, which is what makes a row that recorded `ended: null` and a row that
/// never recorded `ended` the same absence — the one condition `pred_holds_over` reads.
pub(crate) fn json_scalars(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items.iter().flat_map(json_scalars).collect(),
        serde_json::Value::String(s) => vec![s.clone()],
        serde_json::Value::Bool(b) => vec![b.to_string()],
        serde_json::Value::Number(n) => vec![n.to_string()],
        _ => vec![],
    }
}

/// How many distinct nodes each node reaches over each relationship, each way (#2298).
///
/// Keyed by `(node, relationship, direction)`. Built once per query from the same edge
/// list the walk reads, so a step's degree and the hops after it agree about which links are
/// traversable. A node absent from the map reaches nothing, and its count is zero.
type Degrees<'a> = HashMap<(usize, &'a str, Dir), usize>;

/// One traversable edge. Both ends are positions in the corpus, so a hop reaches a node
/// without looking for it and corpus order is the order of the numbers (#2685).
struct Hop<'a> {
    from: usize,
    relationship: &'a str,
    to: usize,
    /// Which of the author's `links:` it is, which is where a hop's filter reads the link's
    /// qualifiers.
    index: usize,
}

fn degrees<'a>(edges: &[Hop<'a>]) -> Degrees<'a> {
    // Distinct ends, not links: two links to one node count once, RFC-0072's rule.
    let mut ends: HashMap<(usize, &'a str, Dir), HashSet<usize>> = HashMap::new();
    for e in edges {
        ends.entry((e.from, e.relationship, Dir::Out))
            .or_default()
            .insert(e.to);
        ends.entry((e.to, e.relationship, Dir::In))
            .or_default()
            .insert(e.from);
    }
    ends.into_iter().map(|(k, v)| (k, v.len())).collect()
}

/// Whether any predicate of any step counts links, which is when [`degrees`] is worth building.
fn counts_links(query: &Query) -> bool {
    query
        .steps
        .iter()
        .any(|s| s.filter.iter().any(|p| p.degree.is_some()))
}

/// Whether a node satisfies a step: its class, then its predicates.
///
/// A degree predicate reads the node's count off `degrees` and compares it as a `number`, so
/// `#supported-by>=2` and `pages>=2` are one comparison over two kinds of value.
///
/// `allowed` is the check's narrowing — for `*` with a predicate, the classes that actually
/// declare it. For a named class it is that class.
fn step_holds(
    node: &Node,
    at: usize,
    step: &Step,
    checked: &Checked,
    allowed: &HashSet<&str>,
    degrees: &Degrees<'_>,
) -> bool {
    let class = class_of(node);
    if !allowed.contains(class.as_str()) {
        return false;
    }
    step.filter.iter().all(|p| {
        if let Some(direction) = p.degree {
            let count = degrees
                .get(&(at, p.prop.as_str(), direction))
                .copied()
                .unwrap_or(0);
            return pred_holds_over(&[count.to_string()], p, Some("number"));
        }
        let declared = checked
            .declared
            .get(&(class.clone(), p.prop.clone()))
            .map(String::as_str);
        pred_holds(node, p, declared)
    })
}

/// Run a checked query.
///
/// `entry` is the similarity anchor's entry set in this corpus when the first step had one.
/// It replaces the entry scan rather than filtering it: that substitution *is* hybrid
/// anchoring, and it is where the cost difference the benchmark measures actually comes from.
pub fn execute(
    query: &Query,
    checked: &Checked,
    nodes: &[Node],
    resolved_edges: &Edges,
    corpus_dir: &str,
    entry: Option<&super::anchor::Entered>,
) -> Outcome {
    let id = |at: usize| id_of(&nodes[at], corpus_dir);

    // Every traversable edge once, in corpus order. The gate's own set.
    let mut edges: Vec<Hop<'_>> = Vec::new();
    for (from, node) in nodes.iter().enumerate() {
        for (edge, to) in resolved_edges.instance_links(from) {
            edges.push(Hop {
                from,
                relationship: edge
                    .written_as(node)
                    .relationship
                    .as_deref()
                    .unwrap_or_default(),
                to,
                index: edge.index,
            });
        }
    }

    let degrees = match counts_links(query) {
        true => degrees(&edges),
        false => Degrees::new(),
    };
    // The nodes charged for, and the ids an anchor read that name none of them: retrieval
    // may answer from an index older than the corpus.
    let mut read: HashSet<usize> = HashSet::new();
    let mut read_elsewhere: BTreeSet<&str> = BTreeSet::new();
    let mut edges_walked = 0usize;

    let narrowed: Vec<HashSet<&str>> = (0..query.steps.len())
        .map(|step| {
            let classes = checked.narrowed.get(step).into_iter().flatten();
            classes.map(String::as_str).collect()
        })
        .collect();
    // The entry step: every node whose class and predicates hold. Corpus order, which
    // `walk_corpus_instances` already sorts, so the result order is specified rather than
    // incidental — golden fixtures depend on it.
    let mut current: Vec<usize> = Vec::new();
    match entry {
        // Anchored: the entry set is what retrieval returned, in score order — the one place
        // in this surface where the order is not corpus order. The step's predicates still
        // apply, so `reach~"…"[claim_tag=open]` means what it reads as; what the anchor
        // replaces is *which nodes were considered*, not what qualifies them.
        Some(resolved) => {
            let by_id: HashMap<String, usize> = (0..nodes.len()).map(|at| (id(at), at)).collect();
            for id in &resolved.read {
                match by_id.get(id) {
                    Some(at) => {
                        read.insert(*at);
                    }
                    None => {
                        read_elsewhere.insert(id);
                    }
                }
            }
            for want in &resolved.entries {
                let Some(&at) = by_id.get(want) else {
                    continue;
                };
                read.insert(at);
                if step_holds(
                    &nodes[at],
                    at,
                    &query.steps[0],
                    checked,
                    &narrowed[0],
                    &degrees,
                ) {
                    current.push(at);
                }
            }
        }
        None => {
            for (at, node) in nodes.iter().enumerate() {
                // **Class narrowing is a directory listing, not a read.** A corpus stores
                // each class in its own directory, so an agent that knows the class never
                // opens the others — and charging the entry step for the whole corpus would
                // make an anchored lookup cost exactly what a full scan costs, which is the
                // comparison #264 exists to make.
                //
                // Every node of a *candidate* class is charged, matching or not: a predicate
                // has to be evaluated against a node to reject it, and charging only for the
                // matches would make a filter that rejects everything look free.
                if !narrowed[0].contains(class_of(node).as_str()) {
                    continue;
                }
                read.insert(at);
                if step_holds(node, at, &query.steps[0], checked, &narrowed[0], &degrees) {
                    current.push(at);
                }
            }
        }
    }

    let mut reached: Vec<usize> = vec![current.len()];
    let mut followed: Vec<usize> = vec![0];
    let mut turned_away: Vec<usize> = vec![0];
    // The links of each node a filter has asked about, read once. A hop with no filter reads
    // none, so a query that names no qualifier parses nothing twice.
    let mut links: BTreeMap<usize, Vec<yidam_core::yaml::Value>> = BTreeMap::new();

    for (index, hop) in query.hops.iter().enumerate() {
        let landing = &query.steps[index + 1];
        let leaving: HashSet<usize> = current.iter().copied().collect();
        // Corpus order again, not discovery order: two runs must agree. The set keeps it, and
        // holds a node two edges reach once.
        let mut next: BTreeSet<usize> = BTreeSet::new();
        let mut into = 0usize;
        let mut away = 0usize;
        for edge in &edges {
            if edge.relationship != hop.relationship {
                continue;
            }
            // `-rel->` walks the edge in its authoring direction; `<-rel-` walks it
            // backwards. The edge itself is stored once, on the node that wrote it.
            let (source, target) = match hop.direction {
                Dir::Out => (edge.from, edge.to),
                Dir::In => (edge.to, edge.from),
            };
            if !leaving.contains(&source) {
                continue;
            }
            if !hop.filter.is_empty() {
                // The author's file is read to test its link, whichever end it is.
                read.insert(edge.from);
                let links = links
                    .entry(edge.from)
                    .or_insert_with(|| written_links(&nodes[edge.from]));
                if !link_holds(links.get(edge.index), &hop.filter) {
                    away += 1;
                    continue;
                }
            }
            edges_walked += 1;
            into += 1;
            read.insert(target);
            if !next.contains(&target)
                && step_holds(
                    &nodes[target],
                    target,
                    landing,
                    checked,
                    &narrowed[index + 1],
                    &degrees,
                )
            {
                next.insert(target);
            }
        }
        current = next.into_iter().collect();
        reached.push(current.len());
        followed.push(into);
        turned_away.push(away);
    }

    Outcome {
        matched: current.into_iter().map(id).collect(),
        cost: Cost {
            steps: query.steps.len(),
            edges_walked,
            nodes_read: read.len() + read_elsewhere.len(),
            corpus_nodes: nodes.len(),
            ..Cost::default()
        },
        reached,
        followed,
        turned_away,
    }
}

/// Project the matched nodes onto the selected fields.
///
/// `chars` is the serialized size of what comes back, so the token count is the cost of the
/// *answer* rather than of the walk — which is where a benchmark's budget belongs.
pub fn project(
    matched: &[String],
    nodes: &[Node],
    corpus_dir: &str,
    select: &[String],
) -> (Vec<Row>, usize) {
    // Indexed once rather than scanned per id. With `--limit 50` the linear scan was
    // invisible; the per-goal pack (#282) projects every match, and `matched × nodes` on a
    // corpus of any size is the whole command.
    let by_id: BTreeMap<String, &Node> = nodes.iter().map(|n| (id_of(n, corpus_dir), n)).collect();
    let mut rows = Vec::new();
    for want in matched {
        let Some(node) = by_id.get(want.as_str()) else {
            continue;
        };
        let mut row = Row::new();
        for field in select {
            let value = match field.as_str() {
                "node" => Some(serde_json::Value::String(want.clone())),
                "class" => Some(serde_json::Value::String(class_of(node))),
                "label" => node.inst.label.clone().map(serde_json::Value::String),
                "description" => node.inst.description.clone().map(serde_json::Value::String),
                // The raw instance text. For a YAML corpus that is the whole node, which is
                // what an agent asked for `body` actually wants.
                //
                // From the node rather than from `node.path`. A query at a past commit holds
                // nodes whose paths name today's files — or name nothing at all — and reading
                // the working tree there would answer with the wrong revision's prose under a
                // report that says which commit it is about.
                "body" => Some(serde_json::Value::String(node.text.clone())),
                other => other
                    .strip_prefix("properties.")
                    .and_then(|name| property(node, name))
                    .map(projected),
            };
            row.insert(field.clone(), value.unwrap_or(serde_json::Value::Null));
        }
        rows.push(row);
    }
    let chars = serde_json::to_string(&rows).map(|s| s.len()).unwrap_or(0);
    (rows, chars)
}

/// Every relationship the corpus authors, and the classes that author it.
///
/// **Wider than the traversable set on purpose**: citations and dangling links count. A name
/// written on a link into the catalog is still a name this corpus uses, and the diagnostic
/// that says "no node authors it" would be false if this only counted edges.
pub fn authored(nodes: &[Node]) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for node in nodes {
        for link in node.inst.links.as_deref().unwrap_or(&[]) {
            let Some(relationship) = link.relationship.as_deref() else {
                continue;
            };
            out.entry(relationship.to_string())
                .or_default()
                .insert(class_of(node));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{CorpusInstance, CorpusLink};
    use std::path::PathBuf;

    fn node(
        rel: &str,
        class: &str,
        props: &[(&str, yidam_core::yaml::Value)],
        links: &[(&str, &str)],
    ) -> Node {
        let mut mapping = yidam_core::yaml::Mapping::new();
        for (name, value) in props {
            mapping.insert(
                yidam_core::yaml::Value::String(name.to_string()),
                value.clone(),
            );
        }
        Node {
            path: PathBuf::from(format!("/r/.yidam/corpus/{rel}")),
            rel: format!(".yidam/corpus/{rel}"),
            inst: CorpusInstance {
                class: Some(class.to_string()),
                label: Some(rel.to_string()),
                description: None,
                properties: Some(mapping),
                links: Some(
                    links
                        .iter()
                        .map(|(target, relationship)| CorpusLink {
                            target: Some(target.to_string()),
                            relationship: Some(relationship.to_string()),
                            ..Default::default()
                        })
                        .collect(),
                ),
                references: None,
                refuses: None,
                not_refusals: None,
                withholds: None,
                cites: None,
                extra: Default::default(),
            },
            // These fixtures build the instance directly rather than from YAML, so there is
            // no source text to keep. `--select body` is the only reader, and no case here
            // selects it.
            text: String::new(),
            // Nothing was parsed, so nothing failed to. This is the one construction that
            // does not go through `Node::parse`, and it is why the field is not private: a
            // fixture that states its instance in Rust has no bytes to be malformed.
            malformed: None,
            stripped: None,
        }
    }

    fn text(s: &str) -> yidam_core::yaml::Value {
        yidam_core::yaml::Value::String(s.to_string())
    }

    /// What `id_of` writes for a node at `rel`, with the corpus directory `corpus_dir`. The
    /// prefix is a string argument, taken off the front of `rel` as a string and nowhere else.
    fn listed(rel: &str, corpus_dir: &str) -> String {
        let mut n = node("x.yml", "c", &[], &[]);
        n.rel = rel.to_string();
        id_of(&n, corpus_dir)
    }

    /// The form `query` writes is the node's path under the corpus directory, `.yml` kept
    /// (#1637). It is pinned here for every shape a node's `rel` takes, so that one
    /// constructor for the form can replace the three writers without changing a byte.
    #[test]
    fn id_of_writes_the_path_under_the_corpus_directory_with_its_yml() {
        let dir = ".yidam/corpus";
        for (rel, written) in [
            (
                ".yidam/corpus/gage/canyon-outlet.yml",
                "gage/canyon-outlet.yml",
            ),
            (".yidam/corpus/a/b/x.yml", "a/b/x.yml"),
            (".yidam/corpus/gage.ont.yml", "gage.ont.yml"),
            (".yidam/corpus/a/x", "a/x"),
            (".yidam/corpus/a/x.yaml", "a/x.yaml"),
        ] {
            assert_eq!(listed(rel, dir), written, "{rel}");
        }
    }

    /// A node outside the corpus directory keeps its whole path, and a backslash is not a
    /// separator to this writer: the prefix is the string it was given, and nothing else is
    /// rewritten.
    #[test]
    fn id_of_keeps_a_path_outside_the_corpus_and_rewrites_no_separator() {
        let dir = ".yidam/corpus";
        for (rel, written) in [
            (".yidam/catalog/c.md", ".yidam/catalog/c.md"),
            (
                ".yidam/tonpa/other/corpus/gage/x.yml",
                ".yidam/tonpa/other/corpus/gage/x.yml",
            ),
            ("gage/x.yml", "gage/x.yml"),
            ("./.yidam/corpus/gage/x.yml", "./.yidam/corpus/gage/x.yml"),
            ("/r/.yidam/corpus/gage/x.yml", "/r/.yidam/corpus/gage/x.yml"),
            (".yidam/corpusx/gage/x.yml", ".yidam/corpusx/gage/x.yml"),
            (r".yidam/corpus/a\x.yml", r"a\x.yml"),
            (r".yidam\corpus\a\x.yml", r".yidam\corpus\a\x.yml"),
        ] {
            assert_eq!(listed(rel, dir), written, "{rel}");
        }
    }

    /// The prefix is the corpus directory it is given: a dependency's own corpus is read
    /// with its own directory, and the same path is foreign to this one.
    #[test]
    fn id_of_takes_the_prefix_from_its_argument() {
        let dep = ".yidam/tonpa/other/corpus/gage/x.yml";
        assert_eq!(listed(dep, ".yidam/tonpa/other/corpus"), "gage/x.yml");
        assert_eq!(listed(dep, ".yidam/corpus"), dep);
        assert_eq!(
            listed(".yidam/corpus/gage/x.yml", ".yidam/corpus/"),
            ".yidam/corpus/gage/x.yml"
        );
    }

    /// Two reaches, two gages, one concept — streamflow's shape in miniature.
    fn corpus() -> Vec<Node> {
        vec![
            node(
                "concept/low-flow.yml",
                "concept",
                &[("claim_tag", text("inference"))],
                &[],
            ),
            node(
                "gage/canyon.yml",
                "gage",
                &[("parameter", text("00060"))],
                &[
                    ("../concept/low-flow.yml", "sources-from"),
                    ("../../catalog/x.md", "sourced-from"),
                ],
            ),
            node(
                "gage/valley.yml",
                "gage",
                &[("parameter", text("00065"))],
                &[],
            ),
            node(
                "reach/tailwater.yml",
                "reach",
                &[
                    ("regulated", text("yes — outlet works")),
                    ("claim_tag", text("open")),
                ],
                &[
                    ("../gage/canyon.yml", "measured-by"),
                    ("../gage/missing.yml", "measured-by"),
                ],
            ),
        ]
    }

    fn run(query: &str, narrowed: Vec<Vec<&str>>) -> Outcome {
        let nodes = corpus();
        let q = super::super::lang::parse(query).unwrap();
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: BTreeMap::new(),
            narrowed: narrowed
                .into_iter()
                .map(|v| v.into_iter().map(String::from).collect())
                .collect(),
        };
        execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
    }

    /// Two reaches measured by gages: `upper` by two, once twice over; `lower` by one.
    fn degrees_corpus() -> Vec<Node> {
        vec![
            node("gage/canyon.yml", "gage", &[], &[]),
            node("gage/valley.yml", "gage", &[], &[]),
            node("gage/idle.yml", "gage", &[], &[]),
            node(
                "reach/upper.yml",
                "reach",
                &[],
                &[
                    ("../gage/canyon.yml", "measured-by"),
                    ("../gage/canyon.yml", "measured-by"),
                    ("../gage/valley.yml", "measured-by"),
                ],
            ),
            node(
                "reach/lower.yml",
                "reach",
                &[],
                &[("../gage/canyon.yml", "measured-by")],
            ),
        ]
    }

    fn run_degrees(query: &str, narrowed: Vec<Vec<&str>>) -> Outcome {
        let nodes = degrees_corpus();
        let q = super::super::lang::parse(query).unwrap();
        let checked = Checked {
            narrowed: narrowed
                .into_iter()
                .map(|v| v.into_iter().map(String::from).collect())
                .collect(),
            ..Checked::default()
        };
        execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
    }

    /// #2298: the count is of distinct nodes at the far end, RFC-0072's rule, so two links
    /// from `upper` to `canyon` count once and `upper` reaches two gages, not three.
    #[test]
    fn a_degree_counts_distinct_nodes_at_the_far_end() {
        let one = run_degrees("reach[#measured-by=1]", vec![vec!["reach"]]);
        assert_eq!(one.matched, vec!["reach/lower.yml"]);
        let two = run_degrees("reach[#measured-by=2]", vec![vec!["reach"]]);
        assert_eq!(two.matched, vec!["reach/upper.yml"]);
        let three = run_degrees("reach[#measured-by>=3]", vec![vec!["reach"]]);
        assert!(three.matched.is_empty(), "{:?}", three.matched);
    }

    /// `#^` counts the links that land on a node, and a node nothing reaches counts zero.
    #[test]
    fn a_backward_degree_counts_who_links_here_and_absent_is_zero() {
        let shared = run_degrees("gage[#^measured-by>=2]", vec![vec!["gage"]]);
        assert_eq!(shared.matched, vec!["gage/canyon.yml"]);
        let unmeasuring = run_degrees("gage[#^measured-by=0]", vec![vec!["gage"]]);
        assert_eq!(unmeasuring.matched, vec!["gage/idle.yml"]);
        let other = run_degrees("gage[#measured-by=0]", vec![vec!["gage"]]);
        assert_eq!(other.matched.len(), 3, "no gage authors `measured-by`");
    }

    /// A degree filters a landing step too, and the walk after it starts from what it kept.
    #[test]
    fn a_degree_filters_a_step_the_walk_lands_on() {
        let out = run_degrees(
            "reach[#measured-by=1] -measured-by-> gage[#^measured-by>=2]",
            vec![vec!["reach"], vec!["gage"]],
        );
        assert_eq!(out.matched, vec!["gage/canyon.yml"]);
        assert_eq!(out.reached, vec![1, 1]);
    }

    #[test]
    fn a_bare_class_matches_its_instances_in_corpus_order() {
        let out = run("gage", vec![vec!["gage"]]);
        assert_eq!(out.matched, vec!["gage/canyon.yml", "gage/valley.yml"]);
    }

    #[test]
    fn a_typed_hop_follows_only_its_own_relationship() {
        let out = run(
            "reach -measured-by-> gage",
            vec![vec!["reach"], vec!["gage"]],
        );
        assert_eq!(out.matched, vec!["gage/canyon.yml"]);
    }

    /// A hop answers in corpus order, not the order its links are found in. `reach/a` is walked
    /// first and lands on the last gage, then on the middle one; `reach/b` lands on the first.
    #[test]
    fn a_hop_answers_in_corpus_order_whatever_order_it_lands_in() {
        let reach = |rel, targets: &[(&str, &str)]| node(rel, "reach", &[], targets);
        let nodes = vec![
            node("gage/a.yml", "gage", &[], &[]),
            node("gage/m.yml", "gage", &[], &[]),
            node("gage/z.yml", "gage", &[], &[]),
            reach(
                "reach/a.yml",
                &[
                    ("../gage/z.yml", "measured-by"),
                    ("../gage/m.yml", "measured-by"),
                ],
            ),
            reach("reach/b.yml", &[("../gage/a.yml", "measured-by")]),
        ];
        let q = super::super::lang::parse("reach -measured-by-> gage").unwrap();
        let checked = Checked {
            narrowed: vec![vec!["reach".to_string()], vec!["gage".to_string()]],
            ..Checked::default()
        };
        let edges = Edges::build(&nodes);
        let out = execute(&q, &checked, &nodes, &edges, ".yidam/corpus", None);
        assert_eq!(out.matched, ["gage/a.yml", "gage/m.yml", "gage/z.yml"]);
    }

    /// The narrower reader, pinned. `reach/tailwater` authors two `measured-by` links and
    /// one of them names a file that is not there; `graph.rs` would keep it, and a query
    /// cannot walk it.
    #[test]
    fn an_edge_to_a_file_that_is_not_there_is_not_traversable() {
        let out = run(
            "reach -measured-by-> gage",
            vec![vec!["reach"], vec!["gage"]],
        );
        assert_eq!(
            out.cost.edges_walked, 1,
            "the dangling edge must not be walked"
        );
    }

    /// `instance-of` points at the class file and `sourced-from` into the catalog. Neither
    /// is an ontology edge, and `unlicensed-edge` says so in as many words.
    #[test]
    fn a_citation_is_not_traversable_but_is_still_an_authored_name() {
        let nodes = corpus();
        let out = run(
            "gage -sourced-from-> concept",
            vec![vec!["gage"], vec!["concept"]],
        );
        assert!(out.matched.is_empty());
        assert_eq!(out.cost.edges_walked, 0);
        // ...and the name is still one the corpus uses, so a diagnostic must not claim
        // nobody authors it.
        assert!(authored(&nodes).contains_key("sourced-from"));
    }

    #[test]
    fn a_backward_hop_walks_the_edge_from_the_other_end() {
        let out = run(
            "gage <-measured-by- reach",
            vec![vec!["gage"], vec!["reach"]],
        );
        assert_eq!(out.matched, vec!["reach/tailwater.yml"]);
    }

    #[test]
    fn a_two_hop_path_composes() {
        let out = run(
            "reach -measured-by-> gage -sources-from-> concept",
            vec![vec!["reach"], vec!["gage"], vec!["concept"]],
        );
        assert_eq!(out.matched, vec!["concept/low-flow.yml"]);
        assert_eq!(out.cost.steps, 3);
        assert_eq!(out.cost.edges_walked, 2);
    }

    // ── predicates ────────────────────────────────────────────────────────────

    /// The example that shipped wrong in the RFC's first draft: `regulated` holds prose, so
    /// `=` matches nothing and `~` is the working form.
    #[test]
    fn equality_is_exact_and_containment_is_not() {
        assert!(run("reach[regulated=yes]", vec![vec!["reach"]])
            .matched
            .is_empty());
        assert_eq!(
            run("reach[regulated~yes]", vec![vec!["reach"]]).matched,
            vec!["reach/tailwater.yml"]
        );
    }

    #[test]
    fn an_absent_property_never_matches_even_under_inequality() {
        // `gage` carries no `claim_tag` at all.
        assert!(run("gage[claim_tag!=open]", vec![vec!["gage"]])
            .matched
            .is_empty());
    }

    #[test]
    fn a_list_valued_property_matches_if_any_element_does() {
        let mut nodes = corpus();
        let mut mapping = yidam_core::yaml::Mapping::new();
        mapping.insert(
            text("claim_tag"),
            yidam_core::yaml::Value::Sequence(vec![text("open"), text("verified")]),
        );
        nodes[0].inst.properties = Some(mapping);
        let q = super::super::lang::parse("concept[claim_tag=open]").unwrap();
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: BTreeMap::new(),
            narrowed: vec![vec!["concept".to_string()]],
        };
        assert_eq!(
            execute(
                &q,
                &checked,
                &nodes,
                &Edges::build(&nodes),
                ".yidam/corpus",
                None,
            )
            .matched,
            vec!["concept/low-flow.yml"]
        );
        // ...and `!=` has to hold of every element, or a node tagged both would satisfy it.
        let q = super::super::lang::parse("concept[claim_tag!=open]").unwrap();
        assert!(execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
        .matched
        .is_empty());
    }

    /// A `date` predicate at the precision it was written.
    #[test]
    fn equality_on_a_date_compares_at_the_precision_given() {
        let nodes = vec![node(
            "note/a.yml",
            "note",
            &[("observed_on", text("2026-08-23"))],
            &[],
        )];
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: BTreeMap::new(),
            narrowed: vec![vec!["note".to_string()]],
        };
        for query in ["note[observed_on=2026-08]", "note[observed_on=2026-08-23]"] {
            let q = super::super::lang::parse(query).unwrap();
            assert_eq!(
                execute(
                    &q,
                    &checked,
                    &nodes,
                    &Edges::build(&nodes),
                    ".yidam/corpus",
                    None,
                )
                .matched
                .len(),
                1,
                "{query}"
            );
        }
        let q = super::super::lang::parse("note[observed_on=2026-09]").unwrap();
        assert!(execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
        .matched
        .is_empty());
    }

    // ── ordering and absence (#725) ───────────────────────────────────────────

    /// The shape #725 measured: eleven classes across six real corpora declare a start date
    /// and an end date, and the end is absent exactly when the interval is still open.
    ///
    /// `allen-county-ohio`'s `tenure`, in miniature — including the case that makes the
    /// feature non-trivial: `partial` knows its start to the year only.
    fn tenures() -> Vec<Node> {
        vec![
            node(
                "tenure/closed-before.yml",
                "tenure",
                &[("began", text("1885-01-05")), ("ended", text("1889-01-07"))],
                &[],
            ),
            node(
                "tenure/spanning.yml",
                "tenure",
                &[("began", text("1891-01-05")), ("ended", text("1895-01-07"))],
                &[],
            ),
            node(
                "tenure/still-open.yml",
                "tenure",
                &[("began", text("1892-01-04"))],
                &[],
            ),
            node(
                "tenure/partial.yml",
                "tenure",
                &[("began", text("1893"))],
                &[],
            ),
            node(
                "tenure/undated.yml",
                "tenure",
                &[("began", text("unknown"))],
                &[],
            ),
        ]
    }

    fn over_tenures(query: &str) -> Vec<String> {
        let q = super::super::lang::parse(query).unwrap();
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: BTreeMap::new(),
            narrowed: vec![vec!["tenure".to_string()]],
        };
        let nodes = tenures();
        execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
        .matched
    }

    /// **The query the corpora wrote down in prose and could not run.**
    ///
    /// `allen-county-ohio`'s `tenure/ACTIONS.md`: *"Tenures open at a date: `began` on or
    /// before it, `ended` after it or absent."* That is this string, and the `?` is the half
    /// no conjunction of `=`, `!=` and `~` could express.
    #[test]
    fn the_canonical_interval_query_answers_who_held_the_office_in_1893() {
        assert_eq!(
            over_tenures("tenure[began<=1893,ended>?1893]"),
            vec![
                // Ran 1891–1895, so 1893 falls inside it.
                "tenure/spanning.yml",
                // Began 1892 and never ended: `?` is why it is here.
                "tenure/still-open.yml",
                // Began *in* 1893, known to the year. At the shared precision the corpus has,
                // it was open — and dropping it would be the silent undercount.
                "tenure/partial.yml",
            ]
        );
    }

    /// Each half of that query on its own, so a failure says which half moved.
    #[test]
    fn ordering_excludes_what_the_interval_query_includes_only_through_the_affix() {
        // Without `?`, a tenure that never ended is not in the answer — the standing rule.
        assert_eq!(
            over_tenures("tenure[began<=1893,ended>1893]"),
            vec!["tenure/spanning.yml"]
        );
        // The complement: everything that ended, before or during 1893.
        assert_eq!(
            over_tenures("tenure[ended<=1893]"),
            vec!["tenure/closed-before.yml"]
        );
        assert_eq!(
            over_tenures("tenure[began<1893]"),
            vec![
                "tenure/closed-before.yml",
                "tenure/spanning.yml",
                "tenure/still-open.yml",
            ]
        );
    }

    /// `prop?` is the shape of a node, not a value, so it reads a missing key and a key
    /// holding nothing as the same thing — which is what every other operator already did by
    /// coming back false for both.
    #[test]
    fn the_absence_test_matches_a_missing_key_and_a_valueless_one() {
        assert_eq!(
            over_tenures("tenure[ended?]"),
            vec![
                "tenure/still-open.yml",
                "tenure/partial.yml",
                "tenure/undated.yml",
            ]
        );
        let mut nodes = tenures();
        let mut mapping = yidam_core::yaml::Mapping::new();
        mapping.insert(text("began"), text("1885-01-05"));
        mapping.insert(text("ended"), yidam_core::yaml::Value::Null);
        nodes[0].inst.properties = Some(mapping);
        let q = super::super::lang::parse("tenure[ended?]").unwrap();
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: BTreeMap::new(),
            narrowed: vec![vec!["tenure".to_string()]],
        };
        assert!(
            execute(
                &q,
                &checked,
                &nodes,
                &Edges::build(&nodes),
                ".yidam/corpus",
                None,
            )
            .matched
            .contains(&"tenure/closed-before.yml".to_string()),
            "`ended: null` carries no value and is absent by the same rule"
        );
    }

    /// A comparison drops to the coarser side, which is the difference between an answer and
    /// a silent undercount: `partial` knows only `1893`, and it is genuinely before 1900.
    #[test]
    fn a_comparison_runs_at_the_precision_the_two_sides_share() {
        assert!(over_tenures("tenure[began<1900-06-01]").contains(&"tenure/partial.yml".into()));
        assert!(over_tenures("tenure[began>1892-06-01]").contains(&"tenure/partial.yml".into()));
        // The consequence to know, stated as a test rather than left to be discovered: where
        // the corpus is coarser than the query, `<=` and `>=` can both hold where `=` does not.
        assert!(over_tenures("tenure[began<=1893-04-01]").contains(&"tenure/partial.yml".into()));
        assert!(over_tenures("tenure[began>=1893-04-01]").contains(&"tenure/partial.yml".into()));
        assert!(!over_tenures("tenure[began=1893-04-01]").contains(&"tenure/partial.yml".into()));
    }

    /// At equal precision the three are trichotomous — exactly one holds — which is the
    /// property a caller actually reasons with.
    #[test]
    fn exactly_one_of_less_equal_and_greater_holds_at_equal_precision() {
        for probe in ["1885-01-05", "1891-01-05", "1900-01-01"] {
            let hits = ["<", "=", ">"]
                .iter()
                .filter(|op| {
                    over_tenures(&format!("tenure[began{op}{probe}]"))
                        .contains(&"tenure/closed-before.yml".to_string())
                })
                .count();
            assert_eq!(hits, 1, "at {probe}");
        }
    }

    /// `property-type` reports a malformed date and does not gate, so a query meets one. It
    /// is not orderable and it is not absent — answering either would be an invention.
    #[test]
    fn a_stored_value_that_is_not_a_date_orders_against_nothing() {
        for query in [
            "tenure[began<1900]",
            "tenure[began>1900]",
            "tenure[began>?1900]",
        ] {
            assert!(
                !over_tenures(query).contains(&"tenure/undated.yml".to_string()),
                "{query}"
            );
        }
        assert!(!over_tenures("tenure[began?]").contains(&"tenure/undated.yml".to_string()));
    }

    // ── ordering a number (#1030) ─────────────────────────────────────────────

    fn number(n: f64) -> yidam_core::yaml::Value {
        yidam_core::yaml::Value::Number(yidam_core::yaml::Number::from(n))
    }

    /// Three reaches whose lengths sort one way as numbers and the other as text, plus one
    /// whose length `property-type` reports and does not gate.
    fn reaches() -> Vec<Node> {
        vec![
            node(
                "reach/long.yml",
                "reach",
                &[("length_km", number(10.0))],
                &[],
            ),
            node("reach/mid.yml", "reach", &[("length_km", number(9.0))], &[]),
            node(
                "reach/short.yml",
                "reach",
                &[("length_km", number(7.0))],
                &[],
            ),
            node(
                "reach/vague.yml",
                "reach",
                &[("length_km", text("~24"))],
                &[],
            ),
        ]
    }

    fn over_reaches(query: &str, declared: Option<&str>) -> Vec<String> {
        let q = super::super::lang::parse(query).unwrap();
        let mut types = BTreeMap::new();
        if let Some(t) = declared {
            types.insert(
                ("reach".to_string(), "length_km".to_string()),
                t.to_string(),
            );
        }
        let checked = Checked {
            diagnostics: vec![],
            unschematised: false,
            declared: types,
            narrowed: vec![vec!["reach".to_string()]],
        };
        let nodes = reaches();
        execute(
            &q,
            &checked,
            &nodes,
            &Edges::build(&nodes),
            ".yidam/corpus",
            None,
        )
        .matched
    }

    /// **The query #1030 was opened for.** `10 > 9` as numbers; as text, `"10" < "9"`.
    #[test]
    fn an_ordering_on_a_number_is_numeric_not_lexical() {
        assert_eq!(
            over_reaches("reach[length_km>9]", Some("number")),
            vec!["reach/long.yml"]
        );
        assert_eq!(
            over_reaches("reach[length_km<9]", Some("number")),
            vec!["reach/short.yml"]
        );
        assert_eq!(
            over_reaches("reach[length_km>=9]", Some("number")),
            vec!["reach/long.yml", "reach/mid.yml"]
        );
        assert_eq!(
            over_reaches("reach[length_km<=9]", Some("number")),
            vec!["reach/mid.yml", "reach/short.yml"]
        );
    }

    /// **`=` on a `number` is numeric**, so `7.0` and `7` are the same point and the three
    /// operators stay trichotomous. There is no precision rule to make them otherwise.
    #[test]
    fn equality_on_a_number_is_numeric_and_trichotomous_with_the_orderings() {
        assert_eq!(
            over_reaches("reach[length_km=7.0]", Some("number")),
            vec!["reach/short.yml"]
        );
        assert_eq!(
            over_reaches("reach[length_km!=7]", Some("number")),
            vec!["reach/long.yml", "reach/mid.yml", "reach/vague.yml"]
        );
        for probe in ["7", "9.0", "10", "8.5"] {
            let hits = ["<", "=", ">"]
                .iter()
                .filter(|op| {
                    over_reaches(&format!("reach[length_km{op}{probe}]"), Some("number"))
                        .contains(&"reach/mid.yml".to_string())
                })
                .count();
            assert_eq!(hits, 1, "at {probe}");
        }
    }

    /// `property-type` reports `"~24"` in a `number` field and does not gate, so a query
    /// meets it. It is not orderable and it is not absent — answering either would be an
    /// invention — and `~` still reads it as the text it is.
    #[test]
    fn a_stored_value_that_is_not_a_number_orders_against_nothing() {
        for query in [
            "reach[length_km<100]",
            "reach[length_km>0]",
            "reach[length_km>?0]",
            "reach[length_km=24]",
            "reach[length_km?]",
        ] {
            assert!(
                !over_reaches(query, Some("number")).contains(&"reach/vague.yml".to_string()),
                "{query}"
            );
        }
        assert_eq!(
            over_reaches("reach[length_km~24]", Some("number")),
            vec!["reach/vague.yml"]
        );
    }

    /// **The declaration decides, never the value.** The stored `7.0` on a property the
    /// check recorded as text — or recorded nothing for — is the text `7.0`, which `7` is
    /// not; that is every rule that existed before `number` did, and the value's own shape
    /// never promotes it.
    #[test]
    fn equality_on_a_property_not_declared_number_stays_textual() {
        assert!(over_reaches("reach[length_km=7]", Some("string")).is_empty());
        assert!(over_reaches("reach[length_km=7]", None).is_empty());
        assert_eq!(
            over_reaches("reach[length_km=7]", Some("number")),
            vec!["reach/short.yml"]
        );
    }

    /// One rule with no exceptions: `?` is the affix on every operator, so the standing
    /// absent-never-matches rule stays the default and is opted out of one predicate at a time.
    #[test]
    fn the_affix_works_on_the_operators_that_predate_it() {
        assert_eq!(
            run("gage[claim_tag!=?open]", vec![vec!["gage"]]).matched,
            vec!["gage/canyon.yml", "gage/valley.yml"],
            "neither gage carries `claim_tag`, and `?` is the caller asking for that"
        );
        assert_eq!(
            run("gage[claim_tag=?open]", vec![vec!["gage"]]).matched,
            vec!["gage/canyon.yml", "gage/valley.yml"]
        );
    }

    // ── `*` ───────────────────────────────────────────────────────────────────

    #[test]
    fn a_star_matches_only_the_classes_the_check_narrowed_to() {
        let out = run("*[claim_tag=open]", vec![vec!["concept", "reach"]]);
        assert_eq!(out.matched, vec!["reach/tailwater.yml"]);
    }

    // ── cost ──────────────────────────────────────────────────────────────────

    /// `nodes_read` is the agent's cost, not the process's: every node tested plus every
    /// node landed on. Charging only for matches would make a filter that rejects everything
    /// look free.
    /// Every node of a candidate class is charged, matching or not — a predicate has to be
    /// evaluated to reject one. Nodes of *other* classes are not: narrowing by class is a
    /// directory listing, and charging for them would make an anchored lookup cost exactly
    /// what a full scan costs.
    #[test]
    fn nodes_read_counts_the_candidate_class_and_not_the_whole_corpus() {
        let out = run("gage[parameter=00060]", vec![vec!["gage"]]);
        assert_eq!(out.matched.len(), 1);
        assert_eq!(
            out.cost.nodes_read, 2,
            "both gages tested, neither concept nor reach"
        );
        assert_eq!(out.cost.corpus_nodes, 4);
    }

    /// The narrowing is what the check decided, so `*` with no predicate pays for
    /// everything and a narrowed `*` does not.
    #[test]
    fn a_star_with_no_narrowing_pays_for_the_whole_corpus() {
        let all = vec!["concept", "gage", "reach"];
        assert_eq!(run("*", vec![all.clone()]).cost.nodes_read, 4);
        assert_eq!(
            run("*[claim_tag=open]", vec![vec!["reach"]])
                .cost
                .nodes_read,
            1
        );
    }

    #[test]
    fn the_projection_carries_the_selected_fields_and_its_own_size() {
        let nodes = corpus();
        let (rows, chars) = project(
            &["gage/canyon.yml".to_string()],
            &nodes,
            ".yidam/corpus",
            &["node".into(), "class".into(), "properties.parameter".into()],
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["class"], serde_json::json!("gage"));
        assert_eq!(rows[0]["properties.parameter"], serde_json::json!("00060"));
        assert!(chars > 0);
    }

    #[test]
    fn a_selected_property_holding_entries_is_carried_as_written() {
        let yaml = |s: &str| -> yidam_core::yaml::Value { yidam_core::yaml::from_str(s).unwrap() };
        let nodes = vec![node(
            "obligation/notice.yml",
            "obligation",
            &[
                (
                    "clause",
                    yaml("[{of: lease, span: not later than 31 December}]"),
                ),
                ("cited", yaml("{of: lease, span: in writing}")),
                ("tags", yaml("[verified, open]")),
            ],
            &[],
        )];
        let (rows, _) = project(
            &["obligation/notice.yml".to_string()],
            &nodes,
            ".yidam/corpus",
            &[
                "properties.clause".into(),
                "properties.cited".into(),
                "properties.tags".into(),
            ],
        );
        assert_eq!(
            rows[0]["properties.clause"],
            serde_json::json!([{"of": "lease", "span": "not later than 31 December"}])
        );
        assert_eq!(
            rows[0]["properties.cited"],
            serde_json::json!({"of": "lease", "span": "in writing"})
        );
        assert_eq!(
            rows[0]["properties.tags"],
            serde_json::json!("verified, open")
        );
    }

    #[test]
    fn a_selected_property_a_node_lacks_is_null_rather_than_missing() {
        let nodes = corpus();
        let (rows, _) = project(
            &["gage/canyon.yml".to_string()],
            &nodes,
            ".yidam/corpus",
            &["properties.claim_tag".into()],
        );
        assert_eq!(rows[0]["properties.claim_tag"], serde_json::Value::Null);
    }
}
