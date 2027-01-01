//! A baseline entry whose `since` names a commit the history no longer holds (#3270).
//!
//! `lint` names it and `--bless` starts its clock again. Neither may happen where the commit is
//! only out of sight: in a shallow clone, and on the other side of a merge that is still open.

use crate::common::git::{git_at, init, out, out_at, raw_at};
use crate::common::{self, Run};
use std::path::{Path, PathBuf};

const BASELINE: &str = ".yidam/lint-baseline.yml";
const NAMED: &str = "have a `since` that names no commit in this history";

/// `yidam` on the corpus at `root`, which can sit below the top of its repository.
fn run(root: &Path, args: &[&str]) -> Run {
    common::run(root, &[args, &["--root", "."]].concat())
}

fn read(root: &Path) -> String {
    std::fs::read_to_string(root.join(BASELINE)).unwrap()
}

fn on(day: u8) -> String {
    format!("2026-01-{day:02}T00:00:00Z")
}

fn commit(dir: &Path, subject: &str, day: u8) -> String {
    git_at(dir, &["add", "-A"], &on(day));
    git_at(dir, &["commit", "-q", "-m", subject], &on(day));
    out(dir, &["rev-parse", "HEAD"])
}

/// A concept linked to something that is not there.
fn dangling(root: &Path, name: &str) {
    std::fs::write(
        root.join(format!(".yidam/corpus/concept/{name}.yml")),
        format!(
            "class: concept\nlabel: {name}\ndescription: A thing called {name}. [open]\n\
             links:\n  - target: ./gone.yml\n    relationship: relates-to\n"
        ),
    )
    .unwrap();
}

/// A repository whose corpus is at `at`, with one dangling link blessed in it. The corpus's root.
fn blessed(top: &Path, at: &str) -> PathBuf {
    let root = top.join(at);
    std::fs::create_dir_all(&root).unwrap();
    init(top, "fixture@yidam.test", "Fixture");
    git_at(top, &["config", "core.autocrlf", "false"], &on(1));
    // `yidam init` writes at the top, so a corpus below it is moved there.
    common::run(top, &["init"]).ok();
    if !at.is_empty() {
        std::fs::rename(top.join(".yidam"), root.join(".yidam")).unwrap();
    }
    dangling(&root, "aaa");
    commit(top, "genesis: a corpus", 1);
    run(&root, &["lint", "--bless"]).ok();
    commit(top, "fix: accept what is there", 2);
    root
}

/// The history of `top` as one commit of the same tree. Its hash.
fn squash(top: &Path) -> String {
    git_at(top, &["checkout", "-q", "--orphan", "one"], &on(3));
    let head = commit(top, "genesis: squashed", 3);
    git_at(top, &["branch", "-q", "-D", "main"], &on(3));
    git_at(top, &["branch", "-q", "-m", "main"], &on(3));
    head
}

fn sinces(text: &str) -> Vec<String> {
    let lines = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("since: "));
    lines.map(str::to_string).collect()
}

/// **The issue's reproduction**, with the corpus at the top of its repository and below it.
#[test]
fn a_lost_clock_is_named_and_a_bless_starts_it_again() {
    for at in ["", "corpora/one"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = blessed(tmp.path(), at);
        let was = sinces(&read(&root)).remove(0);
        assert!(!run(&root, &["lint"]).said().contains(NAMED));
        let doc = run(&root, &["lint", "--format", "json"]).json();
        assert!(doc["gate"].get("lost_baseline_clocks").is_none());

        let head = squash(tmp.path());
        let node = ".yidam/corpus/concept/aaa.yml";
        let lint = run(&root, &["lint"]);
        lint.ok();
        assert!(lint.stdout.contains("no regression"), "{}", lint.stdout);
        for words in [
            NAMED,
            "yidam lint --bless",
            &format!("[dangling-edge] {node} — since {was}"),
        ] {
            assert!(lint.stderr.contains(words), "{words}: {}", lint.stderr);
        }
        let report = run(&root, &["lint", "--format", "json"]);
        report.ok();
        assert!(report.stderr.contains(NAMED), "{}", report.stderr);
        let doc = report.json();
        assert_eq!(doc["gate"]["passed"], true);
        assert_eq!(
            doc["gate"]["lost_baseline_clocks"],
            serde_json::json!([{ "check": "dangling-edge", "node": node, "since": was }])
        );
        common::assert_declared("lint", [&doc]);
        common::assert_prints(
            "lint",
            [&doc],
            &[
                "gate.lost_baseline_clocks",
                "gate.lost_baseline_clocks[].check",
                "gate.lost_baseline_clocks[].node",
                "gate.lost_baseline_clocks[].since",
            ],
        );
        let marked = run(&root, &["lint", "--format", "github"]);
        marked.ok();
        assert!(marked.said().contains(NAMED), "{}", marked.said());
        assert!(!run(&root, &["lint", "--warn"]).said().contains(NAMED));

        let bless = run(&root, &["lint", "--bless"]);
        bless.ok();
        assert!(bless.stdout.contains("1 of them had no `since`"));
        assert_eq!(sinces(&read(&root)), [head]);
        assert!(!run(&root, &["lint"]).said().contains(NAMED));
        let bless = run(&root, &["lint", "--bless"]);
        assert!(!bless.stdout.contains("had no `since`"), "{}", bless.stdout);
    }
}

