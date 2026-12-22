//! `migrate split`, `migrate merge` and `migrate retire` (RFC-0093 §6), over a copy of the
//! example corpus, with the gate run on the result.

use crate::migrate::Corpus;
use crate::migrate_move::{edit, leaves_the_pair, runs};
use crate::migrate_restructure::refused;

const REACH: &str = ".yidam/corpus/reach.ont.yml";
const GAGE: &str = ".yidam/corpus/gage.ont.yml";
const CONCEPT: &str = ".yidam/corpus/concept.ont.yml";
const CANYON: &str = ".yidam/corpus/canyon.ont.yml";
const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const TAILWATER: &str = ".yidam/corpus/reach/tailwater.yml";
const MOVED: &str = ".yidam/corpus/canyon/lower-canyon.yml";

/// `gage` says that reaches are measured by it, so an edge at `reach` has a mirror to follow.
fn with_a_mirror(c: &Corpus) {
    edit(
        c,
        GAGE,
        "edges:\n",
        "edges:\n  - relationship: measured-by\n    target: reach\n    direction: in\n",
    );
}

fn split(c: &Corpus) -> String {
    runs(c, &["migrate", "split", "reach", "canyon", "lower-canyon"])
}

fn commit(c: &Corpus) {
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "sketch: a change to migrate from"]);
}

#[test]
fn a_split_moves_the_named_instances_and_declares_both_classes() {
    let c = Corpus::new();
    with_a_mirror(&c);
    // A link at the instance that moves, from one that stays.
    edit(
        &c,
        TAILWATER,
        "links:\n",
        "links:\n  - target: ./lower-canyon.yml\n    relationship: downstream-of\n",
    );
    let dry = runs(
        &c,
        &[
            "migrate",
            "--dry-run",
            "split",
            "reach",
            "canyon",
            "reach/lower-canyon.yml",
        ],
    );
    assert!(dry.contains("(1 instance(s) across"), "{dry}");
    assert!(dry.contains("new   .yidam/corpus/canyon.ont.yml"), "{dry}");
    assert!(dry.contains(&format!("move  {LOWER} → {MOVED}")), "{dry}");
    assert!(!c.path().join(CANYON).exists(), "a dry run wrote");

    split(&c);
    assert!(!c.path().join(LOWER).exists());
    let moved = c.read(MOVED);
    for held in [
        "class: canyon\n",
        "target: ../canyon.ont.yml",
        "target: ../reach/tailwater.yml",
        "target: ../gage/valley-bridge.yml",
        "\nmoved-from: ../reach/lower-canyon.yml\n",
    ] {
        assert!(moved.contains(held), "{held} in {moved}");
    }
    let stayed = c.read(TAILWATER);
    assert!(stayed.contains("target: ../canyon/lower-canyon.yml"));
    assert!(stayed.contains("target: ../reach.ont.yml"), "{stayed}");
    let class = c.read(CANYON);
    assert!(class.starts_with("class: canyon\n"), "{class}");
    // The copy is the class it came from, but for its name.
    assert_eq!(
        class.replacen("class: canyon", "class: reach", 1),
        c.read(REACH)
    );
    assert!(class.contains("target: canyon\n") && class.contains("target: reach\n"));
    assert_eq!(c.read(GAGE).matches("relationship: measured-by").count(), 2);
    leaves_the_pair(&c, "split-canyon-out-of-reach");
    assert!(c.gate_is_clean());
}

#[test]
fn a_split_that_names_no_instance_or_every_one_is_refused() {
    let c = Corpus::new();
    for (args, why) in [
        (
            &["reach", "canyon", "upper"][..],
            "`upper` is no instance of `reach`",
        ),
        (
            &["reach", "canyon", "lower-canyon", "tailwater"],
            "yidam migrate class reach canyon",
        ),
        (
            &["reach", "gage", "tailwater"],
            "`gage` already exists — a split writes a new class",
        ),
        (&["reach", "a/b", "tailwater"], "`a/b` is not a class name"),
        (
            &["nowhere", "canyon", "tailwater"],
            "class `nowhere` has no nowhere.ont.yml",
        ),
    ] {
        refused(&c, &[&["migrate", "split"], args].concat(), why);
    }
}

#[test]
fn a_merge_undoes_a_split() {
    let c = Corpus::new();
    with_a_mirror(&c);
    let before = [REACH, GAGE, CONCEPT, TAILWATER].map(|f| c.read(f));
    split(&c);
    let out = runs(&c, &["migrate", "merge", "canyon", "reach"]);
    assert!(out.contains("(1 instance(s) across"), "{out}");
    assert!(!c.path().join(CANYON).exists());
    assert!(
        !c.path().join(".yidam/corpus/canyon").exists(),
        "an empty directory is left"
    );
    assert_eq!([REACH, GAGE, CONCEPT, TAILWATER].map(|f| c.read(f)), before);
    let back = c.read(LOWER);
    for held in [
        "class: reach\n",
        "target: ../reach.ont.yml",
        "target: ../reach/tailwater.yml",
        "\nmoved-from: ../canyon/lower-canyon.yml\n",
    ] {
        assert!(back.contains(held), "{held} in {back}");
    }
    assert_eq!(back.matches("moved-from:").count(), 1);
    leaves_the_pair(&c, "merge-canyon-into-reach");
    let record = c.read(".yidam/migrations/merge-canyon-into-reach.yml");
    let removed = record.split_once("removed:\n").expect("no `removed:`").1;
    for held in [CANYON, "class: canyon", "Approximate channel length", GAGE] {
        assert!(removed.contains(held), "{held} in {record}");
    }
    assert!(c.gate_is_clean());
}

