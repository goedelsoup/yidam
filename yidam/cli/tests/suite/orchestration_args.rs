//! The arguments of `cohort`, `run`, `gather` and `dispatch` reach the report through the
//! binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to a function or an `Options` by name or by position. A parser test holds that a
//! flag lands in its field; it cannot see `run` drop one, or hand `--dry-run` to `force`. These
//! tests read each value back out of the report, or out of what the command wrote, with a value
//! for every argument that differs from its default and from every other argument of the same
//! type in the same invocation.
//!
//! `propose` has no test here: `tests/suite/propose.rs` already runs it through the binary with
//! each of its two flags alone, and a swap or a drop fails one of its tests.
//!
//! Nothing here reaches a network, an index or a provider. `gather` and `dispatch` run against
//! a repository built for them, in `gather.rs` and `dispatch.rs`; `run` runs the steps of
//! `examples/streamflow` that this build can invoke, as a dry run.

use crate::common;
use crate::dispatch;
use crate::gather;

use std::path::Path;

use common::git::{git, git_at, out, FIXTURE_DATE};
use serde_json::Value;

fn canonical(p: &str) -> std::path::PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

// ── cohort ────────────────────────────────────────────────────────────────────

/// `--root` is read from the flag and not from the directory the command ran in, every
/// repository given is handed on, and `--paths` prints them.
///
/// The members come back ordered by history length, not by the order given, so the member
/// assertions cannot hold the order. The order given is what the `skipped` list shows: two
/// empty directories, one before the repositories and one after, must come back in that order.
///
/// Run from a directory that holds no corpus, so that a `--root` the struct dropped has
/// nowhere to fall back to. The three corpora are three examples, so a root handed over as a
/// member, or members handed over as the root, shows in the paths.
#[test]
fn cohort_root_repos_and_paths_each_land_where_the_report_shows_them() {
    let root = common::Example::materialize("property");
    let first = common::Example::materialize("incidents");
    let second = common::Example::materialize("streamflow");
    let elsewhere = tempfile::tempdir().unwrap();
    let unread_before = tempfile::tempdir().unwrap();
    let unread_after = tempfile::tempdir().unwrap();

    let o = common::yidam()
        .current_dir(elsewhere.path())
        .arg("cohort")
        .arg(unread_before.path())
        .arg(second.path())
        .arg("--paths")
        .arg(first.path())
        .arg(unread_after.path())
        .arg("--root")
        .arg(root.path())
        .args(["--format", "json"])
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(o.status.success(), "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"));

    assert_eq!(
        canonical(v["root"].as_str().unwrap()),
        canonical(root.path().to_str().unwrap()),
        "{v}"
    );
    let members = v["members"].as_array().unwrap();
    let paths: Vec<_> = members
        .iter()
        .map(|m| canonical(m["path"].as_str().unwrap_or_else(|| panic!("no path: {m}"))))
        .collect();
    assert_eq!(
        paths,
        [
            canonical(second.path().to_str().unwrap()),
            canonical(first.path().to_str().unwrap())
        ],
        "{v}"
    );
    assert_eq!(members[0]["letter"], "A", "{v}");
    assert_eq!(members[1]["letter"], "B", "{v}");

    let skipped: Vec<_> = v["skipped"]
        .as_array()
        .unwrap_or_else(|| panic!("no skipped list: {v}"))
        .iter()
        .map(|s| canonical(s["path"].as_str().unwrap_or_else(|| panic!("no path: {s}"))))
        .collect();
    assert_eq!(
        skipped,
        [
            canonical(unread_before.path().to_str().unwrap()),
            canonical(unread_after.path().to_str().unwrap())
        ],
        "the paths that read nothing come back in the order given: {v}"
    );
}

