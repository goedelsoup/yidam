//! One dialogue over a class whose instances outgrew it (#2134, RFC-0096).
//!
//! The order is the `revising-a-class` skill's: read `fit`, put each candidate to a person,
//! record what was declined, take what was drafted, migrate what belongs elsewhere. The
//! property held here is the one the issue asks for: every undeclared relationship past the
//! threshold comes out declared, migrated or declined on the record, and asking again drafts
//! none of them.

use crate::common::{self, yidam, Run};
use std::collections::BTreeSet;
use std::path::Path;

fn git(dir: &Path, args: &[&str]) -> String {
    common::git::out_at(dir, args, "@1700000000 +0000")
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn run(dir: &Path, args: &[&str]) -> Run {
    Run::of(
        yidam()
            .current_dir(dir)
            .args(args)
            .env("GIT_AUTHOR_DATE", "@1700000000 +0000")
            .env("GIT_COMMITTER_DATE", "@1700000000 +0000"),
    )
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let run = run(dir, &[args, &["--format", "json"]].concat());
    run.ok();
    run.json()
}

/// Every path `report` emits is declared. The goldens' fixture has neither a set in prose nor
/// a threshold, so these are the rows no golden reaches.
fn declared(report: &serde_json::Value, reaches: &[&str]) {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = BTreeSet::new();
    common::paths_of(report, "", &mut emitted);
    for path in &emitted {
        assert!(common::declares(&schema, path), "`{path}` is undeclared");
    }
    for path in reaches {
        assert!(emitted.contains(*path), "{path}: {emitted:?}");
    }
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn class(dir: &Path, name: &str, rest: &str) {
    write(
        dir,
        &format!(".yidam/corpus/{name}.ont.yml"),
        &format!("class: {name}\nlabel: {name}\ndescription: |\n  A {name}.\n{rest}"),
    );
}

fn node(dir: &Path, class: &str, name: &str, properties: &str, links: &[(&str, &str)]) {
    let links: String = links
        .iter()
        .map(|(rel, to)| format!("  - target: ../{to}.yml\n    relationship: {rel}\n"))
        .collect();
    write(
        dir,
        &format!(".yidam/corpus/{class}/{name}.yml"),
        &format!(
            "class: {class}\nlabel: {name}\ndescription: |\n  One {class}.\n{properties}links:\n  \
             - target: ../{class}.ont.yml\n    relationship: instance-of\n{links}"
        ),
    );
}

/// Three wells. All three author `drilled-by` and `overlies`, two author `near`, and one
/// `photographed-from`. None is declared, and `status` keeps its values in prose.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        ".yidam/config.toml",
        "[propose]\nrevise_class_after = 2\n",
    );
    class(root, "driller", "");
    class(root, "aquifer", "");
    class(root, "site", "");
    class(
        root,
        "well",
        "properties:\n  - name: status\n    type: string\n    required: false\n    \
         description: One of active | plugged.\n\
         # Where it stands.\nedges:\n  - relationship: at\n    target: site\n    \
         direction: out\n    description: The site it was drilled on.\n",
    );
    node(root, "driller", "acme", "", &[]);
    node(root, "aquifer", "sandstone", "", &[]);
    for name in ["one", "two", "three"] {
        node(root, "site", name, "", &[]);
        let at = format!("site/{name}");
        let mut links = vec![
            ("at", at.as_str()),
            ("drilled-by", "driller/acme"),
            ("overlies", "aquifer/sandstone"),
        ];
        match name {
            "one" => links.push(("photographed-from", "site/two")),
            "two" => links.push(("near", "well/one")),
            _ => links.push(("near", "well/two")),
        }
        node(
            root,
            "well",
            name,
            "properties:\n  status: active\n",
            &links,
        );
    }
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "tester@example.org"]);
    git(root, &["config", "user.name", "Tester"]);
    commit(root, "genesis: corpus");
    dir
}