#[test]
fn a_merge_reports_an_instance_that_lacks_a_required_property() {
    let c = Corpus::new();
    split(&c);
    edit(
        &c,
        REACH,
        "properties:\n",
        "properties:\n  - name: surveyed\n    type: string\n    required: true\n    \
         description: When this was last walked.\n",
    );
    let out = runs(&c, &["migrate", "merge", "canyon", "reach"]);
    assert!(
        out.contains("reach/lower-canyon.yml: `reach` requires `surveyed`"),
        "{out}"
    );
}

#[test]
fn a_merge_that_would_leave_something_undeclared_is_refused() {
    let c = Corpus::new();
    split(&c);
    commit(&c);
    let merge = ["migrate", "merge", "canyon", "reach"];
    refused(
        &c,
        &["migrate", "merge", "reach", "reach"],
        "`reach` is both ends of this merge",
    );
    refused(
        &c,
        &["migrate", "merge", "reach", "nowhere"],
        "class `nowhere` has no nowhere.ont.yml",
    );

    edit(&c, REACH, "    unit: km\n", "    unit: mi\n");
    refused(
        &c,
        &merge,
        "both declare `length_km`, with a different `unit:`",
    );
    edit(&c, REACH, "    unit: mi\n", "    unit: km\n");

    edit(
        &c,
        REACH,
        "  - name: regulated\n    type: string\n    description: Whether flow in this reach is \
         controlled by an upstream structure.\n",
        "",
    );
    edit(
        &c,
        TAILWATER,
        "  regulated: \"yes — discharge set by outlet works\"\n",
        "",
    );
    refused(
        &c,
        &merge,
        "holds `regulated`, which `reach` does not declare",
    );
}

#[test]
fn a_merge_is_refused_over_a_link_or_a_filename_the_other_class_cannot_take() {
    let c = Corpus::new();
    split(&c);
    edit(
        &c,
        REACH,
        "  - relationship: exhibits\n    target: concept\n    direction: out\n    description: A \
         flow behaviour or regime this reach displays.\n",
        "",
    );
    edit(
        &c,
        TAILWATER,
        "  - target: ../concept/hydropeaking.yml\n    relationship: exhibits\n",
        "",
    );
    std::fs::copy(c.path().join(TAILWATER), c.path().join(LOWER)).expect("copying an instance");
    commit(&c);
    let merge = ["migrate", "merge", "canyon", "reach"];
    refused(
        &c,
        &merge,
        "links to a `concept` by `exhibits`, which `reach` does not declare",
    );
    refused(&c, &merge, "`reach` already has an instance of that name");
}

#[test]
fn a_retired_class_goes_with_every_edge_at_it() {
    let c = Corpus::new();
    for (class, edge) in [("weir", "impounded-by"), ("bar", "deposits")] {
        std::fs::write(
            c.path().join(format!(".yidam/corpus/{class}.ont.yml")),
            format!(
                "class: {class}\nlabel: A {class}\ndescription: Nothing here is one yet.\nedges:\n  \
                 - relationship: {edge}\n    target: reach\n    direction: in\n"
            ),
        )
        .expect("writing a class");
        edit(
            &c,
            REACH,
            "edges:\n",
            &format!("edges:\n  - relationship: {edge}\n    target: {class}\n    direction: out\n"),
        );
    }
    std::fs::create_dir(c.path().join(".yidam/corpus/weir")).expect("an empty directory");
    let out = runs(&c, &["migrate", "retire", "weir", "bar"]);
    assert!(out.contains("(2 edge(s) across 3 file(s))"), "{out}");
    for gone in ["weir.ont.yml", "bar.ont.yml", "weir"] {
        assert!(
            !c.path().join(".yidam/corpus").join(gone).exists(),
            "{gone}"
        );
    }
    let class = c.read(REACH);
    assert!(!class.contains("impounded-by") && !class.contains("deposits"));
    leaves_the_pair(&c, "retire-weir-and-bar");
    let record = c.read(".yidam/migrations/retire-weir-and-bar.yml");
    for held in ["class: weir", "class: bar", REACH, "impounded-by"] {
        assert!(record.contains(held), "{held} in {record}");
    }
    assert!(c.gate_is_clean());
}

#[test]
fn a_class_something_still_uses_is_not_retired() {
    let c = Corpus::new();
    refused(
        &c,
        &["migrate", "retire", "gage"],
        "`gage` has 2 instance(s)",
    );
    std::fs::write(
        c.path().join(".yidam/corpus/weir.ont.yml"),
        "class: weir\nlabel: Weir\ndescription: Nothing here is one yet.\n",
    )
    .expect("writing a class");
    edit(
        &c,
        TAILWATER,
        "links:\n",
        "links:\n  - target: ../weir.ont.yml\n    relationship: see-also\n",
    );
    commit(&c);
    refused(&c, &["migrate", "retire", "weir"], "links to `weir`");
}
