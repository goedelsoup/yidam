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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

#[test]
fn the_record_keeps_the_source_and_not_what_it_parses_to() {
    let c = Corpus::new();
    let held = "  # from the 1998 survey\n  length_km: -0.00920 # surveyed twice\n";
    edit(&c, TAILWATER, "  length_km: 6\n", held);
    let args = ["remove-property", "reach", "length_km"];
    let dry = runs(&c, &[&["migrate", "--dry-run"][..], &args].concat());
    assert!(
        dry.contains("length_km: -0.00920 # surveyed twice"),
        "{dry}"
    );
    runs(&c, &[&["migrate"][..], &args].concat());
    let record = c.read(".yidam/migrations/remove-property-length-km-from-reach.yml");
    assert!(
        record.contains("# from the 1998 survey\n")
            && record.contains("length_km: -0.00920 # surveyed twice"),
        "{record}"
    );
}

#[test]
fn a_second_run_leaves_the_first_one_its_record_and_its_decision() {
    let c = Corpus::new();
    let was = [REACH, LOWER, TAILWATER].map(|f| (f, c.read(f)));
    let args = ["migrate", "remove-property", "reach", "regulated"];
    runs(&c, &args);
    let name = "remove-property-regulated-from-reach";
    let paths = [
        format!(".yidam/migrations/{name}.yml"),
        format!(".yidam/decisions/{name}.yml"),
    ];
    let first = paths.each_ref().map(|p| c.read(p));
    for (file, text) in &was {
        crate::migrate_restructure::write(&c, file, text);
    }
    edit(&c, LOWER, "inherited from upstream", "said again");
    runs(&c, &args);
    assert_eq!(paths.each_ref().map(|p| c.read(p)), first);
    leaves_the_pair(&c, name);
    leaves_the_pair(&c, &format!("{name}-2"));
    let second = c.read(&format!(".yidam/migrations/{name}-2.yml"));
    assert!(second.contains("said again"), "{second}");
}

/// The write that fails is a real one: the directory refuses it.
#[cfg(unix)]
#[test]
fn a_write_that_fails_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let c = Corpus::new();
    let dir = c.path().join(".yidam/corpus/reach");
    let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    // Root writes through the mode, so there is no failure to see.
    let refused = std::fs::write(dir.join("probe"), "").is_err();
    let (ok, out) = c.run(&["migrate", "remove-property", "reach", "regulated"]);
    mode(0o755);
    if refused {
        assert!(!ok && out.contains("Nothing was migrated"), "{out}");
        assert!(!c.dirty(), "{out}");
    }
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
    // `exhibits` was all that reached the concept, and removing it was the request.
    c.gate_reports_only(&["concept/instream-flow-right.yml: nothing links to this node"]);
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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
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
