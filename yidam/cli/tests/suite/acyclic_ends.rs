//! RFC-0089's last amendment (#2384): no surface lists the order an acyclic relationship
//! implies, and the documents name what a reader does instead. This holds each of those to
//! its answer, so the pointer cannot go back to naming a surface that cannot answer.
//!
//! - The first units are `unit[#requires=0]`, and the current wordings `section[#^amends=0]`.
//! - The graph report holds what a sort of the rest needs.
//! - Over a loop the queries leave its nodes out, and `edge-cycle` names them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use crate::common;

/// A class whose instances link to one another by each of `relationships`, all one group.
fn class(root: &Path, name: &str, relationships: &[&str]) {
    let mut text = format!("name: {name}\nlabel: {name}\ndescription: A {name}.\nedges:\n");
    for r in relationships {
        write!(
            text,
            "  - relationship: {r}\n    target: {name}\n    direction: out\n    acyclic: {name}-order\n"
        )
        .unwrap();
    }
    let corpus = root.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join(name)).unwrap();
    std::fs::write(corpus.join(format!("{name}.ont.yml")), text).unwrap();
}

fn node(root: &Path, class: &str, id: &str, links: &[(&str, &str)]) {
    let mut text = format!("class: {class}\nlabel: {id}\ndescription: A node.\n");
    if !links.is_empty() {
        text.push_str("links:\n");
    }
    for (relationship, target) in links {
        write!(
            text,
            "  - target: {target}.yml\n    relationship: {relationship}\n"
        )
        .unwrap();
    }
    std::fs::write(root.join(format!(".yidam/corpus/{class}/{id}.yml")), text).unwrap();
}

/// A curriculum and a rulebook.
///
/// File names run against the order on purpose: `a-calculus` requires `z-algebra`, so an
/// answer in path order is not an answer in dependency order. `d-pottery` links to nothing
/// and nothing links to it. The rulebook has two chains, and `r3` was never amended.
fn curriculum() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    class(root, "unit", &["requires", "builds-on"]);
    node(root, "unit", "a-calculus", &[("requires", "z-algebra")]);
    node(root, "unit", "b-geometry", &[]);
    node(
        root,
        "unit",
        "c-mechanics",
        &[("requires", "a-calculus"), ("requires", "b-geometry")],
    );
    node(root, "unit", "d-pottery", &[]);
    node(root, "unit", "e-glazing", &[("builds-on", "d-pottery")]);
    node(root, "unit", "z-algebra", &[]);
    class(root, "section", &["amends"]);
    node(root, "section", "r1", &[]);
    node(root, "section", "r1-2019", &[("amends", "r1")]);
    node(root, "section", "r1-2023", &[("amends", "r1-2019")]);
    node(root, "section", "r2", &[]);
    node(root, "section", "r2-2020", &[("amends", "r2")]);
    node(root, "section", "r3", &[]);
    common::stage(root, "genesis: acyclic ends fixture")
}

fn json(root: &Path, args: &[&str]) -> serde_json::Value {
    common::run(root, &[args, &["--format", "json"]].concat()).json()
}

/// The ids a query returns, in the order it returns them.
fn answer(root: &Path, query: &str) -> Vec<String> {
    let doc = json(root, &["query", query]);
    assert!(doc["rejected"].is_null(), "`{query}` was refused: {doc:#}");
    doc["results"]
        .as_array()
        .unwrap_or_else(|| panic!("no results: {doc:#}"))
        .iter()
        .map(|r| r["node"].as_str().unwrap().to_string())
        .collect()
}

