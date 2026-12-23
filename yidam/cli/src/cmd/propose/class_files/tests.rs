//! What is closed in a class file and what is left, over files on disk.

use super::*;
use crate::cmd::propose::Skipped;
use std::path::Path;

const WELL: &str = ".yidam/corpus/well.ont.yml";
const SITE: &str = ".yidam/corpus/site.ont.yml";
const NEAR: &str = "usage/relationship-unauthored/near";
const EMPTY_SITE: &str = "usage/class-unpopulated/site";
/// A class file as a person writes one, with what a rewrite of the whole file would lose.
const CLASS: &str = "class: well\nlabel: Well   # as people say it\ndescription: |\n  A hole.\n\n\
                     # What it touches.\nedges:\n  - relationship: near\n    target: well\n";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `well` declares `near`, and `site` is declared. Neither gap is filled.
fn corpus() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), WELL, CLASS);
    write(dir.path(), SITE, "class: site\n");
    write(dir.path(), ".yidam/corpus/well/one.yml", "class: well\n");
    dir
}

fn author_near(root: &Path) {
    let linked = "class: well\nlinks:\n  - target: one.yml\n    relationship: near\n";
    write(root, ".yidam/corpus/well/two.yml", linked);
}

fn record(check: &str) -> Finding {
    Finding::open(check, &format!("what `{check}` found"), "abc1234")
}

fn holding(text: &str, checks: &[&str]) -> String {
    checks.iter().fold(text.to_string(), |text, check| {
        findings::add(&text, &record(check)).unwrap()
    })
}

/// A run of `lint` that asked `id`, and what it reported.
fn check(id: &'static str, nodes: &[&str]) -> Check {
    let found = nodes
        .iter()
        .map(|n| crate::cmd::lint::model::Violation::new(*n, "found"))
        .collect();
    let mut check = Check::new(&crate::cmd::lint::checks::FINDINGS_MALFORMED, found);
    check.id = id;
    check
}

fn closed(root: &Path, checks: &[Check]) -> (Vec<Proposal>, Vec<Skipped>) {
    let corpus = Corpus::open(root);
    let mut drafts = Drafts::new(root, corpus.decisions());
    closes(&corpus, checks, &mut drafts);
    (drafts.proposals, drafts.skipped)
}

fn content(p: &Proposal) -> &str {
    match &p.changes[..] {
        [Change::Write { content, .. }] => content,
        other => panic!("one file is written: {other:?}"),
    }
}

#[test]
fn a_usage_question_is_closed_once_its_gap_is_filled_and_the_file_is_as_it_was() {
    let dir = corpus();
    let root = dir.path();
    for eol in ["\n", "\r\n"] {
        let bare = CLASS.replace('\n', eol);
        write(root, WELL, &holding(&bare, &[NEAR]));
        write(root, SITE, &holding("class: site\n", &[EMPTY_SITE]));
        let _ = std::fs::remove_file(root.join(".yidam/corpus/well/two.yml"));
        let _ = std::fs::remove_file(root.join(".yidam/corpus/site/a.yml"));
        let (proposals, skipped) = closed(root, &[]);
        assert!(proposals.is_empty() && skipped.is_empty(), "{proposals:?}");

        author_near(root);
        write(root, ".yidam/corpus/site/a.yml", "class: site\n");
        let (proposals, skipped) = closed(root, &[]);
        assert!(skipped.is_empty(), "{skipped:?}");
        let [site, well] = &proposals[..] else {
            panic!("both are closed: {proposals:?}")
        };
        assert_eq!(content(site), "class: site\n");
        assert_eq!(content(well), bare);
        assert_eq!((well.verb, well.node.as_str()), (Verb::Close, WELL));
        let message = well.message("abc1234");
        assert!(
            message.starts_with("close: well — the [usage/"),
            "{message}"
        );
        assert!(message.contains(&format!("Finding: {NEAR} {WELL}")));
        assert!(message.lines().next().unwrap().chars().count() <= 72);
    }
}

/// `reported` at any severity keeps it, and so does a run that never asked the check.
#[test]
fn a_lint_question_is_closed_only_when_lint_was_asked_and_does_not_report_it() {
    let dir = corpus();
    let root = dir.path();
    write(root, WELL, &holding(CLASS, &["class-asserts-purpose"]));
    let id = "class-asserts-purpose";

    assert!(closed(root, &[]).0.is_empty());
    assert!(closed(root, &[check(id, &[WELL])]).0.is_empty());
    let (proposals, _) = closed(root, &[check(id, &[SITE])]);
    assert_eq!(content(&proposals[0]), CLASS);
}

/// Two records on one file close one after the other, each from what the last left.
#[test]
fn one_of_two_is_closed_and_the_other_stays() {
    let dir = corpus();
    let root = dir.path();
    write(root, WELL, &holding(CLASS, &["a-check", NEAR, "b-check"]));
    author_near(root);
    let asked = [check("a-check", &[]), check("b-check", &[WELL])];
    let (proposals, _) = closed(root, &asked);
    assert_eq!(proposals.len(), 2, "{proposals:?}");
    assert_eq!(content(&proposals[1]), holding(CLASS, &["b-check"]));
}

/// Nothing here is a finding of this tool's that has gone, so nothing is said of it either.
#[test]
fn a_record_with_no_finding_behind_it_is_left_alone() {
    let dir = corpus();
    let root = dir.path();
    author_near(root);
    write(root, ".yidam/corpus/site/a.yml", "class: site\n");
    let names = [
        findings::READER_DOUBT,
        "my-own-question",
        "usage/class-undeclared/site",
        "usage/near",
    ];
    write(root, WELL, &holding(CLASS, &names));
    // One a person has already given another standing.
    let settled = holding("class: site\n", &[EMPTY_SITE]).replace("standing: open", "standing: no");
    write(root, SITE, &settled);
    let (proposals, skipped) = closed(root, &[check("another", &[])]);
    assert!(proposals.is_empty(), "{proposals:?}");
    assert!(skipped.is_empty(), "{skipped:?}");
}

/// Each of these is a line a person wrote, and each is reported rather than removed.
#[test]
fn a_record_or_a_block_a_person_wrote_in_is_not_removed() {
    let dir = corpus();
    let root = dir.path();
    author_near(root);
    let ours = holding(CLASS, &[NEAR]);
    let id = record(NEAR).id;
    for (what, text) in [
        ("their own id", ours.replace(&id, "mine")),
        ("their own words", ours.replace("found'", "found, I think'")),
        ("a key", format!("{ours}      note: ask Ana\n")),
        (
            "a comment",
            ours.replace("  findings:", "  # ask Ana\n  findings:"),
        ),
        ("a second key", format!("{ours}  kept: by a person\n")),
    ] {
        assert_ne!(text, ours, "{what}");
        write(root, WELL, &text);
        let (proposals, skipped) = closed(root, &[]);
        assert!(proposals.is_empty(), "{what}: {proposals:?}");
        assert_eq!(skipped.len(), 1, "{what}");
        assert_eq!(skipped[0].node, WELL, "{what}");
        assert!(skipped[0].reason.contains("a person's"), "{what}");
    }
}

#[test]
fn a_declined_question_is_not_closed_either() {
    let dir = corpus();
    let root = dir.path();
    author_near(root);
    write(root, WELL, &holding(CLASS, &[NEAR]));
    let declines = format!("id: near\ndeclines:\n  - node: {WELL}\n    finding: {NEAR}\n");
    write(root, ".yidam/decisions/near.yml", &declines);
    assert!(closed(root, &[]).0.is_empty());
}
