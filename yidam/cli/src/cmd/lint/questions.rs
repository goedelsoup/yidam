//! `.yidam/bench/questions.yml` held to the corpus beside it (#2654).
//!
//! A question set is written once and scored later, and the corpus under it keeps changing. A
//! node that is renamed, corrected or re-tagged can make a question false, and the measure it
//! feeds then reports a wrong number and not an error. These checks say so at the edit. The
//! gate over this repository's own examples calls [`at_root`], so an example and a derived
//! corpus are held to one rule.
//!
//! # What a finding does not say
//!
//! Each check reads the nodes a question cites and asks whether they *could* support the
//! answer. That a cited node makes a claim at the required standing does not make it the claim
//! the question is about, and a value found in a node may be there for another reason. A clean
//! report is not a true set.
//!
//! # What a finding does not print
//!
//! An answer may be labelled by a person who must not see what was expected. So no finding
//! here prints a `value` or a `standing`, and one about support does not name the cited nodes.
//! `question-cite-unresolved` has to name the node it could not find.

use std::collections::BTreeSet;
use std::path::Path;

use super::model::{Check, CheckSpec, FixEdit, Severity, Violation};
use super::moves::{self, Moves, Step, Went};
use crate::claims::{ClaimFields, ClaimScope};
use crate::cmd::bench::questions::{
    question_line, read_questions, states_value, Question, QUESTIONS_FILE,
};
use crate::corpus::id::NodeId;
use crate::corpus::{Corpus, Edges, Node, Overlay};

pub const QUESTION_SET_MALFORMED: CheckSpec = CheckSpec {
    id: "question-set-malformed",
    title: "Question set that cannot be read",
    severity: Severity::Error,
    rationale: "A question set that is not in its own format is scored by nothing, and none of \
         its questions can be held to the corpus. Error, because every other finding about the \
         set is missing until this one is repaired. The first fault is reported, so repair it \
         and run again.",
};

pub const QUESTION_CITE_UNRESOLVED: CheckSpec = CheckSpec {
    id: "question-cite-unresolved",
    title: "Question citing a node that does not exist",
    severity: Severity::Error,
    rationale: "A question's `cites` is every node a correct answer rests on. Where one of them \
         was renamed or removed, no answer can cite the set, so every answer to that question is \
         scored as wrong. Error, because a missing node is a fact and not a judgement, as it is \
         for `dangling-edge`. Correct the id, or retire the question.",
};

pub const QUESTION_UNSUPPORTED: CheckSpec = CheckSpec {
    id: "question-unsupported",
    title: "Question whose cited nodes may no longer support its answer",
    severity: Severity::Warn,
    rationale: "The cited nodes exist and do not show what the question needs: no spelling of \
         its value is in them, nothing in them is tagged at the standing it requires, or no \
         links join the nodes of a multi-hop question. A corrected or re-tagged node does this, \
         and so does one that was only reworded, which is why it warns and does not gate. Read \
         the question again against the nodes. The expected answer is not printed, because a \
         person may be labelling answers blind.",
};

/// The group's checks, one field per spec and named for it (#1630).
pub(crate) struct Checks {
    pub(crate) question_set_malformed: Check,
    pub(crate) question_cite_unresolved: Check,
    pub(crate) question_unsupported: Check,
}

/// What the checks read: the set through `overlay`, and the corpus as every other check has it.
pub(crate) struct Subject<'a> {
    pub(crate) root: &'a Path,
    pub(crate) overlay: &'a Overlay,
    pub(crate) nodes: &'a [Node],
    pub(crate) edges: &'a Edges,
    pub(crate) fields: &'a ClaimFields,
    pub(crate) moves: &'a Moves<'a>,
}

