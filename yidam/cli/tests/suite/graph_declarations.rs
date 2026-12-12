//! RFC-0071 §5 and RFC-0072 §5 end to end: `yidam graph --format json` carries a class's
//! `metrics:` and an edge's `cardinality:`, and a class declaring neither reads as it did.
//! RFC-0076 the same way: a node's and a class's `aliases`, and a row declaring none unchanged.
//!
//! The basic fixture's ontology declares neither, and declaring them there would move every
//! golden graded against its commit — `log`, `replay` and the runners reading them — for
//! fields only `graph` emits. So this file stages the fixture, adds them to one class, and
//! holds every emitted path to the committed report schema. `report_goldens.rs` lists these
//! fields in `UNREACHED` and names this file.

use std::path::{Path, PathBuf};

use crate::common;

fn graph(root: &Path) -> serde_json::Value {
    let out = common::yidam()
        .current_dir(root)
        .args(["graph", "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn basic() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic")
}

fn schema() -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(basic().join("../report.schema.json")).unwrap())
        .unwrap()
}

fn class<'a>(doc: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    doc["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["class"] == name)
        .unwrap_or_else(|| panic!("no class `{name}`: {doc:#}"))
}

#[test]
fn a_class_s_metrics_and_bounds_reach_the_report_and_the_schema_declares_them() {
    let tmp = common::stage(&basic().join("repo"), "genesis: graph declarations fixture");
    let root = tmp.path();
    let gauge = root.join(".yidam/corpus/gauge.ont.yml");
    let mut text = std::fs::read_to_string(&gauge).unwrap();
    text = text.replace(
        "    type: string\n    description: The operator's identifier for this station.\n",
        "    type: string\n    description: The operator's identifier for this station.\n\
         \x20 - name: discharge\n    type: number\n    unit: m3/s\n    \
         description: Flow through the section.\n",
    );
    text = text.replace(
        "    target: concept\n    direction: out\n",
        "    target: concept\n    direction: out\n    cardinality: one\n    acyclic: true\n",
    );
    // A second edge naming an acyclic group, which the report carries by name (#2382).
    text.push_str(
        "  - relationship: upstream-of\n    target: gauge\n    direction: out\n    \
         acyclic: river-order\n",
    );
    text.push_str(
        "metrics:\n  - name: peak_discharge\n    aggregate: max\n    over: discharge\n    \
         by: station\n    description: The highest flow each station read.\n\
         \x20 - name: readings\n    aggregate: count\n",
    );
    std::fs::write(&gauge, text).unwrap();

    let doc = graph(root);
    let g = class(&doc, "gauge");
    assert_eq!(
        g["metrics"],
        serde_json::json!([
            {"name": "peak_discharge", "aggregate": "max", "over": "discharge",
             "by": "station", "description": "The highest flow each station read.",
             "unit": "m3/s"},
            {"name": "readings", "aggregate": "count"},
        ]),
        "{g:#}"
    );
    assert_eq!(g["edges"][0]["cardinality"], "one", "{g:#}");
    assert_eq!(g["edges"][0]["acyclic"], true, "{g:#}");
    assert_eq!(g["edges"][1]["acyclic"], "river-order", "{g:#}");

    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(basic().join("expected/graph.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        without_review(class(&doc, "concept").clone()),
        without_review(class(&golden, "concept").clone()),
        "a class declaring neither key is what the golden pins"
    );

    let schema = schema();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in emitted.iter().filter(|p| p.starts_with("classes")) {
        assert!(
            common::declares(&schema, path),
            "`graph` emits `{path}`, which report.schema.json does not declare"
        );
    }
    for witness in [
        "classes[].metrics[].name",
        "classes[].metrics[].aggregate",
        "classes[].metrics[].over",
        "classes[].metrics[].by",
        "classes[].metrics[].description",
        "classes[].metrics[].unit",
        "classes[].edges[].cardinality",
        "classes[].edges[].acyclic",
    ] {
        assert!(emitted.contains(witness), "never emitted `{witness}`");
    }
}

/// `v` without any `review`: it names a commit the golden redacts, and is `report_goldens`'
/// to pin (RFC-0078 §5).
fn without_review(mut v: serde_json::Value) -> serde_json::Value {
    let mut stack = vec![&mut v];
    while let Some(v) = stack.pop() {
        match v {
            serde_json::Value::Object(m) => {
                m.remove("review");
                stack.extend(m.values_mut());
            }
            serde_json::Value::Array(a) => stack.extend(a.iter_mut()),
            _ => {}
        }
    }
    v
}

/// RFC-0076: a node's row carries the aliases the lint keeps, its own and its class's
/// `alias_properties:`, and a class carries its own. A node declaring none is the golden's row.
#[test]
fn a_node_s_and_a_class_s_aliases_reach_the_report_and_the_schema_declares_them() {
    let tmp = common::stage(&basic().join("repo"), "genesis: graph aliases fixture");
    let root = tmp.path();
    let gauge = root.join(".yidam/corpus/gauge.ont.yml");
    let mut text = std::fs::read_to_string(&gauge).unwrap();
    text.push_str(
        "aliases:\n  - {name: stream gauge, kind: former}\nalias_properties: [station]\n",
    );
    std::fs::write(&gauge, text).unwrap();
    let station = root.join(".yidam/corpus/gauge/riffle-station.yml");
    let text = std::fs::read_to_string(&station).unwrap().replace(
        "label: Riffle station\n",
        "label: Riffle station\naliases:\n  - RS\n  - {name: Riffle gauge, kind: former}\n",
    );
    std::fs::write(&station, text).unwrap();

    let doc = graph(root);
    let row = |node: &str| {
        doc["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["node"] == node)
            .unwrap_or_else(|| panic!("no node `{node}`: {doc:#}"))
            .clone()
    };
    assert_eq!(
        row("gauge/riffle-station.yml")["aliases"],
        serde_json::json!([
            {"name": "RS"},
            {"name": "Riffle gauge", "kind": "former"},
            {"name": "03274000"},
        ]),
    );
    assert_eq!(
        class(&doc, "gauge")["aliases"],
        serde_json::json!([{"name": "stream gauge", "kind": "former"}])
    );

    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(basic().join("expected/graph.json")).unwrap(),
    )
    .unwrap();
    let golden_row = golden["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["node"] == "concept/low-flow.yml")
        .unwrap();
    assert_eq!(
        &row("concept/low-flow.yml"),
        golden_row,
        "a node declaring no aliases is what the golden pins"
    );
    assert_eq!(
        without_review(class(&doc, "concept").clone()),
        without_review(class(&golden, "concept").clone())
    );

    let schema = schema();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in emitted
        .iter()
        .filter(|p| p.starts_with("classes") || p.starts_with("nodes"))
    {
        assert!(
            common::declares(&schema, path),
            "`graph` emits `{path}`, which report.schema.json does not declare"
        );
    }
    for witness in [
        "nodes[].aliases[].name",
        "nodes[].aliases[].kind",
        "classes[].aliases[].name",
        "classes[].aliases[].kind",
    ] {
        assert!(emitted.contains(witness), "never emitted `{witness}`");
    }
}