/// An entry with no `since` is not named, and a blessing with nothing else to do starts its
/// clock (#2891). One whose `since` is abbreviated can be read, so it keeps it.
#[test]
fn a_bless_stamps_an_entry_with_no_since_and_keeps_an_abbreviated_one() {
    let tmp = tempfile::tempdir().unwrap();
    let root = blessed(tmp.path(), "");
    let text = read(&root);
    let since = sinces(&text).remove(0);
    let line = format!("    since: {since}\n");

    std::fs::write(root.join(BASELINE), text.replace(&line, "")).unwrap();
    assert!(!run(&root, &["lint"]).said().contains(NAMED));
    run(&root, &["lint", "--bless"]).ok();
    assert_eq!(read(&root), text);

    let short = text.replace(&since, &since[..10]);
    std::fs::write(root.join(BASELINE), &short).unwrap();
    assert!(!run(&root, &["lint"]).said().contains(NAMED));
    run(&root, &["lint", "--bless"]).ok();
    assert_eq!(read(&root), short);
}

/// A shallow clone holds no older commit, so every clock looks gone there. A blessing that took
/// that for an answer would restart all of them.
#[test]
fn a_shallow_clone_names_no_clock_and_restarts_none() {
    let tmp = tempfile::tempdir().unwrap();
    let top = tmp.path().join("whole");
    std::fs::create_dir_all(&top).unwrap();
    blessed(&top, "");
    let shallow = tmp.path().join("shallow");
    let from = format!("file://{}", top.display());
    let to = shallow.display().to_string();
    git_at(
        tmp.path(),
        &["clone", "-q", "--depth", "1", &from, &to],
        &on(4),
    );
    let before = read(&shallow);
    let lint = run(&shallow, &["lint"]);
    lint.ok();
    assert!(!lint.said().contains(NAMED), "{}", lint.said());
    let doc = run(&shallow, &["lint", "--format", "json"]).json();
    assert!(doc["gate"].get("lost_baseline_clocks").is_none());
    run(&shallow, &["lint", "--bless"]).ok();
    assert_eq!(read(&shallow), before);
}

/// Two branches that each bless a node, and the merge of `a` into `b` left open.
fn merging(root: &Path) -> [String; 2] {
    let mut since = Vec::new();
    for (name, new, day) in [("a", "bbb", 3), ("b", "ccc", 6)] {
        git_at(root, &["switch", "-q", "-c", name, "main"], &on(day));
        dangling(root, new);
        since.push(commit(root, &format!("establish: {new}"), day));
        run(root, &["lint", "--bless"]).ok();
        commit(root, "fix: accept it", day + 1);
    }
    let merged = raw_at(root, &["merge", "a"], &on(20));
    assert!(!merged.status.success(), "the merge has to conflict");
    since.try_into().unwrap()
}

/// The other branch's commits are not in `HEAD`'s history until the merge is made. They are not
/// gone, so nothing names them and nothing restarts their clock: not `--resolve`, not the lint
/// that follows it, not a staged run and not a blessing.
#[test]
fn an_open_merge_keeps_the_clocks_of_both_sides() {
    let tmp = tempfile::tempdir().unwrap();
    let root = blessed(tmp.path(), "");
    let [a, b] = merging(&root);
    let first = sinces(&out(&root, &["show", &format!("main:{BASELINE}")])).remove(0);

    let resolve = run(&root, &["lint", "--resolve"]);
    resolve.ok();
    assert!(!resolve.said().contains(NAMED), "{}", resolve.said());
    let text = read(&root);
    assert_eq!(sinces(&text), [first, a, b]);
    git_at(&root, &["add", "-A"], &on(20));
    for args in [&["lint"][..], &["lint", "--staged"]] {
        let lint = run(&root, args);
        lint.ok();
        assert!(!lint.said().contains(NAMED), "{args:?}: {}", lint.said());
    }
    run(&root, &["lint", "--bless"]).ok();
    assert_eq!(read(&root), text);

    commit(&root, "adopt: both", 21);
    assert!(!run(&root, &["lint"]).said().contains(NAMED));
    run(&root, &["lint", "--bless"]).ok();
    assert_eq!(read(&root), text);
}

/// Where the sides differ on a `since` and only one of them names a commit of the merge, that one
/// is kept, though this clone still holds the other and it is the older. One neither side can
/// read stays as it was written, and is named.
#[test]
fn a_merge_takes_the_clock_it_can_read_and_starts_none() {
    let tmp = tempfile::tempdir().unwrap();
    let root = blessed(tmp.path(), "");
    let first = sinces(&read(&root)).remove(0);
    // Left behind by a rewrite: no branch holds it, and it is older than any commit that is kept.
    let tree = ["commit-tree", "-m", "x", "HEAD^{tree}"];
    let behind = out_at(&root, &tree, "2020-01-01T00:00:00Z");

    for (ours, theirs, kept, named) in [
        (&first, &behind, &first, false),
        (&behind, &first, &first, false),
        (&behind, &behind, &behind, true),
    ] {
        for (name, since, day) in [("theirs", theirs, 3), ("ours", ours, 6)] {
            git_at(&root, &["switch", "-q", "-C", name, "main"], &on(day));
            // A note on each side, so that the entry conflicts whichever `since` is the same.
            let entry = format!("    since: {since}\n    note: {name}\n");
            let text = read(&root).replace(&format!("    since: {first}\n"), &entry);
            std::fs::write(root.join(BASELINE), text).unwrap();
            commit(&root, "fix: a clock", day);
        }
        let merged = raw_at(&root, &["merge", "theirs"], &on(20));
        assert!(!merged.status.success(), "the merge has to conflict");
        let resolve = run(&root, &["lint", "--resolve"]);
        resolve.ok();
        assert_eq!(
            &sinces(&read(&root)),
            std::slice::from_ref(kept),
            "{ours} {theirs}"
        );
        assert_eq!(resolve.said().contains(NAMED), named, "{}", resolve.said());
        git_at(&root, &["merge", "--abort"], &on(20));
    }
}
