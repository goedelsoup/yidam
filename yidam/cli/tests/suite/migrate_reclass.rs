//! `migrate split`, `migrate merge` and `migrate retire` (RFC-0093 §6), over a copy of the
//! example corpus, with the gate run on the result.

use crate::migrate::{Corpus, QUESTIONS};
use crate::migrate_move::{edit, leaves_the_pair, runs};
use crate::migrate_restructure::refused;

const REACH: &str = ".yidam/corpus/reach.ont.yml";
const GAGE: &str = ".yidam/corpus/gage.ont.yml";
const CONCEPT: &str = ".yidam/corpus/concept.ont.yml";
const CANYON: &str = ".yidam/corpus/canyon.ont.yml";
const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const TAILWATER: &str = ".yidam/corpus/reach/tailwater.yml";
const GAUGED: &str = ".yidam/corpus/gage/valley-bridge.yml";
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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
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
        (&["reach", "9a", "tailwater"], "`9a` is not a class name"),
        (
            &["reach", "true", "tailwater"],
            "`true` is not a class name",
        ),
        (&["reach", "yes", "tailwater"], "`yes` is not a class name"),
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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// Add `text` to the end of a class file.
fn with_text(c: &Corpus, file: &str, text: &str) {
    let was = c.read(file);
    std::fs::write(c.path().join(file), format!("{was}{text}")).expect("writing a class");
    commit(c);
}

