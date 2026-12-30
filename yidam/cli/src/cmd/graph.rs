//! `yidam graph` — the corpus as nodes, edges, and the classes that license them.
//!
//! Every other report answers a question about the corpus. This one hands over the corpus
//! itself, because the questions an *editor* asks are not a fixed set: where does this edge
//! go, what points back here, what may this class link to, what properties does it carry.
//!
//! # Why the CLI resolves the edges
//!
//! An edge is a filesystem-relative path inside YAML, resolved by `resolve_target` (a `\` is a `/`) against
//! the instance's own directory and normalized so `../class/x.yml` and `class/x.yml` compare
//! equal. That rule is `dangling_edge`'s and `orphan_in`'s, and it is the whole of what makes
//! the graph a graph. A consumer resolving edges itself would be re-deriving it — and would
//! disagree with the gate about which edges are broken, silently, in the direction of
//! "looks fine here".
//!
//! So `resolved` and `exists` are computed here, by the same call the checks use.
//!
//! # And why the classes come along
//!
//! `.ont.yml` declares which relationships a class may enter into and which class each one
//! points at. Nothing exposed that outside the file, so an editor offering completion would
//! have had to parse the ontology — a second reader of a shape the prelude defines and
//! `yidam schema` already describes.

use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

use crate::cmd::lint::checks::classes_by_name;
use crate::cmd::review::Review;
use crate::corpus::{normalize, resolve_target, Acyclic, Corpus, Omission};

/// One declared property, as this report serialises it.
///
/// **A wire shape, and since #1116 not a parser.** This module used to carry an
/// `OntologyFile` and `yidam_core::yaml::from_str` every `.ont.yml` itself — the fourth reader of a
/// class file, beside `claims`, `prose`, `retrievable` and the corpus model that had already
/// read the same bytes. What kept it here was that [`crate::corpus::ClassProperty`] declared
/// no `description` and [`crate::corpus::Class`] no `label`, so the model could not answer
/// for what this report prints. Those fields are on the model now and this is built from it.
///
/// It stays a type of its own because it is the *envelope*, not the record: `required` is
/// serialised even when false (see below), the field set is frozen by `report.schema.json`,
/// and the model is free to grow a field — `prose`, `retrievable` — without that reaching a
/// consumer versioned separately from the binary.
#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct OntProperty {
    pub name: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub description: String,
    /// Whether every instance of the class must carry this property (#301).
    ///
    /// This report dropped the field until #606, and the omission had a shape worth naming.
    /// `yidam schema` describes `required` on a property and says why it is one declaration:
    /// *"The compiled class schema lists exactly the `true` ones as JSON Schema `required` —
    /// one declaration deciding both, so the editor and the gate cannot disagree."* An editor
    /// reading this report could not see it, so along this route they could, and did.
    ///
    /// **One bool still folds two answers.** `required: false` and silence both arrive as
    /// `false`, and since #1055 `missing-property` reports the second and not the first. A
    /// client labelling every `false` property "reported" is wrong about the ones declared
    /// `false`. [`Self::omission`] keeps the three apart, and this field stays as it was for
    /// the clients that already read it.
    ///
    /// What that cost is a client that cannot tell the one property whose omission fails CI
    /// from the four whose omission is reported and forgiven. It was found by a surface that
    /// rendered a required/optional column from this shape and printed "optional" for every
    /// property in a corpus — a fabricated verdict arriving as a table column, which is the
    /// same failure as one arriving as a check and harder to see.
    ///
    /// **Serialised even when false**, unlike the YAML it is read from, where absent means
    /// false. The two are answering different questions. In a `.ont.yml` the author is the
    /// only writer and silence is theirs to give; in this envelope the reader is a client
    /// versioned independently of the binary that produced it, so an absent field is
    /// ambiguous between *this property is optional* and *this binary predates the field*.
    /// Emitting it always makes its presence the answer to the second question, which is the
    /// distinction whose absence caused the mistake above.
    ///
    /// Additive, and no `format_version` bump: `report.schema.json` states that consumers
    /// MUST ignore unknown fields and that the version rises only when a consumer that
    /// understood the previous one would *mis-read* this one. A reader that has never heard
    /// of `required` reads everything else exactly as before.
    #[serde(default)]
    pub required: bool,
    /// What `missing-property` does when an instance omits this property: `gates`,
    /// `reported`, or `licensed` (#1155).
    ///
    /// **The verdict, not the declaration.** Carrying `required` as `true | false | null`
    /// would also keep the three answers apart, but every client then re-derives the check's
    /// rule from it. It would also break the clients that exist: the web editor reads a
    /// non-boolean `required` on any property as *this binary predates the field*, and would
    /// drop the column for every class with one undeclared property. That is a consumer
    /// mis-reading the report, which `report.schema.json` says only a `format_version` bump
    /// may do.
    ///
    /// Always emitted, for `required`'s reason: absent means the binary predates the field.
    pub omission: Omission,
    /// What history says of this declaration's writer, absent where it cannot say (RFC-0078
    /// §5). Omitted, never null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// One relationship a class may enter into, as this report serialises it.
///
/// `target` is a **class name**, not a path — `holds` on `person` targets `tenure`, and the
/// instances it may point at are the ones in `tenure/`.
///
/// An envelope, for [`OntProperty`]'s reason. `direction` is a `String` here and an
/// `Option<String>` on [`crate::corpus::ClassEdge`], and that difference is the point: the
/// model has to tell *undeclared* from `out`, because `source_classes` reads silence as a
/// third state; a consumer of this report reads the empty string as "the class did not say".
#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct OntEdge {
    pub relationship: String,
    #[serde(default)]
    pub target: String,
    /// `out` when instances of this class author the link, `in` when the other side does.
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub description: String,
    /// The edge's `cardinality:` as written, absent when the edge declares none (RFC-0072 §5).
    ///
    /// **What the file says, not what `lint` thinks of it.** A value outside the four, or one
    /// that disagrees with another entry of its group, is shown as written; whether it bounds
    /// anything is `edge-cardinality-invalid`'s answer. A value that is not a string reads as
    /// absent, as every reader of the key reads it (RFC-0072 §2). Omitted rather than empty, so
    /// a class that declares no bound serialises exactly as it did before the key existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardinality: Option<String>,
    /// `true` when the edge declares `acyclic: true`, the group's name when it declares
    /// `acyclic: <group>`, and absent otherwise (RFC-0089 §4, amended by #2382). Never
    /// `false`: `false`, absence and any other value all declare nothing, and a class
    /// declaring nothing serialises as it did before the key existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acyclic: Option<serde_json::Value>,
    /// What history says of this declaration's writer, absent where it cannot say (RFC-0078
    /// §5). Omitted, never null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// One `metrics:` entry the reader kept, as this report serialises it (RFC-0071 §5).
