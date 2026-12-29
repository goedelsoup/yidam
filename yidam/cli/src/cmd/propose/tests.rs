//! The planner against a real corpus on disk, and the constitutional rule as an assertion.
//!
//! [`super::draft`]'s own tests hold the pure functions. What is left for here is the part
//! that needs a repository: which findings turn into which proposals, that a re-run does not
//! ask the same question twice, and that a question is retired when its finding goes.

use std::path::Path;

use super::draft::Verb;
use super::*;

/// A corpus shaped like the worked example: one class points at another.
///
/// `gage` declares `sources-from -> concept, direction: out`, and that is what makes
/// `concept` a class something is meant to point at — so an uncited `concept` is a finding,
/// while a `gage` is exempt because nothing is declared to point at gages.
///
/// Self-edges do not count. `concept.refines -> concept` says concepts relate to each other,
/// not that every concept is cited: any acyclic self-relation has an endpoint that is not.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let corpus = root.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join("concept")).unwrap();
    std::fs::create_dir_all(corpus.join("gage")).unwrap();
    std::fs::create_dir_all(root.join(".yidam/catalog")).unwrap();

    std::fs::write(
        corpus.join("concept.ont.yml"),
        "class: concept\nlabel: Concept\ndescription: |\n  A notion used to describe flow.\n\
         properties:\n  - name: claim_tag\n    type: claim\n    description: The standing.\n\
         edges:\n  - relationship: refines\n    target: concept\n    direction: out\n    \
         description: A concept this one narrows.\n",
    )
    .unwrap();
    std::fs::write(
        corpus.join("gage.ont.yml"),
        "class: gage\nlabel: Gage\ndescription: |\n  A station on a channel.\n\
         properties:\n  - name: claim_tag\n    type: claim\n    description: The standing.\n\
         edges:\n  - relationship: sources-from\n    target: concept\n    direction: out\n    \
         description: A concept this record computes.\n",
    )
    .unwrap();
    node(
        root,
        "concept",
        "cited",
        "  A gage points at this one. [verified]",
        &[],
    );
    node(
        root,
        "concept",
        "lonely",
        "  Nothing points at this one. [verified]",
        &[],
    );
    node(
        root,
        "gage",
        "probe",
        "  It sources from a concept. [verified]",
        &["../concept/cited.yml"],
    );

    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "t@t"]);
    git(root, &["config", "user.name", "Tester"]);
    commit(root, "genesis: corpus");
    dir
}

/// Write an instance whose description is a block scalar, pointing at `links`.
fn node(root: &Path, class: &str, name: &str, prose: &str, links: &[&str]) {
    let edges: String = links
        .iter()
        .map(|t| format!("  - target: {t}\n    relationship: sources-from\n"))
        .collect();
    std::fs::write(
        root.join(format!(".yidam/corpus/{class}/{name}.yml")),
        format!(
            "class: {class}\nlabel: {name}\ndescription: |\n{prose}\nproperties:\n  \
             claim_tag: verified\nlinks:\n  - target: ../{class}.ont.yml\n    \
             relationship: instance-of\n{edges}"
        ),
    )
    .unwrap();
}

use crate::git::fixture::{commit, git_out as git};

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_default()
}

/// Point `cited` at `lonely`, which is what resolves the orphan finding.
fn link_lonely(root: &Path) {
    let p = ".yidam/corpus/concept/cited.yml";
    let text = read(root, p).replace(
        "    relationship: instance-of\n",
        "    relationship: instance-of\n  - target: ./lonely.yml\n    relationship: refines\n",
    );
    std::fs::write(root.join(p), text).unwrap();
}

fn checks_at(root: &Path) -> Vec<lint::model::Check> {
    lint::run_checks(
        root,
        &lint::Options {
            warn_only: true,
            explain: false,
            commits: false,
            range: None,
            bless: false,
            init_baseline: false,
            fix: false,
            dry_run: false,
            resolve: false,
            format: crate::annotate::GateFormat::Text,
            history: Default::default(),
        },
    )
}

