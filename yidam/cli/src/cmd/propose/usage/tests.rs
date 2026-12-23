//! What is drafted from a tally, over class files on disk. `tests/suite`'s `usage_questions`
//! takes the same path from a served call to a commit.

use super::*;
use crate::cmd::propose::decline::Withheld;
use crate::cmd::propose::Skipped;
use std::path::Path;

const WELL: &str = ".yidam/corpus/well.ont.yml";
const NEAR: &str = "usage/relationship-unauthored/near";
const EMPTY_SITE: &str = "usage/class-unpopulated/site";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `well` declares `near` and has two instances. `site` is declared and has none.
fn corpus() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        WELL,
        "class: well\ndescription: |\n  A hole.\n# What it touches.\nedges:\n  \
         - relationship: near   # by eye\n    target: well\n    direction: out\n",
    );
    write(root, ".yidam/corpus/site.ont.yml", "class: site\n");
    for name in ["one", "two"] {
        write(root, &instance("well", name), "class: well\nlabel: W\n");
    }
    dir
}

fn instance(class: &str, name: &str) -> String {
    format!(".yidam/corpus/{class}/{name}.yml")
}

/// `calls` recorded calls for one reason, no two of them the same question.
fn asked(code: &str, class: Option<&str>, relationship: Option<&str>, calls: usize) -> Tally {
    let lines: Vec<String> = (0..calls)
        .map(|i| {
            serde_json::json!({
                "at": 1_700_000_000 + i, "tool": (["query", "pack"][i % 2]), "outcome": "ok",
                "args_digest": format!("sha256:{i}"), "reason": code, "class": class,
                "relationship": relationship, "words": ["secretword"], "results": 0,
            })
            .to_string()
        })
        .collect();
    Tally::of_text(&lines.join("\n"))
}

fn near(calls: usize) -> Tally {
    asked("relationship-unauthored", Some("well"), Some("near"), calls)
}

fn site(calls: usize) -> Tally {
    asked("class-unpopulated", Some("site"), None, calls)
}

struct Drafted {
    proposals: Vec<Proposal>,
    skipped: Vec<Skipped>,
    withheld: Vec<Withheld>,
}

impl Drafted {
    fn checks(&self) -> Vec<&str> {
        self.proposals.iter().map(|p| p.check.as_str()).collect()
    }

    fn nothing(&self) -> bool {
        self.proposals.is_empty() && self.skipped.is_empty() && self.withheld.is_empty()
    }
}

fn draft(root: &Path, tally: &Tally, after: Option<usize>) -> Drafted {
    let corpus = Corpus::open(root);
    let mut drafts = Drafts::new(root, corpus.decisions());
    questions(&corpus, Some(tally), after, "abc1234", &mut drafts);
    let mut skipped = drafts.skipped;
    skipped.extend(drafts.declines.unmatched(&drafts.withheld));
    Drafted {
        proposals: drafts.proposals,
        skipped,
        withheld: drafts.withheld,
    }
}

fn content(p: &Proposal) -> &str {
    match &p.changes[..] {
        [Change::Write { content, .. }] => content,
        other => panic!("one file is written: {other:?}"),
    }
}

/// Take `p`, as merging its commit would.
fn take(root: &Path, p: &Proposal) {
    write(root, &p.node, content(p));
}

#[test]
fn a_gap_is_drafted_at_the_threshold_and_not_below_it() {
    let dir = corpus();
    for tally in [near, site] {
        assert!(draft(dir.path(), &tally(4), Some(5)).nothing());
        assert_eq!(draft(dir.path(), &tally(5), Some(5)).proposals.len(), 1);
        assert_eq!(draft(dir.path(), &tally(6), Some(5)).proposals.len(), 1);
    }
    // Zero reads as one, as `revise_class_after` does.
    assert_eq!(draft(dir.path(), &near(1), Some(0)).proposals.len(), 1);
}

/// One question asked five times and five asked once are the same five calls.
#[test]
fn calls_are_counted_and_not_questions_over_every_tool_and_class_asked_from() {
    let dir = corpus();
    let mut one = near(1);
    for _ in 0..4 {
        one.merge(&near(1));
    }
    assert_eq!(one.gaps.len(), 1);
    assert_eq!(one.gaps[0].questions.len(), 1);
    assert_eq!(draft(dir.path(), &one, Some(5)).checks(), [NEAR]);

    let mut both = near(3);
    both.merge(&asked(
        "relationship-unauthored",
        Some("site"),
        Some("near"),
        2,
    ));
    let drafted = draft(dir.path(), &both, Some(5));
    assert_eq!(drafted.checks(), [NEAR]);
    assert!(drafted.proposals[0].detail.contains("5 recorded calls"));
}