///
/// **Kept, not valid.** An entry is here when it is a mapping with a usable `name` — a string,
/// not empty after trimming — whether or not `metric-declaration-invalid` reports it, so a
/// consumer of this report sees what the lint sees (RFC-0071, Open questions 4). Every other
/// key is the entry's own, as written, and is omitted when the entry does not declare it or
/// declares it with a value that is not a string: an empty `over` would read as a property
/// named nothing.
#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct OntMetric {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aggregate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The `unit:` of the property `over` names, inherited rather than restated (RFC-0071 §1).
    /// Absent on a `count`, which counts instances, and when `over` names no property that
    /// declares a unit. The report's property carries no unit, so this is where a reader of
    /// the report first sees one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct GraphClass {
    pub class: String,
    pub label: String,
    pub description: String,
    pub properties: Vec<OntProperty>,
    pub edges: Vec<OntEdge>,
    /// The class's metrics, in declaration order, or absent when the reader kept none — so a
    /// class with no `metrics:` serialises exactly as it did before the key existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metrics: Vec<OntMetric>,
    /// The class's own other names, as the lint keeps them (RFC-0076), or absent when it
    /// declares none — so a class with no `aliases:` serialises exactly as it did before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<OntAlias>,
    /// What history says of the class's `label` and `description`; it says nothing of the properties and edges below, absent where it cannot say (RFC-0078
    /// §5). Omitted, never null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// One other name a node or a class goes by (RFC-0076): the entry as written.
///
/// Only the aliases `lint` keeps — an entry that cannot be read, or that repeats the label or
/// an earlier alias, is a finding there and no name here. Where an alias was read from
/// (`aliases:` or an `alias_properties:` property) is not carried: a reader asks what the
/// thing is called, and the lint names the place of any entry that is wrong.
#[derive(serde::Deserialize, serde::Serialize)]
pub struct OntAlias {
    pub name: String,
    /// `former` or `abbreviation`, or absent when the entry did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

fn ont_aliases(kept: Vec<crate::corpus::KeptAlias>) -> Vec<OntAlias> {
    kept.into_iter()
        .map(|a| OntAlias {
            name: a.name,
            kind: a.kind.map(|k| k.as_str().to_string()),
        })
        .collect()
}

/// The metrics `class` declares, as [`OntMetric`] describes them.
///
/// The `name` rule is [`crate::corpus::Class::metric_verdicts`]'s, so an entry this report
/// leaves out is exactly one `lint` names by position rather than by name.
fn kept_metrics(class: &crate::corpus::Class) -> Vec<OntMetric> {
    let text = |entry: &yidam_core::yaml::Mapping, key: &str| {
        entry
            .get(key)
            .and_then(yidam_core::yaml::Value::as_str)
            // Blank reads as absent, as `reference` reads it for the lint; a value that is
            // not blank is kept exactly as written.
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    };
    class
        .metric_verdicts()
        .into_iter()
        .zip(&class.metrics)
        .filter_map(|(verdict, entry)| {
            let name = verdict.name?;
            let entry = entry.as_mapping()?;
            let aggregate = text(entry, "aggregate");
            let over = text(entry, "over");
            let unit = over
                .as_deref()
                .filter(|_| aggregate.as_deref() != Some("count"))
                .and_then(|o| class.properties.iter().find(|p| p.name == o))
                .map(|p| p.unit.clone())
                .filter(|u| !u.is_empty());
            Some(OntMetric {
                name,
                aggregate,
                over,
                by: text(entry, "by"),
                description: text(entry, "description"),
                unit,
            })
        })
        .collect()
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct GraphLink {
    /// Exactly as written, so a consumer can find it in the file.
    pub target: String,
    pub relationship: String,
    /// Corpus-relative path of the resolved target, or empty when it lands outside the
    /// corpus. Resolution is `resolve_target`, which reads a `\` as a `/` — the rule `dangling_edge` and
    /// `orphan_in` apply.
    pub resolved: String,
    /// Whether that path is a file. This is the gate's own test, and a consumer MUST NOT
    /// recompute it: an editor that decided for itself would disagree with `lint` about
    /// which edges are broken.
    pub exists: bool,
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct GraphNode {
    /// Corpus-relative, as `corpus-index` reports it.
    pub node: String,
    pub class: String,
    pub label: String,
    pub description: String,
    pub links: Vec<GraphLink>,
    /// The other names the node goes by — its `aliases:`, then the values of the properties
    /// its class names in `alias_properties:` — as the lint keeps them (RFC-0076). Absent when
    /// it has none, so a node without aliases serialises exactly as it did before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<OntAlias>,
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct GraphReport {
    /// Repository-relative corpus root, so a consumer building a path does not have to
    /// know that it is `.yidam/corpus`.
    pub corpus_dir: String,
    pub nodes: Vec<GraphNode>,
    pub classes: Vec<GraphClass>,
}

/// One node reached by a traversal, described relative to where it was reached from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Neighbor {
    pub id: String,
    pub relationship: String,
    /// `out` when the edge was authored on the node it was reached from, `in` otherwise.
    pub direction: &'static str,
    /// Hops from the start, 1-based.
    pub depth: usize,
}

/// Breadth-first over the **undirected** view of the graph.
///
/// Each reached node is reported once, at its shortest hop distance, carrying the direction
/// of the edge it was reached by. Undirected because a neighbourhood is a question about
/// what a node is connected to, and half the interesting connections are inbound —
/// `orphan-in` exists precisely because nodes are routinely pointed at rather than pointing.
///
/// **This is the traversal `serve --mcp`'s `neighbors` tool performs**, and it is here rather
/// than there so the two surfaces cannot come apart. It used to live in `serve/tools.rs`,
/// which is behind the heavy `index` feature — a light binary could not have answered the
/// same question at all, let alone answered it the same way.
///
/// `edges` is `(from, to, relationship)` in node order; that order is what decides the
/// output's, so a caller building it must walk its nodes in a stable one.
pub(crate) fn walk_neighbors(
    edges: &[(String, String, String)],
    start: &str,
    depth: usize,
) -> Vec<Neighbor> {
    walk(edges, start, depth, &WalkFilter::default())
}

/// [`walk_neighbors`] over the links `filter` admits, asked at every hop.
fn walk(
    edges: &[(String, String, String)],
    start: &str,
    depth: usize,
    filter: &WalkFilter,
) -> Vec<Neighbor> {
    use std::collections::{BTreeSet, HashMap, VecDeque};

    // Each node's edges, in the order `edges` holds them, which is the output's.
    let mut outward: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut inward: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, (from, to, _)) in edges.iter().enumerate() {
        outward.entry(from).or_default().push(i);
        inward.entry(to).or_default().push(i);
    }

    let mut seen: BTreeSet<String> = BTreeSet::from([start.to_string()]);
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(start.to_string(), 0)]);
    let mut found = Vec::new();