/// The planner, with `orphan-in` escalated so its findings gate.
fn plan_at(root: &Path, threshold: Option<usize>) -> (Vec<Proposal>, Vec<Skipped>) {
    let mut checks = checks_at(root);
    for c in &mut checks {
        if c.id == "orphan-in" {
            *c = c.clone().escalating_after(Some(1));
        }
    }
    let head = write::head(root).unwrap().1;
    let corpus = Corpus::open(root);
    let found = Found::read(root, checks).unwrap();
    let drafts = plan(root, &found, threshold, &head, corpus.decisions());
    (drafts.proposals, drafts.skipped)
}

#[test]
fn an_escalated_orphan_becomes_one_open_proposal_against_the_node_itself() {
    let dir = repo();
    let root = dir.path();
    let (proposals, skipped) = plan_at(root, None);

    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(proposals.len(), 1, "{:?}", subjects(&proposals));
    let p = &proposals[0];
    assert_eq!(p.verb, Verb::Open);
    assert_eq!(p.node, ".yidam/corpus/concept/lonely.yml");
    assert_eq!(
        p.changes.len(),
        1,
        "one file, and it is the node the finding is about"
    );
    assert_eq!(p.changes[0].path(), ".yidam/corpus/concept/lonely.yml");
}

/// The constitutional rule, as an assertion. A proposal that paraphrased its finding would
/// be composing, and RFC-0020's whole design rests on it not doing that.
#[test]
fn every_proposal_carries_its_finding_verbatim() {
    let dir = repo();
    let root = dir.path();
    let (proposals, _) = plan_at(root, Some(1));
    assert!(!proposals.is_empty());
    for p in &proposals {
        assert!(
            p.carries(),
            "{} does not quote its finding:\n{}",
            p.subject,
            p.body
        );
    }
}

/// Every proposal's verb is one `lint --commits` recognizes, which is what keeps a branch of
/// generated commits from failing the check that makes the log legible.
#[test]
fn every_subject_is_in_the_closed_vocabulary() {
    let dir = repo();
    let root = dir.path();
    let (proposals, _) = plan_at(root, Some(1));
    assert!(!proposals.is_empty());
    for p in &proposals {
        assert!(
            yidam_core::git::is_recognized_verb(p.verb.as_str()),
            "`{}` is not in GRAPH.md's vocabulary",
            p.verb.as_str()
        );
        let subject = p.message("abc1234").lines().next().unwrap().to_string();
        assert!(
            subject.starts_with(&format!("{}: ", p.verb.as_str())),
            "{subject}"
        );
    }
}

/// A second run must not ask the same question again. Without this the branch grows one copy
/// of every outstanding finding per HEAD, which is a report that writes itself repeatedly —
/// the failure this command exists to fix, wearing a different hat.
#[test]
fn a_question_already_asked_is_not_asked_twice() {
    let dir = repo();
    let root = dir.path();
    let (first, _) = plan_at(root, None);
    assert_eq!(first.len(), 1);

    // Apply it, as a merge would.
    let Change::Write { path, content } = &first[0].changes[0] else {
        panic!("an open proposal writes")
    };
    std::fs::write(root.join(path), content).unwrap();
    commit(root, "open: lonely — nothing links to this node");

    let (second, _) = plan_at(root, None);
    assert!(
        second.iter().all(|p| p.verb != Verb::Open),
        "asked again: {:?}",
        subjects(&second)
    );
}

/// The closing half. The finding goes away, so the question this command opened is retired —
/// and the node comes back to exactly what it was.
#[test]
fn a_question_is_closed_when_its_finding_is_gone_and_the_node_is_restored() {
    let dir = repo();
    let root = dir.path();
    let before = read(root, ".yidam/corpus/concept/lonely.yml");

    let (first, _) = plan_at(root, None);
    let Change::Write { path, content } = &first[0].changes[0] else {
        panic!("an open proposal writes")
    };
    std::fs::write(root.join(path), content).unwrap();
    commit(root, "open: lonely — nothing links to this node");
    assert_ne!(read(root, ".yidam/corpus/concept/lonely.yml"), before);

    // Somebody answers it: the node gets cited.
    link_lonely(root);
    commit(root, "establish: cited refines lonely");

    let (second, _) = plan_at(root, None);
    let closes: Vec<&Proposal> = second.iter().filter(|p| p.verb == Verb::Close).collect();
    assert_eq!(closes.len(), 1, "{:?}", subjects(&second));
    let Change::Write { content, .. } = &closes[0].changes[0] else {
        panic!("a close proposal writes")
    };
    assert_eq!(
        *content, before,
        "the node is exactly what it was before the question"
    );
}

