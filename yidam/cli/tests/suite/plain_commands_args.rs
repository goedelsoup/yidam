//! The arguments of `hook`, `bundle`, `index-build`, `init`, `clone`, `backfill`, `phases`,
//! `replay`, `sangha` and `practice` reach the command through the binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to the command's function. A parser test holds that a flag lands in its field; it
//! cannot see `run` drop one. These tests read each value back out of what the command prints
//! or writes.
//!
//! The commands that take `--root` are pointed at a staged repository and run from an empty
//! directory that holds no repository, so a `--root` the struct dropped falls back to that
//! directory, where every command either refuses or reads nothing. The three that take no
//! `--root` (`init`, `clone`, `backfill`) work on the directory they are run in, or on the
//! target they are given, and each is run in a fresh temporary directory.
//!
//! The three commands that take `--format` are run with `--format json`, read as a report, and
//! without it, read as prose. A `run` that forced either format fails one of the two. A
//! positional or a value is read back under two different values, so that a `run` which
//! passed a constant in its place fails one of them.
//!
//! `index-build` is run only the way `root_flag.rs` runs it: pointed at a directory that holds
//! no corpus, where it refuses before it reads embeddings or loads a model. That holds
//! `--root`; `--model` is held by the parser tests in `src/cmd/index_build_args.rs` alone,
//! because reaching it here would mean resolving an embedding model. Nothing here reaches a
//! network.

use crate::common;

use std::path::Path;

use common::{repo_root, tracked_under};
use serde_json::{json, Value};

const EXAMPLE: &str = "examples/streamflow/";

/// `examples/streamflow` as its own repository, committed once, then two more commits that
/// each touch the corpus, so `replay` has three rows to choose among.
fn staged() -> tempfile::TempDir {
    let root = repo_root();
    let dir = tempfile::tempdir().unwrap();
    for tracked in tracked_under(&root, EXAMPLE) {
        let to = dir.path().join(tracked.strip_prefix(EXAMPLE).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&tracked), &to).unwrap();
    }
    let git = |args: &[&str]| common::git::git_at(dir.path(), args, common::git::FIXTURE_DATE);
    common::git::init(dir.path(), "plain@yidam.test", "Plain");
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "genesis: streamflow"]);
    for (n, verb) in [(1, "establish"), (2, "revise")] {
        let note = dir
            .path()
            .join(format!(".yidam/corpus/concept/plain-{n}.yml"));
        std::fs::write(
            &note,
            format!("class: concept\nlabel: Plain {n}\ndescription: A node commit {n} adds.\n"),
        )
        .unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", &format!("{verb}: plain node {n}")]);
    }
    dir
}

