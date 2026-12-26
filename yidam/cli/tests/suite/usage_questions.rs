//! A question raised from usage, from the served call to the commit (#1909).
//!
//! `src/cmd/propose/usage/tests.rs` holds which gaps are drafted. What is held here needs a real
//! server and a real fold: that nothing a caller typed reaches the branch, that only what is
//! committed is read, and that a decline outlasts the calls that follow it.

use std::path::Path;

use serde_json::{json, Value};

use super::mcp_serve::{stage_corpus, McpClient};
use crate::common::{self, git};

const CONCEPT: &str = ".yidam/corpus/concept.ont.yml";
const NOTE: &str = ".yidam/corpus/note.ont.yml";

/// An anchor, a predicate's value, an undeclared name and a word `covers` cannot place. The
/// corpus keeps the words, which is the case where this machine holds the most to leak.
const TYPED: [&str; 4] = ["hydrangea", "marsupial", "kumquat", "zzqqxxwv"];

fn commit(root: &Path, message: &str) {
    git::git(root, &["add", "-A"]);
    git::git(root, &["commit", "-qm", message]);
}

fn config(root: &Path, propose: &str) {
    std::fs::write(
        root.join(".yidam/config.toml"),
        format!("[serve]\nrecord = true\nrecord_words = true\nact = true\n\n{propose}"),
    )
    .unwrap();
}

/// The conformance corpus under `propose`, asked for what it lacks and folded.
fn asked_corpus(propose: &str) -> tempfile::TempDir {
    let repo = stage_corpus("corpus");
    let root = repo.path();
    config(root, propose);
    std::fs::write(root.join(".gitignore"), ".yidam/record/\n").unwrap();
    // A property to put a value in: a predicate on an undeclared one is refused.
    let note = std::fs::read_to_string(root.join(NOTE)).unwrap();
    std::fs::write(
        root.join(NOTE),
        format!(
            "{note}properties:\n  - name: species\n    type: string\n    description: What it is.\n"
        ),
    )
    .unwrap();
    commit(root, "decide: record what is asked");
    ask(root);
    common::run(root, &["record", "--fold"]).ok();
    repo
}

/// Two calls for `note`, which has no instance, and three for `supersedes`, which none authors.
fn ask(root: &Path) {
    let mut client = McpClient::spawn(root);
    client.initialize();
    for query in [
        "note",
        "note[species=marsupial]",
        "concept -supersedes-> concept",
        "concept~\"embedding space hydrangea\" -supersedes-> concept",
        "concept -supersedes-> concept",
        "concept -kumquat-> concept",
    ] {
        client.tool_json("query", json!({ "query": query }));
    }
    client.tool_json(
        "covers",
        json!({ "question": "Which knowledge graph holds zzqqxxwv?" }),
    );
}

fn propose(root: &Path, args: &[&str]) -> Value {
    let all = [&["propose", "--format", "json"], args].concat();
    let report = common::run(root, &all).ok().json();
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&report, "", &mut emitted);
    for path in &emitted {
        assert!(common::declares(&schema, path), "`{path}` is undeclared");
    }
    report
}