/// Two on one node, recorded in the reverse of their checks' order. Each commit holds the
/// whole file, so taking them out of drafting order would put the first one back.
#[test]
fn two_questions_on_one_node_close_in_an_order_that_removes_both() {
    let dir = repo();
    let root = dir.path();
    link_lonely(root);
    let p = ".yidam/corpus/concept/lonely.yml";
    let before = read(root, p);
    let mut text = before.clone();
    for check in ["orphan-out", "dangling-edge"] {
        let f = crate::findings::Finding::open(check, "It was so.", "abc1234");
        text = crate::findings::add(&text, &f).unwrap();
    }
    std::fs::write(root.join(p), &text).unwrap();

    let (proposals, _) = plan_at(root, None);
    let closed: Vec<&Proposal> = proposals.iter().filter(|q| q.node == p).collect();
    assert_eq!(closed.len(), 2, "{:?}", subjects(&proposals));
    let mut left = 2;
    for q in closed {
        let Change::Write { content, .. } = &q.changes[0] else {
            panic!("a close writes its file");
        };
        left -= 1;
        assert_eq!(crate::findings::parse(content).len(), left, "{content}");
        text = content.clone();
    }
    assert_eq!(text, before);
}

/// Prose a person wrote is never this command's to retire, however much it looks like one of
/// its own questions.
/// The writer renders the block whole, so a draft here would delete the record that is in it.
#[test]
fn a_file_whose_block_does_not_read_is_asked_nothing() {
    let dir = repo();
    let root = dir.path();
    let broken = "yidam:\n  findings:\n    - id: abc\n";
    let files = [
        ".yidam/corpus/concept.ont.yml",
        ".yidam/corpus/concept/cited.yml",
    ];
    for rel in files {
        std::fs::write(root.join(rel), read(root, rel) + broken).unwrap();
    }
    commit(root, "revise: break two blocks");

    let (proposals, skipped) = plan_at(root, None);
    assert!(proposals.iter().all(|p| !files.contains(&p.node.as_str())));
    let said: Vec<&str> = skipped
        .iter()
        .filter(|s| s.check == "findings-malformed" && s.reason.contains("Repair the block"))
        .map(|s| s.node.as_str())
        .collect();
    assert_eq!(said, files);
}

/// `lint` names most findings on a decision record by a line. One that names the file alone is
/// asked about and retired the same way, and by its own words (#2963).
#[test]
fn a_finding_on_a_decision_record_that_names_no_line_is_asked_about_and_closed() {
    let dir = repo();
    let root = dir.path();
    let record = ".yidam/decisions/d.yml";
    let bare = "id: d\nsummary: A choice.   # mine\n";
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(root.join(record), bare).unwrap();
    commit(root, "decide: a choice");

    // On the record alone, with one check reporting each of these words there.
    let drafted = |said: &[&str]| {
        let mut checks = checks_at(root);
        for c in &mut checks {
            c.violations.clear();
            if c.id == "broken-prose-link" {
                let found = said.iter();
                c.violations
                    .extend(found.map(|w| lint::model::Violation::new(record, *w)));
            }
        }
        let found = Found::read(root, checks).unwrap();
        let corpus = Corpus::open(root);
        let head = write::head(root).unwrap().1;
        let drafts = plan(root, &found, None, &head, corpus.decisions());
        assert!(drafts.skipped.is_empty(), "{:?}", drafts.skipped);
        drafts.proposals
    };
    let content = |p: &Proposal| match &p.changes[..] {
        [Change::Write { path, content }] if path == record => content.clone(),
        other => panic!("the record alone is written: {other:?}"),
    };
    let opened = drafted(&["one", "two"]);
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(
        (opened[0].verb, opened[0].detail.as_str()),
        (Verb::Open, "one")
    );
    std::fs::write(root.join(record), content(&opened[0])).unwrap();
    commit(root, "open: one");
    assert!(drafted(&["one", "two"]).is_empty());

    // The first is fixed: its question goes, and the other is asked about in its place.
    let swapped = drafted(&["two"]);
    let said: Vec<_> = swapped
        .iter()
        .map(|p| (p.verb, p.detail.as_str()))
        .collect();
    assert_eq!(said, [(Verb::Open, "two"), (Verb::Close, "one")]);

    let closed = drafted(&[]);
    assert_eq!(closed.len(), 1, "{closed:?}");
    assert_eq!(closed[0].verb, Verb::Close);
    assert_eq!(content(&closed[0]), bare);
}

