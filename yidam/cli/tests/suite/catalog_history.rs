//! The catalog's commit history is read once per run (#2256).
//!
//! `lint::ttl::committed_dates` is one `git log` over `.yidam/catalog`, and a `cycle` used to
//! run it twice: once for the `due` clock that asks which sources have aged out, once for the
//! lint check that asks the same thing. The cost grows with history, so it is counted in git
//! processes rather than timed, as `phase_record` counts the phases read.

use std::path::Path;

use crate::common;
use common::git::{git, git_at, FIXTURE_DATE};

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
