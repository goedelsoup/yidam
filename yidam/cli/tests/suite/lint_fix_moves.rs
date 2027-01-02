//! `yidam lint --fix` after a merge of a branch that renamed a node and a branch that referred to
//! it by its old name (#3254).
//!
//! Each branch passes `lint` and the merge does not. The renamed node says where it was, in
//! `moved-from:`, so the finding names the node and carries the edit `rename` would have made.

use std::path::Path;

use crate::common;
use crate::lint_fix::{commit, findings, only, put, read, second_run_is_idle, tree};
use common::git;

const OLD: &str = ".yidam/corpus/gage/outlet.yml";
const NEW: &str = ".yidam/corpus/gage/mouth.yml";
const REACH: &str = ".yidam/corpus/reach/tailwater.yml";
const NOW: &str = "; the node is now at `.yidam/corpus/gage/mouth.yml`";
const SPAN: &str = "The gage is read weekly";

fn class(name: &str) -> String {
    format!("class: {name}\nlabel: {name}\ndescription: A {name}.\noutgoing: optional\n")
}

fn node(class: &str, more: &str) -> String {
    format!("class: {class}\nlabel: Café\ndescription: {SPAN} [verified].\n{more}")
}

/// Two classes, `gage/outlet`, `reach/tailwater` and `reach/head`, committed.
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    put(root, ".yidam/corpus/gage.ont.yml", &class("gage"));
    put(root, ".yidam/corpus/reach.ont.yml", &class("reach"));
    put(root, OLD, &node("gage", ""));
    put(root, REACH, &node("reach", ""));
    put(root, ".yidam/corpus/reach/head.yml", &node("reach", ""));
    git::init(root, "fixture@yidam.test", "Fixture");
    commit(root, "genesis: a gage and a reach");
    tmp
}

/// The merge of two branches: `renames` ran `yidam rename`, and `refers` wrote `files`. `lint`
/// passes on each.
fn merged(files: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    git::git(root, &["branch", "-M", "main"]);
    git::git(root, &["checkout", "-q", "-b", "renames"]);
    common::run(root, &["rename", "gage/outlet", "gage/mouth"]).ok();
    commit(root, "migrate: gage/outlet is gage/mouth");
    common::run(root, &["lint"]).ok();

    git::git(root, &["checkout", "-q", "-b", "refers", "main"]);
    put(root, "docs/b.md", "Written on the other branch.\n");
    for (rel, text) in files {
        put(root, rel, text);
    }
    commit(root, "establish: what rests on the outlet gage");
    common::run(root, &["lint"]).ok();

    let merge = ["merge", "-q", "--no-edit", "renames"];
    git::git_at(root, &merge, git::FIXTURE_DATE);
    assert!(!root.join(OLD).exists() && root.join(NEW).exists());
    tmp
}

/// `check` finds `words` in the merge and says where the node is now. One `--fix` makes `rel`
/// read `after`, and nothing is then left of `check`.
#[track_caller]
fn repaired(root: &Path, check: &str, words: &str, rel: &str, after: &str) {
    let found = only(root, check);
    assert_eq!(found["detail"], format!("{words}{NOW}"));
    assert!(found.get("fix").is_some(), "{found:#}");
    let dry = common::run(root, &["lint", "--fix", "--dry-run"]);
    let r = common::run(root, &["lint", "--fix", "--warn"]);
    r.ok();
    assert_eq!(read(root, rel), after);
    assert!(findings(root, check).is_empty());

    // The two runs say the same edits, in the same words.
    let edits = |said: &str| -> Vec<String> {
        let edit = |l: &&str| l.starts_with("  [") && l.contains(" → ");
        said.lines().filter(edit).map(str::to_string).collect()
    };
    assert!(!edits(&r.stdout).is_empty(), "{}", r.said());
    assert_eq!(edits(&dry.stderr), edits(&r.stdout));
    second_run_is_idle(root);
}

/// The finding says `words` and no more, it carries no repair, and `--fix` writes nothing.
#[track_caller]
fn unanswered(root: &Path, check: &str, words: &str) {
    let found = only(root, check);
    assert_eq!(found["detail"], words);
    assert!(found.get("fix").is_none(), "{found:#}");
    writes_nothing(root);
}

#[track_caller]
fn writes_nothing(root: &Path) {
    let before = tree(root);
    common::run(root, &["lint", "--fix", "--warn"]).ok();
    assert_eq!(tree(root), before);
}

fn edge(target: &str) -> String {
    node(
        "reach",
        &format!("links:\n  - target: {target} # é\n    relationship: read-at\n"),
    )
}

const DANGLES: &str = "target does not exist: ../gage/outlet.yml";

