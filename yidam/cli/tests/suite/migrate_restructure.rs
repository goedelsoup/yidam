//! The restructuring migrations (RFC-0093), and the decision record every class change names.
//!
//! Held to what [`crate::migrate`] is held to: the real binary, over a copy of the example
//! corpus, with the gate run on the result.

use crate::migrate::Corpus;
use crate::migrate_reclass::alias_findings;

const REACH: &str = ".yidam/corpus/reach.ont.yml";
const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const TAILWATER: &str = ".yidam/corpus/reach/tailwater.yml";
const DRAFT: &str = ".yidam/decisions/promote-reach-ratings-rating-nodes.yml";
const RECORD: &str = ".yidam/migrations/promote-reach-ratings-rating-nodes.yml";

pub(crate) const LOWER_LIST: &str = "  ratings:
    # surveyed twice
    - name: low-stage coefficient
      symbol: C_0
      value: -0.00920
      standing: verified
      source: usgs-nwis
    - name: high-stage exponent
      symbol: b
      value: 1.50 # dimensionless
      standing: inference
      source:
";
pub(crate) const TAILWATER_LIST: &str = "  ratings:
    - name: tailwater coefficient
      symbol: C_0
      value: 3
      standing: open
      source: usgs-nwis
";

pub(crate) fn write(c: &Corpus, file: &str, text: &str) {
    std::fs::write(c.path().join(file), text).unwrap();
}

fn with_list(c: &Corpus, file: &str, list: &str) {
    let text = c.read(file);
    let now = text.replacen("properties:\n", &format!("properties:\n{list}"), 1);
    assert_ne!(text, now, "the fixture drifted");
    write(c, file, &now);
}

/// The example corpus, with the list three corpora outgrew: `reach.ratings`, untyped.
pub(crate) fn listed(lower: &str, tailwater: &str) -> Corpus {
    let c = Corpus::new();
    with_list(
        &c,
        REACH,
        "  - name: ratings\n    required: false\n    description: Rating-curve parameters.\n",
    );
    with_list(&c, LOWER, lower);
    with_list(&c, TAILWATER, tailwater);
    c.git(&["commit", "-qam", "revise: reaches carry their ratings"]);
    c
}

pub(crate) const PROMOTE: [&str; 11] = [
    "migrate",
    "promote",
    "reach",
    "ratings",
    "rating",
    "--name-from",
    "symbol",
    "--cites",
    "source",
    "--map",
    "standing=claim_tag",
];

pub(crate) fn refused(c: &Corpus, args: &[&str], why: &str) {
    let (ok, out) = c.run(args);
    assert!(!ok, "{args:?} should be refused:\n{out}");
    assert!(out.contains(why), "expected `{why}` in:\n{out}");
    assert!(!c.dirty(), "a refused migration touched the tree");
}

#[test]
fn a_promotion_turns_each_entry_into_a_linked_node_and_drops_the_list() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    let (_, before) = c.run(&["lint", "--warn"]);
    assert!(before.contains("claim-property-undeclared"), "{before}");
    let (reach, lower) = (c.read(REACH), c.read(LOWER));

    let (ok, out) = c.run(&PROMOTE);
    assert!(ok, "{out}");
    assert!(out.contains("(3 node(s) across 7 file(s))"), "{out}");

    // The list and its declaration are gone, and nothing else in either file moved.
    assert_eq!(c.read(LOWER), lower.replace(LOWER_LIST, ""));
    assert_eq!(
        c.read(REACH),
        reach.replace(
            "  - name: ratings\n    required: false\n    description: Rating-curve parameters.\n",
            ""
        )
    );
    // Values arrive as they were written: a trailing zero is a significant figure.
    let node = c.read(".yidam/corpus/rating/lower-canyon-c-0.yml");
    assert!(node.contains("label: low-stage coefficient\n"), "{node}");
    assert!(node.contains("  # surveyed twice\n"), "{node}");
    assert!(node.contains("  value: -0.00920\n"), "{node}");
    assert!(node.contains("  claim_tag: verified\n"), "{node}");
    for link in [
        "  - target: ../reach/lower-canyon.yml\n    relationship: rating-of\n",
        "  - target: ../../catalog/usgs-nwis.md\n    relationship: cites\n",
        "  - target: ../rating.ont.yml\n    relationship: instance-of\n",
    ] {
        assert!(node.contains(link), "expected {link} in:\n{node}");
    }
    // A null is not carried, and is not lost either.
    let node = c.read(".yidam/corpus/rating/lower-canyon-b.yml");
    assert!(node.contains("  value: 1.50 # dimensionless\n"), "{node}");
    assert!(node.contains("[open] `source` was null there."), "{node}");
    assert!(!node.contains("relationship: cites"), "{node}");

    let class = c.read(".yidam/corpus/rating.ont.yml");
    assert!(
        class.contains("  - name: value\n    type: number\n"),
        "{class}"
    );
    assert!(
        class.contains("  - name: claim_tag\n    type: claim\n"),
        "{class}"
    );
    assert!(
        !class.contains("name: source"),
        "a citation is a link:\n{class}"
    );
    assert!(
        class.contains("  - relationship: rating-of\n    target: reach\n    direction: out\n"),
        "{class}"
    );
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// The drafted class parses where the list's own name is one that needs quoting (#2928).
#[test]
fn a_promotion_of_a_list_with_a_quoted_name_drafts_a_class_that_parses() {
    let c = Corpus::new();
    with_list(
        &c,
        REACH,
        "  - name: \"a: b\"\n    required: false\n    description: d\n",
    );
    with_list(&c, LOWER, "  \"a: b\":\n    - name: low\n      value: 1\n");
    c.git(&["commit", "-qam", "revise: a list with a quoted name"]);
    let (ok, out) = c.run(&["migrate", "promote", "reach", "a: b", "rating"]);
    assert!(ok, "{out}");
    let (_, lint) = c.run(&["lint", "--warn"]);
    assert!(!lint.contains("malformed-yaml"), "{lint}");
}

