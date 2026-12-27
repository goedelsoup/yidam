//! A report whose root was inferred and holds no `.yidam/` says so on stderr, and names
//! `--root` (#2828).
//!
//! With no root named, the root is the git toplevel. Run inside a corpus in `sub/` of a
//! repository, `status` printed 0 nodes and `diff` no changes, both under exit 0. The rule and
//! the exit codes stay, and so does stdout. What is new is the note.

use std::path::{Path, PathBuf};

use crate::common::git::{git, init};
use crate::common::{run, yidam, Run};

const NOTE: &str = "has no .yidam/ directory";

/// A repository whose last commit changes a node of the corpus at `at`. The path is as git
/// reports it, symlinks resolved.
fn repository(at: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(tmp.path()).unwrap();
    init(&top, "t@t.co", "T");
    let class = top.join(at).join(".yidam/corpus/concept");
    std::fs::create_dir_all(&class).unwrap();
    for label in ["Before", "After"] {
        let node = format!("class: concept\nlabel: {label}\n");
        std::fs::write(class.join("a.yml"), node).unwrap();
        git(&top, &["add", "-A"]);
        git(&top, &["commit", "-q", "-m", label]);
    }
    (tmp, top)
}

/// The reports the issue names, one of them as JSON, and one whose answer is a refused query.
const REPORTS: &[&[&str]] = &[
    &["status"],
    &["status", "--format", "json"],
    &["diff", "HEAD~1..HEAD"],
    &["neighbors", "concept/a"],
];

/// The note once, and nothing else on stderr.
#[track_caller]
fn noted(run: &Run, root: &Path) {
    let first = format!("note: {} {NOTE}.", root.display());
    assert!(run.stderr.starts_with(&first), "{}", run.stderr);
    assert_eq!(run.stderr.matches(NOTE).count(), 1, "{}", run.stderr);
    assert_eq!(run.stderr.lines().count(), 2, "{}", run.stderr);
    assert!(run.stderr.contains("`--root"), "{}", run.stderr);
}

#[test]
fn a_report_run_inside_a_corpus_below_the_toplevel_names_the_corpus() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    let at = format!("inside the corpus at {}. Pass `--root .`", sub.display());
    for args in REPORTS {
        let got = run(&sub, args);
        noted(&got, &top);
        assert!(got.stderr.contains(&at), "{args:?}: {}", got.stderr);
        // The root is still the toplevel: from there the report is the same one.
        let from_top = run(&top, args);
        assert_eq!(got.stdout, from_top.stdout, "{args:?}");
        assert_eq!(got.code, from_top.code, "{args:?}");
        // And what the note says to pass reads the corpus, with nothing to add.
        let named = run(&sub, &[args, &["--root", "."][..]].concat());
        named.ok();
        assert_eq!(named.stderr, "", "{args:?}");
    }
    // The nearest corpus above, not only the directory itself.
    let deep = run(&sub.join(".yidam/corpus"), &["status"]);
    assert!(deep.stderr.contains(&at), "{}", deep.stderr);
}

#[test]
fn a_report_run_where_no_corpus_is_near_names_the_flag_alone() {
    let (_tmp, top) = repository("sub");
    let outside_git = tempfile::tempdir().unwrap();
    let nowhere = std::fs::canonicalize(outside_git.path()).unwrap();
    for dir in [&top, &nowhere] {
        let got = run(dir, &["status"]);
        got.ok();
        noted(&got, dir);
        assert!(got.stderr.contains("`--root <DIR>`"), "{}", got.stderr);
        assert!(!got.stderr.contains("inside"), "{}", got.stderr);
    }
}

#[test]
fn a_corpus_at_the_toplevel_is_reported_as_before() {
    let (_tmp, top) = repository("");
    let below = top.join("docs");
    std::fs::create_dir_all(&below).unwrap();
    for args in REPORTS {
        let got = run(&top, args);
        got.ok();
        assert_eq!(got.stderr, "", "{args:?}");
    }
    for dir in [&top, &below] {
        let status = run(dir, &["status"]);
        assert_eq!(status.stderr, "");
        assert!(
            status.stdout.starts_with("**1 nodes**"),
            "{}",
            status.stdout
        );
    }
    let diff = run(&below, &["diff", "HEAD~1..HEAD"]);
    assert_eq!(diff.stderr, "");
    assert!(
        diff.stdout.contains("corpus/concept/a.yml"),
        "{}",
        diff.stdout
    );
}

/// `YIDAM_ROOT` names a root as the flag does.
#[test]
fn a_root_the_environment_names_is_not_noted() {
    let (_tmp, top) = repository("sub");
    let got = Run::of(
        yidam()
            .current_dir(&top)
            .env("YIDAM_ROOT", top.join("sub"))
            .arg("status"),
    );
    got.ok();
    assert_eq!(got.stderr, "");
}