#[test]
fn a_question_a_person_wrote_is_never_closed() {
    let dir = repo();
    let root = dir.path();
    let p = ".yidam/corpus/concept/cited.yml";
    let text = read(root, p).replace(
        "  A gage points at this one. [verified]\n",
        "  A gage points at this one. [verified]\n\n  Whether it should is unresolved. \
         [open]\n",
    );
    std::fs::write(root.join(p), text).unwrap();
    commit(root, "open: cited — whether it should be pointed at");

    let (proposals, _) = plan_at(root, None);
    assert!(
        proposals.iter().all(|x| x.verb != Verb::Close),
        "{:?}",
        subjects(&proposals)
    );
}

/// A reader's doubt (RFC-0088) is a record under the same key as this command's own, and it
/// is not this command's to retire: no lint check reports it, so "the finding is gone" is
/// true of every one of them from the moment it is written.
#[test]
fn a_readers_doubt_is_never_closed_by_propose() {
    let dir = repo();
    let root = dir.path();
    let p = ".yidam/corpus/concept/cited.yml";
    let head = write::head(root).unwrap().1;
    let doubt = draft::doubt_proposal(&head, p, "Which gage points at this?", &read(root, p))
        .expect("the node takes a record");
    let Change::Write { content, .. } = &doubt.changes[0] else {
        panic!("a doubt writes")
    };
    std::fs::write(root.join(p), content).unwrap();
    commit(root, &format!("open: {}", doubt.subject));

    let (proposals, _) = plan_at(root, None);
    assert!(
        proposals.iter().all(|x| x.verb != Verb::Close),
        "{:?}",
        subjects(&proposals)
    );
    assert_eq!(
        crate::findings::parse(&read(root, p)).len(),
        1,
        "and the record is still on the node"
    );
}

/// Absent the declaration, no withdrawal is ever drafted — which is every corpus by default.
#[test]
fn no_declaration_means_no_withdrawal() {
    let dir = repo();
    let root = dir.path();
    let (proposals, _) = plan_at(root, None);
    assert!(proposals.iter().all(|p| p.verb != Verb::Withdraw));
}

/// With it, the same finding is withdrawn instead of asked about — and only once. A node
/// being deleted must not also be handed a question.
#[test]
fn a_declared_threshold_withdraws_and_does_not_also_ask() {
    let dir = repo();
    let root = dir.path();
    let (proposals, _) = plan_at(root, Some(1));

    let by_node: Vec<&Proposal> = proposals
        .iter()
        .filter(|p| p.node == ".yidam/corpus/concept/lonely.yml")
        .collect();
    assert_eq!(by_node.len(), 1, "{:?}", subjects(&proposals));
    assert_eq!(by_node[0].verb, Verb::Withdraw);
    assert!(matches!(by_node[0].changes[0], Change::Remove { .. }));
}

/// A threshold the finding has not reached is not a licence.
#[test]
fn a_threshold_above_the_residence_time_withdraws_nothing() {
    let dir = repo();
    let root = dir.path();
    let (proposals, _) = plan_at(root, Some(10_000));
    assert!(proposals.iter().all(|p| p.verb != Verb::Withdraw));
    assert!(
        proposals.iter().any(|p| p.verb == Verb::Open),
        "the question still stands"
    );
}