/// Each unit in the graph report, with the units it links to that exist.
fn units(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let doc = json(root, &["graph"]);
    doc["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["class"] == "unit")
        .map(|n| {
            let needs = n["links"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| l["exists"] == true)
                .map(|l| l["resolved"].as_str().unwrap().to_string())
                .collect();
            (n["node"].as_str().unwrap().to_string(), needs)
        })
        .collect()
}

/// Take whatever has nothing left to wait for, until nothing does. What is left is in a loop
/// or behind one.
fn sorted(mut waiting: BTreeMap<String, BTreeSet<String>>) -> (Vec<String>, Vec<String>) {
    let mut order: Vec<String> = Vec::new();
    while let Some(next) = waiting
        .iter()
        .find(|(_, needs)| needs.iter().all(|n| order.contains(n)))
        .map(|(id, _)| id.clone())
    {
        waiting.remove(&next);
        order.push(next);
    }
    (order, waiting.into_keys().collect())
}

#[test]
fn the_first_units_are_the_ones_that_require_nothing() {
    let tmp = curriculum();
    // Three tie, one of them in no chain at all, and `e-glazing` waits by the group's other
    // relationship.
    assert_eq!(
        answer(tmp.path(), "unit[#requires=0, #builds-on=0]"),
        [
            "unit/b-geometry.yml",
            "unit/d-pottery.yml",
            "unit/z-algebra.yml"
        ]
    );
    assert_eq!(
        answer(tmp.path(), "unit[#requires=0]"),
        [
            "unit/b-geometry.yml",
            "unit/d-pottery.yml",
            "unit/e-glazing.yml",
            "unit/z-algebra.yml"
        ],
        "one relationship of the group is asked about alone"
    );
}

#[test]
fn the_current_wordings_are_the_ones_nothing_amends() {
    let tmp = curriculum();
    assert_eq!(
        answer(tmp.path(), "section[#^amends=0]"),
        [
            "section/r1-2023.yml",
            "section/r2-2020.yml",
            "section/r3.yml"
        ],
        "the end of each chain, and the section never amended"
    );
    let doc = json(
        tmp.path(),
        &["query", "--paths", "section/r1-2023", "section/r1"],
    );
    assert_eq!(
        doc["paths"][0]["query"], "section -amends-> section -amends-> section",
        "which section a current wording belongs to: {doc:#}"
    );
}

#[test]
fn the_graph_report_holds_what_a_sort_of_the_rest_needs() {
    let tmp = curriculum();
    let units = units(tmp.path());
    let (order, left) = sorted(units.clone());
    assert!(left.is_empty(), "never placed: {left:?}");
    assert_eq!(order.len(), 6, "every unit once: {order:?}");
    let at = |id: &String| order.iter().position(|o| o == id).unwrap();
    for (id, needs) in &units {
        for need in needs {
            assert!(at(need) < at(id), "{id} is before {need}: {order:?}");
        }
    }
    assert!(
        at(&"unit/z-algebra.yml".into()) < at(&"unit/a-calculus.yml".into()),
        "the links reached the report, so this is not path order: {order:?}"
    );
}

#[test]
fn a_loop_is_missing_from_the_ends_and_named_by_edge_cycle() {
    let tmp = curriculum();
    let root = tmp.path();
    node(root, "unit", "z-algebra", &[("requires", "c-mechanics")]);
    node(root, "section", "r2", &[("amends", "r2-2020")]);

    assert_eq!(
        answer(root, "unit[#requires=0, #builds-on=0]"),
        ["unit/b-geometry.yml", "unit/d-pottery.yml"]
    );
    assert_eq!(
        answer(root, "section[#^amends=0]"),
        ["section/r1-2023.yml", "section/r3.yml"]
    );
    let (_, left) = sorted(units(root));
    assert_eq!(
        left,
        [
            "unit/a-calculus.yml",
            "unit/c-mechanics.yml",
            "unit/z-algebra.yml"
        ]
    );

    let lint = common::run(root, &["lint"]);
    let said = lint.failed().said();
    for id in left.iter().map(String::as_str).chain(["section/r2.yml"]) {
        assert!(
            said.lines()
                .any(|l| l.contains("declared") && l.contains("acyclic") && l.contains(id)),
            "`edge-cycle` does not name {id}:\n{said}"
        );
    }
}
