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

/// A gate says it in its refusal, once, and names the corpus the reader is standing in, not
/// `yidam init`, which would write a second one (#2917).
#[test]
fn a_command_that_refuses_an_absent_corpus_names_the_one_around_the_reader() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    let at = format!("inside the corpus at {}", sub.display());
    let refused = |args: &[&str], remedy: &str| {
        for dir in [&sub, &sub.join(".yidam/corpus")] {
            let got = run(dir, args);
            got.failed();
            assert_eq!(got.stderr.matches(NOTE).count(), 1, "{}", got.stderr);
            for absent in ["note:", "yidam init"] {
                assert!(!got.stderr.contains(absent), "{args:?}: {}", got.stderr);
            }
            for said in [&at, remedy] {
                assert!(got.stderr.contains(said), "{args:?}: {}", got.stderr);
            }
        }
    };
    refused(&["lint"], "Pass `--root .`");
    refused(&["show", "concept/a"], "Pass `--root .`");
    refused(&["cluster", "status"], "Set `YIDAM_ROOT=.`");
    for args in [
        &["phase", "start", "x", "--type", "magic"][..],
        &["migrate", "class", "concept", "idea"],
        &["propose", "list"],
        &["run"],
    ] {
        refused(args, "takes no other root");
    }
    // What each names is right.
    run(&sub, &["lint", "--warn", "--root", "."]).ok();
    let by_variable = yidam()
        .current_dir(&sub)
        .env("YIDAM_ROOT", ".")
        .args(["cluster", "status"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&by_variable.stderr);
    assert!(!said.contains(NOTE), "{said}");
}

/// `--staged` runs the gate again over a scratch tree, with a `--root` of its own. The refusal
/// is about the root this process inferred, and is the one the gate gives without the flag.
#[test]
fn a_staged_gate_refuses_as_the_gate_does() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    for args in [&["lint"][..], &["graph-check"], &["regen", "--check"]] {
        let staged = [args, &["--staged"]].concat();
        let got = run(&sub, &staged);
        let at = format!("inside the corpus at {}. Pass `--root .`", sub.display());
        assert!(got.stderr.contains(&at), "{staged:?}: {}", got.stderr);
        let plain = run(&sub, args);
        assert_eq!(got.stderr, plain.stderr, "{staged:?}");
        assert_eq!(got.code, plain.code, "{staged:?}");
        let up = run(&top, &staged);
        assert!(up.stderr.contains("`yidam init`"), "{}", up.stderr);
        assert_eq!(up.code, got.code, "{staged:?}");
        let named = run(&sub, &[&staged[..], &["--root", "."]].concat());
        assert!(!named.stderr.contains(NOTE), "{}", named.stderr);
    }
}

/// With two corpora in one repository, the one named is the one the reader is in.
#[test]
fn of_two_corpora_the_one_around_the_reader_is_named() {
    let (_tmp, top) = repository("a");
    std::fs::create_dir_all(top.join("b/.yidam/corpus")).unwrap();
    for (here, other) in [("a", "b"), ("b", "a")] {
        for args in [&["lint"][..], &["lint", "--staged"], &["status"]] {
            let got = run(&top.join(here), args);
            let at = |dir| format!("inside the corpus at {}. Pass", top.join(dir).display());
            assert!(got.stderr.contains(&at(here)), "{args:?}: {}", got.stderr);
            assert!(!got.stderr.contains(&at(other)), "{args:?}: {}", got.stderr);
        }
    }
}

