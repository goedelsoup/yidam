//! The corpus an exported web page shows, as the data the page reads (#2659).
//!
//! The page used to read the bundle's YAML itself, one `key: value` line at a time. A block
//! description came out as `|`, no property came out at all, and nothing here could notice: the
//! reader was a second one, in JavaScript, with no test. So the page reads what the CLI has
//! already read. Nodes, their claims and their resolved edges come from [`Corpus`] and
//! [`crate::claims`], and a catalog entry from the same walk `lint` grades.
//!
//! **This publishes the catalog.** No other part of the page did, and `--format bundle` still
//! does not. Whatever decides if a corpus may be exported has to count `.yidam/catalog` among
//! what a web export is built from.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{json, Map, Value};
use yidam_core::yaml;

use crate::claims::{claims_in_node, has_open_claim, ClaimFields};
use crate::corpus::{Corpus, Edge, Node, NodeId, Source};
use crate::parse::{frontmatter_body, split_frontmatter};

/// Everything the page shows about `corpus`: `{ nodes, sources }`.
pub(crate) fn page_data(corpus: &Corpus) -> Value {
    let claim_fields = ClaimFields::from_classes(corpus.classes());
    let sources: HashMap<PathBuf, String> = corpus
        .sources()
        .iter()
        .map(|s| (crate::corpus::normalize(&s.path), source_id(s)))
        .collect();
    let classes = crate::cmd::lint::checks::classes_by_name(corpus.classes());
    let nodes: Vec<Value> = corpus
        .nodes()
        .iter()
        .enumerate()
        .map(|(i, n)| {
            node(
                corpus,
                &classes,
                n,
                corpus.edges().out(i),
                &claim_fields,
                &sources,
            )
        })
        .collect();
    let sources: Vec<Value> = corpus.sources().iter().map(source).collect();
    json!({ "nodes": nodes, "sources": sources })
}

fn id_of(node: &Node) -> String {
    NodeId::of_rel(&node.rel).map_or_else(|| node.rel.clone(), NodeId::into_string)
}

fn node(
    corpus: &Corpus,
    classes: &HashMap<&str, &crate::corpus::Class>,
    node: &Node,
    edges: &[Edge],
    claim_fields: &ClaimFields,
    sources: &HashMap<PathBuf, String>,
) -> Value {
    let id = id_of(node);
    let class = id.split('/').next().unwrap_or_default().to_string();
    let label = node.inst.label.clone().unwrap_or_default();
    let doc = yaml::from_str::<yaml::Value>(node.prose()).unwrap_or(yaml::Value::Null);
    let declared = classes.get(class.as_str()).copied();
    let fields = claim_fields.for_class(&class);

    let properties: Vec<Value> = entries(doc.get("properties"), &[])
        .into_iter()
        .map(|mut p| {
            let kind = declared
                .and_then(|c| c.properties.iter().find(|d| p["name"] == d.name.as_str()))
                .map(|d| d.r#type.clone());
            p["type"] = json!(kind);
            p
        })
        .collect();
    let links: Vec<Value> = edges
        .iter()
        .map(|e| {
            let written = doc.get("links").and_then(|l| l.get(e.index));
            link(corpus, node, e, written, sources)
        })
        .collect();

    json!({
        "id": id,
        "class": class,
        "label": label,
        "description": node.inst.description,
        "properties": properties,
        // What the node says beyond the fields named here, so that nothing is hidden.
        "fields": entries(Some(&doc), &["class", "label", "description", "properties", "links"]),
        "claims": claims_in_node(node.prose(), fields),
        "open": has_open_claim(&label, node.prose(), fields),
        "links": links,
        "text": node.text,
        "malformed": node.malformed,
    })
}

/// One edge: its relationship, and what its target is once resolved.
///
/// `kind` says where `target` leads: another `node`, a catalog `source`, the `class` file every
/// node points at, or somewhere the page has nothing for, which keeps the target as written.
fn link(
    corpus: &Corpus,
    from: &Node,
    edge: &Edge,
    written: Option<&yaml::Value>,
    sources: &HashMap<PathBuf, String>,
) -> Value {
    let entry = edge.written_as(from);
    let class_file = || {
        let dir = crate::corpus::normalize(corpus.dir());
        let rel = crate::paths::slash(edge.resolved.strip_prefix(dir).ok()?);
        rel.strip_suffix(".ont.yml").map(str::to_string)
    };
    let (kind, target) = if let Some(to) = edge.to {
        ("node", id_of(&corpus.nodes()[to]))
    } else if let Some(id) = sources.get(&edge.resolved) {
        ("source", id.clone())
    } else if let Some(class) = class_file() {
        ("class", class)
    } else {
        ("other", entry.target.clone().unwrap_or_default())
    };
    json!({
        "relationship": entry.relationship,
        "kind": kind,
        "target": target,
        "fields": entries(written, &["target", "relationship"]),
    })
}

fn source_id(source: &Source) -> String {
    let name = source.path.file_name().unwrap_or_default();
    format!("catalog/{}", name.to_string_lossy())
}

fn source(source: &Source) -> Value {
    let header = split_frontmatter(source.text.trim_start())
        .ok()
        .flatten()
        .and_then(|s| yaml::from_str::<yaml::Value>(s.yaml).ok())
        .unwrap_or(yaml::Value::Null);
    let id = source_id(source);
    let stem = id.trim_start_matches("catalog/").trim_end_matches(".md");
    let text = |key: &str| header.get(key).and_then(yaml::Value::as_str);
    json!({
        "id": id,
        "label": text("name").unwrap_or(stem),
        "description": text("description"),
        "fields": entries(Some(&header), &["name", "description"]),
        "body": frontmatter_body(&source.text),
        "text": source.text,
        "malformed": source.malformed,
    })
}

/// A mapping's entries as `{ name, value }`, in the order they were written, without `skip`.
///
/// A list and not an object, because the order is the author's and a JSON object here has none.
fn entries(map: Option<&yaml::Value>, skip: &[&str]) -> Vec<Value> {
    let Some(map) = map.and_then(yaml::Value::as_mapping) else {
        return Vec::new();
    };
    map.iter()
        .map(|(k, v)| (as_name(k), v))
        .filter(|(name, _)| !skip.contains(&name.as_str()))
        .map(|(name, v)| json!({ "name": name, "value": typed(v) }))
        .collect()
}

fn as_name(key: &yaml::Value) -> String {
    match key.as_str() {
        Some(s) => s.to_string(),
        None => yaml::to_string(key).unwrap_or_default().trim().to_string(),
    }
}

/// A YAML value as JSON of the same type. A shape JSON has no word for is given as its YAML.
fn typed(value: &yaml::Value) -> Value {
    match value {
        yaml::Value::Sequence(items) => items.iter().map(typed).collect(),
        yaml::Value::Mapping(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (as_name(k), typed(v)))
                .collect::<Map<_, _>>(),
        ),
        scalar => serde_json::to_value(scalar)
            .unwrap_or_else(|_| json!(yaml::to_string(scalar).unwrap_or_default().trim())),
    }
}