/// The three checks over the repository at `root`, and nothing else `lint` asks.
///
/// For the gate over the shipped sets, which cannot reach the roster.
pub fn at_root(root: &Path) -> Vec<Check> {
    let corpus = Corpus::open(root);
    let overlay = Overlay::default();
    let c = checks(&Subject {
        root,
        overlay: &overlay,
        nodes: corpus.nodes(),
        edges: corpus.edges(),
        fields: &ClaimFields::from_classes(corpus.classes()),
        moves: &Moves::over(corpus.nodes()),
    });
    vec![
        c.question_set_malformed,
        c.question_cite_unresolved,
        c.question_unsupported,
    ]
}

/// The three checks. A repository with no question set has nothing to report.
pub(crate) fn checks(s: &Subject) -> Checks {
    let path = crate::paths::yidam_bench_dir(s.root).join(QUESTIONS_FILE);
    let rel = format!(".yidam/bench/{QUESTIONS_FILE}");
    let mut malformed = Vec::new();
    let mut unresolved = Vec::new();
    let mut unsupported = Vec::new();
    match s.overlay.try_read(&path) {
        None if path.exists() => {
            malformed.push(Violation::new(&rel, "cannot be read as UTF-8 text"));
        }
        None => {}
        Some(text) => match read_questions(&text) {
            Err(why) => malformed.push(Violation::new(place(&rel, why.line), why.reason)),
            Ok(set) => {
                for (nth, q) in set.questions.iter().enumerate() {
                    let line = question_line(&text, &q.id);
                    let at = place(&rel, line);
                    let (gone, weak) = hold(s, q);
                    unresolved.extend(gone.into_iter().map(|(words, cite)| {
                        let went = s.moves.of_id(cite);
                        let set = (rel.as_str(), text.as_str(), line.unwrap_or(1));
                        let fix = went
                            .as_ref()
                            .and_then(|went| respelled(set, (nth, q), went));
                        moves::finding(&at, words, went.as_ref()).fixed_by(fix.unwrap_or_default())
                    }));
                    unsupported.extend(weak.into_iter().map(|d| Violation::new(&at, d)));
                }
            }
        },
    }
    Checks {
        question_set_malformed: Check::new(&QUESTION_SET_MALFORMED, malformed),
        question_cite_unresolved: Check::new(&QUESTION_CITE_UNRESOLVED, unresolved),
        question_unsupported: Check::new(&QUESTION_UNSUPPORTED, unsupported),
    }
}

/// The `path:line` identity the prose checks use, because one file trips a check many times.
fn place(rel: &str, line: Option<usize>) -> String {
    line.map_or_else(|| rel.to_string(), |n| format!("{rel}:{n}"))
}

/// The edits that give a node's present id everywhere the question cites it by its old one, or
/// `None` where one of them cannot be made.
///
/// Together, because each set of a question is whole. `None` too where the set would then cite one
/// node twice, which its own reader refuses: which entry to take out is the author's to say.
fn respelled(
    (rel, text, near): (&str, &str, usize),
    (nth, q): (usize, &Question),
    went: &Went,
) -> Option<Vec<FixEdit>> {
    let question = [Step::Key("questions"), Step::At(nth)];
    let (old, now) = (went.old_id(), went.id());
    let cites = (0..q.cites.len()).map(|i| (&q.cites[i], vec![Step::Key("cites"), Step::At(i)]));
    let also = q.also.iter().enumerate().flat_map(|(n, set)| {
        let at = move |i| vec![Step::Key("also"), Step::At(n), Step::At(i)];
        set.iter().enumerate().map(move |(i, id)| (id, at(i)))
    });
    let edits = cites
        .chain(also)
        .filter(|(id, _)| **id == old)
        .map(|(_, steps)| {
            let place: Vec<Step> = question.iter().copied().chain(steps).collect();
            moves::scalar_edit((rel, text, near), &place, (&old, &now))
        })
        .collect::<Option<Vec<_>>>()?;
    let after = super::fix::made_together(text, edits.clone())?;
    read_questions(&after).is_ok().then_some(edits)
}