#[test]
fn without_the_key_nothing_is_drafted_and_nothing_is_said() {
    let dir = corpus();
    assert!(draft(dir.path(), &near(99), None).nothing());
}

#[test]
fn a_licensed_corpus_with_no_committed_fold_is_told_so() {
    let dir = corpus();
    let corpus = Corpus::open(dir.path());
    let mut drafts = Drafts::new(dir.path(), &[]);
    questions(&corpus, None, Some(5), "abc1234", &mut drafts);
    assert!(drafts.proposals.is_empty());
    assert_eq!(drafts.skipped[0].node, COMMITTED);
    assert!(drafts.skipped[0].reason.contains("yidam record --fold"));
}

/// Where it lands, that it says where it came from, and that a person's lines are untouched.
#[test]
fn the_question_lands_in_the_declaring_class_and_says_it_was_raised_from_usage() {
    let dir = corpus();
    let mut tally = near(7);
    tally.merge(&site(6));
    let drafted = draft(dir.path(), &tally, Some(5));
    assert_eq!(drafted.checks(), [EMPTY_SITE, NEAR]);

    let p = &drafted.proposals[1];
    assert_eq!(p.verb, Verb::Open);
    assert_eq!(p.node, WELL);
    assert_eq!(p.subject, "well — raised from usage: no `near` in 7 calls");
    let message = p.message("abc1234");
    for said in [message.as_str(), content(p)] {
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(said.contains("Raised from usage"), "{said}");
        assert!(said.contains("asked by nobody in these words"), "{said}");
        assert!(said.contains("7 recorded calls"), "{said}");
    }
    assert!(message.contains(&format!("Finding: {NEAR} {WELL}")));

    let before = std::fs::read_to_string(dir.path().join(WELL)).unwrap();
    assert!(content(p).starts_with(&before), "{}", content(p));
    let held = findings::parse(content(p));
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].standing, "open");
    assert_eq!(held[0].detail, p.detail);
}

/// A word a line kept, and a question's id, are in the tally's input and in nothing drafted.
#[test]
fn a_draft_repeats_no_word_and_no_question_id() {
    let dir = corpus();
    let drafted = draft(dir.path(), &near(5), Some(5));
    let p = &drafted.proposals[0];
    for said in [p.message("abc1234").as_str(), content(p)] {
        assert!(!said.contains("secretword"), "{said}");
        assert!(!said.contains("sha256"), "{said}");
    }
}

#[test]
fn a_gap_the_corpus_has_filled_since_is_not_drafted() {
    let dir = corpus();
    let root = dir.path();
    write(root, &instance("site", "a"), "class: site\nlabel: A\n");
    assert!(draft(root, &site(9), Some(5)).nothing());
    write(
        root,
        &instance("well", "one"),
        "class: well\nlabel: W\nlinks:\n  - target: two.yml\n    relationship: near\n",
    );
    assert!(draft(root, &near(9), Some(5)).nothing());
}

/// The first two are said of a relationship the corpus authors, so they are about the nodes a
/// question reached. The rest are about how it was asked, or name nothing declared.
#[test]
fn a_reason_that_is_not_a_gap_in_the_corpus_is_not_drafted() {
    let dir = corpus();
    for code in [
        "no-edge-from-here",
        "edge-lands-elsewhere",
        "relationship-unknown",
        "unlicensed-hop",
        "predicate-unsatisfied",
        "class-undeclared",
        "unknown-class",
        "undeclared-property",
        "anchor-empty",
    ] {
        let tally = asked(code, Some("site"), Some("near"), 9);
        assert!(draft(dir.path(), &tally, Some(5)).nothing(), "{code}");
    }
    // A line that kept no name is about no declaration.
    let nameless = asked("class-unpopulated", None, None, 9);
    assert!(draft(dir.path(), &nameless, Some(5)).nothing());
}

