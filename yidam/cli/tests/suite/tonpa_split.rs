//! `yidam tonpa split --dry-run` — the cut report of RFC-0100 phase 0 (#2799).
//!
//! Held here and not by a golden: the shared report fixture has edges that run one way and no
//! source cited from two classes, so it reaches a third of the report. This corpus has what the
//! report is about. Edges cross a cut around `parameter` in both directions, one catalog entry
//! is cited from both sides, a class edge declaration on each side names a class on the other,
//! and a decision record, a skill, a bench set and a binding each name a moved node.

use std::path::Path;

use crate::common;

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Three classes and four nodes. `parameter` points at `model` twice, `model` points back once
/// and at `finding` once, `parameter/rate` points at `parameter/decay`, and one link dangles.
fn corpus() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    let c = ".yidam/corpus";
    write(
        root,
        &format!("{c}/parameter.ont.yml"),
        "class: parameter\nedges:\n  - relationship: parameterises\n    target: model\n    direction: out\n  - relationship: refines\n    target: parameter\n",
    );
    write(
        root,
        &format!("{c}/model.ont.yml"),
        "class: model\nedges:\n  - relationship: parameterises\n    target: parameter\n    direction: in\n  - relationship: calibrated-by\n    target: parameter\n  - relationship: supports\n    target: finding\n",
    );
    write(root, &format!("{c}/finding.ont.yml"), "class: finding\n");
    write(
        root,
        &format!("{c}/parameter/rate.yml"),
        "class: parameter\nlabel: Rate\nlinks:\n  - target: ../model/gravity.yml\n    relationship: parameterises\n    source: shared\n  - target: ./decay.yml\n    relationship: refines\n",
    );
    write(
        root,
        &format!("{c}/parameter/decay.yml"),
        "class: parameter\nlabel: Decay\nlinks:\n  - target: ../model/gravity.yml\n    relationship: parameterises\n    source: only-moved\n  - target: ../model/absent.yml\n    relationship: parameterises\n",
    );
    write(
        root,
        &format!("{c}/model/gravity.yml"),
        "class: model\nlabel: Gravity\nlinks:\n  - target: ../parameter/rate.yml\n    relationship: calibrated-by\n    source: shared\n  - target: ../finding/f.yml\n    relationship: supports\n    source: only-stays\n",
    );
    write(
        root,
        &format!("{c}/finding/f.yml"),
        "class: finding\nlabel: F\n",
    );
    for entry in ["shared", "only-moved", "only-stays", "unused"] {
        write(
            root,
            &format!(".yidam/catalog/{entry}.md"),
            "---\ntype: paper\n---\n",
        );
    }
    write(
        root,
        ".yidam/decisions/d1.yml",
        "id: d1\nsummary: kept parameter/rate apart from model/gravity\n",
    );
    write(
        root,
        ".yidam/skills/calibrate.md",
        "Read [the rate](../corpus/parameter/rate.yml), then parameter/decay.\n",
    );
    write(
        root,
        ".yidam/bench/questions.yml",
        "version: 1\nquestions:\n  - id: q1\n    cites: [parameter/decay]\n",
    );
    write(
        root,
        ".yidam/intersections/b.toml",
        "[subject]\ncorpus = \".\"\n[[layers]]\ncorpus = \"rules\"\n[layers.classes]\nasset = [\"parameter\", \"model\"]\n[[precedence]]\nover = \"rules:parameter/rate\"\nbecause = \"parameter/rate\"\n",
    );
    t
}

/// Every file under `root` with its bytes, so a run that wrote anything is seen.
fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(root).unwrap().display().to_string();
            (rel, std::fs::read(e.path()).unwrap())
        })
        .collect();
    out.sort();
    out
}

fn split(root: &Path, more: &[&str]) -> common::Run {
    common::run(root, &[&["tonpa", "split"], more].concat())
}

#[test]
fn the_text_reports_the_cut_and_writes_nothing() {
    let t = corpus();
    let before = tree(t.path());
    let r = split(
        t.path(),
        &[
            "--dry-run",
            "parameter",
            "--into",
            "../carved",
            "--as",
            "dependent",
        ],
    );
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    for line in [
        "tonpa split --dry-run: parameter --as dependent (nothing written)",
        "  into ../carved, which does not exist yet",
        "moves: 2 nodes in 1 class",
        "  parameter       2 nodes       2 leaving       1 arriving",
        "stays: 2 nodes in 2 classes",
        "edges: 5 between nodes. 1 inside the moved part, 1 inside the rest, 3 crossing",
        "  calibrated-by             0           1",
        "  parameterises             2           0",
        "sources: 1 cited from both sides, 1 from the moved part only, 1 from the rest only, 1 uncited",
        "  both: .yidam/catalog/shared.md",
        "declarations: 3 class edge declarations name a class on the other side",
        "  model (stays): parameterises <- parameter",
        "  parameter (moved): parameterises -> model",
        "names a moved node: 1 decision, 1 skill, 1 bench set, 1 binding",
        "  .yidam/intersections/b.toml (1 node: parameter/rate; 1 class: parameter)",
        "seams: --as dependent: the new corpus holds the seams. 2 written as they are, 1 rewritten from the far end (33.3% of the crossing edges)",
        "  the other way, --as dependency: the origin holds the seams. 1 written as they are, 2 rewritten from the far end (66.7% of the crossing edges)",
    ] {
        assert!(
            r.stdout.lines().any(|l| l == line),
            "no line {line:?} in:\n{}",
            r.stdout
        );
    }
    assert_eq!(tree(t.path()), before, "a dry run wrote to the corpus");
    assert!(!t.path().join("../carved").exists());
}

