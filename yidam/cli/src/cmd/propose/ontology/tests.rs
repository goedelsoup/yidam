//! The edit and the declines, over text. The dialogue they serve is `tests/suite`'s
//! `ontology_dialogue`.

use super::*;

const WELL: &str = "\
class: well
description: |
  A hole.

properties:
  - name: depth
    type: number
  # Filed with the permit.
  - name: status
    type: string   # as filed
    description: One of active | yes.

# What it touches.
edges:
  - relationship: at
    target: site
    direction: out
# Trailing.
";

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

fn edge(text: &str, relationship: &str, targets: &[&str]) -> Option<String> {
    apply(
        text,
        &Declaration::Edge {
            relationship,
            targets: &strings(targets),
            description: "Two of 3: drawn.".into(),
        },
    )
}

fn values(text: &str, property: &str, values: &[&str]) -> Option<String> {
    apply(
        text,
        &Declaration::Values {
            property,
            values: &strings(values),
        },
    )
}

/// Every line of `before` survives, in order, and `added` is what is new.
fn only_adds(before: &str, after: &str, added: &[&str]) {
    let mut old = before.lines().peekable();
    let new: Vec<&str> = after
        .lines()
        .filter(|l| old.next_if(|o| o == l).is_none())
        .collect();
    assert_eq!(old.next(), None, "a line was lost:\n{after}");
    assert_eq!(new, added, "{after}");
}

#[test]
fn an_edge_is_added_per_target_and_no_line_is_lost() {
    let after = edge(WELL, "taps", &["aquifer", "reservoir"]).unwrap();
    only_adds(
        WELL,
        &after,
        &[
            "  - relationship: taps",
            "    target: aquifer",
            "    direction: out",
            "    description: >-",
            "      Two of 3: drawn.",
            "  - relationship: taps",
            "    target: reservoir",
            "    direction: out",
            "    description: >-",
            "      Two of 3: drawn.",
        ],
    );
    let class = Class::parse("well.ont.yml", after);
    assert_eq!(class.edges.len(), 3);
}

/// The ways a class says it has no edges, and a list written against the margin.
#[test]
fn an_edge_is_added_however_the_list_was_left() {
    for text in [
        "class: well\n",
        "class: well\nedges:\n",
        "class: well\nedges: []\n",
        "class: well\nedges: []",
        "class: well\nedges:\n- relationship: at\n  target: site\nlabel: Well\n",
    ] {
        let after = edge(text, "taps", &["aquifer"]).unwrap_or_else(|| panic!("{text}"));
        let class = Class::parse("well.ont.yml", after);
        assert_eq!(class.edges.last().unwrap().relationship, "taps", "{text}");
    }
}

#[test]
fn values_go_under_the_type_and_a_word_yaml_would_read_is_quoted() {
    let after = values(WELL, "status", &["active", "yes", "10"]).unwrap();
    let class = Class::parse("well.ont.yml", after.clone());
    assert_eq!(
        class.properties[1].values,
        ["active", "yes", "10"],
        "{after}"
    );
    assert!(class.properties[0].values.is_empty());
    assert!(
        after.contains("    type: string   # as filed\n    values: ["),
        "{after}"
    );
}

#[test]
fn a_policy_goes_above_the_edges_and_their_comment() {
    let after = apply(WELL, &Declaration::Characteristic).unwrap();
    only_adds(WELL, &after, &["edge_policy: characteristic"]);
    assert!(after.contains("edge_policy: characteristic\n# What it touches.\nedges:"));
}

/// A CRLF class gets the same lines in its own ending, whether or not its last line has one.
#[test]
fn a_crlf_class_keeps_its_ending() {
    let crlf = |t: &str| t.replace('\n', "\r\n");
    for text in [WELL, WELL.trim_end(), "class: well\nedges: []\n"] {
        assert_eq!(
            edge(&crlf(text), "taps", &["aquifer"]),
            edge(text, "taps", &["aquifer"]).map(|t| crlf(&t)),
        );
        assert_eq!(
            apply(&crlf(text), &Declaration::Characteristic),
            apply(text, &Declaration::Characteristic).map(|t| crlf(&t)),
        );
    }
    let set = values(&crlf(WELL), "status", &["active", "plugged"]).unwrap();
    assert_eq!(
        set,
        crlf(&values(WELL, "status", &["active", "plugged"]).unwrap())
    );
}

/// Each of these would need more than an added line, so nothing is offered.
#[test]
fn a_shape_the_edit_cannot_reach_is_refused() {
    assert_eq!(
        edge("class: well\nedges: [{relationship: at}]\n", "taps", &["a"]),
        None
    );
    let flow = "class: well\nproperties:\n  - {name: status, type: string}\n";
    assert_eq!(values(flow, "status", &["a"]), None);
    assert_eq!(values(WELL, "colour", &["a"]), None);
    assert_eq!(
        apply(
            "class: well\nedge_policy: open\n",
            &Declaration::Characteristic
        ),
        None
    );
}

fn record(name: &str, yaml: &str) -> DecisionRecord {
    let rel = format!(".yidam/decisions/{name}.yml");
    DecisionRecord {
        path: rel.clone().into(),
        rel,
        decision: yidam_core::yaml::from_str(yaml).unwrap(),
        malformed: None,
    }
}

#[test]
fn a_decline_is_read_alone_or_in_a_list_and_holds_until_superseded() {
    let mut skipped = Vec::new();
    let one = record("one", "id: first\ndeclines: {class: well, edge: near}\n");
    let many = record(
        "many",
        "declines:\n  - {class: well, values: status}\n  - {class: site, edge_policy: characteristic}\n",
    );
    let read = Declines::read(&[one, many], &mut skipped);
    assert_eq!(
        read.of("well", "edge", "near"),
        Some(".yidam/decisions/one.yml")
    );
    assert!(read.of("well", "values", "status").is_some());
    assert!(read.of("site", "edge_policy", "characteristic").is_some());
    assert_eq!(read.of("site", "edge", "near"), None);
    assert!(skipped.is_empty());

    for by in ["first", "one"] {
        let one = record("one", "id: first\ndeclines: {class: well, edge: near}\n");
        let later = record("later", &format!("supersedes: {by}\n"));
        let read = Declines::read(&[one, later], &mut skipped);
        assert_eq!(read.of("well", "edge", "near"), None, "{by}");
    }
}

#[test]
fn an_entry_that_names_no_candidate_is_reported() {
    let mut skipped = Vec::new();
    for yaml in [
        "declines: near\n",
        "declines: [{class: well}]\n",
        "declines: [{edge: near}]\n",
    ] {
        Declines::read(&[record("r", yaml)], &mut skipped);
    }
    assert_eq!(skipped.len(), 3);
    Declines::read(&[record("r", "declines:\n")], &mut skipped);
    assert_eq!(skipped.len(), 3);
}
