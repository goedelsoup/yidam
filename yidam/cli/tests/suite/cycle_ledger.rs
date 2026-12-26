//! `yidam cycle settle` and `yidam cycle acts`, against real repositories (#2421).
//!
//! What matters here is git's: which refs moved, what a clone receives, whether two writers at
//! once both land, and what a person's checkout looks like afterwards. `cmd/cycle/acts/tests.rs`
//! holds the parts that need no second process.

use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::common::{self, git::git, git::out, Run};

const LEDGER: &str = "yidam/acts";
const BUILD: [&str; 3] = ["yidam", "index", "build"];

fn write(root: &Path, rel: &str, text: &str) {
    let to = root.join(rel);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, text).unwrap();
}

fn node(root: &Path, name: &str, target: &str) {
    write(
        root,
        &format!(".yidam/corpus/concept/{name}.yml"),
        &format!(
            "class: concept\nlabel: {name}\nlinks:\n  - target: ../concept/{target}.yml\n    \
             relationship: reads\n"
        ),
    );
}

/// Two nodes that point at each other, which both gates pass, in one commit on `main`.
fn corpus(root: &Path) {
    node(root, "a", "b");
    node(root, "b", "a");
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    corpus(tmp.path());
    common::git::init(tmp.path(), "someone@private.test", "Someone Private");
    commit(tmp.path(), "establish: a and b");
    tmp
}

fn commit(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn settle(root: &Path, outcome: &str, reason: &str, argv: &[&str]) -> Run {
    let mut args = vec!["cycle", "settle", outcome];
    if !reason.is_empty() {
        args.extend(["--reason", reason]);
    }
    args.push("--");
    args.extend(argv);
    common::run(root, &args)
}

fn report(root: &Path) -> Value {
    common::run(root, &["cycle", "acts", "--format", "json"])
        .ok()
        .json()
}

fn acts(root: &Path) -> Vec<Value> {
    report(root)["acts"].as_array().unwrap().clone()
}

fn reasons(root: &Path) -> Vec<String> {
    let mut all: Vec<String> = acts(root)
        .iter()
        .map(|a| a["reason"].as_str().unwrap().to_string())
        .collect();
    all.sort();
    all
}

fn has_ref(root: &Path, name: &str) -> bool {
    common::git::succeeded(root, &["show-ref", "--verify", "--quiet", name])
}

/// A bare remote holding `main`, and `root` with it as `origin`.
fn with_origin(root: &Path) -> tempfile::TempDir {
    let bare = tempfile::TempDir::new().unwrap();
    git(bare.path(), &["init", "-q", "--bare", "-b", "main"]);
    git(root, &["remote", "add", "origin", path(bare.path())]);
    git(root, &["push", "-q", "origin", "main"]);
    git(root, &["fetch", "-q", "origin"]);
    bare
}

fn clone(bare: &Path, into: &Path, name: &str, extra: &[&str]) -> PathBuf {
    let mut args = vec!["clone", "-q"];
    args.extend(extra);
    let url = format!("file://{}", bare.display());
    args.extend([url.as_str(), name]);
    git(into, &args);
    into.join(name)
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

// ── the three outcomes ────────────────────────────────────────────────────────

/// An undone act carries the gates on both sides of it, and which check moved.
#[test]
fn an_undone_act_is_recorded_with_what_it_did_to_the_gates() {
    let tmp = repo();
    let root = tmp.path();
    common::run(root, &["cycle", "--record"]).ok();
    let head = out(root, &["rev-parse", "HEAD"]);

    // The act: it leaves a node whose link resolves to nothing.
    node(root, "c", "missing");
    let said = settle(root, "undone", "the build left a dangling link", &BUILD);
    let text = said.ok().stdout.clone();
    assert!(text.contains("Nothing was pushed"), "{text}");

    let all = acts(root);
    assert_eq!(all.len(), 1, "{all:?}");
    let a = &all[0];
    assert_eq!(a["outcome"], "undone");
    assert_eq!(a["reason"], "the build left a dangling link");
    assert_eq!(a["argv"], serde_json::json!(BUILD));
    assert_eq!(a["branch"], "main");
    assert_eq!(a["commit"], head.as_str());
    assert_eq!(a["before_commit"], head.as_str());
    assert_eq!(a["before"]["lint"]["failing"], 0);
    assert_eq!(a["before"]["graph_check"]["failing"], 0);
    assert!(
        a["after"]["graph_check"]["failing"].as_u64().unwrap() > 0,
        "{a}"
    );
    let moved = a["moved"].as_array().unwrap();
    assert!(
        moved
            .iter()
            .any(|m| m["gate"] == "graph-check" && m["arrived"] == 1 && m["left"] == 0),
        "{moved:?}"
    );
    assert!(
        !a["moved"].to_string().contains("concept"),
        "a node was named"
    );
    assert_eq!(a["failed_last"], true);
    assert_eq!(a["at_head"], true);
    assert_eq!(a["since_last"], true);
}

#[test]
fn a_kept_act_needs_no_reason_and_clears_an_earlier_failure() {
    let tmp = repo();
    let root = tmp.path();
    settle(root, "undone", "first try", &BUILD).ok();
    assert_eq!(acts(root)[0]["failed_last"], true);
    // Entries order by the second they were settled in.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    settle(root, "kept", "", &BUILD).ok();
    let all = acts(root);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0]["outcome"], "kept");
    assert!(all[0]["reason"].is_null());
    assert!(all.iter().all(|a| a["failed_last"] == false), "{all:?}");
}