/// The merge in the issue, and the gate that failed on it passes.
#[test]
fn journey_smoke_an_edge_follows_the_rename_it_was_merged_with() {
    let tmp = merged(&[(REACH, &edge("../gage/outlet.yml"))]);
    let root = tmp.path();
    common::run(root, &["lint"]).failed();
    assert_eq!(only(root, "dangling-edge")["span"]["line"], 5);
    repaired(
        root,
        "dangling-edge",
        DANGLES,
        REACH,
        &edge("../gage/mouth.yml"),
    );
    common::run(root, &["lint"]).ok();
}

/// A link to the old path dangles for every reader until somebody rewrites it.
#[test]
fn nothing_resolves_through_the_old_name() {
    let tmp = merged(&[(REACH, &edge("../gage/outlet.yml"))]);
    let root = tmp.path();
    let broken = || {
        let r = common::run(root, &["graph-check"]);
        r.said().contains("gage/outlet.yml")
    };
    assert!(broken());
    let inbound = || {
        let doc = common::run(root, &["neighbors", "gage/mouth", "--format", "json"]).json();
        doc.to_string().contains("reach/tailwater")
    };
    assert!(!inbound());
    common::run(root, &["lint", "--fix"]).ok();
    assert!(!broken() && inbound());
}

/// The repair is the text `rename` writes for the same reference, in every form it can have.
#[test]
fn journey_smoke_a_repair_is_spelled_as_rename_spells_it() {
    let questions = "version: 1\ncorpus: c\nquestions:\n  - {id: q, question: Q?, kind: lookup, \
                     cites: [gage/outlet, \"reach/head\"], also: [[reach/tailwater, gage/outlet]]}\n";
    let goals = "version: 1\ncorpus: c\ngoals:\n  - id: g\n    question: Q?\n    \
                 anchored: gage\n    flat: gages\n    expect:\n      - .yidam/corpus/gage/outlet.yml\n      \
                 - gage/outlet\n";
    let reach = node(
        "reach",
        &format!(
            "links:\n  - {{relationship: read-at, target: \"../gage/outlet.yml\"}}\n  \
             - target: ../../corpus/gage/outlet.yml\n    relationship: near\n\
             references: [\"node/gage/outlet#outlet\"]\n\
             cites:\n  - node: gage/outlet.yml\n    span: {SPAN}\n"
        ),
    );
    let files = [
        (REACH, reach.as_str()),
        (
            ".yidam/corpus/gage/bar.yml",
            &node(
                "gage",
                "links:\n  - target: outlet.yml\n    relationship: near\n",
            ),
        ),
        (
            "docs/a.md",
            "é [o](../.yidam/corpus/gage/outlet.yml#label \"t\") and \
             [p](<./../.yidam/corpus/gage/outlet.yml>).\n",
        ),
        (
            ".yidam/corpus/README.md",
            "[o](gage/outlet.yml) [p](./gage/outlet.yml)\n",
        ),
        (".yidam/bench/questions.yml", questions),
        (".yidam/bench/goals.yml", goals),
    ];
    // What `rename` leaves where it sees every reference.
    let whole = repo();
    for (rel, text) in &files {
        put(whole.path(), rel, text);
    }
    commit(whole.path(), "establish: what rests on the outlet gage");
    common::run(whole.path(), &["rename", "gage/outlet", "gage/mouth"]).ok();

    let tmp = merged(&files);
    common::run(tmp.path(), &["lint", "--fix", "--warn"]).ok();
    for (rel, text) in &files {
        let now = read(tmp.path(), rel);
        assert_ne!(now, *text, "{rel}");
        assert_eq!(now, read(whole.path(), rel), "{rel}");
    }
    second_run_is_idle(tmp.path());
}

/// The anchor stays, and the line range behind it is then read and repaired in the same run.
#[test]
fn a_prose_link_keeps_its_anchor() {
    let link = |to: &str| format!("é [the gage](../.yidam/corpus/gage/{to}.yml#label \"t\").\n");
    let tmp = merged(&[("docs/a.md", &link("outlet"))]);
    repaired(
        tmp.path(),
        "broken-prose-link",
        "`../.yidam/corpus/gage/outlet.yml` does not resolve from this file's directory",
        "docs/a.md",
        &link("mouth"),
    );
}

/// The node is renamed and the words that were read from it are not touched, though they hold the
/// old name.
#[test]
fn a_local_citation_keeps_its_span() {
    let words = "Called gage/outlet since 1950";
    let cites = |id: &str| {
        format!("cites:\n  - span: {words}\n    node: {id}\n    tag: verified # gage/outlet\n")
    };
    let tmp = repo();
    let root = tmp.path();
    put(
        root,
        ".yidam/corpus/gage/mouth.yml",
        &format!(
            "class: gage\nlabel: M\ndescription: {words} [verified].\n\
             moved-from: ../gage/outlet.yml\n"
        ),
    );
    std::fs::remove_file(root.join(OLD)).unwrap();
    put(root, REACH, &node("reach", &cites("gage/outlet")));
    repaired(
        root,
        "local-citation-unresolved",
        "cites `gage/outlet` and this corpus has no such node — it was renamed or removed, and \
         the claim resting on it was not read when it was",
        REACH,
        &node("reach", &cites("gage/mouth")),
    );
    assert!(findings(root, "local-citation-span-drift").is_empty());
}

