//! The reduct: the subject as a rule sees it (RFC-0079 §5).
//!
//! A `judges` module is handed a document, not the corpus. Only what the binding bound is in
//! it, and it is spelled in the role's own words: each bound node under its role class, each
//! bound property under its role name, and each link over a bound relationship, written on
//! the node at the role's authoring end. A node's id is replaced by a token, so a rule cannot
//! read the subject's file names and cannot rank nodes by them. A node of a class the binding
//! does not bind is not in the document at all. Neither is a label, a description, a link's
//! target path or a reference, so no rule can read the subject's prose.
//!
//! The token is the first 16 hex digits of a SHA-256 over a seed and the node id. The seed is
//! one of [`SEEDS`], and the law of §8 builds the same reduct under both, and in both
//! [`Order`]s. A rule whose answer moves when only the tokens or only the order moved was
//! reading the encoding, not the subject. That is what makes the encoding safe to choose:
//! nothing may depend on it, and the law checks that nothing does.
//!
//! The document's JSON objects are key-sorted when serialised, so the order of a node's
//! properties is fixed by the serialisation and is not one of the things [`Order`] varies.
//! What it varies is every list: the nodes, each node's links, and `selected`.
//!
//! A `measures` script reads the same reduct, as the value its entry point is applied to:
//! [`Reduct::to_corpus`] writes these nodes and nothing more.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value as Json};

use super::binding::Layer;
use super::decl::RoleFile;
use super::maps::Direction;
use super::opened::node_id;
#[cfg(feature = "calculators-gluon")]
use super::report::ParameterRow;
use crate::cmd::lint::checks::class_of;
use crate::corpus::{Edges, Node};

/// The two seeds a reduct's tokens are drawn from. The first is the baseline, the second is
/// the `tokens` variation of the law.
pub(super) const SEEDS: [&str; 2] = ["yidam-reduct-1", "yidam-reduct-2"];

/// How many hex digits of the digest a token keeps.
const TOKEN_WIDTH: usize = 16;

/// The order every list of a reduct is written in, by token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    /// Ascending: the baseline.
    First,
    /// Descending: the `order` variation of the law.
    Second,
}

/// A corpus as one evaluation reads it: the nodes, their resolved links, and the prefix a
/// node's `rel` carries before its id.
#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    pub nodes: &'a [Node],
    pub edges: &'a Edges,
    pub corpus_dir: &'a str,
}

/// One node of a reduct.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    token: String,
    class: String,
    properties: serde_json::Map<String, Json>,
    /// `(role relationship, target token)`.
    links: Vec<(String, String)>,
}

/// The document a `judges` module reads, and the way back from its tokens to node ids.
#[derive(Debug)]
pub(super) struct Reduct {
    nodes: Vec<Entry>,
    selected: Vec<String>,
    /// Token → node id (`class/name`, as the report spells it).
    pub ids: BTreeMap<String, String>,
}

