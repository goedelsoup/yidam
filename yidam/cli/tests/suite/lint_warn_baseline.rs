//! `lint --warn --format json` over a baseline that does not parse (#1651).
//!
//! `--warn` says it always exits 0. The text route kept that promise since #1623; the JSON
//! route read the baseline before it emitted anything and exited 1 with no report. It now
//! reports against an empty baseline and says so in `gate.baseline_unreadable`. Without
//! `--warn` both routes still refuse the baseline, and the JSON route prints nothing.
//!
//! The basic fixture's goldens cannot hold an unreadable baseline without moving every
//! runner graded against them, so this file stages the arm and holds what it emits to the
//! committed report schema.

use std::path::{Path, PathBuf};

use crate::common;

fn fixture() -> tempfile::TempDir {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sdks/parity/fixtures/reports/basic/repo");
    common::stage(&src, "genesis: unreadable baseline fixture")
}

fn schema() -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn parsed(stdout: &str) -> serde_json::Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("not one JSON report: {e}\n{stdout}"))
}

const BROKEN: &str = "entries: [unclosed\n";

/// The issue's reproduction: one report, exit 0, the same findings an empty baseline gives,
/// and a field that says the baseline was not read.
#[test]
fn warn_json_reports_over_a_baseline_that_does_not_parse() {
    let tmp = fixture();
    let root = tmp.path();
    let args = ["lint", "--warn", "--format", "json"];

    // No baseline at all: the report an empty one gives.
    let empty = common::run(root, &args);
    assert_eq!(empty.code, 0, "{}", empty.said());
    let mut empty = parsed(&empty.stdout);
    assert!(empty["gate"].get("baseline_unreadable").is_none());

    std::fs::write(root.join(".yidam/lint-baseline.yml"), BROKEN).unwrap();
    let r = common::run(root, &args);
    assert_eq!(r.code, 0, "{}", r.said());
    assert_eq!(r.stderr, "", "the report is the only thing said");
    let mut doc = parsed(&r.stdout);

    let validator = jsonschema::validator_for(&schema()).unwrap();
    let errors: Vec<String> = validator.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let declared = &schema()["properties"]["gate"]["properties"]["baseline_unreadable"];
    for key in ["path", "reason"] {
        assert!(declared["properties"].get(key).is_some(), "{declared:#}");
    }

    let gate = doc["gate"].as_object_mut().unwrap();
    let unreadable = gate.remove("baseline_unreadable").expect("named");
    assert_eq!(unreadable["path"], ".yidam/lint-baseline.yml");
    let reason = unreadable["reason"].as_str().unwrap();
    assert!(reason.contains("did not find expected"), "{reason}");
    assert!(
        !reason.contains(&*root.to_string_lossy()),
        "no machine path: {reason}"
    );
    assert_eq!(gate.remove("passed"), Some(false.into()));

    // Everything else is the report over no baseline: the envelope, every check, every count.
    empty["gate"].as_object_mut().unwrap().remove("passed");
    assert_eq!(doc, empty);
}

/// Without `--warn` nothing changed: both routes refuse the baseline and exit 1, and the
/// JSON route writes no report.
#[test]
fn without_warn_a_baseline_that_does_not_parse_still_fails() {
    let tmp = fixture();
    let root = tmp.path();
    std::fs::write(root.join(".yidam/lint-baseline.yml"), BROKEN).unwrap();

    let json = common::run(root, &["lint", "--format", "json"]);
    assert_eq!(json.code, 1, "{}", json.said());
    assert_eq!(json.stdout, "", "no report");
    assert!(json.stderr.contains("lint-baseline.yml"), "{}", json.stderr);
    assert!(
        json.stderr.contains("did not find expected"),
        "{}",
        json.stderr
    );

    let text = common::run(root, &["lint"]);
    assert_eq!(text.code, 1, "{}", text.said());
    assert!(
        text.stderr.contains("did not find expected"),
        "{}",
        text.stderr
    );

    // The text route under `--warn` is #1623's, and says nothing about the baseline.
    let warn = common::run(root, &["lint", "--warn"]);
    assert_eq!(warn.code, 0, "{}", warn.said());
    assert!(!warn.said().contains("lint-baseline"), "{}", warn.said());
}
