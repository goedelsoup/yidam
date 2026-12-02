//! `graph` and `neighbors` find a node's links however the root is spelled (#1962).
//!
//! A link's resolved path is normalized, so it holds no `.` and no `..`. The corpus directory
//! it was stripped from was the root as the caller wrote it, so under `--root .`,
//! `--root ./repo`, `--root ../repo` or `YIDAM_ROOT=.` the strip failed: `graph` printed every
//! link as written, its JSON carried an empty `resolved`, and `neighbors` found no neighbour,
//! each with exit 0. The link is now inside the corpus by the model's rule, the normalized
//! corpus directory, and `exists` is true under every spelling, `--root ../repo` included,
//! since a named root is made absolute where it is read (#1967).
//!
//! The layout is the issue's: `<F>/repo` holds the corpus, `<F>/plain` is an empty directory
//! beside it, and each spelling is run from the directory it is written from.

use crate::common::{yidam, Run};
use std::path::Path;

const FILES: &[(&str, &str)] = &[
    (
        "a.ont.yml",
        "properties: []\nedges:\n  - relationship: cites\n    target: a\n",
    ),
    (
        "a/x.yml",
        "class: a\nlabel: X\nlinks:\n  - target: ./y.yml\n    relationship: cites\n",
    ),
    ("a/y.yml", "class: a\nlabel: Y\n"),
];

/// `<F>/repo`, whose `.yidam/corpus` is [`FILES`], beside an empty `<F>/plain`.
fn layout() -> tempfile::TempDir {
    let f = tempfile::tempdir().unwrap();
    let corpus = f.path().join("repo/.yidam/corpus");
    for (rel, body) in FILES {
        let path = corpus.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    std::fs::create_dir_all(f.path().join("plain")).unwrap();
    f
}

fn ask(from: &Path, root: Option<&str>, env_root: Option<&str>, args: &[&str]) -> Run {
    let mut cmd = yidam();
    cmd.current_dir(from).args(args);
    if let Some(r) = root {
        cmd.args(["--root", r]);
    }
    if let Some(r) = env_root {
        cmd.env("YIDAM_ROOT", r);
    }
    Run::of(&mut cmd)
}

/// Every spelling of the root this issue names, with the plain ones it was right under, as
/// (directory run from, `--root`, `YIDAM_ROOT`, what to call it).
fn spellings(f: &Path) -> Vec<(std::path::PathBuf, Option<String>, Option<String>, String)> {
    let repo = f.join("repo");
    let plain = f.join("plain");
    let abs = repo.to_str().unwrap().to_string();
    vec![
        (repo.clone(), None, None, "no root".into()),
        (
            f.to_path_buf(),
            Some("repo".into()),
            None,
            "--root repo".into(),
        ),
        (plain.clone(), Some(abs), None, "--root <absolute>".into()),
        (repo.clone(), Some(".".into()), None, "--root .".into()),
        (
            f.to_path_buf(),
            Some("./repo".into()),
            None,
            "--root ./repo".into(),
        ),
        (plain, Some("../repo".into()), None, "--root ../repo".into()),
        (repo, None, Some(".".into()), "YIDAM_ROOT=.".into()),
    ]
}

#[test]
fn graph_resolves_a_link_under_every_spelling_of_the_root() {
    let f = layout();
    for (from, root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &from,
            root.as_deref(),
            env_root.as_deref(),
            &["graph", "--format", "json"],
        );
        run.ok();
        let report = run.json();
        let x = report["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["node"] == "a/x.yml")
            .unwrap_or_else(|| panic!("{what}: no node a/x.yml\n{}", run.stdout));
        let link = &x["links"][0];
        assert_eq!(link["resolved"], "a/y.yml", "{what}\n{}", run.stdout);
        // `exists` is held for every spelling, the one that climbs included: a named root is
        // made absolute where it is read (#1967), so no resolved path loses a leading `..` and
        // the filesystem is asked about the file in the repository named.
        assert_eq!(link["exists"], true, "{what}\n{}", run.stdout);
        assert_eq!(link["target"], "./y.yml", "{what}\n{}", run.stdout);

        let text = ask(&from, root.as_deref(), env_root.as_deref(), &["graph"]);
        text.ok();
        assert!(
            text.stdout.contains("a/x.yml -[cites]-> a/y.yml"),
            "{what}\n{}",
            text.said()
        );
    }
}

#[test]
fn neighbors_finds_the_neighbour_under_every_spelling_of_the_root() {
    let f = layout();
    for (from, root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &from,
            root.as_deref(),
            env_root.as_deref(),
            &["neighbors", "a/x", "--format", "json"],
        );
        run.ok();
        let report = run.json();
        assert_eq!(report["node"], "a/x.yml", "{what}\n{}", run.stdout);
        let found = report["neighbors"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{what}\n{}", run.stdout);
        assert_eq!(found[0]["node"], "a/y.yml", "{what}\n{}", run.stdout);
        assert_eq!(found[0]["relationship"], "cites", "{what}\n{}", run.stdout);
        assert_eq!(found[0]["direction"], "out", "{what}\n{}", run.stdout);

        let text = ask(
            &from,
            root.as_deref(),
            env_root.as_deref(),
            &["neighbors", "a/x"],
        );
        text.ok();
        assert!(
            text.stdout.contains("1 neighbour(s) within 1 hop(s)"),
            "{what}\n{}",
            text.said()
        );
    }
}