    while let Some((current, hop)) = queue.pop_front() {
        if hop == depth {
            continue;
        }
        let out = outward.get(current.as_str()).into_iter().flatten();
        let into = inward.get(current.as_str()).into_iter().flatten();

        for (&i, direction) in out.map(|i| (i, "out")).chain(into.map(|i| (i, "in"))) {
            let (from, to, relationship) = &edges[i];
            let next = if direction == "out" { to } else { from };
            if !filter.admits(direction, relationship) || !seen.insert(next.clone()) {
                continue;
            }
            found.push(Neighbor {
                id: next.clone(),
                relationship: relationship.clone(),
                direction,
                depth: hop + 1,
            });
            queue.push_back((next.clone(), hop + 1));
        }
    }
    found
}

fn slash(p: &Path) -> String {
    crate::paths::slash(p)
}

/// The whole corpus as a graph, for a consumer that will not re-derive it.
///
/// Reads the nodes from the [`Corpus`] it is handed rather than walking and parsing its own
/// (#925) — this module was one of the five that wrote out its own `read_to_string`,
/// `parse_instance` and `inst.class` by hand. The link half stays here: it is *wider* than
/// [`crate::corpus::Edges`], which is the gate's reading, and the two are different answers
/// to different questions — see [`GraphLink::exists`].
pub(crate) fn graph_data(read: &Corpus) -> GraphReport {
    graph_data_with(read, &crate::cmd::review::Reviews::default())
}

/// [`graph_data`] with each declaration's `review` (RFC-0078 §5).
///
/// Apart from `graph_data` because the derivation walks every class file's history, and only
/// the JSON report prints what it finds: the text rendering and `neighbors` do not pay for it.
/// Reviews are derived from the class text `read` holds, so each speaks for the bytes printed.
/// Empty outside a repository, which leaves every `review` absent.
pub(crate) fn graph_data_reviewed(read: &Corpus) -> GraphReport {
    graph_data_with(
        read,
        &crate::cmd::review::reviews(read.root(), read.classes()).warned(),
    )
}

fn graph_data_with(read: &Corpus, reviews: &crate::cmd::review::Reviews) -> GraphReport {
    let root = read.root();
    let corpus = read.dir();
    // A link lands inside the corpus as the model decides it does, by
    // [`crate::corpus::link_target`]'s rule: its resolved path, which `resolve_target` has
    // normalized, under the *normalized* corpus directory. Stripping `corpus` as written lost
    // every link under a root spelled with a `.` or a `..` (`--root .`, `--root ../repo`), since
    // a leading `.` is a path component the resolved path no longer has (#1962). `normalize`
    // drops a `..` it cannot pop, and no root the CLI resolves has one: a named root is made
    // absolute (#1967), so a link climbing past its parent into another directory named `repo`
    // reads as outside the corpus, and `exists` asks about the file in the repository named.
    let lands_in = normalize(corpus);
    let by_name = classes_by_name(read.classes());
    let nodes = read
        .nodes()
        .iter()
        .map(|n| {
            let path = &n.path;
            let links = n
                .inst
                .links
                .iter()
                .flatten()
                .map(|l| {
                    let target = l.target.clone().unwrap_or_default();
                    let absolute = resolve_target(path, &target);
                    GraphLink {
                        exists: !target.is_empty() && absolute.is_file(),
                        resolved: absolute
                            .strip_prefix(&lands_in)
                            .map(slash)
                            .unwrap_or_default(),
                        target,
                        relationship: l.relationship.clone().unwrap_or_default(),
                    }
                })
                .collect();
            // The class an instance is read against is its directory's, as the lint reads it.
            let class = crate::paths::class_of_path(path.strip_prefix(corpus).unwrap_or(path));
            let class = by_name.get(class.as_str()).copied();
            GraphNode {
                aliases: ont_aliases(n.kept_aliases(class)),
                node: slash(path.strip_prefix(corpus).unwrap_or(path)),
                class: n.inst.class.clone().unwrap_or_default(),
                label: n.inst.label.clone().unwrap_or_default(),
                description: n.inst.description.clone().unwrap_or_default(),
                links,
            }
        })
        .collect();

    // From [`Corpus::classes`], which read these files already. Until #1116 this opened and
    // parsed every `.ont.yml` a second time, because the model kept neither `label` nor a
    // `description` per property and per edge and so could not answer for what is printed
    // here; it keeps all three now.
    //
    // `class` is [`crate::corpus::Class::name`] — the `<class>.ont.yml` stem — where this
    // used to prefer the file's own `class:` field and fall back to the stem. The comment
    // that stood here said the stem "is the name that actually governs", which is true and
    // was the opposite of what the code did: `graph-check` matches an instance's directory
    // against the stem. The argument and the measurement are on `Class::name`.
    let classes = read
        .classes()
        .iter()
        .map(|c| {
            let review = reviews.of(&c.name);
            GraphClass {
                class: c.name.clone(),
                label: c.label.clone(),
                description: c.description.clone(),
                properties: c
                    .properties
                    .iter()
                    .map(|p| OntProperty {
                        name: p.name.clone(),
                        r#type: p.r#type.clone(),
                        description: p.description.clone(),
                        required: p.required(),
                        omission: p.omission(),
                        review: review.and_then(|r| r.property(&p.name)).cloned(),
                    })
                    .collect(),
                edges: c
                    .edges
                    .iter()
                    .map(|e| OntEdge {
                        relationship: e.relationship.clone(),
                        target: e.target.clone(),
                        direction: e.direction.clone().unwrap_or_default(),
                        description: e.description.clone(),
                        cardinality: e
                            .cardinality
                            .as_ref()
                            .and_then(yidam_core::yaml::Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string),
                        acyclic: e.acyclic_declared().map(|a| match a {
                            Acyclic::Alone => serde_json::json!(true),
                            Acyclic::Group(g) => serde_json::json!(g),
                        }),
                        review: review
                            .and_then(|r| {
                                r.edge(&e.relationship, &e.target, e.direction.as_deref())
                            })
                            .cloned(),
                    })
                    .collect(),
                metrics: kept_metrics(c),
                aliases: ont_aliases(c.kept_aliases()),
                review: review.and_then(|r| r.class()).cloned(),
            }
        })
        .collect();

    GraphReport {
        corpus_dir: slash(corpus.strip_prefix(root).unwrap_or(corpus)),
        nodes,
        classes,
    }
}

// ── neighbors ─────────────────────────────────────────────────────────────────

mod filter;
pub use filter::{FilterRow, WalkFilter};

