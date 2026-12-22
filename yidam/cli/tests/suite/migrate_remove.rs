//! `migrate remove-property` and `migrate remove-edge` (RFC-0093 §5), over a copy of the example
//! corpus, with the gate run on the result.

use crate::migrate::Corpus;
use crate::migrate_move::{edit, leaves_the_pair, runs};
use crate::migrate_restructure::refused;

const REACH: &str = ".yidam/corpus/reach.ont.yml";
const GAGE: &str = ".yidam/corpus/gage.ont.yml";
const CONCEPT: &str = ".yidam/corpus/concept.ont.yml";
const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const TAILWATER: &str = ".yidam/corpus/reach/tailwater.yml";

#[test]
fn a_property_goes_and_the_record_keeps_what_it_held() {
    let c = Corpus::new();
    edit(
        &c,
        TAILWATER,
        "  regulated: \"yes — discharge set by outlet works\"\n",
        "  regulated:\n    - by the outlet works\n    - since the dam\n",
    );
    let args = ["migrate", "remove-property", "reach", "regulated"];
    let dry = runs(
        &c,
        &[
            "migrate",
            "--dry-run",
            "remove-property",
            "reach",
            "regulated",
        ],
    );
    assert!(dry.contains("(2 value(s) across 3 file(s))"), "{dry}");
    assert!(
        dry.contains("to be kept in the migration record:\n"),
        "{dry}"
    );
    // The whole of a value, and not the first line of it.
    assert!(dry.contains("since the dam"), "{dry}");
    assert!(dry.contains("yes — inherited from upstream"), "{dry}");
    assert!(c.read(REACH).contains("regulated"), "a dry run wrote");

    runs(&c, &args);
    for file in [REACH, LOWER, TAILWATER] {
        assert!(!c.read(file).contains("regulated:"), "{file}");
    }
    assert!(!c.read(REACH).contains("name: regulated"));
    assert!(c.read(TAILWATER).contains("  length_km: 6\n  claim_tag:"));
    let name = "remove-property-regulated-from-reach";
    leaves_the_pair(&c, name);
    let record = c.read(&format!(".yidam/migrations/{name}.yml"));
    let removed = record.split_once("removed:\n").expect("no `removed:`").1;
    for held in [
        REACH,
        "controlled by an upstream structure",
        LOWER,
        "yes — inherited from upstream",
        TAILWATER,
        "since the dam",
    ] {
        assert!(removed.contains(held), "{held} in {record}");
    }
    c.gate_is_clean();
}

#[test]
fn a_property_something_reads_or_nothing_declares_is_refused() {
    let c = Corpus::new();
    refused(
        &c,
        &["migrate", "remove-property", "reach", "nothing"],
        "`reach` declares no property `nothing`",
    );
    refused(
        &c,
        &["migrate", "remove-property", "nowhere", "nothing"],
        "class `nowhere` has no nowhere.ont.yml",
    );
    edit(
        &c,
        REACH,
        "edges:\n",
        "metrics:\n  - name: mean_length\n    agg: mean\n    over: length_km\n    by: regulated\nedges:\n",
    );
    refused(
        &c,
        &["migrate", "remove-property", "reach", "regulated"],
        "metric `reach.mean_length` reads `regulated`",
    );
}

#[test]
fn an_edge_goes_from_both_ends_with_every_link() {
    let c = Corpus::new();
    edit(
        &c,
        CONCEPT,
        "edges:\n",
        "edges:\n  - relationship: exhibits\n    target: reach\n    direction: in\n    \
         description: Where this is seen.\n",
    );
    edit(
        &c,
        TAILWATER,
        "    relationship: exhibits\n",
        "    relationship: exhibits\n    note: the clearest case\n",
    );
    let out = runs(&c, &["migrate", "remove-edge", "reach", "exhibits"]);
    assert!(out.contains("(2 link(s) across 4 file(s))"), "{out}");
    for file in [REACH, CONCEPT, LOWER, TAILWATER] {
        assert!(!c.read(file).contains("exhibits"), "{file}");
    }
    let name = "remove-edge-exhibits-from-reach";
    leaves_the_pair(&c, name);
    let record = c.read(&format!(".yidam/migrations/{name}.yml"));
    for held in [
        "Where this is seen.",
        "A flow behaviour or regime this reach displays.",
        "../concept/instream-flow-right.yml",
        "the clearest case",
    ] {
        assert!(record.contains(held), "{held} in {record}");
    }
    c.gate_is_clean();
}

#[test]
fn an_edge_from_a_class_to_itself_goes_with_its_mirror() {
    let c = Corpus::new();
    edit(
        &c,
        REACH,
        "edges:\n",
        "edges:\n  - relationship: downstream-of\n    target: reach\n    direction: in\n",
    );
    runs(&c, &["migrate", "remove-edge", "reach", "downstream-of"]);
    assert!(!c.read(REACH).contains("downstream-of"));
    assert!(!c.read(LOWER).contains("downstream-of"));
    c.gate_is_clean();
}

#[test]
fn a_target_narrows_the_removal_to_one_class() {
    let c = Corpus::new();
    edit(
        &c,
        REACH,
        "edges:\n",
        "edges:\n  - relationship: exhibits\n    target: gage\n    direction: out\n    \
         description: Not a thing a reach does.\n",
    );
    edit(
        &c,
        TAILWATER,
        "links:\n",
        "links:\n  - target: ../gage/valley-bridge.yml\n    relationship: exhibits\n",
    );
    let args = ["migrate", "remove-edge", "reach", "exhibits", "--target"];
    refused(
        &c,
        &[&args[..], &["reach"]].concat(),
        "`reach` declares no relationship `exhibits` → `reach`",
    );
    runs(&c, &[&args[..], &["gage"]].concat());
    assert!(!c.read(REACH).contains("Not a thing a reach does."));
    assert!(c.read(REACH).contains("A flow behaviour or regime"));
    let text = c.read(TAILWATER);
    assert!(!text.contains("valley-bridge"), "{text}");
    assert!(text.contains("hydropeaking.yml\n    relationship: exhibits"));
    leaves_the_pair(&c, "remove-edge-exhibits-gage-from-reach");
    c.gate_is_clean();
}

#[test]
fn an_edge_is_removed_from_the_class_that_authors_it() {
    let c = Corpus::new();
    edit(
        &c,
        GAGE,
        "edges:\n",
        "edges:\n  - relationship: measured-by\n    target: reach\n    direction: in\n",
    );
    refused(
        &c,
        &["migrate", "remove-edge", "gage", "measured-by"],
        "`reach` authors it",
    );
    refused(
        &c,
        &["migrate", "remove-edge", "gage", "nothing"],
        "declares no relationship `nothing`",
    );
}
