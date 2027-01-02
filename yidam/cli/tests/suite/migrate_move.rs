//! `migrate move-property` and `migrate move-edge` (RFC-0093 §4), over a copy of the example
//! corpus, with the gate run on the result.

use crate::migrate::Corpus;
use crate::migrate_restructure::{refused, write};

const REACH: &str = ".yidam/corpus/reach.ont.yml";
const GAGE: &str = ".yidam/corpus/gage.ont.yml";
const CONCEPT: &str = ".yidam/corpus/concept.ont.yml";
const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const TAILWATER: &str = ".yidam/corpus/reach/tailwater.yml";
const CANYON: &str = ".yidam/corpus/gage/canyon-outlet.yml";
const VALLEY: &str = ".yidam/corpus/gage/valley-bridge.yml";

const PROPERTY: [&str; 5] = ["migrate", "move-property", "reach", "regulated", "gage"];
const EDGE: [&str; 5] = ["migrate", "move-edge", "reach", "exhibits", "gage"];

const DECLARED: &str = "  - name: regulated\n    type: string\n    description: Whether flow in \
                        this reach is controlled by an upstream structure.\n";

fn commit(c: &Corpus) {
    c.git(&["commit", "-qam", "revise: the fixture"]);
}

/// Replace once, and fail where the fixture no longer says it.
pub(crate) fn edit(c: &Corpus, file: &str, from: &str, to: &str) {
    let text = c.read(file);
    assert!(text.contains(from), "the fixture drifted: {file}: {from}");
    write(c, file, &text.replacen(from, to, 1));
    commit(c);
}

pub(crate) fn runs(c: &Corpus, args: &[&str]) -> String {
    let (ok, out) = c.run(args);
    assert!(ok, "{out}");
    out
}

fn with<'a>(args: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    [args, more].concat()
}

/// The class change and the record of why, both on disk after one command.
pub(crate) fn leaves_the_pair(c: &Corpus, name: &str) {
    let record = c.read(&format!(".yidam/migrations/{name}.yml"));
    assert!(
        record.contains(&format!("decision: .yidam/decisions/{name}.yml")),
        "{record}"
    );
    let decision = c.read(&format!(".yidam/decisions/{name}.yml"));
    assert!(decision.contains(name), "{decision}");
}

/// Two gages on one reach, so nothing says which of them a value belongs to.
pub(crate) fn forked() -> Corpus {
    let c = Corpus::new();
    edit(
        &c,
        TAILWATER,
        "  - target: ../gage/canyon-outlet.yml\n    relationship: measured-by\n",
        "  - target: ../gage/canyon-outlet.yml\n    relationship: measured-by\n  \
         - target: ../gage/valley-bridge.yml\n    relationship: measured-by\n",
    );
    c
}