/// A refused act says so to the next run, in the text report's first section.
#[test]
fn a_refused_act_is_what_the_next_run_reads_first() {
    let tmp = repo();
    let root = tmp.path();
    settle(root, "refused", "no embedding model here", &BUILD).ok();
    let a = &acts(root)[0];
    assert_eq!(a["outcome"], "refused");
    // No round was recorded, so there is no `before`, and nothing claims to be since one.
    for absent in ["before", "before_commit", "moved", "since_last"] {
        assert!(a[absent].is_null(), "{absent}: {a}");
    }
    let text = common::run(root, &["cycle", "acts"]).ok().stdout.clone();
    let first = text.split("\n\n").nth(1).unwrap();
    assert!(
        first.starts_with("failed the last time it was tried"),
        "{text}"
    );
    assert!(first.contains("yidam index build"), "{text}");
    assert!(first.contains("no embedding model here"), "{text}");
    common::assert_prints("cycle acts", [&report(root)], &["acts[].outcome = refused"]);
}

#[test]
fn a_failure_without_a_usable_reason_is_not_recorded() {
    let tmp = repo();
    let root = tmp.path();
    for outcome in ["undone", "refused"] {
        assert!(settle(root, outcome, "", &BUILD)
            .failed()
            .stderr
            .contains("--reason"));
    }
    settle(root, "undone", "error:\n  a pasted log", &BUILD).failed();
    settle(root, "undone", &"x".repeat(201), &BUILD).failed();
    settle(root, "undone", "no argv", &[]).failed();
    assert!(!has_ref(root, "refs/heads/yidam/acts"));
    settle(root, "undone", &"x".repeat(200), &BUILD).ok();
}

/// An act that broke the file the gates are read through is still recorded.
#[test]
fn an_act_that_leaves_the_gates_unreadable_is_still_recorded() {
    let tmp = repo();
    let root = tmp.path();
    common::run(root, &["cycle", "--record"]).ok();
    write(root, ".yidam/config.toml", "[lint\n");
    settle(root, "undone", "the act broke the config", &BUILD).ok();
    std::fs::remove_file(root.join(".yidam/config.toml")).unwrap();
    let a = &acts(root)[0];
    assert!(a["after"].is_null() && a["moved"].is_null(), "{a}");
    assert_eq!(a["before"]["lint"]["failing"], 0);
}

/// `since_last` is measured from the round, not from the clock.
#[test]
fn an_act_settled_before_the_last_round_is_not_since_it() {
    let tmp = repo();
    let root = tmp.path();
    settle(root, "undone", "before", &BUILD).ok();
    common::run(root, &["cycle", "--record"]).ok();
    settle(root, "undone", "after", &["yidam", "propose"]).ok();
    for a in acts(root) {
        assert_eq!(a["since_last"], a["reason"] == "after", "{a}");
        // A round passing does not make an act that failed one that worked.
        assert_eq!(a["failed_last"], true, "{a}");
    }
}