/// Without `--paths` a member is a letter and no path: the flag is the only thing that opts
/// back in.
#[test]
fn cohort_prints_no_path_unless_asked() {
    let e = common::Example::materialize("streamflow");
    let (out, err, code) = e.run(&["cohort", e.path().to_str().unwrap(), "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["members"][0]["path"].is_null(), "{v}");
}

// ── run ───────────────────────────────────────────────────────────────────────

/// `run <step> --dry-run` plans that step, and writes nothing.
///
/// `requested` is the step the struct handed on, `dry_run` the flag; a dropped step reads back
/// `null` and a dropped flag reads back `false`. A dropped `--dry-run` would also invoke the
/// step and land a commit, which the HEAD check below sees even if the report did not.
#[test]
fn run_step_and_dry_run_are_the_ones_the_report_states() {
    let e = common::Example::materialize_runnable("streamflow");
    let head = out(&e.path(), &["rev-parse", "HEAD"]);

    let (stdout, stderr, code) = e.run(&["run", "travel-tier", "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|x| panic!("{x}\n{stdout}"));
    assert_eq!(v["requested"], "travel-tier", "{v}");
    assert_eq!(v["dry_run"], true, "{v}");
    assert_eq!(v["steps"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["steps"][0]["step"], "travel-tier", "{v}");
    assert_eq!(out(&e.path(), &["rev-parse", "HEAD"]), head);
}

/// Named with nothing, `run` plans the whole manifest — the other half of the step test, so a
/// `requested` that is always `Some` shows.
#[test]
fn run_with_no_step_plans_the_whole_manifest() {
    let e = common::Example::materialize_runnable("streamflow");
    let (stdout, stderr, code) = e.run(&["run", "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert!(v["requested"].is_null(), "{v}");
    assert!(v["steps"].as_array().unwrap().len() > 1, "{v}");
}

// ── gather ────────────────────────────────────────────────────────────────────

/// `--dry-run` asks every peer and lands nothing; the name is the gather the report names.
#[test]
fn gather_name_and_dry_run_are_the_ones_the_report_states() {
    let dir = gather::repo();
    let root = dir.path();
    let v = gather::json(root, &["gather", "peaks", "--dry-run", "--format", "json"]);
    assert_eq!(v["gather"], "peaks", "{v}");
    assert_eq!(v["dry_run"], true, "{v}");
    assert!(v["landed"].is_null(), "{v}");
    assert_eq!(out(root, &["branch", "--list", "propose/*"]), "");
}

/// `--force` replaces a gather branch that holds a different answer, and without it the
/// command refuses.
///
/// Held against both ways it can go wrong: a `force` that is dropped refuses where it should
/// replace, and one handed to `dry_run` reports a dry run where it should land.
#[test]
fn gather_force_replaces_a_branch_that_holds_a_different_answer() {
    let dir = gather::repo();
    let root = dir.path();
    let first = gather::json(root, &["gather", "peaks", "--format", "json"]);
    let branch = first["landed"]["branch"].as_str().unwrap().to_string();

    // A branch of that name at HEAD, holding none of the answer: the state a peer that moved
    // leaves behind, without a dirty tree (which `gather` refuses to read).
    let head = out(root, &["rev-parse", "HEAD"]);
    git(root, &["branch", "-D", &branch]);
    git(root, &["branch", &branch, &head]);

    let (_, stderr, code) = gather::yidam(root, &["gather", "peaks", "--format", "json"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("already exists"), "{stderr}");
    assert_eq!(
        out(root, &["rev-parse", &branch]),
        head,
        "a refusal moved it"
    );

    let v = gather::json(root, &["gather", "peaks", "--force", "--format", "json"]);
    assert_eq!(v["dry_run"], false, "{v}");
    assert_eq!(v["landed"]["branch"], branch.as_str(), "{v}");
    assert_eq!(v["landed"]["unchanged"], false, "{v}");
    assert_ne!(out(root, &["rev-parse", &branch]), head, "--force left it");
}

// ── dispatch ──────────────────────────────────────────────────────────────────

/// The seats come back in the order they were named, under the question that was asked, and
/// `--dry-run` is what the report says it was.
///
/// Every seat is refused here — the registry's `Config` is blank — which is the cheapest report
/// there is, and enough to read the three arguments off. The refusal is a non-zero exit.
#[test]
fn dispatch_question_seats_and_dry_run_are_the_ones_the_report_states() {
    let dir = dispatch::repo_with("#!/bin/sh\n");
    let root = dir.path();
    let (stdout, stderr, _) = dispatch::yidam(
        root,
        &[
            "dispatch",
            "budget",
            "--seat",
            "advocate",
            "--seat",
            "auditor",
            "--dry-run",
            "--format",
            "json",
        ],
    );
    let v: Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}{stderr}"));
    assert_eq!(v["question"], "budget", "{v}");
    assert_eq!(v["dry_run"], true, "{v}");
    let seats: Vec<_> = v["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["seat"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(seats, ["advocate", "auditor"], "{v}");

    let (stdout, _, _) = dispatch::yidam(
        root,
        &["dispatch", "tax", "--seat", "auditor", "--format", "json"],
    );
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["question"], "tax", "{v}");
    assert_eq!(v["dry_run"], false, "{v}");
}

/// An elector whose position is a different one every time it is run: it counts, in a file
/// outside the repository, and writes the count.
fn counting_elector(counter: &Path) -> String {
    format!(
        "#!/bin/sh\nset -eu\nc='{}'\nn=$(cat \"$c\" 2>/dev/null || echo 0)\necho $((n + 1)) > \"$c\"\n\
         mkdir -p \"$YIDAM_OUT/$(dirname \"$YIDAM_POSITION\")\"\n\
         printf '# %s\\n\\nPosition %s.\\n' \"$YIDAM_SEAT\" \"$n\" > \"$YIDAM_OUT/$YIDAM_POSITION\"\n",
        counter.display()
    )
}

/// `--force` replaces a proposal that holds a different position, and without it the seat is
/// not proposed again. `--dry-run` alone writes no branch.
///
/// Three runs, and each one would read differently if the two bools were swapped or one
/// dropped: the repeat without a flag must not replace; `--force` alone must; and `--dry-run`
/// alone must leave the proposal where the forced run put it.
#[test]
fn dispatch_force_replaces_a_proposal_and_dry_run_does_not() {
    let counter_dir = tempfile::tempdir().unwrap();
    let dir = dispatch::repo_with(&counting_elector(&counter_dir.path().join("n")));
    let root = dir.path();
    let argv = |extra: &[&'static str]| {
        let mut v = vec![
            "dispatch", "budget", "--seat", "auditor", "--format", "json",
        ];
        v.extend_from_slice(extra);
        v
    };

    // Registry first: the refusal names the digest, and the seat's branch records it.
    let (stdout, _, _) = dispatch::yidam(root, &argv(&[]));
    let v: Value = serde_json::from_str(&stdout).unwrap();
    let digest = v["seats"][0]["config"].as_str().unwrap().to_string();
    git(root, &["switch", "-q", "ma/auditor"]);
    dispatch::write(
        root,
        ".yidam/sangha/electors.md",
        &dispatch::registry(&digest[..12]),
    );
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "-m", "update: record the occupant"],
        FIXTURE_DATE,
    );
    git(root, &["switch", "-q", "main"]);

    let (stdout, stderr, code) = dispatch::yidam(root, &argv(&[]));
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["seats"][0]["outcome"], "proposed", "{v}");
    let proposal = v["seats"][0]["proposal"].as_str().unwrap().to_string();
    let first = out(root, &["rev-parse", &proposal]);

    // The elector now writes a different position, so a repeat is a replacement and not a
    // no-op: without --force it is not proposed.
    let (stdout, _, code) = dispatch::yidam(root, &argv(&[]));
    assert_ne!(
        code, 0,
        "a replacement went through without --force: {stdout}"
    );
    assert_eq!(out(root, &["rev-parse", &proposal]), first);

    // `--dry-run` runs the elector and writes nothing.
    let (stdout, stderr, code) = dispatch::yidam(root, &argv(&["--dry-run"]));
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["dry_run"], true, "{v}");
    assert_eq!(v["seats"][0]["outcome"], "dry-run", "{v}");
    assert_eq!(
        out(root, &["rev-parse", &proposal]),
        first,
        "a dry run wrote"
    );

    let (stdout, stderr, code) = dispatch::yidam(root, &argv(&["--force"]));
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["dry_run"], false, "{v}");
    assert_eq!(v["seats"][0]["outcome"], "proposed", "{v}");
    assert_ne!(
        out(root, &["rev-parse", &proposal]),
        first,
        "--force kept it"
    );
}
