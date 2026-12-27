//! Each act, as its drafter writes it, and then with one thing about it changed.
//!
//! The whole path, over commits `yidam propose` made, is `tests/suite`'s `cluster_run::drafts`.

use super::*;
use crate::cmd::propose::draft::{
    close_record_proposal, open_proposal, Change, Closed, Eligible, Proposal,
};
use crate::findings::Finding;

const BASE: &str = "abcdef0123456789abcdef0123456789abcdef01";
const NODE: &str = ".yidam/corpus/concept/low-flow.yml";
const TEXT: &str = "class: concept\nlabel: Low flow\ndescription: |\n  A claim. [verified]\n";
/// Long enough that the message wraps it, which is what [`carries`] has to see through.
const DETAIL: &str = "nothing links to this node, and nothing has linked to it since the commit \
                      that authored it, 41 corpus commits ago";

fn everything() -> ProposeConfig {
    ProposeConfig {
        withdraw_uncited_after: Some(1),
        revise_class_after: Some(1),
        open_gap_after: Some(1),
    }
}

/// A drafted proposal, as the lander would read its commit.
struct Drafted {
    message: String,
    path: String,
    before: String,
    after: Option<String>,
}

impl Drafted {
    fn of(p: &Proposal, before: &str) -> Self {
        let after = match &p.changes[0] {
            Change::Write { content, .. } => Some(content.clone()),
            Change::Remove { .. } => None,
        };
        Self {
            message: p.message(&BASE[..7]),
            path: p.changes[0].path().to_string(),
            before: before.to_string(),
            after,
        }
    }

    fn check(&self) -> Result<(), String> {
        self.check_under(&everything())
    }

    fn check_under(&self, licences: &ProposeConfig) -> Result<(), String> {
        check(
            &Commit {
                message: &self.message,
                base: BASE,
                path: &self.path,
                before: &self.before,
                after: self.after.as_deref(),
            },
            licences,
        )
    }

    fn refused(&self, why: &str) {
        let said = self.check().expect_err(why);
        assert!(said.contains(why), "wanted {why:?}, got: {said}");
    }
}

fn eligible(check: &str) -> Eligible {
    Eligible {
        check: check.into(),
        node: NODE.into(),
        detail: DETAIL.into(),
        age: None,
    }
}

fn open() -> Drafted {
    let p = open_proposal(&BASE[..7], &eligible("orphan-in"), TEXT).unwrap();
    Drafted::of(&p, TEXT)
}

fn close() -> Drafted {
    let held = open().after.unwrap();
    let f = findings::parse(&held).remove(0);
    Drafted::of(
        &close_record_proposal(NODE, &held, &f, Closed::Gone).unwrap(),
        &held,
    )
}

fn withdraw() -> Drafted {
    Drafted {
        message: format!(
            "withdraw: low-flow — uncited\n\n{DETAIL}\n\nFinding: orphan-in {NODE}\n\
             Proposed-from: {}\n",
            &BASE[..7]
        ),
        path: NODE.into(),
        before: TEXT.into(),
        after: None,
    }
}

#[test]
fn what_the_drafters_write_is_taken() {
    for d in [open(), close(), withdraw()] {
        assert_eq!(d.check(), Ok(()), "{}", d.message);
    }
}

#[test]
fn a_verb_propose_does_not_draft_is_refused() {
    // `chore:` is outside the vocabulary, which reads as epistemic; `establish:` is inside it.
    for verb in [
        "chore",
        "establish",
        "resolve",
        "compute",
        "open(x)",
        "opened",
    ] {
        let mut d = open();
        d.message = d.message.replacen("open:", &format!("{verb}:"), 1);
        d.refused("drafts nothing else");
    }
}

#[test]
fn an_open_that_changes_anything_beside_its_record_is_refused() {
    let mut retagged = open();
    retagged.after = retagged.after.map(|a| a.replace("[verified]", "[refuted]"));
    retagged.refused("adds one finding record");

    let mut two = open();
    let other = Finding::open("dangling", DETAIL, &BASE[..7]);
    two.after = findings::add(two.after.as_deref().unwrap(), &other);
    two.refused("adds one finding record");

    let mut none = open();
    none.after = Some(none.before.clone());
    none.refused("adds one finding record");
}

#[test]
fn a_record_that_is_not_what_the_message_says_is_refused() {
    let with = |f: Finding| {
        let mut d = open();
        d.after = findings::add(TEXT, &f);
        d
    };
    let honest = || Finding::open("orphan-in", DETAIL, &BASE[..7]);
    with(honest()).check().unwrap();
    with(Finding::open("dangling", DETAIL, &BASE[..7])).refused("not the finding its message");
    with(Finding::open("orphan-in", DETAIL, "1234567")).refused("not the finding its message");
    with(Finding::open("orphan-in", DETAIL, &BASE[..3])).refused("not the finding its message");
    with(Finding {
        id: "0123456789ab".into(),
        ..honest()
    })
    .refused("not the finding its message");
    with(Finding {
        standing: "answered".into(),
        ..honest()
    })
    .refused("not the finding its message");
    with(Finding::open(
        "orphan-in",
        "words nobody was shown",
        &BASE[..7],
    ))
    .refused("does not quote");
}