impl Reduct {
    /// The tokens of the nodes the norm selected.
    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    /// The document as the rule's `input`.
    pub fn to_json(&self) -> Json {
        json!({
            "selected": self.selected,
            "nodes": self.nodes.iter().map(|n| json!({
                "id": n.token,
                "class": n.class,
                "properties": n.properties,
                "links": n.links.iter().map(|(relationship, to)| json!({
                    "relationship": relationship,
                    "to": to,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The document as the `Corpus` a `measures` script is applied to (RFC-0079 §7).
    ///
    /// The same nodes [`Self::to_json`] writes, in the same order, in the record RFC-0042's
    /// arm already reads: a node's `id` is its token, its `class` the role class, and a link's
    /// `resolved` the token it lands on. A label, a description, a link's written target and a
    /// reference are empty, because the reduct holds none. The selection arrives as
    /// `signals`: one row per selected token, carrying `selected = true` and then each of
    /// the norm's `parameters` (RFC-0087 §3), an integer as `Int` and a decimal as `Number`.
    #[cfg(feature = "calculators-gluon")]
    pub fn to_corpus(
        &self,
        role: &RoleFile,
        parameters: &[ParameterRow],
    ) -> crate::gluon_arm::marshal::Corpus {
        use crate::gluon_arm::marshal;
        marshal::Corpus {
            nodes: self
                .nodes
                .iter()
                .map(|n| marshal::NodeView {
                    id: n.token.clone(),
                    class: n.class.clone(),
                    label: String::new(),
                    description: String::new(),
                    properties: n
                        .properties
                        .iter()
                        .map(|(key, value)| marshal::Property {
                            key: key.clone(),
                            value: marshal::signal_read(value),
                        })
                        .collect(),
                    links: n
                        .links
                        .iter()
                        .map(|(relationship, to)| marshal::Link {
                            target: String::new(),
                            relationship: relationship.clone(),
                            resolved: Some(to.clone()),
                        })
                        .collect(),
                    references: Vec::new(),
                    malformed: false,
                })
                .collect(),
            // The role's classes, which are the rule corpus's own words and not the subject's.
            classes: role
                .classes
                .iter()
                .map(|(name, decl)| marshal::ClassView {
                    name: name.clone(),
                    description: decl.description.clone(),
                    properties: decl
                        .properties
                        .iter()
                        .map(|(name, p)| marshal::ClassProperty {
                            name: name.clone(),
                            kind: p.r#type.clone(),
                            required: false,
                            prose: false,
                        })
                        .collect(),
                })
                .collect(),
            signals: self
                .selected
                .iter()
                .map(|t| marshal::Row {
                    node: t.clone(),
                    values: std::iter::once(marshal::Signal {
                        name: super::decl::SELECTED.to_string(),
                        value: marshal::Value::Flag(true),
                    })
                    .chain(parameters.iter().map(|p| marshal::Signal {
                        name: p.name.clone(),
                        value: marshal::signal_read(&p.value),
                    }))
                    .collect(),
                })
                .collect(),
        }
    }
}

/// A node id's token under `seed`.
pub(super) fn token(seed: &str, id: &str) -> String {
    let digest = crate::deps::sha256_hex(format!("{seed}\0{id}").as_bytes());
    digest[..TOKEN_WIDTH].to_string()
}

/// Each node's role class under `layer`, where the binding puts its class under one.
pub(super) fn role_classes<'a>(view: View<'_>, layer: &'a Layer) -> Vec<Option<&'a str>> {
    view.nodes
        .iter()
        .map(|n| layer.maps.role_class_of(&class_of(n)))
        .collect()
}

/// A node's bound properties, each under the role's name for it: what the reduct holds of a
/// node besides its class and its links. A property the binding does not map, a mapped
/// property the node does not carry, and a null are not in it.
pub(super) fn properties(
    node: &Node,
    role_class: &str,
    layer: &Layer,
    role: &RoleFile,
    corpus_dir: &str,
) -> std::result::Result<serde_json::Map<String, Json>, String> {
    let sc = class_of(node);
    let mut properties = serde_json::Map::new();
    if let Some(decl) = role.classes.get(role_class) {
        for role_prop in decl.properties.keys() {
            let Some(subject_prop) = layer.maps.property(role_class, &sc, role_prop) else {
                continue;
            };
            let Some(value) = node
                .inst
                .properties
                .as_ref()
                .and_then(|m| m.get(yidam_core::yaml::Value::String(subject_prop.to_string())))
            else {
                continue;
            };
            if matches!(value, yidam_core::yaml::Value::Null) {
                continue;
            }
            let value = serde_json::to_value(value).map_err(|e| {
                format!(
                    "`{}` holds a `{subject_prop}` that is not JSON: {e}",
                    node_id(node, corpus_dir)
                )
            })?;
            properties.insert(role_prop.clone(), value);
        }
    }
    Ok(properties)
}

/// The links `layer` keeps, as `(authoring node, role relationship, target node)` by index:
/// a link over a bound relationship, between two bound nodes, re-homed to the role's
/// authoring end. `role_class` is [`role_classes`] of the same view.
pub(super) fn links(
    view: View<'_>,
    layer: &Layer,
    role: &RoleFile,
    role_class: &[Option<&str>],
) -> Vec<(usize, String, usize)> {
    let mut links: Vec<(usize, String, usize)> = Vec::new();
    for (i, node) in view.nodes.iter().enumerate() {
        let Some(from_rc) = role_class[i] else {
            continue;
        };
        for (edge, t) in view.edges.instance_links(i) {
            let Some(to_rc) = role_class[t] else { continue };
            let Some(written) = edge.written_as(node).relationship.as_deref() else {
                continue;
            };
            for (role_rel, binding) in &layer.maps.relationships {
                if binding.relationship != written {
                    continue;
                }
                let Some(decl) = role.relationships.get(role_rel) else {
                    continue;
                };
                match binding.direction {
                    Direction::Same if from_rc == decl.from && to_rc == decl.to => {
                        links.push((i, role_rel.clone(), t));
                    }
                    Direction::Reversed if from_rc == decl.to && to_rc == decl.from => {
                        links.push((t, role_rel.clone(), i));
                    }
                    _ => {}
                }
            }
        }
    }
    links
}

/// Build the reduct of `view` through `layer`, for a norm that selected `selected`.
///
/// `Err` is two ids under one token: so unlikely at 64 bits that it is not handled, only
/// refused, and the caller writes it as a rule failure rather than hand a rule a document in
/// which two nodes are one.
pub(super) fn build(
    view: View<'_>,
    layer: &Layer,
    role: &RoleFile,
    selected: &BTreeSet<String>,
    seed: &str,
    order: Order,
) -> std::result::Result<Reduct, String> {
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let mut claim = |id: &str| -> std::result::Result<String, String> {
        let t = token(seed, id);
        match ids.insert(t.clone(), id.to_string()) {
            Some(other) if other != id => Err(format!(
                "`{other}` and `{id}` share the token {t}, so the reduct cannot tell them apart"
            )),
            _ => Ok(t),
        }
    };

    // Each node's role class, where the binding puts its class under one.
    let role_class = role_classes(view, layer);

    let mut entries: BTreeMap<usize, Entry> = BTreeMap::new();
    for (i, node) in view.nodes.iter().enumerate() {
        let Some(rc) = role_class[i] else { continue };
        let properties = properties(node, rc, layer, role, view.corpus_dir)?;
        entries.insert(
            i,
            Entry {
                token: claim(&node_id(node, view.corpus_dir))?,
                class: rc.to_string(),
                properties,
                links: Vec::new(),
            },
        );
    }

    // Links, re-homed to the role's authoring end.
    for (author, role_rel, target) in links(view, layer, role, &role_class) {
        let Some(to) = entries.get(&target).map(|e| e.token.clone()) else {
            continue;
        };
        if let Some(entry) = entries.get_mut(&author) {
            entry.links.push((role_rel, to));
        }
    }

    let mut selected_tokens = Vec::new();
    for id in selected {
        selected_tokens.push(claim(id)?);
    }

    let mut nodes: Vec<Entry> = entries.into_values().collect();
    for n in &mut nodes {
        n.links.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        n.links.dedup();
    }
    nodes.sort_by(|a, b| a.token.cmp(&b.token));
    selected_tokens.sort();
    selected_tokens.dedup();
    if order == Order::Second {
        nodes.reverse();
        for n in &mut nodes {
            n.links.reverse();
        }
        selected_tokens.reverse();
    }

    Ok(Reduct {
        nodes,
        selected: selected_tokens,
        ids,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::cmd::intersect::maps::{Maps, RelBinding};

    fn node(rel: &str, text: &str) -> Node {
        Node::parse(PathBuf::from("/s").join(rel), rel, text.to_string())
    }

    /// A role of `holder` (with `kind`) and `thing`, and `owns` from holder to thing.
    fn role() -> RoleFile {
        toml::from_str(
            r#"
            [norms]
            class = "norm"
            selects = "selects"
            [classes.holder.properties.kind]
            type = "string"
            [classes.thing]
            [relationships.owns]
            from = "holder"
            to = "thing"
            "#,
        )
        .expect("the role parses")
    }

    /// `holder` is `person` (kind = role), `thing` is `asset`; `owns` is `held-by` reversed.
    fn layer() -> Layer {
        Layer {
            name: "rules".into(),
            maps: Maps {
                classes: BTreeMap::from([
                    ("holder".into(), vec!["person".into()]),
                    ("thing".into(), vec!["asset".into()]),
                ]),
                properties: BTreeMap::from([(
                    "holder".into(),
                    BTreeMap::from([(
                        "person".into(),
                        BTreeMap::from([("kind".into(), "role".into())]),
                    )]),
                )]),
                relationships: BTreeMap::from([(
                    "owns".into(),
                    RelBinding {
                        relationship: "held-by".into(),
                        direction: Direction::Reversed,
                    },
                )]),
            },
        }
    }

    fn corpus() -> Vec<Node> {
        vec![
            node(
                "corpus/person/ada.yml",
                "class: person\nlabel: Ada Lovelace\ndescription: secret prose\n\
                 properties:\n  role: owner\n  age: 36\n",
            ),
            node(
                "corpus/asset/mill.yml",
                "class: asset\nlabel: The Mill\nproperties:\n  value: 3\nlinks:\n  \
                 - target: ../person/ada.yml\n    relationship: held-by\n  \
                 - target: ../memo/m.yml\n    relationship: noted-in\n  \
                 - target: ../person/ada.yml\n    relationship: admired-by\n",
            ),
            node(
                "corpus/memo/m.yml",
                "class: memo\nlinks:\n  - target: ../asset/mill.yml\n    relationship: about\n",
            ),
        ]
    }

    fn reduct(seed: &str, order: Order) -> (Reduct, Json) {
        let nodes = corpus();
        let edges = Edges::build(&nodes);
        let view = View {
            nodes: &nodes,
            edges: &edges,
            corpus_dir: "corpus",
        };
        let selected = BTreeSet::from(["asset/mill".to_string()]);
        let r = build(view, &layer(), &role(), &selected, seed, order).expect("builds");
        let j = r.to_json();
        (r, j)
    }

    #[test]
    fn a_bound_node_is_spelled_in_the_role_and_nothing_else_is_written() {
        let (r, j) = reduct(SEEDS[0], Order::First);
        let ada = token(SEEDS[0], "person/ada");
        let mill = token(SEEDS[0], "asset/mill");
        assert_eq!(r.ids.get(&ada).map(String::as_str), Some("person/ada"));
        assert_eq!(j["selected"], json!([mill]));
        let nodes = j["nodes"].as_array().expect("nodes");
        // The memo's class is bound to nothing, so it is absent.
        assert_eq!(nodes.len(), 2);
        let holder = nodes
            .iter()
            .find(|n| n["id"] == json!(ada))
            .expect("ada is in it");
        assert_eq!(holder["class"], "holder");
        // `role` under its role name; `age` bound to nothing, so absent.
        assert_eq!(holder["properties"], json!({"kind": "owner"}));
        let text = j.to_string();
        for leaked in ["Ada", "Mill", "secret", "mill", "person", "asset", ".yml"] {
            assert!(!text.contains(leaked), "{leaked} leaked into {text}");
        }
    }

    #[test]
    fn a_reversed_link_is_rehomed_to_the_authoring_end_and_an_unbound_one_is_dropped() {
        let (_, j) = reduct(SEEDS[0], Order::First);
        let ada = token(SEEDS[0], "person/ada");
        let mill = token(SEEDS[0], "asset/mill");
        let nodes = j["nodes"].as_array().expect("nodes");
        let get = |t: &str| nodes.iter().find(|n| n["id"] == json!(t)).expect("node");
        // The subject wrote `mill held-by ada`; the role reads `ada owns mill`.
        assert_eq!(
            get(&ada)["links"],
            json!([{"relationship": "owns", "to": mill}])
        );
        // `noted-in` lands on an unbound node and `admired-by` is bound to nothing.
        assert_eq!(get(&mill)["links"], json!([]));
    }

    #[test]
    fn a_token_is_sixteen_hex_digits_and_moves_with_the_seed() {
        let t = token(SEEDS[0], "person/ada");
        assert_eq!(t.len(), TOKEN_WIDTH);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(t, token(SEEDS[1], "person/ada"));
        let (a, _) = reduct(SEEDS[0], Order::First);
        let (b, _) = reduct(SEEDS[1], Order::First);
        let ids = |r: &Reduct| r.ids.values().cloned().collect::<BTreeSet<_>>();
        assert_eq!(ids(&a), ids(&b));
        assert!(a.ids.keys().all(|k| !b.ids.contains_key(k)));
    }

    #[test]
    fn the_second_order_reverses_every_list_and_changes_nothing_else() {
        let (_, first) = reduct(SEEDS[0], Order::First);
        let (_, second) = reduct(SEEDS[0], Order::Second);
        let mut a = first["nodes"].as_array().expect("nodes").clone();
        let b = second["nodes"].as_array().expect("nodes").clone();
        assert_ne!(a, b);
        a.reverse();
        assert_eq!(a, b);
    }

    #[test]
    fn the_identity_layer_reads_a_role_vocabulary_corpus_as_written() {
        let role = role();
        let nodes = vec![
            node(
                "corpus/holder/h.yml",
                "class: holder\nproperties:\n  kind: owner\nlinks:\n  \
                 - target: ../thing/t.yml\n    relationship: owns\n",
            ),
            node("corpus/thing/t.yml", "class: thing\n"),
        ];
        let edges = Edges::build(&nodes);
        let view = View {
            nodes: &nodes,
            edges: &edges,
            corpus_dir: "corpus",
        };
        let r = build(
            view,
            &Layer::identity(&role),
            &role,
            &BTreeSet::new(),
            SEEDS[0],
            Order::First,
        )
        .expect("builds");
        let j = r.to_json();
        let h = token(SEEDS[0], "holder/h");
        let t = token(SEEDS[0], "thing/t");
        let holder = j["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .find(|n| n["id"] == json!(h))
            .expect("h")
            .clone();
        assert_eq!(holder["properties"], json!({"kind": "owner"}));
        assert_eq!(holder["links"], json!([{"relationship": "owns", "to": t}]));
    }

    /// The `Corpus` a measure reads is the document a judge reads: the same nodes in the
    /// same order, and nothing the JSON form leaves out.
    #[cfg(feature = "calculators-gluon")]
    #[test]
    fn the_corpus_a_measure_reads_is_the_document_a_judge_reads() {
        use crate::gluon_arm::marshal::Value;

        for order in [Order::First, Order::Second] {
            let (r, j) = reduct(SEEDS[0], order);
            let c = r.to_corpus(&role(), &[]);
            let nodes = j["nodes"].as_array().expect("nodes");
            assert_eq!(c.nodes.len(), nodes.len());
            for (view, json) in c.nodes.iter().zip(nodes) {
                assert_eq!(json["id"], json!(view.id));
                assert_eq!(json["class"], json!(view.class));
                let properties: Vec<(&str, &Value)> = view
                    .properties
                    .iter()
                    .map(|p| (p.key.as_str(), &p.value))
                    .collect();
                let written: Vec<(&str, Value)> = json["properties"]
                    .as_object()
                    .expect("properties")
                    .iter()
                    .map(|(k, v)| (k.as_str(), Value::Text(v.as_str().expect("text").into())))
                    .collect();
                assert_eq!(
                    properties,
                    written.iter().map(|(k, v)| (*k, v)).collect::<Vec<_>>()
                );
                let links: Vec<Json> = view
                    .links
                    .iter()
                    .map(|l| {
                        // The reduct holds no written target, so a link is its resolved end.
                        assert_eq!(l.target, "");
                        json!({"relationship": l.relationship, "to": l.resolved})
                    })
                    .collect();
                assert_eq!(json["links"], json!(links));
                assert_eq!(view.label, "");
                assert_eq!(view.description, "");
                assert!(view.references.is_empty());
                assert!(!view.malformed);
            }
            let classes: Vec<&str> = c.classes.iter().map(|k| k.name.as_str()).collect();
            assert_eq!(classes, ["holder", "thing"]);
        }
    }

    /// The selection and the norm's parameters reach a measure as `signals`, and as nothing
    /// else: each selected token's row carries `selected` and then each parameter, an integer
    /// as `Int` and a decimal as `Number` (RFC-0087 §3).
    #[cfg(feature = "calculators-gluon")]
    #[test]
    fn the_signals_a_measure_reads_are_exactly_the_selection_and_the_parameters() {
        use crate::cmd::intersect::report::ParameterRow;
        use crate::gluon_arm::marshal::Value;

        let parameters = [
            ParameterRow {
                name: "ceiling".to_string(),
                value: json!(5),
            },
            ParameterRow {
                name: "rate".to_string(),
                value: json!(1.5),
            },
        ];
        let (r, _) = reduct(SEEDS[0], Order::First);
        for (passed, expected) in [
            (&parameters[..0], vec![("selected", Value::Flag(true))]),
            (
                &parameters[..],
                vec![
                    ("selected", Value::Flag(true)),
                    ("ceiling", Value::Int(5)),
                    ("rate", Value::Number(1.5)),
                ],
            ),
        ] {
            let c = r.to_corpus(&role(), passed);
            let rows: Vec<&str> = c.signals.iter().map(|row| row.node.as_str()).collect();
            assert_eq!(rows, r.selected());
            assert_eq!(rows, [token(SEEDS[0], "asset/mill")]);
            for row in &c.signals {
                let said: Vec<(&str, Value)> = row
                    .values
                    .iter()
                    .map(|v| (v.name.as_str(), v.value.clone()))
                    .collect();
                assert_eq!(said, expected);
            }
        }
    }
}