// ── what a write leaves alone ─────────────────────────────────────────────────

/// Everything a person would notice: files, index, `HEAD`, the branch and every other ref.
fn checkout(root: &Path) -> Vec<String> {
    let mut seen: Vec<String> = [
        &["status", "--porcelain=v1", "--untracked-files=all"][..],
        &["ls-files", "-s"],
        &["diff"],
        &["diff", "--cached"],
        &["rev-parse", "HEAD"],
        &["rev-parse", "--abbrev-ref", "HEAD"],
        &["stash", "list"],
    ]
    .iter()
    .map(|args| out(root, args))
    .collect();
    seen.push(
        out(root, &["for-each-ref"])
            .lines()
            .filter(|l| !l.ends_with(LEDGER))
            .collect(),
    );
    seen
}

#[test]
fn a_dirty_tree_is_left_exactly_as_it_was() {
    let tmp = repo();
    let root = tmp.path();
    write(root, "staged.txt", "staged\n");
    git(root, &["add", "staged.txt"]);
    write(root, "staged.txt", "staged, then edited\n");
    node(root, "a", "missing");
    write(root, "untracked.txt", "untracked\n");
    let before = checkout(root);
    settle(root, "undone", "red", &BUILD).ok();
    assert_eq!(checkout(root), before);
    assert!(has_ref(root, "refs/heads/yidam/acts"));
    let left: Vec<_> = std::fs::read_dir(root.join(".git"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("yidam-"))
        .collect();
    assert!(left.is_empty(), "a scratch index was left: {left:?}");
}

#[test]
fn a_detached_head_is_recorded_as_no_branch_and_stays_detached() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["checkout", "-q", "--detach"]);
    common::run(root, &["cycle", "--record"]).ok();
    let before = checkout(root);
    settle(root, "undone", "red", &BUILD).ok();
    assert_eq!(checkout(root), before);
    let a = &acts(root)[0];
    assert!(a["branch"].is_null(), "{a}");
    assert_eq!(a["commit"], out(root, &["rev-parse", "HEAD"]).as_str());
    assert_eq!(
        a["since_last"], true,
        "a detached HEAD has a round record too"
    );
}

/// The branch holds entries and shares no history with the corpus.
#[test]
fn the_ledger_is_an_orphan_branch_of_entries() {
    let tmp = repo();
    let root = tmp.path();
    settle(root, "undone", "one", &BUILD).ok();
    settle(root, "undone", "two", &BUILD).ok();
    assert_eq!(out(root, &["rev-list", "--count", LEDGER]), "2");
    assert!(!common::git::succeeded(
        root,
        &["merge-base", "main", LEDGER]
    ));
    let files = out(root, &["ls-tree", "-r", "--name-only", LEDGER]);
    assert_eq!(files.lines().count(), 2);
    assert!(files
        .lines()
        .all(|f| f.starts_with("acts/") && f.ends_with(".json")));
}

/// Moving a branch some worktree has checked out would leave that worktree a commit behind.
#[test]
fn a_ledger_checked_out_in_a_worktree_is_not_written_under_it() {
    let tmp = repo();
    let root = tmp.path();
    settle(root, "undone", "one", &BUILD).ok();
    let aside = tempfile::TempDir::new().unwrap();
    let at = aside.path().join("ledger");
    git(root, &["worktree", "add", "-q", path(&at), LEDGER]);
    let said = settle(root, "undone", "two", &BUILD)
        .failed()
        .stderr
        .clone();
    assert!(said.contains("checked out"), "{said}");
    git(root, &["worktree", "remove", path(&at)]);
    settle(root, "undone", "two", &BUILD).ok();
    assert_eq!(reasons(root), ["one", "two"]);
}

// ── two writers ───────────────────────────────────────────────────────────────