#[derive(serde::Serialize)]
pub struct NeighborRow {
    /// Corpus-relative, as every other report identifies a node.
    pub node: String,
    pub class: String,
    pub label: String,
    pub description: String,
    pub relationship: String,
    pub direction: &'static str,
    /// Hops from the start.
    ///
    /// `hops`, not `depth`: `depth` on this report is the maximum that was asked for, and a
    /// field meaning two things in one document is how a consumer reads one as the other.
    /// (`serve --mcp` calls it `depth` in its own output; that contract is unchanged.)
    pub hops: usize,
    /// False for an `.ont.yml` target or a broken edge — reached, and not a corpus node.
    pub is_node: bool,
}

#[derive(serde::Serialize)]
pub struct NeighborsReport {
    pub corpus_dir: String,
    /// The node asked about, or empty when it was not found.
    pub node: String,
    pub class: String,
    pub label: String,
    pub description: String,
    /// The maximum hop count this traversal was allowed.
    pub depth: usize,
    /// What `--in`, `--out` and `--rel` restricted the walk to, absent when none was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub followed: Option<FilterRow>,
    /// Why the walk was refused, absent unless it was: an unknown `--rel` in a corpus whose
    /// every class closed its vocabulary.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejected: Option<crate::cmd::query::check::Rejection>,
    pub neighbors: Vec<NeighborRow>,
}

/// The node `id` names, read by [`crate::corpus::NodeId::typed`] as `query --paths` reads one.
///
/// `serve --mcp`'s `find_node` reads an id by `yidam_core::uri::parse_reference` instead, and
/// the two differ: that one also takes the `yidam://` forms and a trailing `/`, and answers any
/// path that ends in a node's id.
pub(crate) fn find_node<'a>(graph: &'a GraphReport, id: &str) -> Option<&'a GraphNode> {
    let want = crate::corpus::NodeId::typed(id, &graph.corpus_dir);
    let named = |n: &&GraphNode| crate::corpus::NodeId::written(&n.node) == want;
    graph.nodes.iter().find(named)
}

pub(crate) fn neighbors_data(
    graph: &GraphReport,
    classes: &[crate::corpus::Class],
    id: &str,
    depth: usize,
    filter: &WalkFilter,
) -> NeighborsReport {
    let empty = NeighborsReport {
        corpus_dir: graph.corpus_dir.clone(),
        node: String::new(),
        class: String::new(),
        label: String::new(),
        description: String::new(),
        depth,
        followed: None,
        rejected: None,
        neighbors: vec![],
    };
    let Some(start) = find_node(graph, id) else {
        return empty;
    };
    let (followed, rejected) = match filter::judge(filter, graph, classes) {
        Ok(row) => (row, None),
        Err(rejection) => (None, Some(rejection)),
    };

    // Node order decides output order, and `walk_corpus_instances` sorts.
    let edges: Vec<(String, String, String)> = graph
        .nodes
        .iter()
        .flat_map(|n| {
            n.links
                .iter()
                .filter(|l| !l.resolved.is_empty())
                .map(move |l| (n.node.clone(), l.resolved.clone(), l.relationship.clone()))
        })
        .collect();

    let hits = match rejected {
        Some(_) => vec![],
        None => walk(&edges, &start.node, depth.max(1), filter),
    };
    let by_id: std::collections::HashMap<&str, &GraphNode> =
        graph.nodes.iter().map(|n| (n.node.as_str(), n)).collect();
    let neighbors = hits
        .into_iter()
        .map(|hit| {
            let node = by_id.get(hit.id.as_str());
            NeighborRow {
                class: node.map(|n| n.class.clone()).unwrap_or_default(),
                label: node.map(|n| n.label.clone()).unwrap_or_default(),
                description: node.map(|n| n.description.clone()).unwrap_or_default(),
                is_node: node.is_some(),
                node: hit.id,
                relationship: hit.relationship,
                direction: hit.direction,
                hops: hit.depth,
            }
        })
        .collect();

    NeighborsReport {
        node: start.node.clone(),
        class: start.class.clone(),
        label: start.label.clone(),
        description: start.description.clone(),
        followed,
        rejected,
        neighbors,
        ..empty
    }
}

/// The prose of a report, or for one that found no node, the refusal of `asked`: the words
/// `query --paths` refuses an unknown node with, less its argument number.
pub(crate) fn render_neighbors(r: &NeighborsReport, asked: &str) -> String {
    if r.node.is_empty() {
        return format!(
            "rejected ({}): `{asked}` names no node in this corpus — write it as `class/name`, \
             the id `yidam query` prints",
            crate::cmd::query::check::code::UNKNOWN_NODE
        );
    }
    if let Some(rejection) = &r.rejected {
        return format!("rejected ({}): {}", rejection.code, rejection.message);
    }
    let mut out = format!(
        "{} — {}
{} neighbour(s) within {} hop(s){}
",
        r.label,
        r.node,
        r.neighbors.len(),
        r.depth,
        r.followed
            .as_ref()
            .map(FilterRow::clause)
            .unwrap_or_default()
    );
    for n in &r.neighbors {
        let _ = writeln!(
            out,
            "  {}{} {} {}  ({})",
            "  ".repeat(n.hops - 1),
            if n.direction == "out" { "-→" } else { "←-" },
            n.relationship,
            if n.label.is_empty() {
                &n.node
            } else {
                &n.label
            },
            n.node
        );
    }
    for d in r.followed.iter().flat_map(|f| &f.diagnostics) {
        let _ = writeln!(out, "  [{}] {}", d.level, d.message);
    }
    out.trim_end().to_string()
}

/// Report the neighbourhood of one node.
///
/// An id that names no node is refused, as `query --paths` refuses one (#1956): the report is
/// printed, in either format, and the exit is 1. So is a filter the corpus refuses.
pub fn neighbors(
    root: Option<&std::path::Path>,
    id: &str,
    depth: usize,
    filter: &WalkFilter,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let read = Corpus::open(&root);
    let data = neighbors_data(&graph_data(&read), read.classes(), id, depth, filter);
    let answered = !data.node.is_empty() && data.rejected.is_none();
    crate::report::gate(&root, format, data, answered, |r| {
        println!("{}", render_neighbors(r, id))
    })
}

pub(crate) fn render_graph(r: &GraphReport) -> String {
    if r.nodes.is_empty() && r.classes.is_empty() {
        return "Empty corpus — no instances and no class definitions.".to_string();
    }
    let edges: usize = r.nodes.iter().map(|n| n.links.len()).sum();
    let broken: usize = r
        .nodes
        .iter()
        .map(|n| n.links.iter().filter(|l| !l.exists).count())
        .sum();
    let mut out = format!(
        "{} node(s), {} class(es), {edges} edge(s){}\n",
        r.nodes.len(),
        r.classes.len(),
        if broken > 0 {
            format!(" — {broken} pointing at nothing")
        } else {
            String::new()
        }
    );
    for n in &r.nodes {
        for l in &n.links {
            let _ = writeln!(
                out,
                "  {} -[{}]-> {}{}",
                n.node,
                l.relationship,
                if l.resolved.is_empty() {
                    &l.target
                } else {
                    &l.resolved
                },
                if l.exists { "" } else { "  (missing)" }
            );
        }
    }
    out.trim_end().to_string()
}