#[test]
fn a_readers_doubt_is_neither_opened_nor_closed() {
    let doubt = Finding::open(READER_DOUBT, DETAIL, &BASE[..7]);
    let held = findings::add(TEXT, &doubt).unwrap();
    let said = |verb: &str| {
        format!(
            "{verb}: low-flow\n\n{DETAIL}\n\nFinding: {READER_DOUBT} {NODE}\nProposed-from: {}\n",
            &BASE[..7]
        )
    };
    Drafted {
        message: said("open"),
        path: NODE.into(),
        before: TEXT.into(),
        after: Some(held.clone()),
    }
    .refused("a reader's doubt");
    Drafted {
        message: said("close"),
        path: NODE.into(),
        before: held,
        after: Some(TEXT.into()),
    }
    .refused("only a person closes");
}

#[test]
fn a_close_that_removes_anything_beside_its_question_is_refused() {
    let mut d = close();
    d.after = d.after.map(|a| a.replace("  A claim. [verified]\n", ""));
    d.refused("removes one question");

    // A question that is there, and is not the one the message names.
    let mut other = close();
    other.message = other
        .message
        .replace("Finding: orphan-in", "Finding: dangling");
    other.refused("removes one question");
}

/// A block that does not read is a person's to repair: writing a record there would drop what it
/// holds, so `propose` drafts nothing onto it.
#[test]
fn an_open_onto_a_block_that_does_not_read_is_refused() {
    let before = format!("{TEXT}yidam:\n  findings: words\n");
    let f = Finding::open("orphan-in", DETAIL, &BASE[..7]);
    let mut d = open();
    d.after = findings::add(&before, &f);
    assert!(d.after.is_some());
    d.before = before;
    d.refused("adds one finding record");
}

/// A record in a class file that a person has settled is theirs, though one on a node is not
/// held to that.
#[test]
fn a_class_file_keeps_a_record_a_person_changed() {
    let mut f = Finding::open("orphan-in", DETAIL, &BASE[..7]);
    f.standing = "answered".into();
    let held = findings::add(TEXT, &f).unwrap();
    let mut d = Drafted::of(
        &close_record_proposal(NODE, &held, &f, Closed::Gone).unwrap(),
        &held,
    );
    d.check().unwrap();
    d.message = d.message.replace(NODE, ".yidam/corpus/concept.ont.yml");
    d.path = ".yidam/corpus/concept.ont.yml".into();
    d.refused("removes one question");
}

/// The paragraph an earlier release wrote, which `propose` still closes.
#[test]
fn a_paragraph_from_an_earlier_release_is_closed() {
    let before = format!(
        "class: concept\ndescription: |\n  A claim.\n\n  {}1234567 [orphan-in] — {DETAIL}\n\
         properties: {{}}\n",
        draft::MARKER
    );
    let m = draft::marked(&before).remove(0);
    let mut d = Drafted::of(
        &draft::close_proposal(NODE, &before, &m, Closed::Gone),
        &before,
    );
    d.check().unwrap();
    d.after = d.after.map(|a| a.replace("A claim.", "Another."));
    d.refused("removes one question");
}

#[test]
fn a_withdrawal_deletes_a_node_and_nothing_else() {
    let mut class = withdraw();
    class.path = ".yidam/corpus/concept.ont.yml".into();
    class.message = class.message.replace(NODE, &class.path);
    class.refused("deletes one node");

    let mut emptied = withdraw();
    emptied.after = Some(String::new());
    emptied.refused("deletes one node");

    let mut deleting = open();
    deleting.after = None;
    deleting.refused("only `withdraw:` deletes");
}

#[test]
fn an_act_the_corpus_never_licensed_is_refused() {
    let none = ProposeConfig::default();
    let said = withdraw().check_under(&none).unwrap_err();
    assert!(said.contains("withdraw_uncited_after"), "{said}");
    // A gating finding needs no licence, and a usage gap does.
    open().check_under(&none).unwrap();
    let p = open_proposal(&BASE[..7], &eligible("usage/undeclared/x"), TEXT).unwrap();
    let gap = Drafted::of(&p, TEXT);
    gap.check().unwrap();
    let said = gap.check_under(&none).unwrap_err();
    assert!(said.contains("open_gap_after"), "{said}");
}

#[test]
fn the_trailers_name_the_path_and_the_base() {
    let with = |from: &str, to: &str| {
        let mut d = open();
        assert!(d.message.contains(from), "{}", d.message);
        d.message = d.message.replace(from, to);
        d
    };
    let from = format!("Proposed-from: {}", &BASE[..7]);
    with(&from, "Proposed-from: 1234567").refused("other than its base");
    with(&from, "Proposed-from: a").refused("other than its base");
    with(&from, "").refused("does not end in");
    with(&from, &format!("{from}\nReviewed-by: somebody")).refused("does not end in");
    let finding = format!("Finding: orphan-in {NODE}");
    with(
        &finding,
        "Finding: orphan-in .yidam/corpus/concept/other.yml",
    )
    .refused("a node other");
}

#[test]
fn a_path_that_is_not_the_corpus_is_refused() {
    for path in [
        ".yidam/config.toml",
        ".yidam/decisions/0001-x.md",
        "README.md",
        "elsewhere/x.ont.yml",
        ".github/workflows/ci.yml",
        ".yidam/corpus/concept/notes.txt",
        ".yidam/catalog/x.yml",
    ] {
        let mut d = open();
        d.message = d.message.replace(NODE, path);
        d.path = path.into();
        d.refused("not a node, a class or a catalog entry");
    }
}