/// A withdrawal removes the node and edits no catalog entry, even one still declaring a
/// `used-by:` list that names it (RFC-0053 §2.5). The entry does not store what cites it, so
/// there is nothing to keep in step; the stale list is `catalog-used-by-declared`'s finding.
#[test]
fn a_withdrawal_edits_no_catalog_entry() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/catalog/source.md"),
        "---\nname: source\ndescription: A source.\ntype: api\nobtained: true\nlocation:\n  \
         - kind: url\n    value: https://example.org\nused-by:\n  \
         - ../corpus/concept/lonely.yml\n  - ../corpus/concept/cited.yml\n---\n\n# Source\n\nProse.\n",
    )
    .unwrap();
    commit(root, "catalog: a source");

    let (proposals, _) = plan_at(root, Some(1));
    let w = proposals
        .iter()
        .find(|p| p.verb == Verb::Withdraw)
        .expect("a withdrawal");
    let paths: Vec<&str> = w.changes.iter().map(|c| c.path()).collect();
    assert_eq!(paths, [".yidam/corpus/concept/lonely.yml"]);
}

/// A whole class of refusal that the record removed.
///
/// A node whose `description:` is a plain scalar could not take an appended paragraph
/// without reformatting a line somebody wrote, so the finding about it was reported as
/// skipped and carried nowhere. A record is not prose and does not care how the prose beside
/// it is written, so the question now lands.
#[test]
fn a_node_with_a_plain_scalar_description_can_now_be_asked() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/corpus/concept/lonely.yml"),
        "class: concept\nlabel: lonely\ndescription: One line, not a block.\nproperties:\n  \
         claim_tag: verified\nlinks:\n  - target: ../concept.ont.yml\n    \
         relationship: instance-of\n",
    )
    .unwrap();
    commit(root, "revise: lonely says it on one line");

    let (proposals, skipped) = plan_at(root, None);
    assert!(skipped.is_empty(), "{skipped:?}");
    let p = proposals
        .iter()
        .find(|p| p.node == ".yidam/corpus/concept/lonely.yml")
        .expect("the finding is carried");
    let Some(crate::cmd::propose::Change::Write { content, .. }) = p.changes.first() else {
        panic!("a write")
    };
    assert!(
        content.contains("description: One line, not a block."),
        "the author's line is untouched: {content}"
    );
    assert_eq!(crate::findings::parse(content).len(), 1);
}

/// A finding the baseline forgives is debt the corpus already dispositioned, and re-raising
/// it as a question would be arguing with a decision somebody recorded.
#[test]
fn a_baselined_finding_is_not_proposed_about() {
    let dir = repo();
    let root = dir.path();
    assert_eq!(plan_at(root, None).0.len(), 1);

    let mut checks = checks_at(root);
    for c in &mut checks {
        if c.id == "orphan-in" {
            *c = c.clone().escalating_after(Some(1));
        }
    }
    let head = crate::cmd::lint::history::corpus_commits(root)
        .last()
        .cloned()
        .unwrap_or_default();
    let b = crate::cmd::lint::baseline::Baseline::from_checks(
        &checks,
        &crate::cmd::lint::baseline::Baseline::default(),
        &head,
        &[],
    );
    b.write(root).unwrap();
    commit(root, "fix: bless the orphan");

    assert!(plan_at(root, None).0.is_empty(), "the baseline forgives it");
}