/// The file of every finding of the two checks that read a class's `aliases:`.
pub(crate) fn alias_findings(c: &Corpus) -> Vec<String> {
    let (_, out) = c.run(&["lint", "--format", "json"]);
    let report = crate::migrate_references::json(&out);
    let checks = report["checks"].as_array().expect("checks").iter();
    checks
        .filter(|check| {
            check["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("alias-"))
        })
        .flat_map(|check| check["violations"].as_array().expect("violations"))
        .map(|v| v["node"].as_str().expect("a node").to_string())
        .collect()
}

/// `lint` passes, and no check says anything of an alias.
#[track_caller]
fn aliases_are_sound(c: &Corpus) {
    let (ok, out) = c.run(&["lint", "--warn"]);
    assert!(ok, "{out}");
    assert_eq!(alias_findings(c), Vec::<String>::new(), "{out}");
}

/// #3182: the new class took a copy of `aliases:`, so each name was two classes' and `lint` failed.
/// The class that was there keeps them, and gives up the one that is the new class's name.
#[test]
fn journey_smoke_a_split_leaves_the_aliases_where_they_were() {
    let plain = Corpus::new();
    split(&plain);
    let (reach, canyon) = (plain.read(REACH), plain.read(CANYON));
    let dropped = "`canyon` was an alias of `reach` and is now a class of its own, so `reach` no \
                   longer declares it.";
    let without = "`canyon` is written without `aliases:`. `reach` keeps the ones it declares.";
    for (list, left, removed) in [
        // No alias here is the new name. Any alias at all was enough.
        ("aliases: [segment]\n", "aliases: [segment]\n", None),
        (
            "aliases: [segment,\n  stretch]\n",
            "aliases: [segment,\n  stretch]\n",
            None,
        ),
        (
            "aliases: [\n  segment,\n]\n",
            "aliases: [\n  segment,\n]\n",
            None,
        ),
        (
            "aliases: [canyon, segment] # by hand\n",
            "aliases: [segment] # by hand\n",
            Some("canyon"),
        ),
        (
            "aliases:\n  - segment\n  # as the survey has it\n  - name: Canyon.\n    kind: former\n",
            "aliases:\n  - segment\n",
            Some("# as the survey has it\n- name: Canyon.\n  kind: former"),
        ),
        ("aliases: [CANYON]\n", "", Some("CANYON")),
        ("aliases:\n  - canyon\n", "", Some("- canyon")),
    ] {
        let c = Corpus::new();
        let before = c.read(REACH);
        with_text(&c, REACH, list);
        assert!(c.gate_is_clean(), "{list}");

        let args = ["split", "reach", "canyon", "lower-canyon"];
        let dry = [&["migrate", "--format", "json", "--dry-run"], &args[..]].concat();
        let json: serde_json::Value = serde_json::from_str(&runs(&c, &dry)).expect("a report");
        let held = removed.map(|r| serde_json::json!([r]));
        assert_eq!(json["removed"].get(REACH), held.as_ref(), "{json}");
        assert!(!c.dirty(), "a dry run wrote");

        let out = split(&c);
        assert_eq!(out.contains(dropped), removed.is_some(), "{out}");
        assert_eq!(out.contains(without), !left.is_empty(), "{out}");
        assert_eq!(c.read(REACH), format!("{reach}{left}"), "{list}");
        assert_eq!(c.read(CANYON), canyon, "{list}");
        aliases_are_sound(&c);
        let record = c.read(".yidam/migrations/split-canyon-out-of-reach.yml");
        assert_eq!(
            record.contains("removed:"),
            removed.is_some(),
            "{list}{record}"
        );

        commit(&c);
        runs(&c, &["migrate", "merge", "canyon", "reach"]);
        assert_eq!(c.read(REACH), format!("{before}{left}"), "{list}");
        aliases_are_sound(&c);
    }
}

/// An entry that is no alias is a finding before the split. It stays one finding, on one class.
#[test]
fn a_split_does_not_copy_an_alias_that_is_not_valid() {
    for list in ["aliases:\n  - canyon\n  - 7\n  - Reach\n", "aliases: 7\n"] {
        let c = Corpus::new();
        with_text(&c, REACH, list);
        let before = alias_findings(&c);
        assert!(!before.is_empty(), "{list}");
        split(&c);
        let after = alias_findings(&c);
        assert_eq!(after.len(), before.len(), "{after:?}");
        assert!(
            after.iter().all(|f| f.contains("reach.ont.yml")),
            "{after:?}"
        );
        assert!(!c.read(CANYON).contains("aliases"), "{}", c.read(CANYON));
    }
}

#[test]
fn a_split_keeps_the_line_endings_of_a_class_file_it_takes_an_alias_from() {
    let c = Corpus::new();
    let text = c.read(REACH) + "aliases:\n  - canyon\n  - segment\n";
    std::fs::write(c.path().join(REACH), text.replace('\n', "\r\n")).expect("writing a class");
    commit(&c);
    split(&c);
    let reach = c.read(REACH);
    assert!(reach.ends_with("aliases:\r\n  - segment\r\n"), "{reach:?}");
    for text in [reach, c.read(CANYON)] {
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
    }
    aliases_are_sound(&c);
}

/// A name a third class goes by is refused, as a class rename refuses it, and nothing is written.
/// So is an alias of the class itself that is in a form this cannot edit.
#[test]
fn a_split_is_refused_over_an_alias_it_cannot_settle() {
    for (file, list, why) in [
        (
            GAGE,
            "aliases: [meter, Canyon]\n",
            "`canyon` is an alias of class `gage`: .yidam/corpus/gage.ont.yml declares `Canyon` at \
             `aliases[1]`",
        ),
        (
            REACH,
            "aliases: [canyon,\n  segment]\n",
            "reach.ont.yml: `aliases:` is written",
        ),
    ] {
        let c = Corpus::new();
        with_text(&c, file, list);
        assert!(c.gate_is_clean(), "{list}");
        for how in [&["migrate", "--dry-run"][..], &["migrate"]] {
            let args = [how, &["split", "reach", "canyon", "lower-canyon"]].concat();
            refused(&c, &args, why);
        }
    }
}

/// A split and a merge each move nodes, so each carries the ids into the question set (#2670).
#[test]
fn a_split_and_a_merge_follow_their_nodes_into_the_question_set() {
    let c = Corpus::with_questions();
    let before = c.read(QUESTIONS);
    let after = before.replace("- reach/lower-canyon", "- canyon/lower-canyon");
    assert_ne!(before, after);
    let line = |from: &str, to: &str| format!("  {from}/lower-canyon → {to}/lower-canyon\n");

    let out = split(&c);
    assert_eq!(c.read(QUESTIONS), after, "{out}");
    let cited = before.matches("- reach/lower-canyon").count();
    assert_eq!(
        out.matches(&line("reach", "canyon")).count(),
        cited,
        "{out}"
    );
    // Nothing linked to the node from its own class, so it is an orphan and nothing more.
    c.gate_reports_only(&["nothing links to this node"]);

    let out = runs(&c, &["migrate", "merge", "canyon", "reach"]);
    assert_eq!(c.read(QUESTIONS), before, "{out}");
    assert_eq!(
        out.matches(&line("canyon", "reach")).count(),
        cited,
        "{out}"
    );
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// A class `site` with two nodes of one file name, in two directories, each linked to the other.
/// A node's id is its whole path under the corpus (#1637), so these are two nodes.
pub(crate) fn with_nested_nodes(c: &Corpus) {
    let corpus = c.path().join(".yidam/corpus");
    // No `target:`, so the edge holds whatever the class at either end becomes.
    let class =
        "class: site\nlabel: Site\ndescription: A place.\nedges:\n  - relationship: near\n    \
                 direction: out\n    description: A place beside this one.\n";
    std::fs::write(corpus.join("site.ont.yml"), class).expect("writing a class");
    for (here, there) in [("north", "south"), ("south", "north")] {
        std::fs::create_dir_all(corpus.join("site").join(here)).expect("a directory");
        let node = format!(
            "class: site\nlabel: The {here} weir\ndescription: A weir.\nlinks:\n  - target: \
             ../../site.ont.yml\n    relationship: instance-of\n  - target: ../{there}/weir.yml\n    \
             relationship: near\n"
        );
        std::fs::write(corpus.join(format!("site/{here}/weir.yml")), node).expect("a node");
    }
    commit(c);
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// Both nodes of [`with_nested_nodes`] are at `class`, each itself, and the gate passes.
pub(crate) fn both_nested_nodes_are_at(c: &Corpus, class: &str) {
    for (here, there) in [("north", "south"), ("south", "north")] {
        let node = c.read(&format!(".yidam/corpus/{class}/{here}/weir.yml"));
        for held in [
            format!("class: {class}\nlabel: The {here} weir\n"),
            format!("target: ../../{class}.ont.yml\n"),
            format!("{there}/weir.yml\n"),
            format!("\nmoved-from: ../../site/{here}/weir.yml\n"),
        ] {
            assert!(node.contains(&held), "{held} in {node}");
        }
    }
    let old = c.path().join(".yidam/corpus/site");
    assert!(!old.exists(), "an empty directory is left");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// #3046: a merge put each at `place/weir.yml`, and stopped partway over the second.
#[test]
fn a_merge_keeps_a_nested_nodes_path_below_the_class() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    let class = c.read(".yidam/corpus/site.ont.yml");
    let place = class.replace("site", "place");
    std::fs::write(c.path().join(".yidam/corpus/place.ont.yml"), place).expect("a class");
    commit(&c);
    let out = runs(&c, &["migrate", "merge", "site", "place"]);
    assert!(out.contains("(2 instance(s) across"), "{out}");
    assert!(!out.contains("still in the directory"), "{out}");
    both_nested_nodes_are_at(&c, "place");
}

/// A path both classes have is refused, with both files named. A node of the same file name in
/// another directory is no collision.
#[test]
fn a_merge_onto_a_nested_path_that_is_taken_is_refused() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    runs(&c, &["migrate", "split", "site", "place", "north/weir"]);
    std::fs::create_dir(c.path().join(".yidam/corpus/site/north")).expect("a directory");
    let taken = c.read(".yidam/corpus/site/south/weir.yml");
    std::fs::write(c.path().join(".yidam/corpus/site/north/weir.yml"), taken).expect("a node");
    commit(&c);
    refused(
        &c,
        &["migrate", "merge", "site", "place"],
        ".yidam/corpus/site/north/weir.yml: `place` already has an instance of that name, \
         .yidam/corpus/place/north/weir.yml",
    );
}

/// What stays in a class that goes is named where it is, and a directory that a node moved out of
/// is not.
#[test]
fn a_merge_names_what_it_leaves_beside_a_nested_node() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    let class = c.read(".yidam/corpus/site.ont.yml");
    let place = class.replace("site", "place");
    std::fs::write(c.path().join(".yidam/corpus/place.ont.yml"), place).expect("a class");
    let notes = ".yidam/corpus/site/north/notes.txt";
    std::fs::write(c.path().join(notes), "Kept.\n").expect("a file");
    commit(&c);
    let out = runs(&c, &["migrate", "merge", "site", "place"]);
    assert_eq!(out.matches("still in the directory").count(), 1, "{out}");
    assert!(out.contains(&format!("  {notes}:1  still in")), "{out}");
    assert_eq!(c.read(notes), "Kept.\n");
    assert!(!c.path().join(".yidam/corpus/site/south").exists());
}

#[test]
fn a_split_keeps_a_nested_nodes_path_below_the_class() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    runs(&c, &["migrate", "split", "site", "place", "north/weir"]);
    let moved = c.read(".yidam/corpus/place/north/weir.yml");
    for held in [
        "class: place\nlabel: The north weir\n",
        "target: ../../place.ont.yml\n",
        "target: ../../site/south/weir.yml\n",
        "\nmoved-from: ../../site/north/weir.yml\n",
    ] {
        assert!(moved.contains(held), "{held} in {moved}");
    }
    let stayed = c.read(".yidam/corpus/site/south/weir.yml");
    assert!(
        stayed.contains("target: ../../place/north/weir.yml\n"),
        "{stayed}"
    );
    assert!(!c.path().join(".yidam/corpus/site/north").exists());
    // The copied label is the author's to rewrite.
    c.gate_reports_only(&[
        "`Site` is also the label of `.yidam/corpus/site.ont.yml`",
        "`Site` is also the label of `.yidam/corpus/place.ont.yml`",
    ]);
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

/// `overlooks` between the two classes, said at `class` as a mirror and nowhere else.
fn mirror(c: &Corpus, class: &str, at: &str) {
    let entry =
        format!("edges:\n  - relationship: overlooks\n    target: {at}\n    direction: in\n");
    edit(c, class, "edges:\n", &entry);
}

fn link(c: &Corpus, file: &str, target: &str) {
    let entry = format!("links:\n  - target: {target}\n    relationship: overlooks\n");
    edit(c, file, "links:\n", &entry);
}

const MERGE: [&str; 4] = ["migrate", "merge", "canyon", "reach"];

/// The gate reads the class that writes a link, whichever way its declaration runs. So a mirror
/// on the class that goes can be all that allows a link its instances write.
#[test]
fn a_merge_is_refused_over_a_link_only_a_mirror_on_the_deleted_class_allowed() {
    let c = Corpus::new();
    split(&c);
    commit(&c);
    mirror(&c, CANYON, "gage");
    link(&c, MOVED, "../gage/valley-bridge.yml");
    assert!(!c.run(&["lint", "--warn"]).1.contains("unlicensed-edge"));
    let why = "canyon/lower-canyon.yml: links to a `gage` by `overlooks`, which `reach` does not";
    refused(&c, &MERGE, why);
    mirror(&c, REACH, "gage");
    runs(&c, &MERGE);
    assert!(!c.run(&["lint", "--warn"]).1.contains("unlicensed-edge"));
}

/// The same from the other end: `gage` allows it by a mirror at the class that goes, and the
/// merge drops a mirror that `<into>` does not author.
#[test]
fn a_merge_is_refused_over_a_link_at_the_deleted_class_that_nothing_else_allows() {
    let c = Corpus::new();
    split(&c);
    commit(&c);
    mirror(&c, GAGE, "canyon");
    link(&c, GAUGED, "../canyon/lower-canyon.yml");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
    let why = "valley-bridge.yml: links to a `canyon` by `overlooks`, which `gage` would no longer";
    refused(&c, &MERGE, why);
    mirror(&c, GAGE, "reach");
    runs(&c, &MERGE);
    assert!(!c.run(&["lint", "--warn"]).1.contains("unlicensed-edge"));
}

/// A link the gate already reports, which the deleted class was the only one to describe.
#[test]
fn a_merge_is_refused_where_only_the_deleted_class_describes_a_link_at_it() {
    let c = Corpus::new();
    split(&c);
    commit(&c);
    mirror(&c, CANYON, "gage");
    link(&c, GAUGED, "../canyon/lower-canyon.yml");
    let why = "valley-bridge.yml: links to a `canyon` by `overlooks`, which only `canyon` declares";
    refused(&c, &MERGE, why);
    mirror(&c, REACH, "gage");
    runs(&c, &MERGE);
}

#[test]
fn a_merge_run_again_keeps_the_first_ones_record() {
    let c = Corpus::new();
    split(&c);
    let class = c.read(CANYON);
    let first_class = format!("# drawn from the 1998 survey\n{class}");
    crate::migrate_restructure::write(&c, CANYON, &first_class);
    let merge = ["migrate", "merge", "canyon", "reach"];
    runs(&c, &merge);
    let name = "merge-canyon-into-reach";
    let paths = ["migrations", "decisions"].map(|d| format!(".yidam/{d}/{name}.yml"));
    let first = paths.each_ref().map(|p| c.read(p));
    // The class file as it was written, comment and all.
    let record: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&first[0]).expect("the record parses");
    let held = record.get("removed").and_then(|r| r.get(CANYON));
    let held = held.and_then(|h| h.get(0)).and_then(|t| t.as_str());
    assert_eq!(held, Some(first_class.as_str()));

    split(&c);
    runs(&c, &merge);
    assert_eq!(paths.each_ref().map(|p| c.read(p)), first);
    for again in [
        "split-canyon-out-of-reach-2",
        "merge-canyon-into-reach-2",
        name,
    ] {
        leaves_the_pair(&c, again);
    }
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
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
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

/// `merge canyon reach`, stopped by a real failure after its first files are in place: the
/// directory it moves an instance out of refuses the deletion. `None` where root writes
/// through the mode, and there is no failure to see.
#[cfg(unix)]
fn stopped(c: &Corpus) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    split(c);
    commit(c);
    let dir = c.path().join(".yidam/corpus/canyon");
    let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o555);
    let refused = std::fs::write(dir.join("probe"), "").is_err();
    let (ok, out) = c.run(&MERGE);
    mode(0o755);
    if !refused {
        return None;
    }
    assert!(!ok && out.contains("stopped partway"), "{out}");
    Some(".yidam/migrations/merge-canyon-into-reach.yml".into())
}