/// The root did not overshoot these: it is below the corpus, and the remedy is for the root.
#[test]
fn a_corpus_above_the_root_is_not_the_one_a_refusal_names() {
    // Outside any repository, in a directory of a corpus.
    let tmp = tempfile::tempdir().unwrap();
    let corpus = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(corpus.join(".yidam/corpus")).unwrap();
    let docs = corpus.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    for args in [
        &["phase", "start", "x", "--type", "magic"][..],
        &["lint"],
        &["doctor", "--only", "repository"],
    ] {
        let got = run(&docs, args);
        got.failed();
        let said = got.said();
        assert!(said.contains("is not inside a git repository"), "{said}");
        assert!(said.contains("git init, then yidam init"), "{said}");
        assert!(!said.contains("toplevel, and"), "{said}");
    }
    let renamed = run(&docs, &["rename", "concept/a", "concept/b"]);
    assert_eq!(
        renamed.stderr.matches(NOTE).count(),
        0,
        "{}",
        renamed.stderr
    );
    // A repository of its own inside the corpus, and then a clone waiting for its bootstrap.
    git(&docs, &["init", "-q"]);
    for (pin, remedy) in [(false, "yidam init"), (true, "BOOTSTRAP.md")] {
        if pin {
            std::fs::write(docs.join(".yidam.toml"), "[yidam]\n").unwrap();
        }
        for args in [&["lint"][..], &["doctor", "--only", "repository"]] {
            let said = run(&docs, args).said();
            assert!(said.contains(remedy), "{args:?}: {said}");
            assert!(!said.contains("inside the corpus"), "{args:?}: {said}");
        }
    }
}

/// The refusal is the one it was where the reader is in no corpus, and where a root is named.
#[test]
fn a_refusal_outside_a_corpus_still_names_init() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    let up = run(&top, &["lint"]);
    let named = run(&sub, &["lint", "--root", ".."]);
    for got in [&up, &named] {
        got.failed();
        assert!(got.stderr.contains("`yidam init`"), "{}", got.stderr);
        assert!(!got.stderr.contains("inside"), "{}", got.stderr);
    }
}

/// These take no `--root`, and said only that the node or the entry was not found (#2917).
#[test]
fn a_command_that_works_at_the_toplevel_says_so() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    let at = format!("inside the corpus at {}", sub.display());
    for args in [
        &["rename", "concept/a", "concept/b"][..],
        &["catalog", "extract"],
        &["catalog", "profile", "a"],
        &["backfill"],
    ] {
        let inside = run(&sub, args);
        assert!(inside.stderr.contains(&at), "{args:?}: {}", inside.stderr);
        for said in ["note: ", "corpus at the git toplevel"] {
            assert!(inside.stderr.contains(said), "{args:?}: {}", inside.stderr);
        }
        assert!(!inside.stderr.contains("--root ."), "{}", inside.stderr);
        // The answer itself is as it was.
        let up = run(&top, args);
        assert_eq!(inside.stdout, up.stdout, "{args:?}");
        assert_eq!(inside.code, up.code, "{args:?}");
        assert!(!up.stderr.contains("inside"), "{args:?}: {}", up.stderr);
    }
    // With the corpus at the top there is nothing to add.
    let (_tmp, whole) = repository("");
    let renamed = run(&whole, &["rename", "concept/a", "concept/b"]);
    assert_eq!(renamed.stderr, "");
}

/// `doctor` gives the gates' remedy on its `repository` row.
#[test]
fn doctor_names_the_corpus_around_the_reader() {
    let (_tmp, top) = repository("sub");
    let sub = top.join("sub");
    let args = ["doctor", "--only", "repository"];
    let inside = run(&sub, &args);
    let at = format!("inside the corpus at {}", sub.display());
    assert!(inside.stdout.contains(&at), "{}", inside.stdout);
    assert!(inside.stdout.contains("yidam doctor --root ."));
    assert!(!inside.stdout.contains("yidam init"), "{}", inside.stdout);
    for (dir, root) in [(&top, None), (&sub, Some(["--root", ".."]))] {
        let args = [&args[..], root.as_ref().map_or(&[][..], |r| &r[..])].concat();
        let got = run(dir, &args);
        assert!(!got.stdout.contains("inside"), "{}", got.stdout);
    }
    // A clone waiting for its bootstrap is still a warning.
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    std::fs::write(clone.path().join(".yidam.toml"), "[yidam]\n").unwrap();
    let example = clone.path().join("examples/one");
    std::fs::create_dir_all(example.join(".yidam")).unwrap();
    let got = run(&example, &args);
    got.ok();
    assert!(got.stdout.contains("BOOTSTRAP.md"), "{}", got.stdout);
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