/// The report says what did not happen. A reader who assumes a proposal landed is the failure
/// mode of a command that writes epistemic commits.
#[test]
fn the_report_says_nothing_was_merged() {
    let r = ProposeReport {
        branch: "propose/abc1234".into(),
        head: "abc1234".into(),
        proposals: vec![Drafted {
            verb: "open",
            subject: "lonely — nothing links to this node".into(),
            check: "orphan-in".into(),
            node: ".yidam/corpus/concept/lonely.yml".into(),
            detail: "nothing links to this node".into(),
            paths: vec![".yidam/corpus/concept/lonely.yml".into()],
        }],
        skipped: vec![],
        written: Some(write::Written {
            branch: "propose/abc1234".into(),
            commits: vec!["deadbee".into()],
        }),
        withdraw_uncited_after: None,
        withheld: Vec::new(),
        revise_class_after: None,
        open_gap_after: None,
        failing: false,
    };
    let text = render(&r, false);
    assert!(
        text.contains("nothing was merged, and no claim was re-tagged"),
        "{text}"
    );
    assert!(
        text.contains("git log --reverse"),
        "review is one command away: {text}"
    );
    assert!(
        text.contains("git branch -D"),
        "and so is rejection: {text}"
    );
}

/// A quiet run says the threshold is off rather than printing a bare "nothing", which reads
/// as a clean bill of health on a corpus that simply never licensed the act.
#[test]
fn a_quiet_run_says_the_withdrawal_threshold_is_undeclared() {
    let r = ProposeReport {
        branch: "propose/abc1234".into(),
        head: "abc1234".into(),
        proposals: vec![],
        skipped: vec![],
        written: None,
        withdraw_uncited_after: None,
        withheld: Vec::new(),
        revise_class_after: None,
        open_gap_after: None,
        failing: false,
    };
    let text = render(&r, false);
    assert!(text.contains("withdraw_uncited_after"), "{text}");
    assert!(text.contains("That is the default"), "{text}");
}

/// An expired source record, licensed by a TTL this corpus declared.
fn with_expired_source(root: &Path) {
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[catalog]\nttl_days = 30\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/catalog/source.md"),
        "---\nname: source\ndescription: A source.\ntype: api\nobtained: true\n\
         retrieved: 2000-01-01\nlocation:\n  - kind: url\n    \
         value: https://example.org\n---\n\n# Source\n\nProse about the source.\n",
    )
    .unwrap();
    commit(root, "catalog: a source with a declared ttl");
}

/// The second `open:` target. A source record's expiry is a finding about a file that is not
/// a node, and the question belongs on the source rather than on any one node citing it.
#[test]
fn an_expired_source_is_proposed_as_a_question_on_the_source_itself() {
    let dir = repo();
    let root = dir.path();
    with_expired_source(root);

    let (proposals, skipped) = plan_at(root, None);
    assert!(skipped.is_empty(), "{skipped:?}");
    let p = proposals
        .iter()
        .find(|p| p.check == "catalog-expired")
        .unwrap_or_else(|| panic!("no expiry proposal: {:?}", subjects(&proposals)));
    assert_eq!(p.verb, Verb::Open);
    assert_eq!(p.node, ".yidam/catalog/source.md");
    assert_eq!(p.changes[0].path(), ".yidam/catalog/source.md");
    assert!(p.carries(), "{}", p.body);
}

/// #270's gap, and the reason the carriage rule pays for itself here.
///
/// The question lands on the source, so a reader of a node resting on it would not otherwise
/// learn that its evidence aged. `catalog-expired` names those nodes in its finding, and
/// because a proposal must quote its finding verbatim, the names arrive in the commit body
/// with no code in `propose` that knows anything about citations.
#[test]
fn the_expiry_proposal_names_the_nodes_resting_on_the_source() {
    let dir = repo();
    let root = dir.path();
    with_expired_source(root);
    // A node that draws on it, which is the case the naming exists for.
    let cited = root.join(".yidam/corpus/concept/cited.yml");
    let text = std::fs::read_to_string(&cited).unwrap();
    std::fs::write(
        &cited,
        format!(
            "{text}
  Drawn from [the source](../../catalog/source.md).
"
        ),
    )
    .unwrap();
    commit(root, "revise: the concept draws on the source");

    let (proposals, _) = plan_at(root, None);
    let p = proposals
        .iter()
        .find(|p| p.check == "catalog-expired")
        .expect("an expiry proposal");
    assert!(
        p.detail.contains("concept/cited.yml"),
        "the finding names what rests on it: {}",
        p.detail
    );
    assert!(
        p.body.contains("concept/cited.yml"),
        "and carriage puts it in the message: {}",
        p.body
    );
    assert!(p.carries(), "{}", p.body);
}

