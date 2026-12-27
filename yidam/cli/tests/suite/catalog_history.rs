//! The catalog's commit history is read once per run (#2256).
//!
//! `lint::ttl::committed_dates` is one `git log` over `.yidam/catalog`, and a `cycle` used to
//! run it twice: once for the `due` clock that asks which sources have aged out, once for the
//! lint check that asks the same thing. The cost grows with history, so it is counted in git
//! processes rather than timed, as `phase_record` counts the phases read.

use std::path::Path;

use crate::common;
use common::git::{git, git_at, out, FIXTURE_DATE};

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let corpus = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::write(corpus.join("lonely.yml"), "class: concept\nlabel: Lonely\n").unwrap();
    let catalog = root.join(".yidam/catalog");
    std::fs::create_dir_all(&catalog).unwrap();
    std::fs::write(catalog.join("source.md"), "# A source\n").unwrap();
    common::git::init(root, "t@t.co", "Test");
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "establish: a source"],
        FIXTURE_DATE,
    );
    tmp
}

/// How many `git log` processes over the catalog `yidam <args>` starts.
fn catalog_log_spawns(root: &Path, args: &[&str]) -> usize {
    // Its own directory: git appends to the file it is given, and the repository is not the
    // place to leave one.
    let scratch = tempfile::TempDir::new().unwrap();
    let trace = scratch.path().join("trace");
    let out = common::yidam()
        .args(args)
        .current_dir(root)
        .env("GIT_TRACE", &trace)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .filter(|l| l.contains("trace: built-in: git log") && l.contains("--name-only"))
        .filter(|l| l.contains(".yidam/catalog"))
        .count()
}

#[test]
fn a_cycle_reads_the_catalog_history_once() {
    let tmp = repo();
    assert_eq!(catalog_log_spawns(tmp.path(), &["cycle"]), 1);
}

#[test]
fn lint_and_due_each_read_it_once() {
    let tmp = repo();
    assert_eq!(catalog_log_spawns(tmp.path(), &["lint", "--warn"]), 1);
    assert_eq!(catalog_log_spawns(tmp.path(), &["due"]), 1);
}

/// Commit everything, with an author line that holds no date. `git log` prints an empty `%ad`
/// for such a commit, and `commit` will not write one.
fn commit_undated(root: &Path) {
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "revise: undated"],
        FIXTURE_DATE,
    );
    let written = out(root, &["cat-file", "commit", "HEAD"]);
    let object: String = written
        .lines()
        .map(|line| match line.strip_prefix("author ") {
            Some(who) => format!("author {}>\n", who.split_once('>').unwrap().0),
            None => format!("{line}\n"),
        })
        .collect();
    let scratch = tempfile::TempDir::new().unwrap();
    let file = scratch.path().join("commit");
    std::fs::write(&file, object).unwrap();
    let args = ["hash-object", "-t", "commit", "-w", "--literally"];
    let sha = out(root, &[&args[..], &[file.to_str().unwrap()]].concat());
    git(root, &["update-ref", "HEAD", &sha]);
    assert_eq!(out(root, &["log", "-1", "--format=%ad"]), "");
}

/// A commit whose author date git cannot read dates none of its paths, and the first of them is
/// not taken for the date of the others (#2956).
#[test]
fn a_commit_without_an_author_date_dates_nothing() {
    let tmp = repo();
    let root = tmp.path();
    let write = |name: &str, text: &str| {
        let text = format!("---\nttl_days: 30\n---\n\n# {text}\n");
        std::fs::write(root.join(".yidam/catalog").join(name), text).unwrap();
    };
    write("a.md", "One");
    write("b.md", "One");
    git(root, &["add", "."]);
    let args = ["commit", "-q", "-m", "revise: two sources"];
    git_at(root, &args, "2026-01-02T00:00:00Z");
    write("a.md", "Two");
    write("b.md", "Two");
    write("c.md", "New");
    write("d.md", "New");
    commit_undated(root);

    let done = common::yidam()
        .args(["lint", "--warn", "--format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
    let checks = report["checks"].as_array().unwrap();
    let check = checks.iter().find(|c| c["id"] == "catalog-expired");
    let found: Vec<(&str, &str)> = check.unwrap()["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["node"].as_str().unwrap(), v["detail"].as_str().unwrap()))
        .collect();
    let starts = [
        ("a.md", "retrieved 2026-01-02 (from git), "),
        ("b.md", "retrieved 2026-01-02 (from git), "),
        ("c.md", "declares a 30-day TTL and nothing records"),
        ("d.md", "declares a 30-day TTL and nothing records"),
    ];
    assert_eq!(found.len(), starts.len(), "{found:?}");
    for ((node, detail), (name, start)) in found.iter().zip(starts) {
        assert!(node.ends_with(name), "{found:?}");
        assert!(detail.starts_with(start), "{found:?}");
    }
}
