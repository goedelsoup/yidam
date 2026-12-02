//! `graph`, `graph-check` and `lint` ask the filesystem about a link in the repository named,
//! however the root is spelled (#1967).
//!
//! A link is resolved lexically, and a `..` with nothing before it is dropped. Under a root
//! that climbed, `--root ../repo` or `YIDAM_ROOT=../repo`, every node's path started with that
//! `..`, so every resolved link lost it and named a path below the working directory: a link to
//! a file that is there read as missing, and one to a file that is not read as present when a
//! look-alike sat below the working directory. A named root is now made absolute where it is
//! read, so there is no leading `..` to drop.
//!
//! The layout is the issue's. `<F>/work/repo` is the repository; `<F>/work/side` is where each
//! command runs from, and holds the look-alike `repo/.yidam/corpus/a/` with `gone.yml` and
//! `z.yml` in it; `<F>/repo/.yidam/corpus/a/w.yml` sits one level above `work`.

use crate::common::{yidam, Run};
use std::path::{Path, PathBuf};

/// `a/x.yml`'s four links: one to a node that is there, one to nothing in the repository (and
/// to a decoy below the working directory), and two to files outside the corpus that are there.
const Y: &str = "./y.yml";
const GONE: &str = "./gone.yml";
const Z: &str = "../../../../side/repo/.yidam/corpus/a/z.yml";
/// Climbs past the root's parent into another directory named `repo` (#1969's gap).
const W: &str = "../../../../../repo/.yidam/corpus/a/w.yml";

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn layout() -> tempfile::TempDir {
    let f = tempfile::tempdir().unwrap();
    let corpus = f.path().join("work/repo/.yidam/corpus");
    write(
        &corpus.join("a.ont.yml"),
        "properties: []\nedges:\n  - relationship: cites\n    target: a\n",
    );
    let links: String = [Y, GONE, Z, W]
        .iter()
        .map(|t| format!("  - target: {t}\n    relationship: cites\n"))
        .collect();
    write(
        &corpus.join("a/x.yml"),
        &format!("class: a\nlabel: X\nlinks:\n{links}"),
    );
    write(&corpus.join("a/y.yml"), "class: a\nlabel: Y\n");
    let decoys = f.path().join("work/side/repo/.yidam/corpus/a");
    write(&decoys.join("gone.yml"), "class: a\nlabel: Decoy\n");
    write(&decoys.join("z.yml"), "class: a\nlabel: Z\n");
    write(
        &f.path().join("repo/.yidam/corpus/a/w.yml"),
        "class: a\nlabel: W\n",
    );
    f
}

/// The spellings of the root, each run from `<F>/work/side`: the absolute path, which was
/// right, and the two that climb, which were not.
fn spellings(f: &Path) -> Vec<(Option<String>, Option<String>, &'static str)> {
    let abs = f.join("work/repo").to_str().unwrap().to_string();
    vec![
        (Some(abs), None, "--root <absolute>"),
        (Some("../repo".into()), None, "--root ../repo"),
        (None, Some("../repo".into()), "YIDAM_ROOT=../repo"),
    ]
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

fn side(f: &Path) -> PathBuf {
    f.join("work/side")
}

#[test]
fn graph_asks_about_the_file_in_the_repository_named() {
    let f = layout();
    for (root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &side(f.path()),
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
        let exists = |target: &str| {
            x["links"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["target"] == target)
                .unwrap_or_else(|| panic!("{what}: no link {target}\n{}", run.stdout))["exists"]
                .clone()
        };
        assert_eq!(exists(Y), true, "{what}: {Y}\n{}", run.stdout);
        assert_eq!(exists(GONE), false, "{what}: {GONE}\n{}", run.stdout);
        assert_eq!(exists(Z), true, "{what}: {Z}\n{}", run.stdout);
        assert_eq!(exists(W), true, "{what}: {W}\n{}", run.stdout);

        let text = ask(
            &side(f.path()),
            root.as_deref(),
            env_root.as_deref(),
            &["graph"],
        );
        text.ok();
        assert!(
            text.stdout.contains("4 edge(s) — 1 pointing at nothing"),
            "{what}\n{}",
            text.said()
        );
        assert!(
            text.stdout
                .contains("a/x.yml -[cites]-> a/gone.yml  (missing)"),
            "{what}\n{}",
            text.said()
        );
        assert!(
            !text.stdout.contains("a/y.yml  (missing)"),
            "{what}\n{}",
            text.said()
        );
    }
}

#[test]
fn graph_check_reports_the_link_that_is_broken_and_no_other() {
    let f = layout();
    for (root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &side(f.path()),
            root.as_deref(),
            env_root.as_deref(),
            &["graph-check"],
        );
        run.failed();
        let said = run.said();
        let broken: Vec<&str> = said
            .lines()
            .filter_map(|l| l.trim().strip_prefix("- broken link: "))
            .collect();
        assert_eq!(broken, [GONE], "{what}\n{said}");
    }
}

