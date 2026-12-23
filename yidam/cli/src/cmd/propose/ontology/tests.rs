//! The edit, over text. The dialogue they serve is `tests/suite`'s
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

// ── the edit, read back from somebody else's commit (#429) ──────────────────

#[test]
fn what_apply_writes_only_declares() {
    let policy = apply(WELL, &Declaration::Characteristic).unwrap();
    assert!(only_declares(POLICY, WELL, &policy));
    let edges = edge(WELL, "taps", &["aquifer", "reservoir"]).unwrap();
    assert!(only_declares(UNDECLARED, WELL, &edges));
    let set = values(WELL, "status", &["active", "yes"]).unwrap();
    assert!(only_declares(PROSE_SET, WELL, &set));
    // A class with no edges yet, in the spelling `add_edges` rewrites, and with the key absent.
    let bare = "class: well\nedges: []\n";
    assert!(only_declares(
        UNDECLARED,
        bare,
        &edge(bare, "taps", &["aquifer"]).unwrap()
    ));
    let none = "class: well\n";
    assert!(only_declares(
        UNDECLARED,
        none,
        &edge(none, "taps", &["aquifer"]).unwrap()
    ));

    // Each is the declaration its own finding names, and not another's.
    for (check, after) in [(UNDECLARED, &set), (PROSE_SET, &policy), (POLICY, &edges)] {
        assert!(!only_declares(check, WELL, after), "{check}");
    }
    assert!(!only_declares("orphan-in", WELL, &policy));
    assert!(!only_declares(POLICY, WELL, WELL));
}

#[test]
fn a_declaration_with_anything_beside_it_is_not_one() {
    let policy = apply(WELL, &Declaration::Characteristic).unwrap();
    for (from, to) in [
        // A claim reworded, a comment dropped, and a key nobody named.
        ("  A hole.", "  A borehole."),
        ("# Trailing.\n", ""),
        ("class: well\n", "class: well\nsealed: true\n"),
        ("characteristic", "exhaustive"),
    ] {
        assert!(policy.contains(from), "{from}");
        let after = policy.replacen(from, to, 1);
        assert!(!only_declares(POLICY, WELL, &after), "{from:?} -> {to:?}");
    }
    let edges = edge(WELL, "taps", &["aquifer"]).unwrap();
    let both = edge(&edges, "drains", &["river"]).unwrap();
    assert!(!only_declares(UNDECLARED, WELL, &both), "two relationships");
    let inward = edges.replacen(
        "target: aquifer\n    direction: out",
        "target: aquifer\n    direction: in",
        1,
    );
    assert_ne!(inward, edges);
    assert!(!only_declares(UNDECLARED, WELL, &inward));
    let more = edges.replacen(
        "target: aquifer\n    direction: out",
        "target: aquifer\n    required: true\n    direction: out",
        1,
    );
    assert_ne!(more, edges);
    assert!(!only_declares(UNDECLARED, WELL, &more), "a fifth key");
    // Words no parser sees, which a person reading the class would (#2633).
    let set = values(WELL, "status", &["active", "yes"]).unwrap();
    for (check, after, line) in [
        (POLICY, &policy, "edge_policy: characteristic\n"),
        (UNDECLARED, &edges, "    target: aquifer\n"),
        (PROSE_SET, &set, "    values: [active, \"yes\"]\n"),
    ] {
        assert!(only_declares(check, WELL, after), "{check}");
        assert_eq!(after.matches(line).count(), 1, "{line:?} in:\n{after}");
        let bare = line.trim_end();
        for beside in [
            format!("# ANY TEXT HERE\n{line}"),
            format!("{line}# ANY TEXT HERE\n"),
            format!("{bare} # ANY TEXT HERE\n"),
            format!("\n{line}"),
            format!("{line}\n"),
            format!("{bare} \n"),
        ] {
            let after = after.replacen(line, &beside, 1);
            assert!(!only_declares(check, WELL, &after), "{check}: {beside:?}");
        }
        for ending in ["# ANY TEXT HERE\n", "\n"] {
            assert!(!only_declares(check, WELL, &format!("{after}{ending}")));
        }
    }
    // Written as `apply` would, and naming nothing: no `propose` offers these.
    let nameless = edge(WELL, " ", &["aquifer"]).unwrap();
    assert!(!only_declares(UNDECLARED, WELL, &nameless));
    let empty = values(WELL, "status", &[]).unwrap();
    assert!(!only_declares(PROSE_SET, WELL, &empty));
    // A policy already there is changed, not declared.
    let was = policy.replacen("edge_policy: characteristic", "edge_policy: exhaustive", 1);
    assert_ne!(was, policy);
    assert!(!only_declares(POLICY, &was, &policy));
}
