//! An absolute root written with a `..` is read as the directory it names (#1975).
//!
//! The walk up to a `.yidam/` is lexical, and an absolute root was walked as written, so the
//! ancestors of `<F>/work/repo/../side` included `<F>/work/repo`: that repository's graph was
//! printed and the command exited 0, though the directory named holds no corpus. Named without
//! the `..`, the same directory was refused (#1000). An absolute root is now normalized
//! lexically before the walk, as a relative one has been since #1967.
//!
//! The layout is the issue's. `<F>/work/repo` is a corpus with two nodes, `<F>/work/side` is a
//! directory holding none, and `<F>/work/nothing-here` is not there. Every command runs from
//! `<F>`, which is in no repository.

use crate::common::{yidam, Run};
use std::path::{Path, PathBuf};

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
    write(
        &corpus.join("a/x.yml"),
        "class: a\nlabel: X\nlinks:\n  - target: ./y.yml\n    relationship: cites\n",
    );
    write(&corpus.join("a/y.yml"), "class: a\nlabel: Y\n");
    std::fs::create_dir_all(f.path().join("work/side")).unwrap();
    f
}

/// `<F>/<rel>` as a string, its `.` and `..` kept as written.
fn spelled(f: &Path, rel: &str) -> String {
    format!("{}/{rel}", f.display())
}

/// Run `args` from `<F>` with the root given by `--root` or, when `by_env`, by `YIDAM_ROOT`.
fn ask(f: &Path, root: &str, by_env: bool, args: &[&str]) -> Run {
    let mut cmd = yidam();
    cmd.current_dir(f).args(args);
    if by_env {
        cmd.env("YIDAM_ROOT", root);
    } else {
        cmd.args(["--root", root]);
    }
    Run::of(&mut cmd)
}

/// The issue's table, as (the root below `<F>`, the directory it names below `<F>`). Each was
/// refused or read `work/repo`; each is now refused, naming the directory it lands on.
const TABLE: &[(&str, &str)] = &[
    ("work/side", "work/side"),
    ("work/repo/../side", "work/side"),
    ("work/repo/.yidam/corpus/../../../side", "work/side"),
    ("work/nothing-here", "work/nothing-here"),
    ("work/repo/../nothing-here", "work/nothing-here"),
];

#[test]
fn every_row_of_the_table_is_refused_naming_the_directory_it_names() {
    let f = layout();
    for by_env in [false, true] {
        for (rel, lands) in TABLE {
            let root = spelled(f.path(), rel);
            let what = format!("{} {rel}", if by_env { "YIDAM_ROOT" } else { "--root" });
            let run = ask(f.path(), &root, by_env, &["graph"]);
            assert_eq!(run.code, 1, "{what}\n{}", run.said());
            let named = f.path().join(lands);
            assert!(
                run.stderr
                    .contains(&format!("not a yidam repository: {} ", named.display())),
                "{what}: the refusal names {}\n{}",
                named.display(),
                run.said()
            );
            assert!(
                !run.stdout.contains("node(s)"),
                "{what}: printed a graph\n{}",
                run.said()
            );
        }
    }
}

/// A `..` that stays inside the corpus still walks up to it, and the root printed back is the
/// corpus spelled without the `..`.
#[test]
fn an_absolute_root_inside_a_corpus_with_a_dotdot_walks_up_to_it() {
    let f = layout();
    let repo: PathBuf = f.path().join("work/repo");
    for by_env in [false, true] {
        for rel in ["work/repo/.yidam/../.yidam/corpus", "work/repo/x/.."] {
            let root = spelled(f.path(), rel);
            let what = format!("{} {rel}", if by_env { "YIDAM_ROOT" } else { "--root" });
            let run = ask(f.path(), &root, by_env, &["graph"]);
            run.ok();
            assert!(
                run.stdout.contains("a/x.yml -[cites]-> a/y.yml"),
                "{what}\n{}",
                run.said()
            );
            let lint = ask(f.path(), &root, by_env, &["lint", "--format", "json"]);
            assert_eq!(
                lint.json()["root"],
                repo.display().to_string(),
                "{what}\n{}",
                lint.said()
            );
        }
    }
}

/// `cohort` redacts a skipped member's path from the reason `resolve_root` gives, and that
/// reason quotes the directory normalized. The redaction covers that spelling, so neither the
/// directory nor the fixture it sits in is printed.
#[test]
fn cohort_redacts_an_absolute_member_written_with_a_dotdot() {
    let f = layout();
    for rel in ["work/repo/../side", "work/repo/../nothing-here"] {
        let member = spelled(f.path(), rel);
        let mut cmd = yidam();
        cmd.current_dir(f.path()).args(["cohort", &member]);
        let run = Run::of(&mut cmd);
        run.ok();
        assert!(
            run.stdout.contains("not a yidam repository: <path> "),
            "{rel}\n{}",
            run.said()
        );
        // `/side`, because the refusal's own words say "inside".
        assert!(!run.said().contains("/side"), "{rel}\n{}", run.said());
        assert!(
            !run.said().contains("nothing-here"),
            "{rel}\n{}",
            run.said()
        );
        assert!(
            !run.said().contains(f.path().to_str().unwrap()),
            "{rel}\n{}",
            run.said()
        );
    }
}
