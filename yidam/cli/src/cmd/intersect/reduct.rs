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
//! RFC-0079 Phase 4 reads the same reduct for `measures`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value as Json};

use super::{class_of, node_id, Direction, Edges, Layer, Node, RoleFile};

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
}

/// A node id's token under `seed`.
pub(super) fn token(seed: &str, id: &str) -> String {
    let digest = crate::deps::sha256_hex(format!("{seed}\0{id}").as_bytes());
    digest[..TOKEN_WIDTH].to_string()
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
    let role_class: Vec<Option<&str>> = view
        .nodes
        .iter()
        .map(|n| layer.role_class_of(&class_of(n)))
        .collect();

    let mut entries: BTreeMap<usize, Entry> = BTreeMap::new();
    for (i, node) in view.nodes.iter().enumerate() {
        let Some(rc) = role_class[i] else { continue };
        let sc = class_of(node);
        let mut properties = serde_json::Map::new();
        if let Some(decl) = role.classes.get(rc) {
            for role_prop in decl.properties.keys() {
                let Some(subject_prop) = layer.property(rc, &sc, role_prop) else {
                    continue;
                };
                let Some(value) =
                    node.inst.properties.as_ref().and_then(|m| {
                        m.get(yidam_core::yaml::Value::String(subject_prop.to_string()))
                    })
                else {
                    continue;
                };
                if matches!(value, yidam_core::yaml::Value::Null) {
                    continue;
                }
                let value = serde_json::to_value(value).map_err(|e| {
                    format!(
                        "`{}` holds a `{subject_prop}` that is not JSON: {e}",
                        node_id(node, view.corpus_dir)
                    )
                })?;
                properties.insert(role_prop.clone(), value);
            }
        }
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
            for (role_rel, binding) in &layer.relationships {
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
    for (author, role_rel, target) in links {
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
    use crate::cmd::intersect::RelBinding;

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
            corpus: "rules".into(),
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
}