#[test]
fn a_property_moves_with_its_declaration_and_every_value() {
    let c = Corpus::new();
    edit(
        &c,
        TAILWATER,
        "  regulated: \"yes — discharge set by outlet works\"\n",
        "  # by the operator's own account\n  regulated: \"yes — discharge set by outlet works\"\n",
    );
    let dry = runs(
        &c,
        &[
            "migrate",
            "--dry-run",
            "move-property",
            "reach",
            "regulated",
            "gage",
        ],
    );
    assert!(dry.starts_with("Would migrate"), "{dry}");
    assert!(dry.contains("(2 value(s) across 6 file(s))"), "{dry}");
    assert!(c.read(REACH).contains(DECLARED), "a dry run wrote");

    runs(&c, &PROPERTY);
    assert!(!c.read(REACH).contains("regulated"));
    assert!(c.read(GAGE).contains(DECLARED));
    for file in [LOWER, TAILWATER] {
        assert!(!c.read(file).contains("regulated:"), "{file}");
    }
    assert!(c.read(CANYON).contains(
        "  claim_tag: inference\n  # by the operator's own account\n  \
         regulated: \"yes — discharge set by outlet works\"\nlinks:\n"
    ));
    assert!(c
        .read(VALLEY)
        .contains("  regulated: \"yes — inherited from upstream\"\nlinks:\n"));
    leaves_the_pair(&c, "move-property-regulated-from-reach-to-gage");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

#[test]
fn a_value_with_no_single_destination_is_refused_until_it_is_assigned() {
    let c = forked();
    refused(&c, &PROPERTY, "canyon-outlet, valley-bridge");
    refused(
        &c,
        &with(&PROPERTY, &["--via", "supersedes"]),
        "is linked with no `gage` by `supersedes`",
    );
    // Both reaches now reach valley-bridge, and say different things about it.
    refused(
        &c,
        &with(&PROPERTY, &["--assign", "tailwater=valley-bridge"]),
        "the two differ",
    );
    runs(
        &c,
        &with(&PROPERTY, &["--assign", "tailwater=gage/canyon-outlet.yml"]),
    );
    assert!(c.read(CANYON).contains("discharge set by outlet works\""));
}

#[test]
fn an_assignment_that_names_nothing_is_refused() {
    let c = Corpus::new();
    for (assign, why) in [
        ("tailwater=nowhere", "`gage` has no instance `nowhere`"),
        ("nowhere=canyon-outlet", "`reach` has no instance `nowhere`"),
    ] {
        refused(&c, &with(&PROPERTY, &["--assign", assign]), why);
    }
    refused(
        &c,
        &with(
            &PROPERTY,
            &[
                "--assign",
                "tailwater=canyon-outlet",
                "--assign",
                "tailwater=valley-bridge",
            ],
        ),
        "twice",
    );
    edit(
        &c,
        TAILWATER,
        "  regulated: \"yes — discharge set by outlet works\"\n",
        "",
    );
    refused(
        &c,
        &with(&PROPERTY, &["--assign", "tailwater=canyon-outlet"]),
        "holds no `regulated`",
    );
}

#[test]
fn keep_leaves_the_declaration_and_what_has_nowhere_to_go() {
    let c = forked();
    let out = runs(&c, &with(&PROPERTY, &["--keep"]));
    assert!(
        out.contains(
            "1 instance(s) kept their value, with no one instance to send it to:\n  \
             .yidam/corpus/reach/tailwater.yml: keeps `regulated`: it is linked with 2 instances"
        ),
        "{out}"
    );
    assert!(c.read(REACH).contains(DECLARED));
    assert!(c.read(GAGE).contains(DECLARED));
    assert!(c.read(TAILWATER).contains("  regulated: "));
    assert!(!c.read(LOWER).contains("  regulated: "));
    assert!(c.read(VALLEY).contains("inherited from upstream"));
    // The property is required on both classes now, and one of each has none.
    c.gate_reports_only(&[
        "gage/canyon-outlet.yml: `regulated` is declared",
        "reach/lower-canyon.yml: `regulated` is declared",
    ]);
}

#[test]
fn a_property_the_new_class_has_or_the_old_one_reads_is_refused() {
    let c = Corpus::new();
    refused(
        &c,
        &["migrate", "move-property", "reach", "claim_tag", "gage"],
        "`gage` already declares `claim_tag`",
    );
    refused(
        &c,
        &["migrate", "move-property", "reach", "nothing", "gage"],
        "declares no property `nothing`",
    );
    refused(
        &c,
        &["migrate", "move-property", "reach", "regulated", "reach"],
        "both ends of this move",
    );
    // An instance may hold a key its class never declared.
    edit(
        &c,
        CANYON,
        "properties:\n",
        "properties:\n  regulated: no idea\n",
    );
    refused(&c, &PROPERTY, "already holds a `regulated`");
}

#[test]
fn a_required_property_names_the_instances_left_without_one() {
    let c = Corpus::new();
    edit(
        &c,
        REACH,
        "  - name: regulated\n",
        "  - name: regulated\n    required: true\n",
    );
    edit(
        &c,
        LOWER,
        "  regulated: \"yes — inherited from upstream\"\n",
        "",
    );
    let out = runs(&c, &PROPERTY);
    assert!(
        out.contains("valley-bridge.yml: `gage` requires `regulated`"),
        "{out}"
    );
    assert!(!out.contains("canyon-outlet.yml: `gage` requires"), "{out}");
}

#[test]
fn an_edge_moves_with_its_mirror_and_every_link() {
    let c = Corpus::new();
    edit(
        &c,
        CONCEPT,
        "edges:\n",
        "edges:\n  - relationship: exhibits\n    target: reach\n    direction: in\n    \
         description: Where this is seen.\n",
    );
    let out = runs(&c, &EDGE);
    assert!(out.contains("(2 link(s) across 7 file(s))"), "{out}");
    assert!(!c.read(REACH).contains("exhibits"));
    assert!(c.read(GAGE).contains(
        "  - relationship: exhibits\n    target: concept\n    direction: out\n    \
         description: A flow behaviour or regime this reach displays.\n"
    ));
    assert!(c
        .read(CONCEPT)
        .contains("  - relationship: exhibits\n    target: gage\n    direction: in\n"));
    for file in [LOWER, TAILWATER] {
        assert!(!c.read(file).contains("exhibits"), "{file}");
    }
    assert!(c
        .read(CANYON)
        .ends_with("  - target: ../concept/hydropeaking.yml\n    relationship: exhibits\n"));
    assert!(c
        .read(VALLEY)
        .ends_with("  - target: ../concept/instream-flow-right.yml\n    relationship: exhibits\n"));
    leaves_the_pair(&c, "move-edge-exhibits-from-reach-to-gage");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

#[test]
fn a_target_beside_its_old_file_is_respelled_for_the_new_one() {
    let c = Corpus::new();
    runs(
        &c,
        &["migrate", "move-edge", "reach", "downstream-of", "gage"],
    );
    assert!(c
        .read(VALLEY)
        .contains("  - target: ../reach/tailwater.yml\n    relationship: downstream-of\n"));
    // The gage links to tailwater now, so nothing points at the reach that did.
    c.gate_reports_only(&["reach/lower-canyon.yml: nothing links to this node"]);
}

#[test]
fn an_edge_is_moved_from_the_class_that_authors_it() {
    let c = Corpus::new();
    edit(
        &c,
        GAGE,
        "edges:\n",
        "edges:\n  - relationship: measured-by\n    target: reach\n    direction: in\n",
    );
    refused(
        &c,
        &["migrate", "move-edge", "gage", "measured-by", "concept"],
        "`reach` authors it",
    );
    refused(
        &c,
        &["migrate", "move-edge", "gage", "nothing", "concept"],
        "declares no relationship `nothing`",
    );
}

#[test]
fn a_link_the_move_would_turn_on_its_own_node_is_refused() {
    let c = Corpus::new();
    // The relationship being moved places nothing, so the only link between them is no help.
    let args = ["migrate", "move-edge", "reach", "measured-by", "gage"];
    refused(&c, &args, "is linked with no `gage`");
    refused(
        &c,
        &with(
            &args,
            &[
                "--assign",
                "tailwater=canyon-outlet",
                "--assign",
                "lower-canyon=canyon-outlet",
            ],
        ),
        "cannot link to itself",
    );
}

#[test]
fn a_link_already_there_is_kept_once_and_a_different_one_is_refused() {
    let c = Corpus::new();
    let there = "  - target: ../concept/hydropeaking.yml\n    relationship: exhibits\n";
    let text = c.read(CANYON);
    write(
        &c,
        CANYON,
        &format!("{text}{there}    note: seen in the record\n"),
    );
    commit(&c);
    refused(&c, &EDGE, "say different things");
    write(&c, CANYON, &format!("{text}{there}"));
    commit(&c);
    runs(&c, &EDGE);
    assert_eq!(c.read(CANYON).matches("relationship: exhibits").count(), 1);
    // The one that was not needed is written nowhere else, so the record has it.
    let record = c.read(".yidam/migrations/move-edge-exhibits-from-reach-to-gage.yml");
    let dropped = record.split_once("removed:\n").expect("no `removed:`").1;
    assert!(dropped.contains("relationship: exhibits"), "{record}");
}

/// A reach in a directory below its class, with the file name of one that is not. `links` are its
/// links to gages.
fn with_a_nested_reach(c: &Corpus, regulated: &str, links: &str) {
    let node = |class: &str, label: &str, more: &str| {
        format!("class: {class}\nlabel: {label}\ndescription: |\n  The one at the {label}.\n{more}")
    };
    let instance = |class: &str| {
        format!("links:\n  - target: ../../{class}.ont.yml\n    relationship: instance-of\n")
    };
    for (dir, label) in [("up", "Upper weir"), ("down", "Lower weir")] {
        let path = format!(".yidam/corpus/gage/{dir}");
        std::fs::create_dir_all(c.path().join(&path)).expect("a directory");
        let text = node("gage", label, &instance("gage"));
        write(c, &format!("{path}/weir.yml"), &text);
    }
    std::fs::create_dir_all(c.path().join(".yidam/corpus/reach/up")).expect("a directory");
    let held = format!(
        "properties:\n  regulated: {regulated}\n{}  - target: ../../concept/hydropeaking.yml\n    \
         relationship: exhibits\n{links}",
        instance("reach")
    );
    write(c, NESTED, &node("reach", "Upper tailwater", &held));
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "establish: nodes below their class"]);
}