/// Every file under `.yidam/` and its bytes: the tree is already dirty when a run has stopped.
#[cfg(unix)]
fn everything(c: &Corpus) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(c.path().join(".yidam"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).unwrap()))
        .collect()
}

/// Nobody has to run `migrate` again to learn of it (#2550): `doctor` names the record and the way
/// back.
#[cfg(unix)]
#[test]
fn doctor_fails_on_a_migration_that_stopped_partway() {
    let c = Corpus::new();
    let row = || c.run(&["doctor", "--only", "migration"]);
    let (ok, out) = row();
    assert!(
        ok && out.contains("no unfinished migration recorded"),
        "{out}"
    );
    let Some(record) = stopped(&c) else { return };
    let (ok, out) = row();
    assert!(!ok, "{out}");
    let marked = format!("{record} is marked `unfinished: true`");
    assert!(out.contains(&marked), "{out}");
    assert!(out.contains("→ The record holds every file"), "{out}");
}

#[cfg(unix)]
#[test]
fn no_migration_runs_over_one_that_stopped_partway_until_it_is_undone() {
    use yidam_core::yaml::Value;
    let c = Corpus::new();
    let Some(record) = stopped(&c) else { return };
    let left = everything(&c);
    let marked = format!("{record} is marked `unfinished: true`");
    // The same operation, another that restructures, one that rewrites lines, and one that
    // creates a file: each with a dry run, which plans over the same files.
    for op in [
        &MERGE[..],
        &["migrate", "remove-property", "reach", "regulated"],
        &["migrate", "class", "gage", "station"],
        &["migrate", "scaffold", "--entry", "gemini"],
    ] {
        let dry = [&op[..1], &["--dry-run"], &op[1..]].concat();
        for args in [op, &dry] {
            let (ok, out) = c.run(args);
            assert!(!ok, "{op:?} should be refused:\n{out}");
            for said in [&marked, "`before:`", "delete the record", "`creating:`"] {
                assert!(out.contains(said), "{op:?}: {said} in {out}");
            }
            assert_eq!(everything(&c), left, "{op:?} touched the tree");
        }
    }
    let class = ["class", "gage", "station"];
    let (_, json) = c.run(&[&["migrate", "--dry-run", "--format", "json"][..], &class].concat());
    assert!(
        json.contains("\"blocked\"") && json.contains(&record),
        "{json}"
    );

    // What the refusal says to do, and nothing else.
    let held: Value = yidam_core::yaml::from_str(&c.read(&record)).expect("the record parses");
    for (file, text) in held.get("before").and_then(Value::as_mapping).unwrap() {
        crate::migrate_restructure::write(&c, file.as_str().unwrap(), text.as_str().unwrap());
    }
    std::fs::remove_file(c.path().join(&record)).unwrap();
    for file in held.get("creating").and_then(Value::as_sequence).unwrap() {
        let _ = std::fs::remove_file(c.path().join(file.as_str().unwrap()));
    }
    assert!(!c.dirty(), "undoing it left something behind");
    runs(&c, &MERGE);
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
    assert!(!c
        .path()
        .join(".yidam/migrations/merge-canyon-into-reach-2.yml")
        .exists());
}

#[test]
fn a_record_that_does_not_read_blocks_the_next_migration() {
    let c = Corpus::new();
    split(&c);
    let record = ".yidam/migrations/split-canyon-out-of-reach.yml";
    let text = c.read(record);
    let conflicted = format!("<<<<<<< HEAD\n{text}=======\n>>>>>>> main\n");
    crate::migrate_restructure::write(&c, record, &conflicted);
    commit(&c);
    let why = format!("{record} does not read as a migration record");
    refused(&c, &MERGE, &why);
    crate::migrate_restructure::write(&c, record, &text);
    runs(&c, &MERGE);
}