#[test]
fn a_reference_follows_the_rename() {
    let entry = |id: &str| node("reach", &format!("references:\n  - node/gage/{id}#label\n"));
    let tmp = merged(&[(REACH, &entry("outlet"))]);
    repaired(
        tmp.path(),
        "reference-unresolved",
        "`node/gage/outlet#label` under `references:` names `gage/outlet`, and this corpus has no \
         such node",
        REACH,
        &entry("mouth"),
    );
}

fn question(cites: &str) -> String {
    format!(
        "version: 1\ncorpus: c\nquestions:\n  - id: first\n    question: Q?\n    kind: lookup\n    \
         cites: [reach/tailwater]\n  - id: asked # gage/outlet\n    question: Q?\n    \
         kind: lookup\n{cites}"
    )
}

const QUESTIONS: &str = ".yidam/bench/questions.yml";
const UNCITED: &str = "question `asked` cites `gage/outlet`, and the corpus has no node of that id";

/// Every set of the question is repaired together.
#[test]
fn a_question_follows_the_rename_in_each_of_its_sets() {
    let cites = |id: &str| {
        question(&format!(
            "    cites: [{id}, reach/tailwater]\n    also:\n      - [reach/head, {id}]\n"
        ))
    };
    let tmp = merged(&[(QUESTIONS, &cites("gage/outlet"))]);
    repaired(
        tmp.path(),
        "question-cite-unresolved",
        UNCITED,
        QUESTIONS,
        &cites("gage/mouth"),
    );
}

const GOALS: &str = ".yidam/bench/goals.yml";

fn goal(expect: &str) -> String {
    format!(
        "version: 1\ncorpus: c\ngoals:\n  - id: g\n    question: Q?\n    anchored: gage\n    \
         flat: gages\n    expect:\n{expect}"
    )
}

fn unmet(id: &str) -> String {
    format!(
        "goal `g` expects `{id}`, and the corpus has no node of that id — correct the id, or \
         remove the goal"
    )
}

#[test]
fn a_goal_follows_the_rename() {
    let expect = |id: &str| {
        goal(&format!(
            "      - reach/tailwater\n      - \"gage/{id}.yml\"\n"
        ))
    };
    let tmp = merged(&[(GOALS, &expect("outlet"))]);
    repaired(
        tmp.path(),
        "goal-node-missing",
        &unmet("gage/outlet.yml"),
        GOALS,
        &expect("mouth"),
    );
}

/// A set that names the node by both names would name it twice. Which to take out is a person's.
#[test]
fn a_set_that_has_both_names_is_told_and_not_edited() {
    let tmp = merged(&[]);
    let root = tmp.path();
    put(
        root,
        QUESTIONS,
        &question("    cites: [gage/outlet, gage/mouth]\n"),
    );
    put(
        root,
        GOALS,
        &goal("      - gage/outlet\n      - gage/mouth.yml\n"),
    );
    for (check, words) in [
        ("question-cite-unresolved", UNCITED.to_string()),
        ("goal-node-missing", unmet("gage/outlet")),
    ] {
        let found = only(root, check);
        assert_eq!(found["detail"], format!("{words}{NOW}"));
        assert!(found.get("fix").is_none(), "{found:#}");
    }
    writes_nothing(root);
}

/// Two nodes say they came from the path, so the tree does not say which one was meant.
#[test]
fn two_nodes_that_left_the_path_are_no_answer() {
    let tmp = merged(&[(REACH, &edge("../gage/outlet.yml"))]);
    let root = tmp.path();
    assert!(only(root, "dangling-edge").get("fix").is_some());
    put(
        root,
        ".yidam/corpus/gage/bar.yml",
        &node("gage", "moved-from: ../gage/outlet.yml\n"),
    );
    unanswered(root, "dangling-edge", DANGLES);
}

/// A node at the old path again is what every reference to it names.
#[test]
fn a_path_in_use_again_is_not_followed() {
    let tmp = merged(&[
        (REACH, &edge("../gage/outlet.yml")),
        ("docs/a.md", "[o](../.yidam/corpus/gage/outlet.yml)\n"),
    ]);
    let root = tmp.path();
    for check in ["dangling-edge", "broken-prose-link"] {
        assert!(only(root, check).get("fix").is_some());
    }
    put(root, OLD, &node("gage", ""));
    assert!(findings(root, "dangling-edge").is_empty());
    assert!(findings(root, "broken-prose-link").is_empty());
    writes_nothing(root);
}