const NESTED: &str = ".yidam/corpus/reach/up/tailwater.yml";

/// The line of a refusal that is about `file`.
fn said_of(c: &Corpus, args: &[&str], file: &str) -> String {
    let (ok, out) = c.run(args);
    assert!(!ok, "{args:?} should be refused:\n{out}");
    let line = out.lines().find(|l| l.contains(file));
    line.unwrap_or_else(|| panic!("{file} in {out}"))
        .to_string()
}

/// #3052: the message gave the last part of the id, and `--assign` read that as another node, or
/// none. Each name printed is taken out of the message here and handed back.
#[test]
fn journey_smoke_an_assignment_is_accepted_as_the_message_prints_it() {
    let two = "  - target: ../../gage/up/weir.yml\n    relationship: measured-by\n  \
               - target: ../../gage/down/weir.yml\n    relationship: measured-by\n";
    for args in [&PROPERTY, &EDGE] {
        for (links, why) in [
            ("", "is linked with no `gage` — "),
            (two, "is linked with 2 instances of `gage` ("),
        ] {
            let c = Corpus::new();
            with_a_nested_reach(&c, "no idea", links);
            let said = said_of(&c, args, NESTED);
            let (_, rest) = said.split_once(why).expect(why);
            let owner = rest.split_once("--assign ").expect(rest).1;
            let owner = owner.strip_suffix("=<gage>").expect(owner);
            let gages: Vec<&str> = match links {
                "" => vec!["down/weir"],
                _ => rest.split_once(')').expect(rest).0.split(", ").collect(),
            };
            assert_eq!(gages.len(), links.matches("target").count().max(1));
            for gage in gages {
                let out = runs(&c, &with(args, &["--assign", &format!("{owner}={gage}")]));
                assert!(out.contains(&format!("  {NESTED}:")), "{out}");
                assert!(
                    out.contains(&format!("  .yidam/corpus/gage/{gage}.yml:")),
                    "{out}"
                );
                let held = c.read(&format!(".yidam/corpus/gage/{gage}.yml"));
                let moved = ["regulated: no idea", "relationship: exhibits"];
                assert!(moved.iter().any(|m| held.contains(m)), "{held}");
                c.git(&["reset", "-q", "--hard"]);
                c.git(&["clean", "-qfd"]);
            }
        }
    }
}

/// Two nodes of one file name are told apart wherever a message names one.
#[test]
fn a_message_names_a_nested_instance_by_its_path_below_the_class() {
    let c = Corpus::new();
    let link = "  - target: ../../gage/canyon-outlet.yml\n    relationship: measured-by\n";
    with_a_nested_reach(&c, "no idea", link);
    refused(
        &c,
        &PROPERTY,
        "`tailwater` and `up/tailwater` both send it a `regulated`, and the two differ",
    );
    edit(&c, NESTED, "properties:\n  regulated: no idea\n", "");
    refused(
        &c,
        &with(&PROPERTY, &["--assign", "up/tailwater=up/weir"]),
        "--assign names `up/tailwater`, a `reach` that holds no `regulated`",
    );
}
