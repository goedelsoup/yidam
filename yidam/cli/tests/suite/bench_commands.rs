//! `yidam bench --scaling --write` writes a corpus every command accepts, and
//! `scripts/bench-commands.py` measures one (#2684).
//!
//! The figures themselves are one machine's and no test holds them. What is held here, over the
//! 64-node corpus in the same committed file, is that the instrument works: the corpus is
//! clean, the script fills every cell, and a command that fails or answers wrongly is reported
//! and never printed as a time.

use crate::common;
use common::{git, Run};

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Write `corpus` under `dir` and hand back the manifest.
fn write(dir: &Path, corpus: &str) -> serde_json::Value {
    let run = Run::of(
        common::yidam()
            .current_dir(dir)
            .args(["bench", "--scaling", "--write", ".", "--corpus", corpus])
            .args(["--format", "json"]),
    );
    run.ok();
    serde_json::from_str(&run.stdout).unwrap()
}

/// The script over the small corpus, measuring `yidam`, with its record kept in `dir`.
fn measure(dir: &Path, yidam: &Path, extra: &[&str]) -> Run {
    Run::of(
        common::cleared("python3")
            .arg(common::repo_root().join("scripts/bench-commands.py"))
            .args(["--corpus", "tiny", "--yidam"])
            .arg(yidam)
            .arg("--record-file")
            .arg(dir.join("commands.json"))
            .args(extra),
    )
}

/// This build, behind a script that runs `edit` first.
fn wrapped(dir: &Path, edit: &str) -> std::path::PathBuf {
    let path = dir.join("yidam");
    let real = common::yidam().get_program().to_string_lossy().into_owned();
    std::fs::write(&path, format!("#!/bin/sh\n{edit}\nexec '{real}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_written_corpus_is_clean_and_answers_what_its_manifest_says() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = write(dir.path(), "tiny");
    let corpus = &manifest["corpora"][0];
    let root = dir.path().join("tiny");
    let yidam = |args: &[&str]| Run::of(common::yidam().current_dir(&root).args(args));

    yidam(&["graph-check"]).ok();
    // Clean of errors, and of anything about the catalog or the prose: a generated corpus that
    // tripped a check on every node would time the printing of findings.
    let lint = yidam(&["lint", "--format", "json"]);
    lint.ok();
    let report: serde_json::Value = serde_json::from_str(&lint.stdout).unwrap();
    let found: Vec<&str> = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| !c["violations"].as_array().unwrap().is_empty())
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(found, ["orphan-in"], "what a random graph leaves");

    let query = yidam(&["query", corpus["query"].as_str().unwrap()]);
    let want = format!("{} result(s)", corpus["query_results"]);
    assert!(query.ok().stdout.contains(&want), "{}", query.stdout);
    yidam(&["show", corpus["node"].as_str().unwrap()]).ok();

    assert_eq!(
        git::raw_at(&root, &["status", "--porcelain"], git::FIXTURE_DATE).stdout,
        b""
    );
    let log = yidam(&["log"]);
    assert!(
        log.ok().stdout.contains("revise: settle nodes"),
        "{}",
        log.stdout
    );
}

#[test]
fn writing_over_a_corpus_or_an_unknown_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tiny");
    let again = |corpus: &str| {
        Run::of(common::yidam().current_dir(dir.path()).args([
            "bench",
            "--scaling",
            "--write",
            ".",
            "--corpus",
            corpus,
        ]))
    };
    assert!(again("tiny").stderr.contains("is not empty"));
    assert!(again("huge")
        .stderr
        .contains("no generated corpus or set is named `huge`"));
}

#[test]
fn the_script_measures_every_command_and_records_it_beside_the_rows_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("commands.json");
    std::fs::write(&record, r#"{"corpora": [{"name": "4k", "commands": {}}]}"#).unwrap();
    let yidam = common::yidam().get_program().to_owned();
    measure(dir.path(), Path::new(&yidam), &["--record"]).ok();

    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    let rows = written["corpora"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "the row it did not measure is kept");
    let row = rows.iter().find(|r| r["name"] == "tiny").unwrap();
    for command in [
        "status", "lint", "query", "show", "replay", "between", "regen",
    ] {
        let cost = &row["commands"][command];
        for figure in ["seconds", "cpu_seconds", "peak_mb"] {
            assert!(
                cost[figure].as_f64().unwrap() > 0.0,
                "{command} {figure}: {cost}"
            );
        }
    }

    // A second run is read against the first.
    let again = measure(dir.path(), Path::new(&yidam), &["--command", "status"]);
    assert!(again.ok().stdout.contains("x)"), "{}", again.stdout);
}

#[test]
fn a_command_that_fails_or_answers_wrongly_is_not_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let failing = wrapped(
        dir.path(),
        r#"[ "$1" = show ] && { echo broke >&2; exit 3; }"#,
    );
    let run = measure(dir.path(), &failing, &["--command", "show"]);
    assert_eq!(run.code, 1, "{}", run.said());
    assert!(
        run.stderr.contains("show over tiny exited 3: broke"),
        "{}",
        run.stderr
    );
    assert!(run.stdout.contains("| failed |"), "{}", run.stdout);

    let wrong = wrapped(
        dir.path(),
        r#"[ "$1" = query ] && { echo '0 result(s)'; exit 0; }"#,
    );
    let run = measure(dir.path(), &wrong, &["--command", "query", "--record"]);
    assert_eq!(run.code, 2, "--record takes every command: {}", run.said());
    let run = measure(dir.path(), &wrong, &["--command", "query"]);
    assert_eq!(run.code, 1, "{}", run.said());
    assert!(
        run.stderr.contains("query over tiny did not report"),
        "{}",
        run.stderr
    );
    assert!(
        !dir.path().join("commands.json").exists(),
        "a failed run records nothing"
    );
}

#[test]
fn a_command_that_does_not_finish_is_killed_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let hung = wrapped(dir.path(), r#"[ "$1" = status ] && exec sleep 60"#);
    let run = measure(
        dir.path(),
        &hung,
        &["--command", "status", "--timeout", "1"],
    );
    assert_eq!(run.code, 1, "{}", run.said());
    assert!(
        run.stderr.contains("status over tiny killed after 1 s"),
        "{}",
        run.stderr
    );
}
