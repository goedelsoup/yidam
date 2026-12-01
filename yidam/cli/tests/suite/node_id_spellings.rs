//! `neighbors` and `query --paths` read a node id typed by hand by one rule (#1956).
//!
//! The rule is `NodeId::typed`, and a unit test in `cmd/bench` holds every spelling through
//! every reader. These tests hold what only the binary shows: `neighbors` refuses an id that
//! names no node and exits 1, and `a/x.yml.yml` loses one `.yml`, so it names the node
//! `a/x.yml.yml` and not `a/x.yml`.
//!
//! The corpus is staged in a temporary directory and read with `--root`, from a second
//! temporary directory that holds no repository.

use crate::common;

use std::path::Path;

const FILES: &[(&str, &str)] = &[
    (
        "a.ont.yml",
        "class: a\nlabel: A\ndescription: |\n  A class.\nedges:\n  - relationship: cites\n    \
         target: a\n    direction: out\n    description: Cites another a.\n",
    ),
    (
        "a/x.yml",
        "class: a\nlabel: X\ndescription: |\n  X.\nlinks:\n  - target: ./y.yml\n    \
         relationship: cites\n",
    ),
    ("a/y.yml", "class: a\nlabel: Y\ndescription: |\n  Y.\n"),
    ("a/z.yml", "class: a\nlabel: Z\ndescription: |\n  Z.\n"),
    (
        "a/x.yml.yml",
        "class: a\nlabel: X twice\ndescription: |\n  X twice.\nlinks:\n  - target: ./z.yml\n    \
         relationship: cites\n",
    ),
];

/// A corpus of four nodes: `a/x` cites `a/y`, and `a/x.yml` cites `a/z`.
fn staged() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in FILES {
        let to = dir.path().join(".yidam/corpus").join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    dir
}

/// `command --root <root> args…` from a directory that holds no repository: stdout, stderr
/// and the exit code.
fn run(command: &str, root: &Path, args: &[&str]) -> (String, String, i32) {
    let elsewhere = tempfile::tempdir().unwrap();
    let o = common::yidam()
        .current_dir(elsewhere.path())
        .arg(command)
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

/// An id that names no node is refused in the words `query --paths` uses, and the run exits 1.
#[test]
fn neighbors_refuses_an_id_that_names_no_node() {
    let r = staged();
    let (stdout, stderr, code) = run("neighbors", r.path(), &["a/nosuch"]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    assert_eq!(
        stdout,
        "rejected (unknown-node): `a/nosuch` names no node in this corpus — write it as \
         `class/name`, the id `yidam query` prints\n"
    );
    assert_eq!(stderr, "");
}

/// The JSON report of a miss keeps its shape, with an empty `node`, and the run exits 1.
#[test]
fn neighbors_json_of_an_id_that_names_no_node_exits_1() {
    let r = staged();
    let (stdout, stderr, code) = run("neighbors", r.path(), &["--format", "json", "a/nosuch"]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["node"], "");
    assert_eq!(v["neighbors"], serde_json::json!([]));
}

/// `./a/x` was "Node not found." before #1956; it names `a/x` now, as `query --paths` reads it.
#[test]
fn neighbors_reads_a_leading_dot_slash() {
    let r = staged();
    let (stdout, stderr, code) = run("neighbors", r.path(), &["./a/x"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.starts_with("X — a/x.yml\n"), "{stdout}");
    assert!(stdout.contains("(a/y.yml)"), "{stdout}");
}

/// One `.yml` comes off, so `a/x.yml.yml` names the node of that name, which cites `a/z`.
#[test]
fn neighbors_of_a_doubled_yml_is_the_second_node() {
    let r = staged();
    let (stdout, stderr, code) = run("neighbors", r.path(), &["a/x.yml.yml"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.starts_with("X twice — a/x.yml.yml\n"), "{stdout}");
    assert!(stdout.contains("(a/z.yml)"), "{stdout}");
    assert!(!stdout.contains("(a/y.yml)"), "{stdout}");
}

/// `query --paths` reads the same spelling the same way: the second node reaches `a/z` in one
/// hop, where `a/x` reaches it by no path.
#[test]
fn query_paths_from_a_doubled_yml_starts_at_the_second_node() {
    let r = staged();
    let (stdout, stderr, code) = run("query", r.path(), &["--paths", "a/x.yml.yml", "a/z"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("a/x.yml.yml → a/z.yml"), "{stdout}");
    let (stdout, stderr, code) = run("query", r.path(), &["--paths", "a/x", "a/z"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.starts_with("no path: `a/x.yml` and `a/z.yml`"),
        "{stdout}"
    );
}
