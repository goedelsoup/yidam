//! `yidam diff` reports one corpus the same way wherever it sits in its git repository (#2818).
//!
//! Git names a changed path from the top of the repository, and a `<rev>:<path>` from there too.
//! `diff` read both as though the corpus were at the top, so below it a node was reported as
//! `sub/.yidam/corpus/…` and a claim property its class declares was not counted.

use std::path::Path;

use serde_json::{json, Value};

use crate::common;
use crate::common::git::{git, init};

/// The report of `args`, run in `dir` with `env`.
fn report(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Value {
    let args = [&["diff", "HEAD~1..HEAD", "--format", "json"], args].concat();
    serde_json::from_str(&stdout(dir, &args, env)).unwrap()
}

fn stdout(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut cmd = common::yidam();
    cmd.current_dir(dir).args(args).envs(env.iter().copied());
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    String::from_utf8(out.stdout).unwrap()
}

/// What the report says changed: everything in it but the root and the header.
fn changes(report: &Value) -> Value {
    json!({ "nodes": report["nodes"], "edges": report["edges"] })
}

const NOTHING: &str = "No corpus instance changes in HEAD~1..HEAD.\n";

/// A lead, whose class declares `standing` as a claim.
fn lead(label: &str, standing: &str, target: &str) -> String {
    format!(
        "class: lead\nlabel: {label}\nproperties:\n  standing: {standing}\nlinks:\n  \
         - target: {target}\n    relationship: relates-to\n"
    )
}

/// Write the corpus at `at` as it is before the change.
fn write_before(at: &Path) {
    let corpus = at.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join("lead")).unwrap();
    let class = "class: lead\nlabel: Lead\nproperties:\n  - name: standing\n    type: claim\n";
    std::fs::write(corpus.join("lead.ont.yml"), class).unwrap();
    for (name, label) in [
        ("changed", "Changed"),
        ("gone", "Gone"),
        ("moved", "Moved"),
        ("two words", "Two words"),
        ("café", "Café"),
    ] {
        let text = lead(label, "open", "../lead/moved.yml");
        std::fs::write(corpus.join(format!("lead/{name}.yml")), text).unwrap();
    }
}

/// Change that corpus: retag three nodes, one of them also repointed, remove one and move one.
fn write_after(at: &Path) {
    let leads = at.join(".yidam/corpus/lead");
    for (name, label, target) in [
        ("changed", "Changed", "../lead/moved-on.yml"),
        ("two words", "Two words", "../lead/moved.yml"),
        ("café", "Café", "../lead/moved.yml"),
    ] {
        let text = lead(label, "verified", target);
        std::fs::write(leads.join(format!("{name}.yml")), text).unwrap();
    }
    std::fs::remove_file(leads.join("gone.yml")).unwrap();
    std::fs::rename(leads.join("moved.yml"), leads.join("moved-on.yml")).unwrap();
}

fn commit(repo: &Path, subject: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "--no-gpg-sign", "-m", subject]);
}

/// A repository with a corpus at each of `corpora`, whose last commit changes the one at
/// `changed` and a file beside it.
fn repository(corpora: &[&str], changed: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path(), "t@t.co", "T");
    for at in corpora {
        write_before(&tmp.path().join(at));
    }
    commit(tmp.path(), "genesis: seed");
    write_after(&tmp.path().join(changed));
    std::fs::write(tmp.path().join(changed).join("beside.yml"), "a: b\n").unwrap();
    commit(tmp.path(), "revise: the leads");
    tmp
}

/// What [`write_after`] changed, as every report of it must say.
fn expected() -> Value {
    let node = |name: &str, status: &str, label: &str, claims: u64| {
        json!({
            "node": format!("corpus/lead/{name}.yml"),
            "status": status,
            "label": label,
            "claims_changed": claims,
        })
    };
    let edge = |status: &str, from: &str, to: &str| {
        json!({
            "status": status,
            "from": from,
            "relationship": "relates-to",
            "to": to,
            "claims_changed": 0,
        })
    };
    json!({
        "nodes": [
            node("café", "modified", "Café", 1),
            node("changed", "modified", "Changed", 1),
            node("gone", "removed", "Gone", 0),
            node("moved-on", "added", "Moved", 0),
            node("moved", "removed", "Moved", 0),
            node("two words", "modified", "Two words", 1),
        ],
        "edges": [
            edge("added", "Changed", "../lead/moved-on.yml"),
            edge("removed", "Changed", "../lead/moved.yml"),
            edge("removed", "Gone", "../lead/moved.yml"),
            edge("added", "Moved", "../lead/moved.yml"),
            edge("removed", "Moved", "../lead/moved.yml"),
        ],
    })
}

#[test]
fn a_corpus_at_the_top_is_reported_from_its_own_root() {
    let repo = repository(&[""], "");
    assert_eq!(changes(&report(repo.path(), &[], &[])), expected());
    let deeper = repo.path().join(".yidam/corpus/lead");
    assert_eq!(changes(&report(&deeper, &[], &[])), expected());
}