/// One move back. The second rename overwrote the first name.
#[test]
fn a_node_renamed_twice_answers_for_its_last_name_alone() {
    let tmp = merged(&[(REACH, &edge("../gage/outlet.yml"))]);
    let root = tmp.path();
    assert!(only(root, "dangling-edge").get("fix").is_some());
    common::run(root, &["rename", "gage/mouth", "gage/delta"]).ok();
    unanswered(root, "dangling-edge", DANGLES);
}

/// Each file `rename` leaves as it was written says where the node went and is not edited. Nor is
/// one in a region somebody else writes.
#[test]
fn a_record_is_told_where_the_node_went_and_never_edited() {
    let link = "[o](../../corpus/gage/outlet.yml)\n";
    for rel in [
        ".yidam/sangha/resolutions/bed.md",
        ".yidam/sangha/positions/advocate-bed.md",
        ".yidam/sangha/commitments/advocate.md",
    ] {
        let tmp = merged(&[]);
        put(tmp.path(), rel, link);
        told_and_left(tmp.path(), rel);
    }
    for rel in [
        ".yidam/constitution/domain.md",
        ".yidam/phases/one.md",
        ".yidam/migrations/one.md",
        ".yidam/runs/one.md",
        ".yidam/loop/one.md",
    ] {
        let tmp = merged(&[]);
        put(tmp.path(), rel, &link.replace("../../", "../"));
        told_and_left(tmp.path(), rel);
    }
    // The body of a generated block is its command's to write.
    let tmp = merged(&[]);
    let block = format!(
        "<!-- REGEN: yidam count nodes -->\n{}<!-- /REGEN -->\n",
        link.replace("../../", "../.yidam/")
    );
    put(tmp.path(), "docs/a.md", &block);
    told_and_left(tmp.path(), "docs/a.md");
}

#[track_caller]
fn told_and_left(root: &Path, rel: &str) {
    let found: Vec<_> = findings(root, "broken-prose-link")
        .into_iter()
        .filter(|v| v["node"].as_str().unwrap().starts_with(rel))
        .collect();
    assert_eq!(found.len(), 1, "{rel}: {found:#?}");
    let detail = found[0]["detail"].as_str().unwrap();
    assert!(detail.ends_with(NOW), "{detail}");
    assert!(found[0].get("fix").is_none(), "{:#}", found[0]);
    writes_nothing(root);
}

/// A link in words quoted from another corpus is a link there, and the words have to stay what
/// that corpus says.
#[test]
fn a_link_quoted_from_another_corpus_is_not_edited() {
    let tmp = merged(&[]);
    let root = tmp.path();
    let quote = |package: &str| {
        node(
            "reach",
            &format!(
                "cites:\n  - node: gage/mouth\n{package}    tag: verified\n    \
                 span: See [o](../gage/outlet.yml)\n"
            ),
        )
    };
    put(root, REACH, &quote("    package: upstream\n"));
    assert!(only(root, "broken-prose-link").get("fix").is_none());
    writes_nothing(root);
    // The same words quoted from a node of this corpus, which the repair of that node changes too.
    put(root, REACH, &quote(""));
    assert!(only(root, "broken-prose-link").get("fix").is_some());
}

/// A corpus that accepted a dangling edge before its words could say where the node went. The
/// entry still forgives it, keeps its clock and is not stale.
#[test]
fn an_entry_blessed_with_the_old_words_still_holds() {
    let tmp = merged(&[(REACH, &edge("../gage/outlet.yml"))]);
    let root = tmp.path();
    let since = git::out(root, &["rev-parse", "HEAD"]).trim().to_string();
    let baseline = format!(
        "violations:\n  dangling-edge:\n  - node: {REACH}\n    detail: '{DANGLES}'\n    \
         since: {since}\n"
    );
    put(root, ".yidam/lint-baseline.yml", &baseline);
    commit(root, "decide: the edge is accepted for now");
    common::run(root, &["lint"]).ok();
    let doc = common::run(root, &["lint", "--format", "json"]).json();
    assert_eq!(doc["gate"]["passed"], true);
    assert_eq!(doc["gate"]["baselined_violations"], 1);
    let found = only(root, "dangling-edge");
    assert_eq!(found["in_baseline"], true);
    assert_eq!(found["detail"], format!("{DANGLES}{NOW}"));
    assert_eq!(found["span"]["line"], 5);

    common::run(root, &["lint", "--bless"]).ok();
    let blessed = read(root, ".yidam/lint-baseline.yml");
    assert!(blessed.contains(&format!("since: {since}")), "{blessed}");
}