/// Twelve processes over two worktrees, all writing at once: every entry lands.
#[test]
fn writers_at_once_in_two_worktrees_lose_no_entry() {
    let tmp = repo();
    let root = tmp.path();
    let aside = tempfile::TempDir::new().unwrap();
    let other = aside.path().join("other");
    git(
        root,
        &["worktree", "add", "-q", "-b", "phase/x", path(&other)],
    );

    let children: Vec<_> = (0..12)
        .map(|n| {
            common::yidam()
                .args(["cycle", "settle", "undone", "--reason", &format!("w{n:02}")])
                .args(["--", "yidam", "run"])
                .current_dir(if n % 2 == 0 { root } else { &other })
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let done = child.wait_with_output().unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
    let want: Vec<String> = (0..12).map(|n| format!("w{n:02}")).collect();
    assert_eq!(reasons(root), want);
    assert_eq!(reasons(&other), want);
}

// ── clones ────────────────────────────────────────────────────────────────────

/// Nothing reaches the remote until a person runs the push the command printed; then a fresh
/// clone, which has only the remote-tracking branch, reads every entry and builds on it.
#[test]
fn a_fresh_clone_reads_what_was_pushed_and_nothing_is_pushed_unasked() {
    let tmp = repo();
    let root = tmp.path();
    let bare = with_origin(root);
    let said = settle(root, "undone", "from the first", &BUILD)
        .ok()
        .stdout
        .clone();
    let push = "git push origin yidam/acts";
    assert!(said.contains(push), "{said}");
    assert!(
        !has_ref(bare.path(), "refs/heads/yidam/acts"),
        "the CLI pushed"
    );
    assert_eq!(report(root)["acts_ledger"]["unpushed"], 1);
    git(root, &push.split(' ').skip(1).collect::<Vec<_>>());
    assert_eq!(report(root)["acts_ledger"]["unpushed"], 0);

    let into = tempfile::TempDir::new().unwrap();
    let fresh = clone(bare.path(), into.path(), "fresh", &[]);
    assert!(!has_ref(&fresh, "refs/heads/yidam/acts"));
    let all = acts(&fresh);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["failed_last"], true);
    assert_eq!(all[0]["at_head"], true);

    settle(&fresh, "undone", "from the clone", &BUILD).ok();
    assert_eq!(reasons(&fresh), ["from the clone", "from the first"]);
    git(&fresh, &["push", "-q", "origin", LEDGER]);
}

/// A clone that did not fetch the branch does not read as one where nothing was tried.
#[test]
fn a_single_branch_clone_says_the_ledger_is_not_here() {
    let tmp = repo();
    let root = tmp.path();
    let bare = with_origin(root);
    settle(root, "undone", "one", &BUILD).ok();
    git(root, &["push", "-q", "origin", LEDGER]);
    let into = tempfile::TempDir::new().unwrap();
    let narrow = clone(bare.path(), into.path(), "narrow", &["--single-branch"]);
    assert_eq!(report(&narrow)["acts_ledger"]["present"], false);
    let text = common::run(&narrow, &["cycle", "acts"]).ok().stdout.clone();
    assert!(
        text.contains("not the same as nothing having been tried"),
        "{text}"
    );
}

/// Two machines that each began a ledger. The second push is refused, and after a fetch the
/// next act joins them.
#[test]
fn two_machines_ledgers_are_joined_by_a_fetch_and_the_next_act() {
    let tmp = repo();
    let root = tmp.path();
    let bare = with_origin(root);
    let into = tempfile::TempDir::new().unwrap();
    let other = clone(bare.path(), into.path(), "other", &[]);

    settle(root, "undone", "first machine", &BUILD).ok();
    git(root, &["push", "-q", "origin", LEDGER]);
    settle(&other, "undone", "second machine", &BUILD).ok();
    let push = ["push", "-q", "origin", LEDGER];
    assert!(
        !common::git::succeeded(&other, &push),
        "the push should be refused"
    );

    git(&other, &["fetch", "-q", "origin"]);
    assert_eq!(reasons(&other), ["first machine", "second machine"]);
    settle(&other, "undone", "third", &BUILD).ok();
    git(&other, &push);
    let fresh = clone(bare.path(), into.path(), "fresh", &[]);
    assert_eq!(
        reasons(&fresh),
        ["first machine", "second machine", "third"]
    );
}

/// The same with plain git, as the reference gives it, for when there is no act to settle.
#[test]
fn two_machines_ledgers_merge_with_plain_git() {
    let tmp = repo();
    let root = tmp.path();
    let bare = with_origin(root);
    let into = tempfile::TempDir::new().unwrap();
    let other = clone(bare.path(), into.path(), "other", &[]);
    git(&other, &["config", "user.email", "t@t.co"]);
    git(&other, &["config", "user.name", "T"]);
    settle(root, "undone", "first machine", &BUILD).ok();
    git(root, &["push", "-q", "origin", LEDGER]);
    settle(&other, "undone", "second machine", &BUILD).ok();

    let at = into.path().join("acts");
    git(&other, &["fetch", "-q", "origin"]);
    git(&other, &["worktree", "add", "-q", path(&at), LEDGER]);
    git(
        &at,
        &[
            "merge",
            "-q",
            "--no-edit",
            "--allow-unrelated-histories",
            "origin/yidam/acts",
        ],
    );
    git(&other, &["worktree", "remove", path(&at)]);
    git(&other, &["push", "-q", "origin", LEDGER]);
    let fresh = clone(bare.path(), into.path(), "fresh", &[]);
    assert_eq!(reasons(&fresh), ["first machine", "second machine"]);
}

// ── what is stored ────────────────────────────────────────────────────────────

/// Every object in the repository, uncompressed.
fn every_object(root: &Path) -> String {
    out(
        root,
        &["cat-file", "--batch-all-objects", "--batch", "--unordered"],
    )
}

/// No word of an argv yidam does not hand out is kept, in any object, or echoed.
#[test]
fn an_argv_yidam_did_not_hand_out_leaves_no_word_behind() {
    let tmp = repo();
    let root = tmp.path();
    for argv in [
        &["yidam", "index", "push", "--token", "s3cr3t-value"][..],
        &["yidam", "index", "build", "s3cr3t-value"],
        &["curl", "-H", "Authorization: s3cr3t-value"],
        &["s3cr3t-value"],
        &["/home/s3cr3t-value/bin/other", "index", "build"],
    ] {
        let said = settle(root, "undone", "did not work", argv).ok().said();
        assert!(!said.contains("s3cr3t"), "echoed: {said}");
    }
    let all = acts(root);
    assert_eq!(all.len(), 5);
    assert!(all.iter().all(|a| a["argv"].is_null()), "{all:?}");
    // Withheld argvs match nothing, so none claims to be the last try of an act.
    assert!(all.iter().all(|a| a["failed_last"] == false), "{all:?}");
    let objects = every_object(root);
    assert!(objects.contains("did not work"), "the scan read no entry");
    assert!(!objects.contains("s3cr3t"), "a withheld word was stored");
    assert!(!out(root, &["log", "--format=%B", LEDGER]).contains("push"));
}

/// The program's own path is dropped, and the act is still recognised.
#[test]
fn a_path_to_yidam_is_stored_as_yidam() {
    let tmp = repo();
    let root = tmp.path();
    settle(
        root,
        "kept",
        "",
        &["/home/s3cr3t/bin/yidam", "index", "build"],
    )
    .ok();
    assert_eq!(acts(root)[0]["argv"], serde_json::json!(BUILD));
    assert!(!every_object(root).contains("s3cr3t"));
}

/// The branch is meant to be pushed from unattended runs, so its commits name nobody. It also
/// needs no identity configured.
#[test]
fn a_ledger_commit_names_nobody() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["config", "--unset", "user.email"]);
    git(root, &["config", "--unset", "user.name"]);
    settle(root, "undone", "red", &BUILD).ok();
    git(root, &["config", "user.email", "someone@private.test"]);
    settle(root, "undone", "red", &BUILD).ok();
    let who = out(root, &["log", "--format=%an %ae %cn %ce", LEDGER]);
    for line in who.lines() {
        assert_eq!(line, "yidam cycle cycle@yidam yidam cycle cycle@yidam");
    }
}