#[test]
fn lint_finds_the_one_dangling_edge() {
    let f = layout();
    for (root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &side(f.path()),
            root.as_deref(),
            env_root.as_deref(),
            &["lint", "--format", "json"],
        );
        let report = run.json();
        let dangling: Vec<String> = report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == "dangling-edge")
            .flat_map(|c| c["violations"].as_array().cloned().unwrap_or_default())
            .map(|v| v["detail"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(
            dangling,
            [format!("target does not exist: {GONE}")],
            "{what}\n{}",
            run.said()
        );
    }
}

/// The gap #1969 recorded. Under `--root ../repo` the root and the link to `<F>/repo` both lost
/// their leading `..` and then agreed, so the link read as inside the corpus, as `a/w.yml`.
/// It is outside, as it is under an absolute root: `resolved` is empty and the text prints the
/// link as written.
#[test]
fn a_link_climbing_into_another_repo_reads_as_outside_the_corpus() {
    let f = layout();
    for (root, env_root, what) in spellings(f.path()) {
        let run = ask(
            &side(f.path()),
            root.as_deref(),
            env_root.as_deref(),
            &["graph", "--format", "json"],
        );
        run.ok();
        let report = run.json();
        let link = report["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|n| n["links"].as_array().cloned().unwrap_or_default())
            .find(|l| l["target"] == W)
            .unwrap_or_else(|| panic!("{what}: no link {W}\n{}", run.stdout));
        assert_eq!(link["resolved"], "", "{what}\n{}", run.stdout);

        let text = ask(
            &side(f.path()),
            root.as_deref(),
            env_root.as_deref(),
            &["graph"],
        );
        text.ok();
        assert!(
            text.stdout.contains(&format!("a/x.yml -[cites]-> {W}\n")),
            "{what}\n{}",
            text.said()
        );
        assert!(
            !text.stdout.contains("-> a/w.yml"),
            "{what}\n{}",
            text.said()
        );
    }
}

/// A relative root is walked up from where it lands. From inside a corpus, `../nothing-here`
/// was walked as written: its lexical ancestors end in the empty path, whose `.yidam/` is the
/// working directory's, so the corpus the process stood in was read and the command exited 0.
/// A named directory holding no corpus is refused (#1000), from anywhere.
#[test]
fn a_relative_root_with_no_corpus_is_refused_from_inside_one() {
    let f = layout();
    let repo = f.path().join("work/repo");
    for (root, env_root, what) in [
        (Some("../nothing-here"), None, "--root ../nothing-here"),
        (None, Some("../nothing-here"), "YIDAM_ROOT=../nothing-here"),
    ] {
        let run = ask(&repo, root, env_root, &["graph"]);
        run.failed();
        assert!(
            run.stderr.contains("not a yidam repository"),
            "{what}\n{}",
            run.said()
        );
        assert!(
            run.stderr.contains("nothing-here"),
            "{what}\n{}",
            run.said()
        );
    }
}

/// `cohort` redacts a skipped member's path from the reason `resolve_root` gives. That reason
/// now quotes a relative member as the absolute path it was read as, and the redaction has to
/// cover that spelling as well, or the default report discloses the directory it ran in.
#[test]
fn cohort_redacts_a_relative_member_it_skips() {
    let f = layout();
    std::fs::create_dir_all(f.path().join("work/nowhere")).unwrap();
    let run = ask(&side(f.path()), None, None, &["cohort", "../nowhere"]);
    run.ok();
    assert!(
        run.stdout.contains("not a yidam repository: <path> "),
        "{}",
        run.said()
    );
    assert!(!run.stdout.contains("nowhere"), "{}", run.said());
    let work = f.path().join("work");
    assert!(
        !run.said().contains(work.to_str().unwrap()),
        "{}",
        run.said()
    );
}
