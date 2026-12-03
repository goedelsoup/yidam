//! Two nodes that cannot be told apart are reported, end to end (#1911).
//!
//! The rules are tested beside the checks, in `cmd/lint/checks/copies.rs`. What is held here is
//! what only the binary can show: that both checks are on the roster, that a `label-shared`
//! finding lands on the node's `label:` line, that neither check is held against a corpus by a
//! gating run, and that a dependency installed under `.yidam/tonpa/` is not compared with the
//! corpus that installed it.

use crate::common;

use std::path::Path;

const PERSON: &str = "label: Person\ndescription: A human being.\nproperties:\n  - name: \
                      born\n    type: date\n";

/// `PERSON` relabelled and reworded, every declaration intact.
const INDIVIDUAL: &str = "label: Individual\ndescription: One human.\nproperties:\n  - name: \
                          born\n    type: date\n";

fn person(label: &str) -> String {
    format!("class: person\nlabel: {label}\ndescription: A resident of the county.\n")
}

/// Stage `files` under `.yidam/corpus/` in a repository of their own.
fn staged(files: &[(&str, String)]) -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    let corpus = src.path().join(".yidam/corpus");
    for (rel, body) in files {
        let path = corpus.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    common::stage(src.path(), "genesis: near copies")
}

/// What `lint --warn --format json` reports under `check`, and the check's own severity.
fn findings(root: &Path, check: &str) -> (String, Vec<serde_json::Value>) {
    let report = common::run(root, &["lint", "--warn", "--format", "json"]).json();
    let entry = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == check)
        .unwrap_or_else(|| panic!("`{check}` is not on the roster: {report}"));
    (
        entry["severity"].as_str().unwrap().to_string(),
        entry["violations"].as_array().unwrap().clone(),
    )
}

/// What a gating run holds against the corpus: everything `lint` prints after it has listed
/// its findings.
///
/// The corpora here are one class and a node or two, and a node that links nothing is an
/// `orphan-out` error, so the run fails. That failure is what makes the list worth reading:
/// it shows the gate is on, and a warning is absent from it because it is a warning.
fn held_against(root: &Path) -> String {
    let run = common::run(root, &["lint"]);
    run.failed();
    let said = run.said();
    let (_, held) = said
        .split_once("not in the baseline")
        .unwrap_or_else(|| panic!("the run names nothing as introduced:\n{said}"));
    assert!(held.contains("[orphan-out]"), "{said}");
    held.to_string()
}

#[test]
fn a_shared_label_is_reported_on_each_instance_at_its_label_line() {
    let repo = staged(&[
        ("person.ont.yml", PERSON.to_string()),
        ("person/a.yml", person("Samuel Baxter")),
        ("person/b.yml", person("samuel baxter.")),
        ("person/c.yml", person("Someone Else")),
    ]);
    let (severity, found) = findings(repo.path(), "label-shared");
    assert_eq!(severity, "warn");
    let at: Vec<(&str, u64)> = found
        .iter()
        .map(|v| {
            (
                v["node"].as_str().unwrap(),
                v["span"]["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        at,
        [
            (".yidam/corpus/person/a.yml", 2),
            (".yidam/corpus/person/b.yml", 2)
        ],
        "{found:?}"
    );
    assert!(found[0]["detail"]
        .as_str()
        .unwrap()
        .contains("`.yidam/corpus/person/b.yml` in `person`"));

    // A warning: printed by a gating run, and not among what that run holds against the corpus.
    let said = common::run(repo.path(), &["lint"]).said();
    assert!(said.contains("WARN [label-shared]"), "{said}");
    let held = held_against(repo.path());
    assert!(!held.contains("label-shared"), "{held}");
}

#[test]
fn two_classes_of_one_shape_are_reported_on_each_class_file() {
    let repo = staged(&[
        ("person.ont.yml", PERSON.to_string()),
        ("individual.ont.yml", INDIVIDUAL.to_string()),
        ("person/a.yml", person("Samuel Baxter")),
    ]);
    let (severity, found) = findings(repo.path(), "class-shape-shared");
    assert_eq!(severity, "warn");
    let nodes: Vec<&str> = found.iter().map(|v| v["node"].as_str().unwrap()).collect();
    assert_eq!(
        nodes,
        [
            ".yidam/corpus/individual.ont.yml",
            ".yidam/corpus/person.ont.yml"
        ],
        "{found:?}"
    );
    assert!(findings(repo.path(), "label-shared").1.is_empty());
    let held = held_against(repo.path());
    assert!(!held.contains("class-shape-shared"), "{held}");
}

/// A dependency holds its own `person` class and its own Samuel Baxter. Neither is this
/// corpus's to rename or merge, so neither is compared with what this corpus holds.
#[test]
fn a_dependency_is_not_compared_with_the_corpus_that_installed_it() {
    let repo = staged(&[
        ("person.ont.yml", PERSON.to_string()),
        ("person/a.yml", person("Samuel Baxter")),
    ]);
    let root = repo.path();
    common::lock_names(root, &["upstream"]);
    let dep = root.join(".yidam/tonpa/upstream");
    std::fs::create_dir_all(dep.join("corpus/person")).unwrap();
    std::fs::write(
        dep.join("manifest.yml"),
        "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n",
    )
    .unwrap();
    std::fs::write(dep.join("corpus/person.ont.yml"), INDIVIDUAL).unwrap();
    std::fs::write(dep.join("corpus/person/a.yml"), person("Samuel Baxter")).unwrap();

    // The dependency is really there to be compared: the model reads its node.
    let foreign = yidam::model::dependency_nodes(root, "upstream").unwrap();
    assert_eq!(foreign.len(), 1, "{foreign:?}");
    assert_eq!(foreign[0].label, "Samuel Baxter");

    assert!(findings(root, "label-shared").1.is_empty());
    assert!(findings(root, "class-shape-shared").1.is_empty());
}