fn subjects(report: &serde_json::Value) -> Vec<String> {
    report["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["verb"] == "revise")
        .map(|p| p["subject"].as_str().unwrap().to_string())
        .collect()
}

fn undeclared(dir: &Path, class: &str) -> BTreeSet<String> {
    json(dir, &["fit"])["classes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["class"] == class)
        .flat_map(|c| c["undeclared"].as_array().unwrap().clone())
        .map(|u| u["relationship"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_undeclared_relationship_ends_declared_migrated_or_declined() {
    let dir = fixture();
    let root = dir.path();

    // What the person is shown first: what `fit` reads, and what would be drafted from it.
    // One node's `photographed-from` is a coinage and is in the first and not the second.
    assert_eq!(
        undeclared(root, "well"),
        ["drilled-by", "near", "overlies", "photographed-from"]
            .map(String::from)
            .into()
    );
    let first = json(root, &["propose", "--dry-run"]);
    assert_eq!(
        subjects(&first),
        [
            "well declares `drilled-by`",
            "well declares `overlies`",
            "well declares `near`",
            "well closes the values of `status`",
        ]
    );

    // Declined: `near`, on the record and before anything is written.
    write(
        root,
        ".yidam/decisions/near-stays-a-coinage.yml",
        "id: near-stays-a-coinage\nsummary: Nearness is computed from the sites.\n\
         reviews: ontology\ndeclines:\n  - class: well\n    edge: near\n",
    );
    commit(root, "decide: near stays a coinage");

    // What is left coined still says the vocabulary is open, so that is drafted now.
    let report = json(root, &["propose"]);
    assert_eq!(
        subjects(&report),
        [
            "well declares `drilled-by`",
            "well declares `overlies`",
            "well closes the values of `status`",
            "well states `edge_policy: characteristic`",
        ]
    );
    declared(&report, &["withheld[].record", "revise_class_after"]);
    assert_eq!(report["withheld"][0]["declined"], "edge: near");
    common::assert_prints(
        "propose",
        [&report],
        &[
            "proposals[].verb = revise",
            "withheld[].check",
            "withheld[].declined",
            "withheld[].node",
            "withheld[].record",
            "written.branch",
            "written.commits",
        ],
    );
    assert_eq!(
        report["withheld"][0]["record"],
        ".yidam/decisions/near-stays-a-coinage.yml"
    );

    // Nothing merged itself.
    assert!(undeclared(root, "well").contains("drilled-by"));
    let branch = report["branch"].as_str().unwrap();
    let shape = git(root, &["log", "--format=%s", &format!("HEAD..{branch}")]);
    assert!(shape.lines().all(|s| s.starts_with("revise: ")), "{shape}");

    // Declared: the person takes the branch.
    git(root, &["merge", "-q", "--ff-only", branch]);
    let written = std::fs::read_to_string(root.join(".yidam/corpus/well.ont.yml")).unwrap();
    assert!(written.contains("# Where it stands.\nedges:"), "{written}");
    run(root, &["lint"]).ok();

    // Migrated: what a well overlies is a fact about its site.
    let migrate = [
        "migrate",
        "--decision",
        "near-stays-a-coinage",
        "move-edge",
        "well",
        "overlies",
        "site",
        // One well is photographed from a second site, so say which link names its own.
        "--via",
        "at",
    ];
    run(root, &[&["migrate", "--dry-run"], &migrate[1..]].concat()).ok();
    run(root, &migrate).ok();
    commit(root, "migrate: what a well overlies belongs to its site");
    assert_eq!(undeclared(root, "site"), BTreeSet::new());

    // Every one of them has an answer, and asking again drafts none of them.
    assert_eq!(
        undeclared(root, "well"),
        ["near", "photographed-from"].map(String::from).into()
    );
    let again = json(root, &["propose"]);
    assert_eq!(subjects(&again), Vec::<String>::new());
    assert_eq!(again["withheld"].as_array().unwrap().len(), 1);
    run(root, &["lint"]).ok();

    // A decline stands until a record replaces it.
    write(
        root,
        ".yidam/decisions/near-is-declared.yml",
        "id: near-is-declared\nsummary: Surveyors asked for it.\n\
         supersedes: near-stays-a-coinage\n",
    );
    commit(root, "decide: near is declared after all");
    let back = json(root, &["propose", "--dry-run"]);
    assert_eq!(subjects(&back), ["well declares `near`"]);
}

/// The threshold is the corpus's. A corpus that has not written one is shown the rows by
/// `fit` and is drafted nothing.
#[test]
fn without_the_declaration_no_class_change_is_drafted() {
    let dir = fixture();
    let root = dir.path();
    std::fs::remove_file(root.join(".yidam/config.toml")).unwrap();
    commit(root, "decide: no threshold");
    let report = json(root, &["propose", "--dry-run"]);
    assert_eq!(subjects(&report), Vec::<String>::new());
    assert!(report["revise_class_after"].is_null());
    assert!(undeclared(root, "well").contains("drilled-by"));
}

/// A value the description does not list would fail the gate the day the set closed, so `fit`
/// reports it and `propose` says why it drafted nothing.
#[test]
fn a_set_an_instance_steps_outside_is_reported_and_not_drafted() {
    let dir = fixture();
    let root = dir.path();
    node(root, "well", "four", "properties:\n  status: silted\n", &[]);
    commit(root, "establish: a silted well");

    let fit = json(root, &["fit"]);
    declared(&fit, &["classes[].prose_sets[].outside[].value"]);
    let well = fit["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["class"] == "well")
        .unwrap();
    assert_eq!(
        well["prose_sets"][0],
        serde_json::json!({
            "name": "status",
            "values": ["active", "plugged"],
            "nodes": 3,
            "outside": [{ "value": "silted", "nodes": 1 }],
        })
    );

    common::assert_field_printed("fit", "classes[].prose_sets", [&fit], &[]);
    let report = json(root, &["propose", "--dry-run"]);
    assert!(!subjects(&report).iter().any(|s| s.contains("status")));
    let skipped = &report["skipped"][0];
    assert_eq!(skipped["check"], "fit/prose_sets", "{report:#}");
    assert!(skipped["reason"].as_str().unwrap().contains("silted"));
}

/// Run `propose` and hold every commit on its branch to adding lines and taking none away,
/// then return the subjects in commit order and `rel` as the branch leaves it.
fn proposed(root: &Path, rel: &str) -> (Vec<String>, String) {
    let report = json(root, &["propose"]);
    let branch = report["branch"].as_str().unwrap();
    let range = format!("HEAD..{branch}");
    let log = git(root, &["log", "--reverse", "--format=%h %s", &range]);
    let mut subjects = Vec::new();
    for line in log.lines() {
        let (sha, subject) = line.split_once(' ').unwrap();
        let diff = git(root, &["show", "--format=", "--numstat", sha]);
        let counts: Vec<&str> = diff.split_whitespace().collect();
        assert_ne!(counts[0], "0", "{subject} adds nothing");
        assert_eq!(counts[1..], ["0", rel], "{subject} takes a line away");
        subjects.push(subject.to_string());
    }
    let tip = git(root, &["show", &format!("{branch}:{rel}")]);
    (subjects, tip)
}

const WELL: &str = ".yidam/corpus/well.ont.yml";

/// The well class with `extra` on its end, committed.
fn well_with(root: &Path, extra: &str) {
    let text = std::fs::read_to_string(root.join(WELL)).unwrap();
    write(root, WELL, &format!("{text}{extra}"));
    commit(root, "revise: the well class says what it is");
}

/// Each commit holds the whole file, so a class change drafted from the text on disk took back
/// out the finding the commit before it had recorded.
#[test]
fn a_finding_and_class_changes_on_one_file_all_reach_the_branch() {
    let dir = fixture();
    let root = dir.path();
    well_with(root, "foundational_type:\n  ontology: nope\n  type: x\n");
    let (subjects, tip) = proposed(root, WELL);
    assert_eq!(subjects.len(), 5, "{subjects:#?}");
    assert!(subjects[0].starts_with("open: well"), "{subjects:#?}");
    assert!(
        subjects[1..].iter().all(|s| s.starts_with("revise: ")),
        "{subjects:#?}"
    );
    for held in [
        "foundational-type-malformed",
        "relationship: drilled-by",
        "relationship: overlies",
        "relationship: near",
        "values: [active, plugged]",
    ] {
        assert_eq!(tip.matches(held).count(), 1, "{held}:\n{tip}");
    }
}

/// The same, for two checks that gate on one node.
#[test]
fn two_findings_on_one_node_both_reach_the_branch() {
    let dir = fixture();
    let root = dir.path();
    std::fs::remove_file(root.join(".yidam/config.toml")).unwrap();
    well_with(
        root,
        "bfo_type: site\nfoundational_type:\n  ontology: nope\n  type: x\n",
    );
    let (subjects, tip) = proposed(root, WELL);
    assert_eq!(subjects.len(), 2, "{subjects:#?}");
    assert!(
        subjects.iter().all(|s| s.starts_with("open: well")),
        "{subjects:#?}"
    );
    assert_eq!(tip.matches("check:").count(), 2, "{tip}");
}