// ── who must not see it ───────────────────────────────────────────────────────

/// Every reader that counts branches or commits answers the same with a ledger as without one:
/// local, remote-tracking, and both.
#[test]
fn no_reader_of_history_or_branches_sees_the_ledger() {
    let tmp = repo();
    let root = tmp.path();
    let _bare = with_origin(root);
    git(root, &["checkout", "-q", "-b", "phase/look"]);
    node(root, "c", "a");
    commit(root, "establish: c");
    git(root, &["checkout", "-q", "main"]);
    let readers: &[&[&str]] = &[
        &["phases", "--format", "json"],
        &["practice"],
        &["cohort", ".", "--format", "json"],
        &["sangha", "--format", "json"],
        &["status", "--format", "json"],
        &["vocabulary"],
        &["log", "--format", "json"],
        &["due", "--format", "json"],
        &["cycle", "--format", "json"],
        &["lint", "--commits", "--format", "json"],
        &["graph-check", "--format", "json"],
        &["kuten", "check", "--format", "json"],
        &["propose", "list", "--format", "json"],
        &["record", "--format", "json"],
        &["open-questions", "--format", "json"],
    ];
    let read = || -> Vec<(String, String, i32)> {
        readers
            .iter()
            .map(|args| {
                let r = common::run(root, args);
                (args.join(" "), r.said(), r.code)
            })
            .collect()
    };
    let without = read();
    assert!(without[0].1.contains("phase/look"), "{}", without[0].1);
    // Each one has to have read the corpus, or it would match itself by failing.
    for (args, said, code) in &without {
        assert!(
            !said.is_empty() && !said.contains("Usage:"),
            "`{args}`: {said}"
        );
        assert_ne!(*code, 2, "`{args}`: {said}");
    }
    settle(root, "undone", "one", &BUILD).ok();
    assert_eq!(read(), without, "with a local ledger");
    git(root, &["push", "-q", "origin", LEDGER]);
    git(root, &["fetch", "-q", "origin"]);
    assert!(has_ref(root, "refs/remotes/origin/yidam/acts"));
    assert_eq!(read(), without, "with both");
    git(root, &["branch", "-q", "-D", LEDGER]);
    assert_eq!(read(), without, "with the remote-tracking one alone");
}