/// `--map` names a property of the class it drafts, so it is held to the same rule.
#[test]
fn a_map_onto_a_name_no_query_can_write_is_refused() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    for name in ["x: y", "x y", "true", "yes"] {
        let map = format!("value={name}");
        let args = [&PROMOTE[..], &["--map", &map]].concat();
        refused(&c, &args, &format!("`{name}` is not a property name"));
    }
}

/// The class it drafts is one `migrate class` would take.
#[test]
fn a_promotion_to_a_class_no_query_can_write_is_refused() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    for name in ["9a", "123", "true", "yes"] {
        let args = PROMOTE.map(|a| if a == "rating" { name } else { a });
        refused(&c, &args, &format!("`{name}` is not a class name"));
    }
}

/// The pair GRAPH.md asks for: the record names its decision, and the draft names what it is
/// waiting for.
#[test]
fn a_class_change_leaves_the_record_and_the_decision_together() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    let (ok, out) = c.run(&PROMOTE);
    assert!(ok, "{out}");
    let record = c.read(RECORD);
    assert!(record.contains("operation: promote\n"), "{record}");
    assert!(record.contains(&format!("decision: {DRAFT}\n")), "{record}");
    let draft = c.read(DRAFT);
    assert!(draft.contains("rationale: |\n  [open] "), "{draft}");
    assert!(draft.contains(RECORD), "{draft}");
    assert!(
        out.contains("drafted: its rationale is yours to write"),
        "{out}"
    );
}

#[test]
fn a_named_decision_is_cited_and_nothing_is_drafted() {
    let c = Corpus::new();
    let rename = ["property", "gage", "parameter", "parameter_code"];
    let with = |id| [&["migrate", "--decision", id][..], &rename[..]].concat();
    refused(&c, &with("no-such-record"), "is no decision record");

    let (ok, out) = c.run(&with("three-classes"));
    assert!(ok, "{out}");
    let record = c.read(".yidam/migrations/property-rename-gage-parameter-gage-parameter-code.yml");
    assert!(
        record.contains("decision: .yidam/decisions/three-classes.yml\n"),
        "{record}"
    );
    assert!(!out.contains("drafted"), "{out}");
    let decisions = std::fs::read_dir(c.path().join(".yidam/decisions")).unwrap();
    assert!(
        !decisions.flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .starts_with("property-rename")),
        "a decision was drafted beside the one that was named"
    );
    assert!(c.gate_is_clean());
}

/// The five operations that came before the flag draft one too, and stay clean doing it.
#[test]
fn an_operation_that_changes_a_class_drafts_its_decision() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("decision: .yidam/decisions/class-rename-"),
        "{out}"
    );
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

#[test]
fn an_operation_that_changes_no_class_takes_no_decision() {
    let c = Corpus::new();
    refused(
        &c,
        &[
            "migrate",
            "--decision",
            "three-classes",
            "scaffold",
            "--entry",
            "gemini",
        ],
        "changes no class",
    );
}

#[test]
fn a_dry_run_names_every_file_and_writes_none() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    let args = [&["migrate", "--dry-run"][..], &PROMOTE[1..]].concat();
    let (ok, out) = c.run(&args);
    assert!(ok, "{out}");
    for file in [
        ".yidam/corpus/rating.ont.yml",
        ".yidam/corpus/rating/tailwater-c-0.yml",
    ] {
        assert!(out.contains(&format!("new   {file}")), "{out}");
    }
    assert!(!c.dirty());
}

/// RFC-0093 §2: a filename is an identity, so a position in a deleted list is not offered.
#[test]
fn an_entry_with_no_name_of_its_own_is_refused_by_line() {
    let c = listed(LOWER_LIST, "  ratings:\n    - value: 3\n");
    let line = 1 + c
        .read(TAILWATER)
        .lines()
        .position(|l| l == "    - value: 3")
        .unwrap();
    refused(
        &c,
        &PROMOTE,
        &format!("{TAILWATER}:{line}: the entry has no `symbol` to be named by"),
    );
}