#[test]
fn a_relationship_two_classes_or_none_declare_is_skipped_with_the_reason() {
    let dir = corpus();
    let root = dir.path();
    write(
        root,
        ".yidam/corpus/site.ont.yml",
        "class: site\nedges:\n  - relationship: near\n    target: well\n    direction: out\n",
    );
    let drafted = draft(root, &near(5), Some(5));
    assert!(drafted.proposals.is_empty());
    assert_eq!(drafted.skipped.len(), 1);
    assert_eq!(drafted.skipped[0].check, NEAR);
    let reason = &drafted.skipped[0].reason;
    assert!(
        reason.contains("`site`") && reason.contains("`well`"),
        "{reason}"
    );

    for (tally, name) in [
        (
            asked("relationship-unauthored", None, Some("gone"), 5),
            "gone",
        ),
        (asked("class-unpopulated", Some("gone"), None, 5), "gone"),
    ] {
        let drafted = draft(root, &tally, Some(5));
        assert!(drafted.proposals.is_empty());
        let reason = &drafted.skipped[0].reason;
        assert!(
            reason.contains(&format!("declares `{name}` now")),
            "{reason}"
        );
    }
}

/// The identity is the code and the name. The count is in neither, and nor is the class.
#[test]
fn a_declined_question_stays_declined_as_its_count_grows_and_its_declaration_moves() {
    let dir = corpus();
    let root = dir.path();
    let decision = ".yidam/decisions/near.yml";
    write(
        root,
        decision,
        &format!("id: near\ndeclines:\n  - node: {WELL}\n    finding: {NEAR}\n"),
    );
    for calls in [5, 500] {
        let drafted = draft(root, &near(calls), Some(5));
        assert!(drafted.proposals.is_empty(), "{calls}");
        assert!(drafted.skipped.is_empty(), "{:?}", drafted.skipped);
        assert_eq!(drafted.withheld[0].declined, format!("finding: {NEAR}"));
        assert_eq!(drafted.withheld[0].record, decision);
    }
    // It refuses that gap and no other.
    assert_eq!(draft(root, &site(5), Some(5)).checks(), [EMPTY_SITE]);

    // A second class declares it: there is no one file to ask in, and still nothing to ask.
    let well = std::fs::read_to_string(root.join(WELL)).unwrap();
    write(
        root,
        ".yidam/corpus/site.ont.yml",
        &well.replace("class: well", "class: site"),
    );
    let drafted = draft(root, &near(5), Some(5));
    assert_eq!(drafted.withheld.len(), 1);
    assert!(drafted.skipped.is_empty(), "{:?}", drafted.skipped);
    // Then it is `site`'s alone.
    write(root, WELL, "class: well\n");
    let drafted = draft(root, &near(5), Some(5));
    assert!(drafted.proposals.is_empty() && drafted.skipped.is_empty());
    assert_eq!(drafted.withheld.len(), 1);
}

#[test]
fn a_question_that_stands_in_the_class_file_is_not_drafted_again() {
    let dir = corpus();
    let root = dir.path();
    take(root, &draft(root, &near(5), Some(5)).proposals[0]);
    assert!(draft(root, &near(80), Some(5)).nothing());

    // Another gap on the same file is another question, and joins the first.
    let text = std::fs::read_to_string(root.join(WELL)).unwrap();
    let more = "    direction: out\n  - relationship: over\n    target: site\n";
    write(root, WELL, &text.replace("    direction: out\n", more));
    let over = asked("relationship-unauthored", Some("well"), Some("over"), 5);
    let drafted = draft(root, &over, Some(5));
    assert_eq!(drafted.proposals.len(), 1);
    assert_eq!(findings::parse(content(&drafted.proposals[0])).len(), 2);
}

/// Everything under `yidam:` is written whole, so what this cannot read there it would lose.
#[test]
fn a_class_file_the_question_cannot_be_added_to_is_skipped() {
    let dir = corpus();
    let root = dir.path();
    let well = std::fs::read_to_string(root.join(WELL)).unwrap();
    for block in [
        "yidam:\n  findings:\n    - id: abc\n",
        "yidam:\n  kept: by a person\n",
        "yidam: {findings: []}\n",
    ] {
        write(root, WELL, &format!("{well}{block}"));
        let drafted = draft(root, &near(5), Some(5));
        assert!(drafted.proposals.is_empty(), "{block}");
        assert_eq!(drafted.skipped.len(), 1, "{block}");
        assert_eq!(drafted.skipped[0].node, WELL);
    }
}

#[test]
fn a_name_the_trailer_could_not_carry_is_skipped() {
    let dir = corpus();
    let root = dir.path();
    let well = std::fs::read_to_string(root.join(WELL)).unwrap();
    write(root, WELL, &well.replace("near ", "near to "));
    let tally = asked("relationship-unauthored", Some("well"), Some("near to"), 5);
    let drafted = draft(root, &tally, Some(5));
    assert!(drafted.proposals.is_empty());
    assert!(drafted.skipped[0].reason.contains("character"));
}