#[test]
fn a_corpus_in_a_subdirectory_is_reported_as_one_at_the_top_is() {
    for at in ["sub", "two words/café"] {
        let repo = repository(&[at], at);
        let root = repo.path();
        let below = format!("{at}/.yidam/corpus/lead");
        for named in [at, &below] {
            let flag = report(root, &["--root", named], &[]);
            assert_eq!(changes(&flag), expected(), "--root {named}");
            let variable = report(root, &[], &[("YIDAM_ROOT", named)]);
            assert_eq!(changes(&variable), expected(), "YIDAM_ROOT={named}");
        }
        // Standing in the corpus and naming it by where one stands.
        for dir in [at, &below] {
            let here = report(&root.join(dir), &["--root", "."], &[]);
            assert_eq!(changes(&here), expected(), "--root . in {dir}");
        }
    }
}

#[test]
fn the_text_names_a_node_as_the_json_does() {
    let top = repository(&[""], "");
    let sub = repository(&["sub"], "sub");
    let text = stdout(sub.path(), &["diff", "HEAD~1..HEAD", "--root", "sub"], &[]);
    assert_eq!(text, stdout(top.path(), &["diff", "HEAD~1..HEAD"], &[]));
    assert!(
        text.contains("~ node  corpus/lead/two words.yml "),
        "{text}"
    );
    assert!(!text.contains("sub/"), "{text}");
}

/// git writes a name that holds a `"`, a backslash or a control character as a C string, which
/// does not end in `.yml` (#2827).
#[cfg(unix)]
#[test]
fn a_node_whose_name_git_quotes_is_reported() {
    for at in ["", "sub"] {
        for name in ["q\"uote", "back\\slash", "a\ttab", " lead", "two\nlines"] {
            let repo = repository(&[at], at);
            let root = repo.path().join(at);
            let node = root.join(format!(".yidam/corpus/lead/{name}.yml"));
            for standing in ["open", "verified"] {
                std::fs::write(&node, lead("Odd", standing, "../lead/changed.yml")).unwrap();
                commit(repo.path(), standing);
            }
            let got = report(&root, &["--root", "."], &[]);
            let expected = json!([{
                "node": format!("corpus/lead/{name}.yml"),
                "status": "modified",
                "label": "Odd",
                "claims_changed": 1,
            }]);
            assert_eq!(got["nodes"], expected, "{at:?}");
        }
    }
}

/// `diff.relative` in a user's config moves what git names a path from. Neither value may move
/// the report.
#[test]
fn a_users_diff_relative_does_not_change_the_report() {
    let repo = repository(&["sub"], "sub");
    for value in ["true", "false"] {
        git(repo.path(), &["config", "diff.relative", value]);
        let got = report(repo.path(), &["--root", "sub"], &[]);
        assert_eq!(changes(&got), expected(), "diff.relative = {value}");
    }
}

/// A change in another corpus of the repository is not this one's, whether that corpus is beside
/// it, above it or below it.
#[test]
fn a_change_in_another_corpus_of_the_repository_is_not_reported() {
    for (corpora, changed, unchanged) in [
        (["sub", "sub-two"], "sub-two", "sub"),
        (["", "sub"], "sub", "."),
        (["", "sub"], "", "sub"),
    ] {
        let repo = repository(&corpora, changed);
        let range = ["diff", "HEAD~1..HEAD", "--root", unchanged];
        assert_eq!(stdout(repo.path(), &range, &[]), NOTHING, "{unchanged:?}");
        let named = if changed.is_empty() { "." } else { changed };
        let got = report(repo.path(), &["--root", named], &[]);
        assert_eq!(changes(&got), expected(), "{changed:?}");
    }
}

/// With no root named the git toplevel is the root, for `diff` as for every other report. A
/// corpus below it is read once it is named.
#[test]
fn with_no_root_named_diff_reads_the_root_status_reads() {
    let repo = repository(&["sub"], "sub");
    let sub = repo.path().join("sub");
    let status = stdout(&sub, &["status", "--format", "json"], &[]);
    let status: Value = serde_json::from_str(&status).unwrap();
    let diff = report(&sub, &[], &[]);
    assert_eq!(diff["root"], status["root"]);
    assert_eq!(changes(&diff), json!({ "nodes": [], "edges": [] }));
    assert_eq!(stdout(&sub, &["diff", "HEAD~1..HEAD"], &[]), NOTHING);
}

/// A bare repository has no working tree, so git takes no `<rev>:./<path>` in it. Its own
/// directory is the unnamed root, as in a hook on a server.
#[test]
fn a_bare_repository_is_reported_as_its_clone_is() {
    let repo = repository(&[""], "");
    let bare = repo.path().join("bare.git");
    git(repo.path(), &["clone", "-q", "--bare", ".", "bare.git"]);
    assert_eq!(changes(&report(&bare, &[], &[])), expected());
}