#[test]
fn entries_that_would_share_a_file_are_refused() {
    let twice = LOWER_LIST.replace("symbol: b\n", "symbol: c-0\n");
    refused(
        &listed(&twice, TAILWATER_LIST),
        &PROMOTE,
        "would each become .yidam/corpus/rating/lower-canyon-c-0.yml",
    );
}

#[test]
fn a_citation_that_names_no_catalog_entry_is_refused() {
    let list = TAILWATER_LIST.replace("usgs-nwis", "usgs-nwsi");
    refused(
        &listed(LOWER_LIST, &list),
        &PROMOTE,
        "`source` names no entry in .yidam/catalog/",
    );
}

#[test]
fn a_list_written_inline_is_refused_and_left_alone() {
    refused(
        &listed(LOWER_LIST, "  ratings: [{symbol: a, value: 1}]\n"),
        &PROMOTE,
        "is written inline",
    );
}

const RATING: &str = "class: rating
label: Rating
description: One parameter of a rating curve.
properties:
  - name: symbol
    type: string
    description: What the curve calls it.
  - name: value
    type: string
    description: Its value, as published.
  - name: claim_tag
    type: claim
    description: How well it is known.
  - name: method
    type: string
    required: true
    description: How it was fitted.
edges:
  - relationship: rating-of
    target: reach
    direction: out
    description: The reach it was fitted on.
";

/// A class somebody wrote is the authority: quoting bends to it, and nothing else does.
#[test]
fn an_existing_class_holds_the_entries_to_what_it_declares() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    write(&c, ".yidam/corpus/rating.ont.yml", RATING);
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "migrate: a rating is a class"]);

    refused(
        &c,
        &[
            "migrate", "promote", "reach", "ratings", "rating", "--cites", "source",
        ],
        "`rating` declares no property `standing`",
    );
    let other = [&PROMOTE[..], &["--link", "fitted-on"]].concat();
    refused(&c, &other, "declares no edge `fitted-on` to `reach`");

    let (ok, out) = c.run(&PROMOTE);
    assert!(ok, "{out}");
    assert!(
        out.contains("carries no `method`, which `rating` requires"),
        "{out}"
    );
    assert_eq!(c.read(".yidam/corpus/rating.ont.yml"), RATING);
    let node = c.read(".yidam/corpus/rating/lower-canyon-c-0.yml");
    assert!(node.contains("  value: \"-0.00920\"\n"), "{node}");
}

/// #3182: a class drafted under a name that is a class's alias left `alias-collides` failing. It is
/// refused whichever class has the alias, the one that holds the list included. A class that exists
/// gets no new name.
#[test]
fn a_promotion_to_a_name_a_class_has_as_an_alias_is_refused() {
    for class in ["gage", "reach"] {
        let c = listed(LOWER_LIST, TAILWATER_LIST);
        let file = format!(".yidam/corpus/{class}.ont.yml");
        let text = c.read(&file) + "aliases: [meter, Rating]\n";
        write(&c, &file, &text);
        c.git(&["commit", "-qam", "revise: another name for it"]);
        assert!(alias_findings(&c).is_empty());
        let why = format!("`rating` is an alias of class `{class}`: {file} declares `Rating`");
        refused(&c, &PROMOTE, &why);

        write(&c, ".yidam/corpus/rating.ont.yml", RATING);
        c.git(&["add", "-A"]);
        c.git(&["commit", "-qm", "migrate: a rating is a class"]);
        let (ok, out) = c.run(&PROMOTE);
        assert!(ok, "{out}");
    }
}

/// The case `urban-environment-health` had: one list, declared on two classes.
#[test]
fn two_classes_holding_one_list_are_promoted_together() {
    let c = listed(LOWER_LIST, TAILWATER_LIST);
    let gage = ".yidam/corpus/gage.ont.yml";
    let valley = ".yidam/corpus/gage/valley-bridge.yml";
    with_list(
        &c,
        gage,
        "  - name: ratings\n    required: false\n    description: The same.\n",
    );
    with_list(&c, valley, "  ratings:\n    - symbol: k\n      value: 7\n");
    c.git(&["commit", "-qam", "revise: so does one gage"]);

    let args = [&PROMOTE[..], &["--also", "gage"]].concat();
    let (ok, out) = c.run(&args);
    assert!(ok, "{out}");
    assert!(!c.read(gage).contains("ratings") && !c.read(valley).contains("ratings"));
    let class = c.read(".yidam/corpus/rating.ont.yml");
    assert!(
        class.contains("target: reach\n") && class.contains("target: gage\n"),
        "{class}"
    );
    let node = c.read(".yidam/corpus/rating/valley-bridge-k.yml");
    assert!(node.contains("label: k\n"), "{node}");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}