/// Severity is not the licence — `catalog-expired` is Warn and never gates. What licenses the
/// proposal is the `ttl_days` this corpus declared, the same shape as
/// `withdraw_uncited_after` licensing a deletion.
#[test]
fn an_expired_source_is_proposed_although_it_never_gates() {
    let dir = repo();
    let root = dir.path();
    with_expired_source(root);

    let checks = checks_at(root);
    let expired = checks.iter().find(|c| c.id == "catalog-expired").unwrap();
    assert_eq!(expired.violations.len(), 1);
    assert!(
        !expired.gates(&expired.violations[0]),
        "the check must not gate; the declaration is what licenses the proposal"
    );
    assert!(plan_at(root, None)
        .0
        .iter()
        .any(|p| p.check == "catalog-expired"));
}

/// Refreshing the source retires the question, and the entry comes back to exactly what it
/// was — the same round trip the node case makes.
#[test]
fn refreshing_a_source_closes_the_question_and_restores_the_entry() {
    let dir = repo();
    let root = dir.path();
    with_expired_source(root);
    let before = read(root, ".yidam/catalog/source.md");

    let (first, _) = plan_at(root, None);
    let p = first.iter().find(|p| p.check == "catalog-expired").unwrap();
    let Change::Write { path, content } = &p.changes[0] else {
        panic!("an open proposal writes")
    };
    std::fs::write(root.join(path), content).unwrap();
    commit(root, "open: source — the record has aged");

    // Somebody re-fetches it. Today rather than a date far in the future: a future
    // `retrieved:` is read as *undatable* and not as fresh — deliberately, since treating it
    // as fresh would silence the entry forever — so it would leave the finding standing.
    let today = crate::cmd::export::unix_to_iso(crate::dates::today_days() as u64 * 86_400)
        .split('T')
        .next()
        .unwrap_or_default()
        .to_string();
    let refreshed = read(root, ".yidam/catalog/source.md").replace("2000-01-01", &today);
    std::fs::write(root.join(".yidam/catalog/source.md"), refreshed).unwrap();
    commit(root, "refresh: source re-fetched");

    let (second, _) = plan_at(root, None);
    let close = second
        .iter()
        .find(|p| p.verb == Verb::Close)
        .unwrap_or_else(|| panic!("no close: {:?}", subjects(&second)));
    let Change::Write { content, .. } = &close.changes[0] else {
        panic!("a close proposal writes")
    };
    assert_eq!(
        *content,
        before.replace("2000-01-01", &today),
        "closing the question did not restore the entry"
    );
}

/// A corpus that declared no TTL is asked nothing about its sources.
#[test]
fn without_a_declared_ttl_no_source_is_proposed_about() {
    let dir = repo();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/catalog/source.md"),
        "---\nname: source\ndescription: A source.\ntype: api\nobtained: true\n\
         retrieved: 2000-01-01\nlocation:\n  - kind: url\n    \
         value: https://example.org\n---\n\n# Source\n\nProse.\n",
    )
    .unwrap();
    commit(root, "catalog: a source with no ttl");
    assert!(plan_at(root, None)
        .0
        .iter()
        .all(|p| p.check != "catalog-expired"));
}

fn subjects(p: &[Proposal]) -> Vec<String> {
    p.iter()
        .map(|x| format!("{}: {}", x.verb.as_str(), x.subject))
        .collect()
}

// ── a file `lint` refuses (#2007) ─────────────────────────────────────────────