/// The same fields in JSON, both ways round, held to `report.schema.json` (#2747).
#[test]
fn the_json_carries_what_the_contract_declares() {
    let t = corpus();
    let there = t.path().display().to_string();
    let report = |more: &[&str]| {
        let r = split(
            t.path(),
            &[&["--dry-run", "--format", "json"], more].concat(),
        );
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        r.json()
    };
    let dependent = report(&["parameter", "--as", "dependent"]);
    let dependency = report(&["model", "finding", "--as", "dependency", "--into", &there]);
    let docs = [dependent.clone(), dependency.clone()];
    common::assert_emits("tonpa split", &docs, &[]);
    common::assert_shape("tonpa split", &docs, &[]);

    let cut = &dependent["cut"];
    assert_eq!(cut["applied"], false);
    assert_eq!(cut["as"], "dependent");
    assert!(cut.get("into").is_none() && cut.get("into_exists").is_none());
    assert_eq!(cut["moved"]["nodes"], 2);
    assert_eq!(cut["stays"]["nodes"], 2);
    assert_eq!(cut["edges"]["crossing"], 3);
    assert_eq!(cut["edges"]["out_of_moved"], 2);
    assert_eq!(cut["edges"]["into_moved"], 1);
    assert_eq!(
        cut["sources"]["both"],
        serde_json::json!([".yidam/catalog/shared.md"])
    );
    assert_eq!(cut["declarations"].as_array().unwrap().len(), 3);
    assert_eq!(cut["seams"]["holder"], "new");
    assert_eq!(cut["seams"]["rewritten"], 1);
    assert_eq!(cut["seams"]["other"]["rewritten"], 2);

    // The far side of the same cut: what left is what arrives, and the origin holds the seams.
    let far = &dependency["cut"];
    assert_eq!(far["into_exists"], true);
    assert_eq!(far["edges"]["out_of_moved"], 1);
    assert_eq!(far["edges"]["into_moved"], 2);
    assert_eq!(far["seams"]["holder"], "origin");
    assert_eq!(far["seams"]["as_written"], 2);
    assert_eq!(far["seams"]["rewritten"], 1);
}

/// The count of a crossing relationship is the count `query` walks: each of the two
/// `parameter` nodes authors one `parameterises` edge to a `model`.
#[test]
fn a_crossing_count_agrees_with_query() {
    let t = corpus();
    let cut = split(
        t.path(),
        &[
            "--dry-run",
            "parameter",
            "--as",
            "dependent",
            "--format",
            "json",
        ],
    )
    .json();
    let counted = cut["cut"]["edges"]["by_relationship"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["relationship"] == "parameterises")
        .map(|r| r["out_of_moved"].as_u64().unwrap())
        .unwrap();
    let asked = common::run(
        t.path(),
        &[
            "query",
            "model <-parameterises- parameter",
            "--format",
            "json",
        ],
    );
    assert_eq!(asked.code, 0, "{}{}", asked.stdout, asked.stderr);
    assert_eq!(asked.json()["matched"].as_u64().unwrap(), counted);
    assert_eq!(counted, 2);
}

#[test]
fn a_cut_that_cannot_be_made_is_refused_with_the_count() {
    let t = corpus();
    let before = tree(t.path());
    let refused = |args: &[&str], said: &str| {
        let r = split(t.path(), args);
        assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(said), "{args:?}: {}", r.stderr);
        assert_eq!(r.stdout, "", "{args:?} printed a report");
    };
    refused(
        &["--dry-run", "parameter", "modle", "--as", "dependent"],
        "1 of the 2 class(es) named is not in this corpus: modle",
    );
    refused(
        &[
            "--dry-run",
            "parameter",
            "model",
            "finding",
            "--as",
            "dependency",
        ],
        "all 3 classes of this corpus are named, so nothing would stay",
    );
    refused(
        &["--dry-run", "parameter"],
        "`--as dependent` or `--as dependency` is required, and there is no default",
    );
    // The split itself is a later phase, and nothing of it is built.
    refused(
        &["parameter", "--into", "../carved", "--as", "dependent"],
        "`tonpa split` moves nothing in this release",
    );
    assert_eq!(tree(t.path()), before);
    assert!(!t.path().join("../carved").exists());
}