/// Report the corpus graph: nodes, resolved edges, and the classes that license them.
pub fn graph(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let read = Corpus::open(&root);
    // Only the JSON report prints `review`, so only it walks the class files' history.
    let data = match format {
        crate::report::Format::Json => graph_data_reviewed(&read),
        crate::report::Format::Text => graph_data(&read),
    };
    crate::report::finish(&root, format, data, |r| println!("{}", render_graph(r)))
}

/// `yidam graph`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct GraphArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl GraphArgs {
    /// Run `yidam graph` as these arguments ask.
    pub fn run(self) -> Result<()> {
        graph(self.root.as_deref(), self.format.value)
    }
}

/// `yidam neighbors`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct NeighborsArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Node id, e.g. `concept/tailwater.yml` or `concept/tailwater`
    node: String,
    /// Maximum hops (default 1)
    #[arg(long, default_value_t = 1)]
    depth: usize,
    /// Follow links in only, at every hop: the nodes that point here, then what points at those
    #[arg(long = "in", conflicts_with = "outbound")]
    inbound: bool,
    /// Follow links out only, at every hop
    #[arg(long = "out")]
    outbound: bool,
    /// Follow only this relationship, at every hop. Repeatable: any one named is followed
    #[arg(long = "rel", value_name = "RELATIONSHIP")]
    relationships: Vec<String>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl NeighborsArgs {
    /// Run `yidam neighbors` as these arguments ask.
    pub fn run(self) -> Result<()> {
        use crate::cmd::query::lang::Dir;
        let direction = match (self.inbound, self.outbound) {
            (true, _) => Some(Dir::In),
            (_, true) => Some(Dir::Out),
            _ => None,
        };
        neighbors(
            self.root.as_deref(),
            &self.node,
            self.depth,
            &WalkFilter {
                direction,
                relationships: self.relationships,
            },
            self.format.value,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use tempfile::TempDir;

    fn corpus() -> (TempDir, PathBuf, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        let corpus = root.join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("concept")).unwrap();
        std::fs::create_dir_all(corpus.join("gauge")).unwrap();
        (tmp, root, corpus)
    }

    fn write(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
    }

    /// `../class/x.yml` and `class/x.yml` resolve to the same node, which is the rule
    /// `orphan_in` normalizes for and the reason a consumer must not resolve edges itself.
    #[test]
    fn an_edge_resolves_the_way_the_gate_resolves_it() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: ../gauge/g.yml\n    relationship: reads\n",
        );
        write(&corpus.join("gauge/g.yml"), "class: gauge\nlabel: G\n");

        let r = graph_data(&Corpus::open(&root));
        let a = r.nodes.iter().find(|n| n.node == "concept/a.yml").unwrap();
        assert_eq!(a.links[0].resolved, "gauge/g.yml");
        assert!(a.links[0].exists);
        // The raw text is kept, because that is what a consumer has to find in the file.
        assert_eq!(a.links[0].target, "../gauge/g.yml");
    }

    /// A root spelled with a `..` in it is the same corpus, and its links resolve as they do
    /// under the plain spelling (#1962). The resolved path is normalized and the corpus
    /// directory was not, so the strip failed and every `resolved` came back empty. Spelled as
    /// `<tmp>/up/..` here so no test has to change the process's working directory.
    #[test]
    fn a_root_spelled_with_a_dot_dot_resolves_its_links() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: ../gauge/g.yml\n    relationship: reads\n",
        );
        write(&corpus.join("gauge/g.yml"), "class: gauge\nlabel: G\n");
        std::fs::create_dir_all(root.join("up")).unwrap();

        let r = graph_data(&Corpus::open(&root.join("up/..")));
        let a = r.nodes.iter().find(|n| n.node == "concept/a.yml").unwrap();
        assert_eq!(a.links[0].resolved, "gauge/g.yml");
        assert!(a.links[0].exists);
    }

    #[test]
    fn an_edge_pointing_at_nothing_is_reported_as_such_and_still_resolves() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: ../gauge/gone.yml\n    relationship: reads\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let link = &r.nodes[0].links[0];
        assert!(!link.exists);
        // Resolved anyway: a consumer offering "create this node" needs to know where it
        // would go, and a blank would make a broken edge indistinguishable from an
        // unparseable one.
        assert_eq!(link.resolved, "gauge/gone.yml");
    }

    /// #1951: `\` is a separator in a target on every platform, as it is for the model. The
    /// link reaches `a/b/x.yml` and that file is there.
    #[test]
    fn a_backslash_target_is_read_as_the_model_reads_it() {
        let (_t, root, corpus) = corpus();
        std::fs::create_dir_all(corpus.join("concept/b")).unwrap();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: 'b\\x.yml'\n    relationship: reads\n",
        );
        write(&corpus.join("concept/b/x.yml"), "class: gauge\nlabel: X\n");
        let r = graph_data(&Corpus::open(&root));
        let a = r.nodes.iter().find(|n| n.node == "concept/a.yml").unwrap();
        assert_eq!(a.links[0].resolved, "concept/b/x.yml");
        assert!(a.links[0].exists);
    }

    /// The other side of #1951: a file whose name holds a `\` cannot be linked to. With
    /// nothing at the slashed path the link is missing, though the file is there; with
    /// something there, the link reaches that and not the file.
    #[cfg(unix)]
    #[test]
    fn a_file_named_with_a_backslash_is_not_what_a_backslash_target_reaches() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: 'b\\x.yml'\n    relationship: reads\n",
        );
        write(
            &corpus.join("concept/b\\x.yml"),
            "class: gauge\nlabel: Lit\n",
        );
        let link = |root: &Path| {
            let r = graph_data(&Corpus::open(root));
            let l = &r
                .nodes
                .iter()
                .find(|n| n.node == "concept/a.yml")
                .unwrap()
                .links[0];
            (l.resolved.clone(), l.exists)
        };
        assert_eq!(link(&root), ("concept/b/x.yml".to_string(), false));

        std::fs::create_dir_all(corpus.join("concept/b")).unwrap();
        write(&corpus.join("concept/b/x.yml"), "class: gauge\nlabel: X\n");
        assert_eq!(link(&root), ("concept/b/x.yml".to_string(), true));
    }

    /// A directory is not a node. `dangling_edge` tests `.exists()`; this tests `is_file()`,
    /// which is the same answer for every real target and the right one for `../gauge`.
    #[test]
    fn a_directory_is_not_a_target() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: ../gauge\n    relationship: reads\n",
        );
        assert!(!graph_data(&Corpus::open(&root)).nodes[0].links[0].exists);
    }

    #[test]
    fn a_class_carries_its_properties_and_edges() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\n\
             properties:\n  - name: datum\n    type: string\n    description: Which datum.\n\
             edges:\n  - relationship: reads\n    target: gauge\n    direction: out\n    \
             description: The concept reads a gauge.\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let c = &r.classes[0];
        assert_eq!(c.class, "concept");
        assert_eq!(c.properties[0].name, "datum");
        assert_eq!(c.edges[0].relationship, "reads");
        assert_eq!(c.edges[0].target, "gauge");
        assert_eq!(c.edges[0].direction, "out");
    }

    /// RFC-0071 §5 and RFC-0072 §5: a class's metrics, each with the unit it inherits, and an
    /// edge's bound reach the report as written.
    #[test]
    fn a_class_carries_its_metrics_and_its_edge_bounds() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("case_report.ont.yml"),
            "class: case_report\nlabel: Case report\ndescription: A report.\n\
             properties:\n  - name: cases\n    type: integer\n    unit: cases\n    \
             description: Cases.\n\
             \x20 - name: region\n    type: string\n    description: Where.\n\
             edges:\n  - relationship: reported-in\n    target: region\n    cardinality: one\n\
             \x20 - relationship: cites\n    target: source\n\
             metrics:\n  - name: total_cases\n    aggregate: sum\n    over: cases\n    \
             by: region\n    description: Cases per region.\n\
             \x20 - name: reports\n    aggregate: count\n    over: cases\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        assert_eq!(
            c["metrics"],
            serde_json::json!([
                {"name": "total_cases", "aggregate": "sum", "over": "cases", "by": "region",
                 "description": "Cases per region.", "unit": "cases"},
                {"name": "reports", "aggregate": "count", "over": "cases"},
            ]),
            "a count inherits no unit; a sum inherits its property's"
        );
        assert_eq!(c["edges"][0]["cardinality"], "one");
        assert!(
            c["edges"][1].get("cardinality").is_none(),
            "an edge that declares no bound has no key: {}",
            c["edges"][1]
        );
    }

    /// RFC-0076: a node's row carries the aliases the lint keeps — its own `aliases:`, then
    /// its class's `alias_properties:` — and a class carries its own. An entry the lint
    /// reports (here, one equal to the label, and one that is not a name) is not served.
    #[test]
    fn a_node_and_a_class_carry_their_aliases() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\n\
             aliases: [Notion, {name: idea, kind: former}]\n\
             alias_properties: [ticker]\n\
             properties:\n  - name: ticker\n    type: string\n    description: d\n",
        );
        write(
            &corpus.join("concept/uaw.yml"),
            "class: concept\nlabel: United Auto Workers\n\
             aliases:\n  - UAW\n  - {name: International Union UAW, kind: former}\n\
             \x20 - United Auto Workers\n  - 3\nproperties:\n  ticker: UAWX\n",
        );
        write(
            &corpus.join("concept/plain.yml"),
            "class: concept\nlabel: Plain\n",
        );

        let r = graph_data(&Corpus::open(&root));
        let row = |name: &str| {
            let n = r.nodes.iter().find(|n| n.node == name).unwrap();
            serde_json::to_value(n).unwrap()
        };
        assert_eq!(
            row("concept/uaw.yml")["aliases"],
            serde_json::json!([
                {"name": "UAW"},
                {"name": "International Union UAW", "kind": "former"},
                {"name": "UAWX"},
            ])
        );
        assert!(
            row("concept/plain.yml").get("aliases").is_none(),
            "a node with no aliases has no key"
        );
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        assert_eq!(
            c["aliases"],
            serde_json::json!([{"name": "Notion"}, {"name": "idea", "kind": "former"}])
        );
    }

    /// A class that declares neither serialises exactly as it did before either key existed.
    #[test]
    fn a_class_without_metrics_or_bounds_is_unchanged() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\n\
             edges:\n  - relationship: reads\n    target: gauge\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        assert_eq!(
            c,
            serde_json::json!({
                "class": "concept", "label": "Concept", "description": "A unit.",
                "properties": [],
                "edges": [{"relationship": "reads", "target": "gauge", "direction": "",
                           "description": ""}],
            })
        );
    }

    /// RFC-0071, Open questions 4: an entry is kept when it has a usable name, whether or not
    /// the lint reports it. One without a name, or not a mapping, is left out; a key of the
    /// wrong shape reads as absent, and so does a bound that is not a string (RFC-0072 §2).
    #[test]
    fn an_invalid_metric_with_a_name_is_kept_as_written() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("case_report.ont.yml"),
            "class: case_report\nlabel: Case report\ndescription: A report.\n\
             properties:\n  - name: share\n    type: number\n    unit: percent\n    \
             description: A share.\n\
             edges:\n  - relationship: cites\n    target: source\n    cardinality: several\n\
             \x20 - relationship: cites\n    target: report\n    cardinality: [one]\n\
             \x20 - relationship: cites\n    target: memo\n    cardinality: \"\"\n\
             metrics:\n  - name: total_share\n    aggregate: sum\n    over: share\n\
             \x20 - name: guess\n    aggregate: median\n    over: nothing\n    by: [region]\n\
             \x20 - name: blank_over\n    aggregate: sum\n    over: \"  \"\n    by: \" \"\n\
             \x20 - aggregate: count\n\
             \x20 - name: \"  \"\n    aggregate: count\n\
             \x20 - just a string\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        assert_eq!(
            c["metrics"],
            serde_json::json!([
                {"name": "total_share", "aggregate": "sum", "over": "share", "unit": "percent"},
                {"name": "guess", "aggregate": "median", "over": "nothing"},
                {"name": "blank_over", "aggregate": "sum"},
            ])
        );
        assert_eq!(c["edges"][0]["cardinality"], "several", "shown as written");
        assert!(c["edges"][1].get("cardinality").is_none(), "not a string");
        assert!(
            c["edges"][2].get("cardinality").is_none(),
            "an empty bound declares none, as `licensed_edges` reads it"
        );
    }

    /// An edge whose `target` is not a string is reported with the target as written, and
    /// carries its review: the derivation files it under the class reader's own reading, so
    /// `0x10` is not looked up as `16` (#2100).
    #[test]
    fn an_edge_whose_target_is_not_a_string_carries_its_review() {
        use crate::git::fixture::{git, git_out, init, write};
        let (_t, root, _corpus) = corpus();
        init(&root);
        write(
            &root,
            ".yidam/corpus/concept.ont.yml",
            "class: concept\nlabel: Concept\ndescription: Idea.\nedges:\n  \
             - relationship: counts\n    target: 42\n    direction: out\n  \
             - relationship: counts\n    target: 0x10\n    direction: out\n  \
             - relationship: affirms\n    target: true\n",
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "seed", "--no-gpg-sign"]);
        let seed = git_out(&root, &["rev-parse", "HEAD"]);

        let r = graph_data_reviewed(&Corpus::open(&root));
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        let edges = c["edges"].as_array().unwrap();
        let targets: Vec<&str> = edges.iter().filter_map(|e| e["target"].as_str()).collect();
        assert_eq!(targets, ["42", "0x10", "true"], "{c}");
        for e in edges {
            assert_eq!(
                e["review"],
                serde_json::json!({"state": "unattested", "commit": seed}),
                "{e}"
            );
        }
    }

    /// RFC-0078 §5: each class, property and edge carries the review history gives it, and a
    /// declaration history cannot speak for has no `review` key at all — absent, never null.
    #[test]
    fn a_declaration_carries_its_review_and_an_uncommitted_edit_has_none() {
        use crate::git::fixture::{git, git_out, init, write};
        const FILE: &str = ".yidam/corpus/concept.ont.yml";
        let class = |description: &str, a_says: &str, edge_says: &str| {
            format!(
                "class: concept\nlabel: Concept\ndescription: {description}\nproperties:\n  \
                 - name: a\n    type: string\n    description: {a_says}\nedges:\n  \
                 - relationship: sources-from\n    target: source\n    direction: out\n    \
                 description: {edge_says}\n"
            )
        };
        let (_t, root, _corpus) = corpus();
        init(&root);
        write(&root, FILE, &class("Idea.", "First.", "Drawn from."));
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "seed", "--no-gpg-sign"]);
        // A yidam tool rewrites the class's description, so the class reads `drafted`.
        write(
            &root,
            FILE,
            &class("A tool's idea.", "First.", "Drawn from."),
        );
        git(&root, &["add", "-A"]);
        git(
            &root,
            &[
                "commit",
                "-q",
                "-m",
                "tool",
                "--no-gpg-sign",
                "--author",
                "propose <propose@yidam>",
            ],
        );
        let tool = git_out(&root, &["rev-parse", "HEAD"]);
        // An ordinary commit rewrites the property, which reads `unattested`.
        write(
            &root,
            FILE,
            &class("A tool's idea.", "Second.", "Drawn from."),
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "person", "--no-gpg-sign"]);
        let person = git_out(&root, &["rev-parse", "HEAD"]);
        // An edit to the edge nobody has committed: no commit wrote those bytes.
        write(
            &root,
            FILE,
            &class("A tool's idea.", "Second.", "Edited, not saved."),
        );

        let r = graph_data_reviewed(&Corpus::open(&root));
        let c = serde_json::to_value(&r.classes[0]).unwrap();
        assert_eq!(
            c["review"],
            serde_json::json!({"state": "drafted", "commit": tool})
        );
        assert_eq!(
            c["properties"][0]["review"],
            serde_json::json!({"state": "unattested", "commit": person})
        );
        assert!(
            c["edges"][0].get("review").is_none(),
            "an uncommitted edit has no review key: {}",
            c["edges"][0]
        );
    }

    /// The distinction `missing-property` gates on has to survive into the report, or the
    /// claim `yidam schema` makes for `required` — "one declaration deciding both, so the
    /// editor and the gate cannot disagree" — is false along this route. It was.
    #[test]
    fn a_property_carries_whether_it_is_required() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\n\
             properties:\n  - name: parameter\n    type: string\n    required: true\n    \
             description: The one that gates.\n\
             \x20 - name: datum\n    type: string\n    description: The one that does not.\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let props = &r.classes[0].properties;
        assert!(
            props[0].required,
            "`required: true` did not reach the report"
        );
        assert!(
            !props[1].required,
            "a property that said nothing about being required was reported as required"
        );

        // Absent means false when *reading* the ontology, and present-and-false when
        // *writing* the report. A client is versioned independently of the binary, so an
        // absent field would be ambiguous between "optional" and "this binary is older than
        // the field" — and it is the second reading that produced a page claiming every
        // property in a corpus was optional.
        let json = serde_json::to_value(&r.classes[0]).expect("classes serialise");
        let emitted = &json["properties"][1];
        assert_eq!(
            emitted["required"],
            serde_json::json!(false),
            "an optional property must still carry `required: false`, so its presence \
             answers whether this binary reports requiredness at all"
        );
    }

    /// `required: false` and silence both serialise `required` as `false`, and
    /// `missing-property` treats them differently (#1055). `omission` is what keeps them
    /// apart in the report, so an editor does not label a licensed omission "reported" (#1155).
    #[test]
    fn a_property_carries_what_omitting_it_costs() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\n\
             properties:\n  - name: parameter\n    type: string\n    required: true\n    \
             description: Gates.\n\
             \x20 - name: datum\n    type: string\n    description: Nobody decided.\n\
             \x20 - name: note\n    type: string\n    required: false\n    \
             description: Licensed.\n",
        );
        let r = graph_data(&Corpus::open(&root));
        let json = serde_json::to_value(&r.classes[0]).expect("classes serialise");
        let omission: Vec<_> = json["properties"]
            .as_array()
            .expect("properties is an array")
            .iter()
            .map(|p| (p["name"].as_str().unwrap(), p["omission"].clone()))
            .collect();
        assert_eq!(
            omission,
            [
                ("parameter", serde_json::json!("gates")),
                ("datum", serde_json::json!("reported")),
                ("note", serde_json::json!("licensed")),
            ],
        );
        // The bool is unchanged for the clients that already read it, which is why it cannot
        // tell the last two apart.
        assert_eq!(json["properties"][2]["required"], serde_json::json!(false));
    }

    /// The filename governs when the field is absent — `graph-check` matches an instance's
    /// directory against `<class>.ont.yml`, not against the `class:` field.
    #[test]
    fn a_class_without_a_class_field_is_named_by_its_file() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("gauge.ont.yml"), "label: Gauge\n");
        assert_eq!(graph_data(&Corpus::open(&root)).classes[0].class, "gauge");
    }

    /// And it governs when the field is *present and different*, which is the behaviour
    /// #1116 changed: this route preferred the declared field and fell back to the stem.
    /// A consumer reads `class` to find the directory an instance of it lives in.
    #[test]
    fn a_class_declaring_another_name_is_still_named_by_its_file() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("gauge.ont.yml"),
            "class: measure\nlabel: Gauge\n",
        );
        let r = graph_data(&Corpus::open(&root));
        assert_eq!(r.classes[0].class, "gauge");
        assert_eq!(r.classes[0].label, "Gauge");
    }

    #[test]
    fn the_corpus_root_is_reported_so_nobody_has_to_hardcode_it() {
        let (_t, root, _corpus) = corpus();
        assert_eq!(graph_data(&Corpus::open(&root)).corpus_dir, ".yidam/corpus");
    }

    fn edge(from: &str, to: &str, rel: &str) -> (String, String, String) {
        (from.to_string(), to.to_string(), rel.to_string())
    }

    /// Undirected: half the interesting connections are inbound, which is why `orphan-in`
    /// exists at all.
    #[test]
    fn the_walk_goes_both_ways() {
        let edges = vec![edge("a", "b", "cites")];
        let from_b = walk_neighbors(&edges, "b", 1);
        assert_eq!(from_b.len(), 1);
        assert_eq!(from_b[0].id, "a");
        assert_eq!(from_b[0].direction, "in");
        assert_eq!(walk_neighbors(&edges, "a", 1)[0].direction, "out");
    }

    /// Each node once, at its *shortest* hop. A node reachable at 1 and 2 is a 1.
    #[test]
    fn a_node_is_reported_once_at_its_shortest_distance() {
        let edges = vec![
            edge("a", "b", "x"),
            edge("b", "c", "y"),
            edge("a", "c", "z"),
        ];
        let found = walk_neighbors(&edges, "a", 2);
        assert_eq!(found.len(), 2);
        assert_eq!(found.iter().find(|n| n.id == "c").unwrap().depth, 1);
    }

    /// Nearest first; at one distance, a node's links out before its links in, each in the order
    /// the corpus writes them and not by id.
    #[test]
    fn neighbors_come_in_the_order_the_corpus_writes_their_links() {
        let edges = vec![
            edge("y", "a", "in-first"),
            edge("a", "z", "out-first"),
            edge("b", "a", "in-second"),
            edge("a", "c", "out-second"),
            edge("z", "d", "far"),
        ];
        let found = walk_neighbors(&edges, "a", 2);
        let ids: Vec<&str> = found.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["z", "c", "y", "b", "d"]);
    }

    #[test]
    fn a_cycle_terminates() {
        let edges = vec![edge("a", "b", "x"), edge("b", "a", "y")];
        assert_eq!(walk_neighbors(&edges, "a", 9).len(), 1);
    }

    #[test]
    fn depth_bounds_the_walk() {
        let edges = vec![edge("a", "b", "x"), edge("b", "c", "y")];
        assert_eq!(walk_neighbors(&edges, "a", 1).len(), 1);
        assert_eq!(walk_neighbors(&edges, "a", 2).len(), 2);
    }

    /// A target that is not a corpus node — an `.ont.yml`, or a broken edge — is still
    /// reached. Dropping it would make a neighbourhood disagree with the graph it came from.
    #[test]
    fn a_reached_non_node_is_reported_as_one() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\nlinks:\n  - target: ../concept.ont.yml\n    relationship: instance-of\n",
        );
        write(
            &corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\n",
        );
        let g = graph_data(&Corpus::open(&root));
        let r = neighbors_data(&g, &[], "concept/a", 1, &WalkFilter::default());
        assert_eq!(r.node, "concept/a.yml", "a bare id resolves");
        assert_eq!(r.neighbors.len(), 1);
        assert_eq!(r.neighbors[0].node, "concept.ont.yml");
        assert!(!r.neighbors[0].is_node);
    }

    /// The report of a miss is empty, and its prose is `query --paths`'s refusal (#1956).
    #[test]
    fn an_unknown_node_is_an_empty_report_rendered_as_a_refusal() {
        let (_t, root, _corpus) = corpus();
        let g = graph_data(&Corpus::open(&root));
        let r = neighbors_data(&g, &[], "nowhere/at-all", 1, &WalkFilter::default());
        assert!(r.node.is_empty());
        assert_eq!(
            render_neighbors(&r, "nowhere/at-all"),
            "rejected (unknown-node): `nowhere/at-all` names no node in this corpus — write it \
             as `class/name`, the id `yidam query` prints"
        );
    }

    #[test]
    fn an_empty_corpus_says_so() {
        let (_t, root, _corpus) = corpus();
        assert!(render_graph(&graph_data(&Corpus::open(&root))).contains("Empty corpus"));
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{GraphArgs, NeighborsArgs};

    #[derive(Parser)]
    struct GraphArgsHarness {
        #[command(flatten)]
        args: GraphArgs,
    }

    fn graph_args(argv: &[&str]) -> Result<GraphArgs, clap::Error> {
        GraphArgsHarness::try_parse_from(std::iter::once("graph").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn graph_bare_reads_here_as_text() {
        let a = graph_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn graph_flags_land_in_their_own_fields() {
        let a = graph_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn graph_refuses_a_format_it_does_not_have() {
        let e = graph_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[derive(Parser)]
    struct NeighborsArgsHarness {
        #[command(flatten)]
        args: NeighborsArgs,
    }

    fn neighbors_args(argv: &[&str]) -> Result<NeighborsArgs, clap::Error> {
        NeighborsArgsHarness::try_parse_from(
            std::iter::once("neighbors").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn neighbors_of_a_node_reads_here_one_hop_as_text() {
        let a = neighbors_args(&["concept/tailwater"]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert_eq!(a.node, "concept/tailwater");
        assert_eq!(a.depth, 1);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn neighbors_flags_land_in_their_own_fields() {
        let a = neighbors_args(&[
            "--depth",
            "3",
            "concept/tailwater",
            "--format",
            "json",
            "--root",
            "there",
        ])
        .unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert_eq!(a.node, "concept/tailwater");
        assert_eq!(a.depth, 3);
        assert!(a.format.value.is_json());
    }

    #[test]
    fn neighbors_directions_and_relationships_land_in_their_own_fields() {
        let bare = neighbors_args(&["concept/tailwater"]).unwrap();
        assert!(!bare.inbound && !bare.outbound && bare.relationships.is_empty());
        let a = neighbors_args(&["concept/a", "--in", "--rel", "cites", "--rel", "refines"]);
        let a = a.unwrap();
        assert!(a.inbound && !a.outbound);
        assert_eq!(a.relationships, ["cites", "refines"]);
        assert!(neighbors_args(&["concept/a", "--out"]).unwrap().outbound);
        let e = neighbors_args(&["concept/a", "--in", "--out"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn neighbors_needs_a_node() {
        let e = neighbors_args(&[]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn neighbors_refuses_a_depth_that_is_not_a_count() {
        let e = neighbors_args(&["concept/tailwater", "--depth", "many"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::ValueValidation);
    }

    #[test]
    fn neighbors_refuses_a_format_it_does_not_have() {
        let e = neighbors_args(&["concept/tailwater", "--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