/// Run the binary in `dir`; stdout, stderr and the exit code.
fn run_in(dir: &Path, args: &[&str]) -> (String, String, i32) {
    let o = common::yidam()
        .current_dir(dir)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

/// Run the binary from a directory that holds no repository.
fn run(args: &[&str]) -> (String, String, i32) {
    let elsewhere = tempfile::tempdir().unwrap();
    run_in(elsewhere.path(), args)
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `command [before] --root <root> [after]`; stdout, stderr and the exit code.
fn run_at(command: &str, before: &[&str], root: &Path, after: &[&str]) -> (String, String, i32) {
    // A grouped command is spelled with its space, `index build` (#2446).
    let mut argv: Vec<&str> = command.split(' ').collect();
    argv.extend_from_slice(before);
    argv.extend_from_slice(&["--root", path(root)]);
    argv.extend_from_slice(after);
    run(&argv)
}

/// `run_at`, which must exit 0; stdout.
fn ok_at(command: &str, before: &[&str], root: &Path, after: &[&str]) -> String {
    let (stdout, stderr, code) = run_at(command, before, root, after);
    assert_eq!(code, 0, "{command}: {stdout}{stderr}");
    stdout
}

fn report(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"))
}

// ── hook ──────────────────────────────────────────────────────────────────────

/// The event named is the one handled, and the round lands in the corpus `--root` names.
#[test]
fn hook_handles_the_event_it_is_given_in_the_staged_root() {
    let r = staged();
    let start = ok_at("hook", &["session-start"], r.path(), &[]);
    assert!(start.starts_with("yidam cycle --brief"), "{start}");
    assert!(r.path().join(".yidam/loop/main.json").exists());

    let r = staged();
    let stop = ok_at("hook", &["stop"], r.path(), &[]);
    assert!(!stop.starts_with("yidam cycle --brief"), "{stop}");
    assert!(r.path().join(".yidam/loop/main.json").exists());
}

// ── bundle ────────────────────────────────────────────────────────────────────

/// The bundle is written into the staged root.
#[test]
fn bundle_writes_into_the_staged_root() {
    let r = staged();
    ok_at("bundle", &[], r.path(), &[]);
    assert!(r.path().join(".yidam/bundle.yiz").is_file());
}

// ── index build ───────────────────────────────────────────────────────────────

/// Pointed at a directory that holds no corpus, the refusal names that directory, with or
/// without `--model`.
#[test]
fn index_build_refuses_naming_the_root_it_is_given() {
    let nowhere = tempfile::tempdir().unwrap();
    for before in [&[][..], &["--model", "some/model"][..]] {
        let (stdout, stderr, code) = run_at("index build", before, nowhere.path(), &[]);
        assert_ne!(code, 0, "{stdout}{stderr}");
        assert!(stderr.contains(path(nowhere.path())), "{stderr}");
    }
}

// ── init ──────────────────────────────────────────────────────────────────────

/// Each `--class` is a class written, and only those.
#[test]
fn init_writes_the_classes_it_is_given() {
    for classes in [&["reach", "gage"][..], &["thing"][..]] {
        let d = tempfile::tempdir().unwrap();
        common::git::init(d.path(), "plain@yidam.test", "Plain");
        let mut argv = vec!["init"];
        for c in classes {
            argv.extend_from_slice(&["--class", c]);
        }
        let (stdout, stderr, code) = run_in(d.path(), &argv);
        assert_eq!(code, 0, "{stdout}{stderr}");
        let mut written: Vec<String> = std::fs::read_dir(d.path().join(".yidam/corpus"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".ont.yml"))
            .collect();
        written.sort();
        let mut expected: Vec<String> = classes.iter().map(|c| format!("{c}.ont.yml")).collect();
        expected.sort();
        assert_eq!(written, expected);
    }
}

// ── clone ─────────────────────────────────────────────────────────────────────

/// The target named is the one checked: two targets that already exist, two refusals that
/// each name their own. Neither run copies anything.
#[test]
fn clone_checks_the_target_it_is_given() {
    let d = tempfile::tempdir().unwrap();
    for name in ["one", "two"] {
        let target = d.path().join(name);
        std::fs::create_dir(&target).unwrap();
        let (stdout, stderr, code) = run(&["clone", path(&target)]);
        assert_ne!(code, 0, "{stdout}{stderr}");
        assert!(stderr.contains(path(&target)), "{stderr}");
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    }
}

// ── backfill ──────────────────────────────────────────────────────────────────

/// Without `--since` every commit is scanned; with it, only those after the ref named.
#[test]
fn backfill_scans_from_the_ref_it_is_given() {
    let r = staged();
    let (stdout, stderr, code) = run_in(r.path(), &["backfill"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.starts_with("Backfill: scanning 3 commit(s) (HEAD)\n"),
        "{stdout}"
    );

    for (since, count) in [("HEAD~1", 1), ("HEAD~2", 2)] {
        let r = staged();
        let (stdout, stderr, code) = run_in(r.path(), &["backfill", "--since", since]);
        assert_eq!(code, 0, "{stdout}{stderr}");
        assert!(
            stdout.starts_with(&format!(
                "Backfill: scanning {count} commit(s) ({since}..HEAD)\n"
            )),
            "{stdout}"
        );
    }
}

// ── phases ────────────────────────────────────────────────────────────────────

#[test]
fn phases_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at("phases", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
}

#[test]
fn phases_without_a_format_is_prose() {
    let r = staged();
    let stdout = ok_at("phases", &[], r.path(), &[]);
    assert!(serde_json::from_str::<Value>(&stdout).is_err(), "{stdout}");
    assert!(!stdout.is_empty());
}

// ── replay ────────────────────────────────────────────────────────────────────

#[test]
fn replay_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at("replay", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
}

/// `--every` is the number of rows printed: two of the staged root's three corpus commits
/// print a different table from all three.
#[test]
fn replay_prints_as_many_rows_as_every_asks() {
    let r = staged();
    let rows = |every: &str| -> usize {
        let stdout = ok_at("replay", &[], r.path(), &["--every", every]);
        assert!(serde_json::from_str::<Value>(&stdout).is_err(), "{stdout}");
        stdout.lines().count()
    };
    assert_ne!(rows("0"), rows("2"));
}

/// `--every 1` prints the state at `HEAD` and no other row (#1923; it once divided by zero
/// over more than one commit). Each row names its commit by the first seven characters of
/// the hash, so the newest is told from the two before it by that column.
#[test]
fn replay_every_one_prints_the_newest_commit_only() {
    let r = staged();
    let sha = |rev: &str| -> String {
        common::git::out(r.path(), &["rev-parse", rev])
            .chars()
            .take(7)
            .collect()
    };
    let stdout = ok_at("replay", &[], r.path(), &["--every", "1"]);
    let row_of = |commit: &str| {
        stdout
            .lines()
            .any(|l| l.contains(&format!("   {commit}   ")))
    };
    assert!(row_of(&sha("HEAD")), "{stdout}");
    assert!(!row_of(&sha("HEAD~1")), "{stdout}");
    assert!(!row_of(&sha("HEAD~2")), "{stdout}");
    assert!(stdout.contains("1 of 3 commits shown"), "{stdout}");
}

// ── sangha ────────────────────────────────────────────────────────────────────

#[test]
fn sangha_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at("sangha", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
}

#[test]
fn sangha_without_a_format_is_prose() {
    let r = staged();
    let stdout = ok_at("sangha", &[], r.path(), &[]);
    assert!(serde_json::from_str::<Value>(&stdout).is_err(), "{stdout}");
    assert!(stdout.contains("not in collective mode"), "{stdout}");
}

// ── practice ──────────────────────────────────────────────────────────────────

/// Run without a `PRACTICE.md`, the command prints the section that opts back in; with one
/// seeded in the staged root, it is that file `regen practice` rewrites.
#[test]
fn practice_writes_the_practice_of_the_staged_root() {
    let r = staged();
    let seeded = "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n";
    std::fs::write(r.path().join("PRACTICE.md"), seeded).unwrap();
    ok_at("practice", &[], r.path(), &[]);
    let read = std::fs::read_to_string(r.path().join("PRACTICE.md")).unwrap();
    assert_eq!(read, seeded, "`practice` run directly wrote PRACTICE.md");
    ok_at("regen", &["practice"], r.path(), &[]);
    let after = std::fs::read_to_string(r.path().join("PRACTICE.md")).unwrap();
    assert!(!after.contains("_placeholder_"), "{after}");
}