/// What is wrong with one question: the nodes it cites that are not there, each in words and by
/// id, then what its citation sets do not show.
///
/// Each set is held to the corpus alone, because `also` says each is enough alone. A set with
/// a node missing is asked nothing more: what the rest of it shows is not what was cited.
fn hold<'q>(s: &Subject, q: &'q Question) -> (BTreeSet<(String, &'q str)>, Vec<String>) {
    let id = &q.id;
    let mut gone = BTreeSet::new();
    let mut weak = Vec::new();
    for (n, set) in q.citation_sets().enumerate() {
        let mut cited = Vec::new();
        let mut whole = true;
        for cite in set {
            match s
                .nodes
                .iter()
                .position(|n| NodeId::of_rel(&n.rel).is_some_and(|i| i.as_str() == cite))
            {
                Some(i) => cited.push(i),
                None => {
                    whole = false;
                    let words = format!(
                        "question `{id}` cites `{cite}`, and the corpus has no node of that id"
                    );
                    gone.insert((words, cite.as_str()));
                }
            }
        }
        if !whole {
            continue;
        }
        let which = match n {
            0 => "`cites`".to_string(),
            n => format!("entry {n} of `also`"),
        };
        if !q.value.is_empty()
            && !cited
                .iter()
                .any(|&i| states_value(s.nodes[i].prose(), &q.value))
        {
            weak.push(format!(
                "question `{id}`: no spelling in its `value` is in a node of {which}"
            ));
        }
        if let Some(standing) = &q.standing {
            let shown: Vec<Standing> = cited.iter().map(|&i| standing_of(s, i, standing)).collect();
            if !shown.contains(&Standing::Shown) {
                let but = if shown.contains(&Standing::OnlyDeclared) {
                    " — a property still declares it, and the tagged sentences disagree"
                } else {
                    ""
                };
                weak.push(format!(
                    "question `{id}`: no sentence or link in the nodes of {which} is tagged at \
                     the `standing` it requires{but}"
                ));
            }
        }
        if q.kind == "multi-hop" && !joined(s.edges, &cited) {
            weak.push(format!(
                "question `{id}`: it is `multi-hop`, and no links between the nodes of {which} \
                 join them all"
            ));
        }
    }
    (gone, weak)
}

/// How a node stands to a required standing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// A sentence or a link is tagged at it, or the node tags no sentence and declares it.
    Shown,
    /// The node declares it, and its own tagged sentences say otherwise.
    OnlyDeclared,
    Absent,
}

/// Whether node `i` makes any claim at `standing`, read by the claim parser: so a declared
/// `type: claim` property is seen, and a link written `[opening hours](…)` is not.
///
/// **A tagged sentence outranks the declared property.** The corpora write one standing twice,
/// `[open]` after the sentence and `claim_tag: open` below it. When the sentence is settled and
/// the property is forgotten, counting the property would hide the edit these checks are for.
/// A link's tag is a claim of its own and always counts.
fn standing_of(s: &Subject, i: usize, standing: &str) -> Standing {
    let node = &s.nodes[i];
    let text = node.prose();
    let fields = s.fields.for_class(&super::checks::class_of(node));
    let (sentences, declared): (Vec<_>, Vec<_>) = crate::claims::claims_in_node(text, fields)
        .into_iter()
        .partition(|c| c.scope == ClaimScope::Statement);
    let links = crate::claims::edge_claims_of(&node.inst);
    if sentences
        .iter()
        .chain(&links)
        .any(|c| c.standing == standing)
    {
        return Standing::Shown;
    }
    let label = node.inst.label.as_deref().unwrap_or_default();
    let declares = declared.iter().any(|c| c.standing == standing)
        || standing == "open" && crate::claims::has_open_claim(label, text, fields);
    match (declares, sentences.is_empty()) {
        (true, true) => Standing::Shown,
        (true, false) => Standing::OnlyDeclared,
        (false, _) => Standing::Absent,
    }
}