/// The usage drafts of a report, as `(node, check, count said)`.
fn drafted(report: &Value) -> Vec<(String, String, String)> {
    report["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["check"].as_str().unwrap().starts_with("usage/"))
        .map(|p| {
            let detail = p["detail"].as_str().unwrap();
            let count = detail.split(": ").nth(1).unwrap();
            (
                p["node"].as_str().unwrap().into(),
                p["check"].as_str().unwrap().into(),
                count.split(' ').next().unwrap().into(),
            )
        })
        .collect()
}

fn row(node: &str, check: &str, count: &str) -> (String, String, String) {
    (node.into(), format!("usage/{check}"), count.into())
}

#[test]
fn what_callers_kept_asking_for_is_drafted_and_nothing_they_typed_is() {
    let repo = asked_corpus("[propose]\nopen_gap_after = 2\n");
    let root = repo.path();
    // The record does hold the words, or this shows nothing.
    let record = std::fs::read_to_string(root.join(".yidam/record/calls.jsonl")).unwrap();
    assert!(record.contains("zzqqxxwv") && record.contains("kumquat"));

    let report = propose(root, &[]);
    assert_eq!(report["open_gap_after"], 2);
    assert_eq!(
        drafted(&report),
        [
            row(NOTE, "class-unpopulated/note", "2"),
            row(CONCEPT, "relationship-unauthored/supersedes", "3"),
        ],
        "{report:#}"
    );

    let branch = report["branch"].as_str().unwrap();
    let range = format!("HEAD..{branch}");
    let log = git::out(root, &["log", "-p", "--format=fuller", &range]);
    let said = common::run(root, &["propose", "--dry-run"])
        .ok()
        .stdout
        .clone();
    let listed = common::run(root, &["propose", "list"]).ok().stdout.clone();
    for (what, text) in [
        ("the branch", &log),
        ("the report", &report.to_string()),
        ("the text", &said),
        ("the list", &listed),
    ] {
        for typed in TYPED {
            assert!(!text.contains(typed), "`{typed}` is in {what}:\n{text}");
        }
        assert!(!text.contains("sha256"), "an id is in {what}:\n{text}");
    }
    assert!(
        log.contains("raised from usage: no `supersedes` in 3 calls"),
        "{log}"
    );

    // `accept` undoes a draft that brings the gate a finding, so these bring none.
    let hashes = git::out(
        root,
        &["log", "--reverse", "--format=%h", "--grep=usage/", &range],
    );
    let taken: Vec<&str> = ["propose", "accept"]
        .into_iter()
        .chain(hashes.split_whitespace())
        .collect();
    assert_eq!(taken.len(), 4, "{hashes}");
    common::run(root, &taken).ok();
    assert!(drafted(&propose(root, &["--dry-run"])).is_empty());
}

/// Take every draft of `verb`, as the report's branch holds them.
fn accept(root: &Path, report: &Value, verb: &str) {
    let range = format!("HEAD..{}", report["branch"].as_str().unwrap());
    let grep = format!("--grep=^{verb}: ");
    let hashes = git::out(root, &["log", "--reverse", "--format=%h", &grep, &range]);
    let taken: Vec<&str> = ["propose", "accept"]
        .into_iter()
        .chain(hashes.split_whitespace())
        .collect();
    common::run(root, &taken).ok();
}

/// The classes `open-questions` says a question is in, and the count on the `questions` clock.
fn listed(root: &Path) -> (Vec<String>, String) {
    let report = common::run(root, &["open-questions", "--format", "json"])
        .ok()
        .json();
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&report, "", &mut emitted);
    for path in &emitted {
        assert!(common::declares(&schema, path), "`{path}` is undeclared");
    }
    let files = report["class_questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["file"].as_str().unwrap().to_string())
        .collect();
    let due = common::run(root, &["due", "--format", "json"]).json();
    let clock = due["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "questions")
        .unwrap();
    (files, clock["detail"].as_str().unwrap().to_string())
}

/// From the draft to its close: listed while it stands, kept when only the licence or the fold
/// is gone, and retired when the corpus fills the gap, leaving the class file as it was.
#[test]
fn a_question_in_a_class_file_is_listed_until_the_gap_is_filled_and_then_closed() {
    let repo = asked_corpus("[propose]\nopen_gap_after = 2\n");
    let root = repo.path();
    let before = std::fs::read_to_string(root.join(NOTE)).unwrap();
    let (none, clock) = listed(root);
    assert!(none.is_empty());
    let nodes: usize = clock.split(' ').next().unwrap().parse().unwrap();

    accept(root, &propose(root, &[]), "open");
    let (files, clock) = listed(root);
    assert_eq!(files, [CONCEPT, NOTE]);
    let report = common::run(root, &["open-questions", "--format", "json"]).json();
    common::assert_field_printed("open-questions", "class_questions", [&report], &[]);
    assert!(
        clock.starts_with(&format!("{} open question(s)", nodes + 2)),
        "{clock}"
    );

    config(root, "");
    std::fs::remove_file(root.join(".yidam/consumption.json")).unwrap();
    commit(root, "decide: ask nothing from usage");
    let report = propose(root, &["--dry-run"]);
    assert_eq!(drafted(&report), [], "{report:#}");

    std::fs::create_dir_all(root.join(".yidam/corpus/note")).unwrap();
    std::fs::write(
        root.join(".yidam/corpus/note/first.yml"),
        "class: note\nlabel: First\ndescription: |\n  A note.\nlinks:\n  \
         - target: ../note.ont.yml\n    relationship: instance-of\n",
    )
    .unwrap();
    commit(root, "establish: a first note");
    let report = propose(root, &[]);
    assert_eq!(
        drafted(&report),
        [row(NOTE, "class-unpopulated/note", "2")],
        "{report:#}"
    );
    common::assert_prints("propose", [&report], &["proposals[].verb = close"]);
    accept(root, &report, "close");
    assert_eq!(std::fs::read_to_string(root.join(NOTE)).unwrap(), before);
    assert_eq!(listed(root).0, [CONCEPT]);
}

#[test]
fn without_the_key_no_question_is_drafted() {
    let repo = asked_corpus("");
    let report = propose(repo.path(), &["--dry-run"]);
    assert!(report["open_gap_after"].is_null(), "{report:#}");
    assert!(drafted(&report).is_empty(), "{report:#}");
    // Nor is anything said of a gap that was not licensed.
    assert!(
        !report["skipped"].to_string().contains("usage"),
        "{report:#}"
    );
}

/// The draft is a function of the commit: a call not yet folded adds nothing to it, and a clone
/// with no record of its own drafts the same.
#[test]
fn only_the_committed_fold_is_read() {
    let repo = asked_corpus("[propose]\nopen_gap_after = 3\n");
    let root = repo.path();
    let first = propose(root, &["--dry-run"]);
    assert_eq!(
        drafted(&first),
        [row(CONCEPT, "relationship-unauthored/supersedes", "3")]
    );
    ask(root);
    assert_eq!(propose(root, &["--dry-run"]), first);
    std::fs::remove_dir_all(root.join(".yidam/record")).unwrap();
    assert_eq!(propose(root, &["--dry-run"]), first);
}

/// The contract says what `propose` answers with, and this adds no field to it.
#[test]
fn the_tool_drafts_the_same_and_answers_in_the_contracts_fields() {
    let repo = asked_corpus("[propose]\nopen_gap_after = 2\n");
    let mut client = McpClient::spawn(repo.path());
    client.initialize();
    let answer = client.tool_json("propose", json!({ "dry_run": true }));
    let mut report = propose(repo.path(), &["--dry-run"]);
    assert_eq!(drafted(&answer).len(), 2, "{answer:#}");
    report.as_object_mut().unwrap().remove("open_gap_after");
    for key in answer.as_object().unwrap().keys() {
        assert!(report.get(key).is_some(), "`{key}` is not in the report");
    }
    assert!(answer.get("open_gap_after").is_none(), "{answer:#}");
}

/// The entry is copied from the commit it refuses, and more calls do not undo it.
#[test]
fn a_declined_question_is_not_drafted_after_more_calls_are_folded() {
    let repo = asked_corpus("[propose]\nopen_gap_after = 2\n");
    let root = repo.path();
    let report = propose(root, &[]);
    let branch = report["branch"].as_str().unwrap();
    let trailer = git::out(
        root,
        &[
            "log",
            "-1",
            "--format=%(trailers:key=Finding,valueonly)",
            branch,
        ],
    );
    let (check, node) = trailer.trim().split_once(' ').unwrap();
    assert_eq!(node, CONCEPT);
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/no-supersession.yml"),
        format!(
            "id: no-supersession\nsummary: Nothing here has been replaced yet.\ndeclines:\n  \
             - node: {node}\n    finding: {check}\n"
        ),
    )
    .unwrap();
    commit(root, "decide: nothing is superseded yet");
    let listed = common::run(root, &["propose", "list"]).ok().stdout.clone();
    assert!(
        listed.contains("declined by .yidam/decisions/no-supersession.yml"),
        "{listed}"
    );

    ask(root);
    common::run(root, &["record", "--fold"]).ok();
    let report = propose(root, &["--dry-run"]);
    assert_eq!(
        drafted(&report),
        [row(NOTE, "class-unpopulated/note", "4")],
        "{report:#}"
    );
    assert_eq!(report["withheld"][0]["check"], check);
}
