//! Each conformance case must produce the result its `expected.json` records (RFC-0068 §3).
//!
//! `yidam/sdks/conformance/cases/` is what a producer that never builds yidam runs its own
//! validator over. So a case is only worth shipping if the release it ships with really
//! produces what it says, and this is where that is held: each case is staged per
//! `conformance/stage.toml`, the real binary runs `graph-check` and `lint` over it, and the
//! two reports are projected onto the case's shape and compared.
//!
//! **What is fixed is which checks fire, on which node, at which severity.** A message, a
//! rationale and a `detail` are free to change, so the projection drops them. `graph-check`
//! has no per-issue id, so it is matched by file: whether it passed, and which nodes and
//! which class files had issues.
//!
//! `UPDATE_GOLDENS=1` rewrites every `expected.json`. The recipe is read from the committed
//! `stage.toml` rather than restated here, because it ships in the asset and a consumer's
//! runner stages from the same file.

use crate::common::yidam;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common;

fn conformance() -> PathBuf {
    common::repo_root().join("yidam/sdks/conformance")
}

/// Every case directory, by name.
fn cases() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(conformance().join("cases"))
        .expect("conformance/cases")
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_map(Result::ok)
    {
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

/// Copy `cases/<case>/repo/` into a temporary directory and commit it per `stage.toml`.
fn stage(case: &str) -> tempfile::TempDir {
    let recipe: toml::Value = toml::from_str(
        &std::fs::read_to_string(conformance().join("stage.toml")).expect("stage.toml"),
    )
    .expect("stage.toml parses");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    copy_dir(&conformance().join("cases").join(case).join("repo"), root);

    let branch = recipe["branch"].as_str().expect("branch");
    let date = recipe["date"].as_str().expect("date");
    let name = recipe["author"]["name"].as_str().expect("author.name");
    let email = recipe["author"]["email"].as_str().expect("author.email");
    common::git::git(root, &["init", "-q", "-b", branch]);
    common::git::git(root, &["config", "user.name", name]);
    common::git::git(root, &["config", "user.email", email]);
    for commit in recipe["commits"].as_array().expect("commits") {
        let message = commit["message"].as_str().expect("commits.message");
        common::git::git(root, &["add", "-A"]);
        common::git::git_at(
            root,
            &["commit", "-q", "--allow-empty", "-m", message],
            date,
        );
    }
    tmp
}

fn report(root: &Path, command: &str) -> Value {
    report_with(root, &[command])
}

/// `yidam <args> --format json`, parsed.
fn report_with(root: &Path, args: &[&str]) -> Value {
    let out = yidam()
        .current_dir(root)
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "`yidam {} --format json` printed no JSON ({e}).\nstderr:\n{}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

/// The paths a `graph-check` issue list names, sorted.
fn paths(rows: &Value) -> Vec<Value> {
    let mut out: Vec<String> = rows
        .as_array()
        .expect("an issue list")
        .iter()
        .map(|r| r["node"].as_str().expect("node").to_string())
        .collect();
    out.sort();
    out.into_iter().map(Value::from).collect()
}

/// The two reports, projected onto the case's shape.
fn observe(root: &Path) -> Value {
    let gc = report(root, "graph-check");
    let lint = report(root, "lint");
    let mut findings: Vec<(String, String, String)> = Vec::new();
    for check in lint["checks"].as_array().expect("lint checks") {
        let id = check["id"].as_str().expect("check id");
        for v in check["violations"].as_array().into_iter().flatten() {
            findings.push((
                id.to_string(),
                v["severity"].as_str().expect("severity").to_string(),
                v["node"].as_str().expect("node").to_string(),
            ));
        }
    }
    findings.sort();
    json!({
        "graph_check": {
            "passed": gc["passed"],
            "nodes": paths(&gc["nodes_with_issues"]),
            "classes": paths(&gc["classes_with_issues"]),
        },
        "lint": findings
            .into_iter()
            .map(|(check, severity, node)| json!({ "check": check, "severity": severity, "node": node }))
            .collect::<Vec<_>>(),
    })
}

#[test]
fn every_case_produces_what_it_records() {
    let names = cases();
    assert!(!names.is_empty(), "conformance/cases holds no case");
    let mut drifted = Vec::new();
    for case in &names {
        let staged = stage(case);
        let actual = format!(
            "{}\n",
            serde_json::to_string_pretty(&observe(staged.path())).unwrap()
        );
        let path = conformance().join("cases").join(case).join("expected.json");
        if let Err(failure) = crate::common::golden::check(&path, &actual) {
            drifted.push(format!("{case}: {failure}"));
        }
    }
    assert!(
        drifted.is_empty(),
        "\nconformance cases drifted from what the binary produces.\n\n{}",
        drifted.join("\n")
    );
}

/// What each case is for, from RFC-0068's table, held against the recorded result.
///
/// `expected.json` is written by the gate, so on its own it would accept whatever the binary
/// did. These are the properties that made each case worth adding; a regeneration that loses
/// one is a regression, not a golden update.
#[test]
fn each_case_still_shows_what_it_was_added_for() {
    let read = |case: &str| -> Value {
        let path = conformance().join("cases").join(case).join("expected.json");
        serde_json::from_str(&std::fs::read_to_string(&path).expect("expected.json"))
            .expect("expected.json parses")
    };
    const TRAVERSAL: &str = ".yidam/corpus/concept/traversal.yml";
    let fired = |v: &Value, check: &str| {
        v["lint"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["check"] == check && f["node"] == TRAVERSAL)
    };
    // The same, at a stated severity: a regeneration that demotes the finding loses the case.
    let fired_at = |v: &Value, check: &str, severity: &str| {
        v["lint"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["check"] == check && f["node"] == TRAVERSAL && f["severity"] == severity)
    };
    let errors = |v: &Value| {
        v["lint"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["severity"] == "error")
            .count()
    };
    let fails_on_traversal = |v: &Value| {
        v["graph_check"]["passed"] == false && v["graph_check"]["nodes"] == json!([TRAVERSAL])
    };

    let minimal = read("minimal");
    assert_eq!(minimal["graph_check"]["passed"], true, "minimal must pass");
    assert_eq!(errors(&minimal), 0, "minimal must carry no lint error");

    let orphan = read("orphan");
    assert!(
        fails_on_traversal(&orphan) && fired_at(&orphan, "orphan-out", "error"),
        "orphan must fail on {TRAVERSAL} with an `orphan-out` error"
    );

    let optional = read("optional-outgoing");
    assert!(
        fails_on_traversal(&optional) && !fired(&optional, "orphan-out"),
        "graph-check does not read `outgoing: optional` and lint does"
    );

    // Each fails graph-check on the node, and lint names the same defect by its own id.
    for (case, check, severity) in [
        ("broken-link", "dangling-edge", "error"),
        ("edge-leaves-the-corpus", "edge-leaves-the-corpus", "error"),
        ("missing-label", "missing-label", "warn"),
        ("unknown-class", "unknown-class", "error"),
    ] {
        let v = read(case);
        assert!(
            fails_on_traversal(&v),
            "{case} must fail graph-check on {TRAVERSAL}"
        );
        assert!(
            fired_at(&v, check, severity),
            "{case} must carry a `{check}` {severity} on {TRAVERSAL}"
        );
    }

    let required = read("missing-required-property");
    assert!(
        fired_at(&required, "missing-property", "error"),
        "an omitted `required: true` property is a lint error, not a warning"
    );

    let claims = read("claim-standings");
    assert_eq!(
        claims["graph_check"]["passed"], true,
        "claim-standings must pass graph-check"
    );
    assert!(
        !claims["lint"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["check"].as_str().unwrap().starts_with("claim-")),
        "bare, bracketed and qualified standings are all readable"
    );
}

/// The error-severity checks no case can show, each with the reason (#1676).
///
/// A case is a tree of files committed once on one branch, per `stage.toml`. A check that
/// needs more than that cannot fire in one, and its reason says what more it needs. Every
/// other error-severity check has a case, which [`every_error_check_has_a_case_or_a_reason`]
/// holds: a check on neither side fails it, and so does a check listed here that a case shows.
const NOT_FILE_DECIDABLE: &[(&str, &str)] = &[
    (
        "calculator-scope",
        "decided only by a build with `calculators-gluon`, so one expected.json cannot hold for both builds",
    ),
    (
        "calculator-type",
        "decided only by a build with `calculators-gluon`, so one expected.json cannot hold for both builds",
    ),
    (
        "catalog-pin-ambiguous",
        "needs two commits sharing an abbreviated prefix, and a case is one commit",
    ),
    (
        "domain-article-edited",
        "needs a constitution that differs from the genesis commit, and a case's one commit is its genesis",
    ),
    (
        "elector-baseline-unmet",
        "reads the history of a `ma/*` branch, and a case stages only `main`",
    ),
    (
        "elector-commitment-vanished",
        "reads a commitments file across a `ma/*` branch's commits, and a case stages only `main`",
    ),
    (
        "elector-commitments-malformed",
        "reads the commitments file at a `ma/*` branch tip, and a case stages only `main`",
    ),
    (
        "elector-signature-unverified",
        "verifies a signed `ma/*` branch tip against a bound key, and a case stages only `main`, unsigned",
    ),
    (
        "quotation-span-drift",
        "compares a span with artifact bytes in this machine's vault cache, which is outside the repository",
    ),
    (
        "resolution-scope-unheld",
        "compares a resolution with the `ma/*` branch tips it names, and a case stages only `main`",
    ),
];

/// Every `expected.json`, by case name.
fn recorded() -> Vec<(String, Value)> {
    cases()
        .into_iter()
        .map(|case| {
            let path = conformance()
                .join("cases")
                .join(&case)
                .join("expected.json");
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            (case, v)
        })
        .collect()
}

/// The checks a recorded result shows at error.
fn errors_in(v: &Value) -> BTreeSet<String> {
    v["lint"]
        .as_array()
        .expect("expected.json lint")
        .iter()
        .filter(|f| f["severity"] == "error")
        .map(|f| f["check"].as_str().expect("check").to_string())
        .collect()
}

/// Every error-severity check this binary asks has a case, or a reason in
/// [`NOT_FILE_DECIDABLE`], and not both (#1676).
///
/// The roster is the binary's own report: `lint --commits` reports every check it asks, each
/// with its declared severity, passing or not. So a new error-severity check fails here until
/// it has a case or a reason, and nothing restates the registry. Which checks exist at all is
/// read from the checks golden, which the registry writes, because a check this build does not
/// compile is absent from its report and is still a check.
#[test]
fn every_error_check_has_a_case_or_a_reason() {
    let staged = stage("minimal");
    let lint = report_with(staged.path(), &["lint", "--commits"]);
    let declared: BTreeMap<String, String> = lint["checks"]
        .as_array()
        .expect("lint checks")
        .iter()
        .map(|c| {
            (
                c["id"].as_str().expect("check id").to_string(),
                c["severity"].as_str().expect("check severity").to_string(),
            )
        })
        .collect();
    let error_checks: BTreeSet<&str> = declared
        .iter()
        .filter(|(_, severity)| *severity == "error")
        .map(|(id, _)| id.as_str())
        .collect();
    assert!(
        !error_checks.is_empty(),
        "the binary reported no error-severity check; the roster is not being read"
    );

    let golden = common::repo_root().join("yidam/sdks/parity/fixtures/reports/checks.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(&golden).expect("checks.json"))
            .expect("checks.json parses");
    let exists: BTreeSet<&str> = golden
        .as_array()
        .expect("checks.json is a list")
        .iter()
        .map(|c| c["id"].as_str().expect("checks.json id"))
        .collect();

    let recorded = recorded();
    let covered: BTreeSet<String> = recorded.iter().flat_map(|(_, v)| errors_in(v)).collect();
    let listed: BTreeSet<&str> = NOT_FILE_DECIDABLE.iter().map(|(id, _)| *id).collect();

    let mut problems = Vec::new();
    if listed.len() != NOT_FILE_DECIDABLE.len() {
        problems.push("NOT_FILE_DECIDABLE names a check twice".to_string());
    }
    for id in &error_checks {
        if !covered.contains(*id) && !listed.contains(id) {
            problems.push(format!(
                "`{id}` is error-severity, no case records it at error, and NOT_FILE_DECIDABLE \
                 gives no reason. Add `cases/{id}/` or a reason no case can show it"
            ));
        }
    }
    for (id, _) in NOT_FILE_DECIDABLE {
        if covered.contains(*id) {
            problems.push(format!(
                "`{id}` is in NOT_FILE_DECIDABLE and a case records it at error. Drop the entry"
            ));
        }
        if !exists.contains(id) {
            problems.push(format!(
                "`{id}` is in NOT_FILE_DECIDABLE and the registry has no such check. Drop the entry"
            ));
        }
        match declared.get(*id) {
            Some(severity) if severity != "error" => problems.push(format!(
                "`{id}` is in NOT_FILE_DECIDABLE and is declared `{severity}`. The list holds \
                 error-severity checks only"
            )),
            // Asked by this build at error, or not compiled into it at all.
            _ => {}
        }
    }
    // A case named for a check is the case for it, so it must keep showing it.
    for (case, v) in &recorded {
        if error_checks.contains(case.as_str()) && !errors_in(v).contains(case) {
            problems.push(format!(
                "cases/{case} is named for an error-severity check and does not record it at error"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "\nconformance coverage of error-severity checks:\n  {}\n",
        problems.join("\n  ")
    );
}

/// The shape a consumer's runner reads at each `conformance/VERSION`: every key path in
/// `expected.json` and in `stage.toml`, with `[]` for an array's items.
///
/// `VERSION` is a number a consumer pins, so it has to move when this shape does. Changing the
/// projection in [`observe`] or a key in `stage.toml` fails here until `VERSION` is bumped and
/// the new shape is recorded beside it. A message, a case or a finding changes no key path, so
/// they need no bump.
const SHAPE: (&str, &[&str]) = (
    "1",
    &[
        "expected.json:graph_check",
        "expected.json:graph_check.classes",
        "expected.json:graph_check.nodes",
        "expected.json:graph_check.nodes[]",
        "expected.json:graph_check.passed",
        "expected.json:lint",
        "expected.json:lint[]",
        "expected.json:lint[].check",
        "expected.json:lint[].node",
        "expected.json:lint[].severity",
        "stage.toml:author",
        "stage.toml:author.email",
        "stage.toml:author.name",
        "stage.toml:branch",
        "stage.toml:commits",
        "stage.toml:commits[]",
        "stage.toml:commits[].message",
        "stage.toml:date",
    ],
);

fn key_paths(prefix: &str, v: &Value, out: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                let path = if prefix.ends_with(':') {
                    format!("{prefix}{k}")
                } else {
                    format!("{prefix}.{k}")
                };
                out.insert(path.clone());
                key_paths(&path, child, out);
            }
        }
        Value::Array(items) => {
            let path = format!("{prefix}[]");
            for item in items {
                out.insert(path.clone());
                key_paths(&path, item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn the_conformance_version_names_the_shape_it_ships() {
    let mut shape = std::collections::BTreeSet::new();
    // An empty list contributes no `[]` path, so the union over cases is the shape: every
    // case is the same projection, and one with findings is enough to name the item keys.
    for case in cases() {
        let path = conformance()
            .join("cases")
            .join(&case)
            .join("expected.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        key_paths("expected.json:", &v, &mut shape);
    }
    let recipe: toml::Value =
        toml::from_str(&std::fs::read_to_string(conformance().join("stage.toml")).unwrap())
            .expect("stage.toml parses");
    let recipe = serde_json::to_value(recipe).expect("stage.toml as JSON");
    key_paths("stage.toml:", &recipe, &mut shape);

    let recorded: std::collections::BTreeSet<String> =
        SHAPE.1.iter().map(|s| s.to_string()).collect();
    let added: Vec<_> = shape.difference(&recorded).collect();
    let dropped: Vec<_> = recorded.difference(&shape).collect();
    assert!(
        added.is_empty() && dropped.is_empty(),
        "\nthe shape a consumer reads changed (added {added:?}, dropped {dropped:?}). Bump \
         yidam/sdks/conformance/VERSION and record the new shape and version in `SHAPE`.\n"
    );

    let version = std::fs::read_to_string(conformance().join("VERSION")).expect("VERSION");
    assert_eq!(
        version.trim(),
        SHAPE.0,
        "conformance/VERSION says {}, and `SHAPE` records the shape of {}. Record the shape \
         beside the version that ships it.",
        version.trim(),
        SHAPE.0
    );
}