/// Whether links between the nodes of `set`, followed either way, reach all of them from one.
fn joined(edges: &Edges, set: &[usize]) -> bool {
    let mut reached: BTreeSet<usize> = set.first().copied().into_iter().collect();
    let mut next: Vec<usize> = reached.iter().copied().collect();
    while let Some(at) = next.pop() {
        for &other in set {
            let linked = edges.instance_links(at).any(|(_, to)| to == other)
                || edges.instance_links(other).any(|(_, to)| to == at);
            if linked && reached.insert(other) {
                next.push(other);
            }
        }
    }
    reached.len() == set.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: &str = ".yidam/bench/questions.yml";

    /// A corpus and a set that is true of it. Each fault below is one edit to this.
    const SOUND: &[(&str, &str)] = &[
        (
            ".yidam/corpus/rule.ont.yml",
            "class: rule\ndescription: A rule.\nproperties:\n  - name: standing\n    type: claim\n",
        ),
        (
            ".yidam/corpus/rule/loan.yml",
            "class: rule\nlabel: Loan\ndescription: >\n  A loan runs for forty\n  one days. [verified]\n\
             links:\n  - target: ../rule/fine.yml\n    relationship: backed-by\n",
        ),
        (
            ".yidam/corpus/rule/fine.yml",
            "class: rule\nlabel: Fine\ndescription: A late loan costs 41 cents.\nproperties:\n  standing: open\n",
        ),
        (
            ".yidam/corpus/rule/motion.yml",
            "class: rule\nlabel: Motion\ndescription: The motion set 41 cents. [inference]\n",
        ),
        (
            SET,
            "version: 1\ncorpus: rules\nquestions:\n\
             \x20 # id: fine-rate is asked first\n\
             \x20 - id: fine-rate\n    question: What does a late loan cost?\n    kind: numeric\n\
             \x20   cites: [rule/fine]\n    also: [[rule/motion]]\n    value: ['41', forty-one]\n\
             \x20 - id: loan-length\n    question: How long is a loan?\n    kind: numeric\n\
             \x20   cites: [rule/loan]\n    value: [Forty one days]\n\
             \x20 - {id: fine, question: Is the fine settled?, kind: standing, cites: [rule/fine], standing: open}\n\
             \x20 - id: fine-behind-the-loan\n    question: What backs a loan?\n    kind: multi-hop\n\
             \x20   cites: [rule/loan, rule/fine]\n\
             \x20 - {id: who-pays, question: Who pays?, kind: unanswerable}\n",
        ),
    ];

    /// [`SOUND`] with each `(file, from, to)` made in it, written out.
    fn repo(edits: &[(&str, &str, &str)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for (rel, text) in SOUND {
            let mut text = text.to_string();
            for (_, from, to) in edits.iter().filter(|(f, ..)| f == rel) {
                assert!(text.contains(from), "{rel} does not hold {from:?}");
                text = text.replace(from, to);
            }
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        tmp
    }

    /// `check at: detail`, every finding of the three.
    fn found(root: &Path) -> Vec<String> {
        at_root(root)
            .iter()
            .flat_map(|c| {
                c.violations
                    .iter()
                    .map(|v| format!("{} {}: {}", c.id, v.node, v.detail))
            })
            .collect()
    }

    #[test]
    fn a_set_true_of_its_corpus_has_no_finding() {
        assert_eq!(found(repo(&[]).path()), Vec::<String>::new());
    }

    #[test]
    fn a_repository_with_no_set_has_no_finding() {
        let tmp = repo(&[]);
        std::fs::remove_file(tmp.path().join(SET)).unwrap();
        assert_eq!(found(tmp.path()), Vec::<String>::new());
        std::fs::remove_dir(tmp.path().join(".yidam/bench")).unwrap();
        assert_eq!(found(tmp.path()), Vec::<String>::new());
    }

    /// One finding for each question that cites the node, and none about what the rest of the
    /// set shows.
    #[test]
    fn a_renamed_node_is_one_finding_per_question_citing_it() {
        let tmp = repo(&[]);
        let node = |n: &str| tmp.path().join(format!(".yidam/corpus/rule/{n}.yml"));
        std::fs::rename(node("loan"), node("lending")).unwrap();
        assert_eq!(
            found(tmp.path()),
            [
                "question-cite-unresolved .yidam/bench/questions.yml:11: question `loan-length` \
                 cites `rule/loan`, and the corpus has no node of that id",
                "question-cite-unresolved .yidam/bench/questions.yml:17: question \
                 `fine-behind-the-loan` cites `rule/loan`, and the corpus has no node of that id",
            ]
        );
    }

    /// `41` corrected to `141`: a search for the characters would still find it.
    #[test]
    fn a_corrected_value_is_a_finding_that_does_not_print_it() {
        let tmp = repo(&[(".yidam/corpus/rule/fine.yml", "41 cents", "141 cents")]);
        assert_eq!(
            found(tmp.path()),
            [
                "question-unsupported .yidam/bench/questions.yml:5: question `fine-rate`: no \
              spelling in its `value` is in a node of `cites`"
            ]
        );
    }

    #[test]
    fn a_changed_tag_is_a_finding_that_does_not_print_the_standing() {
        let tmp = repo(&[(
            ".yidam/corpus/rule/fine.yml",
            "standing: open",
            "standing: verified",
        )]);
        assert_eq!(
            found(tmp.path()),
            [
                "question-unsupported .yidam/bench/questions.yml:16: question `fine`: no \
              sentence or link in the nodes of `cites` is tagged at the `standing` it requires"
            ]
        );
    }

    /// The sentence was settled and the property beside it was not.
    #[test]
    fn a_tagged_sentence_outranks_the_declared_property() {
        let fine = ".yidam/corpus/rule/fine.yml";
        let got = found(repo(&[(fine, "41 cents.", "41 cents. [verified]")]).path());
        assert_eq!(got.len(), 1, "{got:#?}");
        assert!(
            got[0].ends_with("— a property still declares it, and the tagged sentences disagree"),
            "{}",
            got[0]
        );
    }

    /// `cites` still holds, so only the alternative is reported.
    #[test]
    fn a_broken_also_set_is_a_finding_about_that_set() {
        let tmp = repo(&[(".yidam/corpus/rule/motion.yml", "41", "50")]);
        assert_eq!(
            found(tmp.path()),
            [
                "question-unsupported .yidam/bench/questions.yml:5: question `fine-rate`: no \
              spelling in its `value` is in a node of entry 1 of `also`"
            ]
        );
        let tmp = repo(&[(SET, "[[rule/motion]]", "[[rule/vote]]")]);
        assert_eq!(
            found(tmp.path()),
            [
                "question-cite-unresolved .yidam/bench/questions.yml:5: question `fine-rate` cites \
              `rule/vote`, and the corpus has no node of that id"
            ]
        );
    }

    #[test]
    fn a_multi_hop_question_whose_link_was_removed_is_a_finding() {
        let tmp = repo(&[(
            ".yidam/corpus/rule/loan.yml",
            "../rule/fine.yml",
            "../rule/motion.yml",
        )]);
        assert_eq!(
            found(tmp.path()),
            [
                "question-unsupported .yidam/bench/questions.yml:17: question \
              `fine-behind-the-loan`: it is `multi-hop`, and no links between the nodes of `cites` \
              join them all"
            ]
        );
    }

    /// The chain may run through the set in any order, and against a link's direction.
    #[test]
    fn a_multi_hop_question_is_joined_through_any_of_its_nodes() {
        let (motion, body) = (".yidam/corpus/rule/motion.yml", "[inference]\n");
        let linked = "[inference]\nlinks:\n  - target: ../rule/fine.yml\n    relationship: set\n";
        let cites = (
            SET,
            "[rule/loan, rule/fine]",
            "[rule/motion, rule/loan, rule/fine]",
        );
        assert_eq!(
            found(repo(&[cites, (motion, body, linked)]).path()),
            Vec::<String>::new()
        );
        assert_eq!(found(repo(&[cites]).path()).len(), 1);
    }

    /// Every way a claim is written, and a bracket that is not one.
    #[test]
    fn the_standing_is_read_by_the_claim_parser() {
        let fine = ".yidam/corpus/rule/fine.yml";
        let was = "standing: open";
        for (now, findings) in [
            ("note: Who sets it is unsettled. [open]", 0),
            ("note: It holds. [open — for the snapshot]", 0),
            (
                "standing: verified\nlinks:\n  - {target: ../rule/motion.yml, claim_tag: open}",
                0,
            ),
            ("standing: verified\nnote: See [opening hours](x.md).", 1),
        ] {
            let tmp = repo(&[(fine, was, now)]);
            assert_eq!(found(tmp.path()).len(), findings, "{now}");
        }
        let tmp = repo(&[
            (fine, was, "standing: verified"),
            (fine, "label: Fine", "label: '? Fine'"),
        ]);
        assert_eq!(found(tmp.path()), Vec::<String>::new(), "a question node");
    }

    #[test]
    fn an_unreadable_set_is_one_finding_with_its_place() {
        for (from, to, says) in [
            (
                "kind: numeric\n    cites: [rule/loan]",
                "kind: numeric\n    cites: [rule/loan",
                ":15: does not read as a question set: ",
            ),
            (
                "[Forty one days]",
                "Forty one days",
                ":15: does not read as a question set: a field is not a sequence",
            ),
            (
                "id: loan-length",
                "id: fine-rate",
                ":11: question id `fine-rate` appears twice",
            ),
            (
                "standing: open}",
                "standing: opne}",
                ":16: question `fine` names a standing no answer is scored on",
            ),
            (
                "version: 1",
                "version: 2",
                ": question set declares version 2",
            ),
        ] {
            let got = found(repo(&[(SET, from, to)]).path());
            assert_eq!(got.len(), 1, "{got:#?}");
            let head = format!("question-set-malformed {SET}{says}");
            assert!(got[0].starts_with(&head), "{head}\n{}", got[0]);
            for answer in ["Forty", "opne"] {
                assert!(!got[0].contains(answer), "{}", got[0]);
            }
        }
    }

    #[test]
    fn a_set_that_is_empty_or_not_text_is_a_finding() {
        let tmp = repo(&[]);
        std::fs::write(tmp.path().join(SET), "").unwrap();
        assert_eq!(found(tmp.path()).len(), 1);
        std::fs::write(tmp.path().join(SET), [0xff, 0xfe]).unwrap();
        assert_eq!(
            found(tmp.path()),
            ["question-set-malformed .yidam/bench/questions.yml: cannot be read as UTF-8 text"]
        );
    }

    /// Through the roster, and through an editor's unsaved buffers for both the set and a node.
    #[test]
    fn lint_reports_them_and_reads_an_unsaved_buffer() {
        let tmp = repo(&[]);
        let opts = super::super::Options::default();
        let count = |overlay: &Overlay| {
            super::super::run_checks_with(tmp.path(), &opts, overlay)
                .iter()
                .filter(|c| c.id.starts_with("question-"))
                .map(|c| (c.id, c.violations.len()))
                .collect::<Vec<_>>()
        };
        let mut overlay = Overlay::default();
        assert_eq!(
            count(&overlay),
            [
                ("question-set-malformed", 0),
                ("question-cite-unresolved", 0),
                ("question-unsupported", 0)
            ]
        );
        let text = SOUND[4].1.replace("[[rule/motion]]", "[[rule/vote]]");
        overlay.set(tmp.path().join(SET), text);
        assert_eq!(count(&overlay)[1].1, 1, "the set is read from the buffer");
        overlay.set(
            tmp.path().join(".yidam/corpus/rule/fine.yml"),
            "class: rule\nlabel: Fine\n".to_string(),
        );
        assert_eq!(count(&overlay)[2].1, 2, "so is a node");
    }
}