/// Two corpora in one repository share the branch and not the entries.
#[test]
fn a_nested_corpus_keeps_its_own_entries() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    for name in ["one", "two"] {
        corpus(&root.join(name));
    }
    common::git::init(root, "t@t.co", "T");
    commit(root, "establish: two corpora");
    let run = |name: &str, args: &[&str]| {
        let at = root.join(name);
        let args = [&["cycle", args[0], "--root", path(&at)], &args[1..]].concat();
        common::run(root, &args).ok().clone()
    };
    for name in ["one", "two"] {
        run(
            name,
            &["settle", "undone", "--reason", name, "--", "yidam", "run"],
        );
    }
    for name in ["one", "two"] {
        let doc = run(name, &["acts", "--format", "json"]).json();
        assert_eq!(doc["acts"].as_array().unwrap().len(), 1, "{doc}");
        assert_eq!(doc["acts"][0]["reason"], name);
    }
}

/// The report validates, and every path it emits is one the schema declares.
#[test]
fn the_report_is_the_one_the_schema_declares() {
    let tmp = repo();
    let root = tmp.path();
    common::run(root, &["cycle", "--record"]).ok();
    node(root, "c", "missing");
    settle(root, "undone", "red", &BUILD).ok();
    settle(root, "kept", "", &["elsewhere"]).ok();
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let doc = report(root);
    common::assert_field_printed("cycle acts", "acts", [&doc], &["acts[].outcome = refused"]);
    let errors: Vec<String> = jsonschema::validator_for(&schema)
        .unwrap()
        .iter_errors(&doc)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut paths = std::collections::BTreeSet::new();
    common::paths_of(&doc["acts"], "acts", &mut paths);
    common::paths_of(&doc["acts_ledger"], "acts_ledger", &mut paths);
    assert!(
        paths.iter().any(|p| p == "acts[].moved[].arrived"),
        "{paths:?}"
    );
    for p in &paths {
        assert!(common::declares(&schema, p), "`{p}` is undeclared");
    }
}