/// A gate says it in its refusal, once.
#[test]
fn a_command_that_refuses_an_absent_corpus_does_not_say_it_twice() {
    let (_tmp, top) = repository("sub");
    for args in [&["lint"][..], &["show", "concept/a"]] {
        let got = run(&top.join("sub"), args);
        got.failed();
        assert_eq!(got.stderr.matches(NOTE).count(), 1, "{}", got.stderr);
        assert!(!got.stderr.contains("note:"), "{}", got.stderr);
    }
}

/// These have an answer with no corpus, so none is missing. Inside a corpus that was not read,
/// the answer may be about the wrong one: `policy check` would call every rule inherited.
#[test]
fn a_command_that_needs_no_corpus_is_noted_only_inside_one() {
    let (_tmp, top) = repository("sub");
    for args in [
        &["policy", "check"][..],
        &["vocabulary"],
        &["schema", "--settings"],
        &["serve", "--lsp"],
    ] {
        let got = run(&top, args);
        got.ok();
        assert!(!got.stderr.contains(NOTE), "{args:?}: {}", got.stderr);
        let inside = run(&top.join("sub"), args);
        inside.ok();
        assert!(inside.stderr.contains(NOTE), "{args:?}: {}", inside.stderr);
    }
    // `doctor` has a row for it, a hook is silent by contract, and `cohort` names its corpora.
    for args in [
        &["doctor"][..],
        &["hook", "session-start"],
        &["cohort", "."],
        &["status", "--help"],
    ] {
        let got = run(&top.join("sub"), args);
        assert!(!got.stderr.contains(NOTE), "{args:?}: {}", got.stderr);
    }
}

/// Neither the template nor a clone waiting for its bootstrap is meant to hold a corpus yet. A
/// corpus inside one, as `examples/` are in the template, is one a reader can be standing in.
#[test]
fn the_template_and_a_fresh_clone_are_noted_only_from_inside_a_corpus() {
    for pinned in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(tmp.path()).unwrap();
        git(&top, &["init", "-q"]);
        for marker in yidam::TEMPLATE_MARKERS {
            std::fs::create_dir_all(top.join(marker)).unwrap();
        }
        if pinned {
            std::fs::write(top.join(".yidam.toml"), "[yidam]\ncommit = \"abc1234\"\n").unwrap();
        }
        let example = top.join("examples/one");
        std::fs::create_dir_all(example.join(".yidam/corpus")).unwrap();
        let got = run(&top, &["status"]);
        got.ok();
        assert_eq!(got.stderr, "", "pinned = {pinned}");
        noted(&run(&example, &["status"]), &top);
    }
}

/// `init` writes the corpus it did not find, and says nothing about the lack of one.
#[test]
fn init_is_not_noted() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    let got = run(tmp.path(), &["init"]);
    got.ok();
    assert!(!got.stderr.contains(NOTE), "{}", got.stderr);
}

/// `tonpa add` writes the root's first `.yidam/`, so by the end of the run there is one. The
/// template and a fresh clone are no different.
#[test]
fn a_command_that_writes_the_missing_directory_is_not_noted() {
    let (_sib, sibling) = repository("");
    for (markers, pinned) in [(false, false), (true, false), (true, true)] {
        let tmp = tempfile::tempdir().unwrap();
        git(tmp.path(), &["init", "-q"]);
        for marker in yidam::TEMPLATE_MARKERS.iter().filter(|_| markers) {
            std::fs::create_dir_all(tmp.path().join(marker)).unwrap();
        }
        if pinned {
            let pin = "[yidam]\ncommit = \"abc1234\"\n";
            std::fs::write(tmp.path().join(".yidam.toml"), pin).unwrap();
        }
        let sibling = sibling.to_str().unwrap();
        let got = run(tmp.path(), &["tonpa", "add", sibling, "--name", "sib"]);
        got.ok();
        assert!(tmp.path().join(".yidam/tonpa.toml").is_file());
        assert_eq!(got.stderr, "", "markers = {markers}, pinned = {pinned}");
    }
}

/// A bare repository has no working tree to hold a `.yidam/`, and `diff` reads its revisions.
#[test]
fn a_bare_repository_is_not_noted() {
    let (_tmp, top) = repository("");
    git(&top, &["clone", "-q", "--bare", ".", "bare.git"]);
    let got = run(&top.join("bare.git"), &["diff", "HEAD~1..HEAD"]);
    got.ok();
    assert_eq!(got.stderr, "");
    assert!(
        got.stdout.contains("corpus/concept/a.yml"),
        "{}",
        got.stdout
    );
}