/// `run` stops on each file `lint` refuses, naming it, before it drafts from what the checks
/// read without that file. The control is the same repository before the file is written.
#[test]
fn a_file_lint_refuses_stops_the_run_before_anything_is_drafted() {
    let opts = Options {
        dry_run: true,
        force: false,
        format: crate::report::Format::Text,
    };
    for (rel, broken) in [
        (".yidam/tonpa.toml", "[broken\n"),
        (".yidam/tonpa/tonpa.lock", "[[package]\nname = \n"),
        (crate::authorship::MANIFEST, "generated: [\n"),
    ] {
        let dir = repo();
        let root = dir.path();
        run(root, &opts).unwrap_or_else(|e| panic!("control, {rel}: {e:#}"));

        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, broken).unwrap();
        commit(root, "a file that does not load");
        let said = match run(root, &opts) {
            Ok(r) => panic!("{rel}: drafted {} proposal(s)", r.proposals.len()),
            Err(e) => format!("{e:#}"),
        };
        let name = rel.rsplit('/').next().unwrap();
        assert!(
            said.contains("parsing") && said.contains(name),
            "{rel}: {said}"
        );
    }
}

/// `serve --root` drafts over a corpus below the top of its repository, where git names most
/// paths from the top. A finding's file is found there, and `accept` follows its line.
#[test]
fn a_corpus_below_the_top_of_its_repository_resolves_its_findings() {
    let made = repo();
    let top = tempfile::tempdir().unwrap();
    let root = &top.path().join("sub");
    std::fs::create_dir(root).unwrap();
    std::fs::rename(made.path().join(".yidam"), root.join(".yidam")).unwrap();
    git(top.path(), &["init", "-q", "-b", "main"]);
    git(top.path(), &["config", "user.email", "t@t"]);
    git(top.path(), &["config", "user.name", "Tester"]);
    let entry = ".yidam/catalog/d.md";
    let source = |above: &str, link: &str| {
        let text = format!("---\nname: d\nsummary: A source.\n---\n\n{above}[it](./{link})\n");
        std::fs::write(root.join(entry), text).unwrap();
    };
    source("", "gone-a.md");
    commit(root, "genesis: corpus");

    let report = planned(root).unwrap().report;
    let asked = report.proposals.iter().map(|p| p.node.as_str());
    assert_eq!(asked.collect::<Vec<_>>(), [entry], "{report:?}");
    assert_eq!(report.skipped, [], "{report:?}");

    let draft = |name: &str, above: &str, link: &str| {
        git(root, &["switch", "-q", "-c", &format!("propose/{name}")]);
        source(above, link);
        commit(root, "revise: by hand");
        git(root, &["switch", "-q", "main"]);
        let tip = format!("propose/{name}");
        write::git(root, None, &["rev-parse", &tip], None).unwrap()
    };
    let swap = draft("swap", "\n\n", "gone-b.md");
    let refused = accept::accept(root, &[swap]).unwrap_err().to_string();
    assert!(refused.contains("d.md:8"), "{refused}");
    let moved = draft("moved", "\n", "gone-a.md");
    let said = accept::render(&accept::accept(root, &[moved]).unwrap());
    assert!(
        said.contains("d.md:7 (was .yidam/catalog/d.md:6)"),
        "{said}"
    );
}

/// A draft is written, and a file removed, where the corpus is. The repository holds another
/// corpus at its top, with files of the same names (#2951).
#[test]
fn a_draft_changes_the_corpus_it_was_made_for() {
    use crate::git::fixture;
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    fixture::init(top);
    let (kept, gone) = (".yidam/corpus/c/kept.yml", ".yidam/corpus/c/gone.yml");
    for at in ["", "sub/"] {
        fixture::write(top, &format!("{at}{kept}"), "label: Before\n");
        fixture::write(top, &format!("{at}{gone}"), "label: Gone\n");
    }
    fixture::commit(top, "genesis: two corpora");

    let proposal = Proposal {
        verb: Verb::Open,
        subject: "kept — a question".into(),
        body: String::new(),
        check: "orphan-node".into(),
        node: kept.into(),
        detail: "a question".into(),
        changes: vec![
            Change::Write {
                path: kept.into(),
                content: "label: After\n".into(),
            },
            Change::Remove { path: gone.into() },
        ],
    };
    let written = write::write(&top.join("sub"), &[proposal], false).unwrap();
    assert_eq!(
        fixture::git_out(top, &["diff", "--name-status", "main", &written.branch]),
        format!("D\tsub/{gone}\nM\tsub/{kept}")
    );
}
