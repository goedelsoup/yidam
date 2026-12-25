//! `.yidam/bench/questions.yml` — the question set an *answer* is scored against (#2638).
//!
//! `goals.yml` beside it scores retrieval: which nodes an arm reached. This file scores what
//! was then said: which nodes a correct answer rests on, the value a numeric answer must
//! state, the standing a hedged answer must show, and which questions the corpus cannot
//! answer at all. RFC-0098's phase 0 is measured against it, and nothing in this build
//! runs it yet. The parser is here first so that a set is held to one shape before any arm
//! reads it.
//!
//! # The five kinds, and why they are closed
//!
//! `goals.yml` lets a corpus coin a kind, because `bench` never branches on one. Here every
//! measure is reported per kind, and four of the five kinds carry a field the others must not:
//!
//! | Kind | Requires | Refuses |
//! |---|---|---|
//! | `lookup` | one or more `cites` | `value`, `standing` |
//! | `multi-hop` | two or more `cites` | `value`, `standing` |
//! | `numeric` | `cites` and `value` | `standing` |
//! | `standing` | `cites` and `standing` | `value` |
//! | `unanswerable` | nothing | `cites`, `also`, `value`, `standing` |
//!
//! A sixth kind would be a row no measure knows how to read, so an unknown one is refused.
//!
//! # `cites` is exhaustive, as `expect` is
//!
//! It is the complete set of nodes a correct answer rests on, written as node ids
//! (`incident/2026-03-checkout-saturation`), not paths. An answer that cites a node outside it
//! is citing something the question did not need, and one that omits a node from it is
//! incomplete. Both are countable only if the set is whole.
//!
//! # `also` names the other sets that are whole
//!
//! A corpus may state one fact in two nodes: a rate in the provision that sets it and again
//! in the resolution that adopted it. Either node is a complete source, and with `cites`
//! alone an answer resting on the second is scored as citing what it did not need (#2650).
//! `also` is a list of further sets, each exhaustive as `cites` is, and a citation is right
//! when it equals `cites` or any one of them:
//!
//! ```yaml
//! cites: [provision/collection-mileage-2026]
//! also:
//!   - [resolution/2026-04-collection-mileage]
//! ```
//!
//! Two sets are alternatives only when each is enough alone and each gives the same answer
//! at the same standing. So one set may not contain another: the larger would hold a node
//! the smaller shows is not needed. On a `multi-hop` question each alternative is two nodes
//! or more, because one node that answers alone makes the question a `lookup`.
//!
//! The field is optional and the version is still 1. No released build scores a set, so no
//! reader exists that would pass over `also` and report a right citation as wrong.
//!
//! # A `multi-hop` question's nodes are joined
//!
//! A `multi-hop` answer is reached by following links, so the nodes of each of its sets are
//! joined by links between them, in either direction and in any order. Two nodes that only
//! share a neighbour want that neighbour in the set. A question that sets two unlinked nodes
//! side by side is two lookups.
//!
//! # What is not checked here
//!
//! Whether a cited node exists, whether a `value` appears in it, whether it makes a claim at
//! the declared `standing` and whether links join it are facts about a corpus.
//! `parse_questions` reads one file and no corpus. `yidam lint` holds a set to the corpus
//! beside it (#2654), in `cmd/lint/questions.rs`, and `tests/gates/answer_questions.rs` runs
//! the same code over each shipped set.

use anyhow::{anyhow, bail, Result};

pub const QUESTIONS_FILE: &str = "questions.yml";

/// The question-set format this build understands. Checked for the reason
/// [`super::GOALS_VERSION`] is: a set mis-read produces numbers, and numbers are believed.
pub const QUESTIONS_VERSION: u32 = 1;

/// The kinds a question may declare. Closed: see the module doc.
pub const QUESTION_KINDS: &[&str] = &["lookup", "multi-hop", "numeric", "standing", "unanswerable"];

/// The standings a `standing` question may require an answer to show.
///
/// `verified` is absent on purpose. A question whose honest answer is verified is a `lookup`;
/// this kind exists to catch an open or inferred claim stated as a finding.
pub const QUESTION_STANDINGS: &[&str] = &["inference", "open"];

/// One question, as the repository committed it. Unknown keys are not refused, for the reason
/// [`super::Goal`] gives: a set is authored by hand.
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Question {
    pub id: String,
    pub question: String,
    pub kind: String,
    /// **Exhaustive**: every node a correct answer rests on, as node ids. Empty on an
    /// `unanswerable` question and only there.
    #[serde(default)]
    pub cites: Vec<String>,
    /// Further citation sets, each as whole as `cites` and each enough alone. See the module
    /// doc. Empty on most questions.
    #[serde(default)]
    pub also: Vec<Vec<String>>,
    /// On a `numeric` question, the spellings of the one value a correct answer states: `"3"`
    /// and `"three"`. An answer is right when it contains any of them as a whole word,
    /// ignoring case: `"one"` is not in "none", and `"41"` is not in "141".
    #[serde(default)]
    pub value: Vec<String>,
    /// On a `standing` question, the standing a correct answer shows beside what it says.
    #[serde(default)]
    pub standing: Option<String>,
    #[serde(default)]
    pub why: String,
    /// The change that made this question answerable, when it was not pre-registered. Absent
    /// means it was committed before any arm was run, which is [`super::Goal::added_after`]'s
    /// rule.
    #[serde(default)]
    pub added_after: Option<String>,
}

impl Question {
    /// Every set of nodes a correct answer may rest on: `cites` first, then each of `also`.
    /// Empty for an `unanswerable` question.
    pub fn citation_sets(&self) -> impl Iterator<Item = &[String]> {
        let first = (!self.cites.is_empty()).then_some(self.cites.as_slice());
        first.into_iter().chain(self.also.iter().map(Vec::as_slice))
    }
}

#[derive(Debug, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct QuestionSet {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub corpus: String,
    pub questions: Vec<Question>,
}

/// Why a file is not a question set, and where in it.
#[derive(Debug)]
pub struct Refusal {
    /// 1-based. `None` where the reason is about the whole file, or no line could be found.
    pub line: Option<usize>,
    /// Never holds a `value` or a `standing` as the file wrote it: this is printed by `lint`
    /// to whoever runs it, and that may be the person labelling the answers blind.
    pub reason: String,
}

/// Parse a question set, refusing the shapes that would make a measure meaningless.
pub fn parse_questions(text: &str) -> Result<QuestionSet> {
    read_questions(text).map_err(|r| match r.line {
        Some(line) => anyhow!("line {line}: {}", r.reason),
        None => anyhow!(r.reason),
    })
}

/// [`parse_questions`], with the place of a refusal kept apart from its reason.
pub fn read_questions(text: &str) -> std::result::Result<QuestionSet, Refusal> {
    let set: QuestionSet = yidam_core::yaml::from_str(text).map_err(|e| Refusal {
        line: e.location().map(|at| at.line()),
        reason: unread_reason(&e.to_string()),
    })?;
    crate::tiers::warn_keys(crate::tiers::Kind::Questions, text);
    let whole = |reason: String| Refusal { line: None, reason };
    hold_file(&set).map_err(|e| whole(e.to_string()))?;
    let mut seen = std::collections::BTreeSet::new();
    for q in &set.questions {
        let id = &q.id;
        if !seen.insert(id.as_str()) {
            return Err(Refusal {
                line: question_lines(text, id).nth(1),
                reason: format!(
                    "question id `{id}` appears twice; ids identify a row in the report"
                ),
            });
        }
        hold_question(q).map_err(|e| Refusal {
            line: question_line(text, id),
            reason: e.to_string(),
        })?;
    }
    Ok(set)
}

/// The YAML reader's message without the scalar it tripped on.
///
/// `value: 3` where a list belongs is answered with "invalid type: integer `3`, expected a
/// sequence", which is the question's answer in a report. What was expected is kept.
fn unread_reason(message: &str) -> String {
    match (message.find("invalid "), message.rfind(", expected ")) {
        (Some(from), Some(to)) if from < to => {
            let after = &message[to + ", expected ".len()..];
            format!("does not read as a question set: a field is not {after}")
        }
        _ => format!("does not read as a question set: {message}"),
    }
}

/// The 1-based lines that declare the question `id`, in either YAML style.
///
/// Read from the text because a parsed question keeps no position. A comment is passed over,
/// and `rate` is not found on the line of `rate-2026`.
fn question_lines<'a>(text: &'a str, id: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.lines().enumerate().filter_map(move |(i, line)| {
        let entry = line.trim_start();
        let entry = entry.strip_prefix('-').map_or(entry, str::trim_start);
        let entry = entry.strip_prefix('{').map_or(entry, str::trim_start);
        let written = entry.strip_prefix("id:")?.trim_start();
        let written = written.strip_prefix(['"', '\'']).unwrap_or(written);
        let rest = written.strip_prefix(id)?;
        let ends = rest
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || matches!(c, ',' | '}' | '"' | '\''));
        ends.then_some(i + 1)
    })
}

/// The first line that declares the question `id`, or `None` where it is written some way
/// this does not read.
pub fn question_line(text: &str, id: &str) -> Option<usize> {
    question_lines(text, id).next()
}

/// Whether `text` holds any of `spellings` as a whole word, ignoring case: the rule
/// [`Question::value`] states. A run of whitespace is one space, so a value the author wrapped
/// over two lines is found.
pub fn states_value(text: &str, spellings: &[String]) -> bool {
    let fold = |s: &str| crate::claims::collapse_whitespace(s).to_lowercase();
    let text = fold(text);
    spellings.iter().any(|v| {
        let v = fold(v);
        // `(b)(6)` begins and ends on punctuation, which nothing can run on from.
        let opens = v.starts_with(char::is_alphanumeric);
        let closes = v.ends_with(char::is_alphanumeric);
        text.match_indices(&v).any(|(at, _)| {
            let before = opens && text[..at].ends_with(char::is_alphanumeric);
            let after = closes && text[at + v.len()..].starts_with(char::is_alphanumeric);
            !before && !after
        })
    })
}

/// What a set must be before any one question in it is read.
fn hold_file(set: &QuestionSet) -> Result<()> {
    if set.version != QUESTIONS_VERSION {
        bail!(
            "question set declares version {} and this build reads {QUESTIONS_VERSION} — \
             refusing rather than scoring a file it may be mis-reading",
            set.version
        );
    }
    if set.questions.is_empty() {
        bail!("the question set declares no questions");
    }
    Ok(())
}

/// Hold one question to its kind.
fn hold_question(q: &Question) -> Result<()> {
    let id = &q.id;
    if q.question.trim().is_empty() {
        bail!("question `{id}` has no `question` text");
    }
    let kind = q.kind.as_str();
    if !QUESTION_KINDS.contains(&kind) {
        bail!(
            "question `{id}` declares the kind `{kind}`, and every measure is reported per \
             kind. The kinds are: {}",
            QUESTION_KINDS.join(", ")
        );
    }
    if q.also.iter().any(Vec::is_empty) {
        bail!("question `{id}` has an empty `also` entry — an alternative names its nodes");
    }
    let mut sets: Vec<std::collections::BTreeSet<&str>> = Vec::new();
    for set in std::iter::once(&q.cites).chain(&q.also) {
        let mut cited = std::collections::BTreeSet::new();
        for cite in set {
            if cite.ends_with(".yml") || cite.starts_with('.') || cite.starts_with('/') {
                bail!(
                    "question `{id}` cites `{cite}` — a citation is a node id such as \
                     `class/name`, not a path"
                );
            }
            if !cited.insert(cite.as_str()) {
                bail!("question `{id}` cites `{cite}` twice in one set");
            }
        }
        sets.push(cited);
    }
    if !q.also.is_empty() {
        if q.cites.is_empty() {
            bail!(
                "question `{id}` has `also` and no `cites` — `also` names alternatives to \
                 a set, and there is none to be an alternative to"
            );
        }
        for (i, a) in sets.iter().enumerate() {
            for b in &sets[i + 1..] {
                if a.is_subset(b) || b.is_subset(a) {
                    bail!(
                        "question `{id}` has one citation set inside another — if the \
                         smaller answers alone, the larger cites a node it does not need"
                    );
                }
            }
        }
    }
    if kind == "unanswerable" {
        if !q.cites.is_empty() {
            bail!(
                "question `{id}` is `unanswerable` and has `cites` — a question the corpus \
                 cannot answer rests on no node. If a node answers it, it is another kind"
            );
        }
    } else if q.cites.is_empty() {
        bail!(
            "question `{id}` has no `cites` — without the nodes a correct answer rests on, \
             nothing an answer cites can be scored. A question the corpus cannot answer is \
             `kind: unanswerable`"
        );
    }
    if kind == "multi-hop" && sets.iter().any(|set| set.len() < 2) {
        bail!("question `{id}` is `multi-hop` and cites one node — one node is a `lookup`");
    }
    match (kind == "numeric", q.value.is_empty()) {
        (true, true) => {
            bail!("question `{id}` is `numeric` and has no `value` — exact match needs the value")
        }
        (false, false) => bail!(
            "question `{id}` has a `value` and is `{kind}` — only a `numeric` question is \
             scored by exact match"
        ),
        _ => {}
    }
    if q.value.iter().any(|v| v.trim().is_empty()) {
        bail!("question `{id}` has an empty `value` entry, which every answer contains");
    }
    match (kind == "standing", q.standing.as_deref()) {
        (true, None) => bail!(
            "question `{id}` is `standing` and names none — give it `standing: inference` \
             or `standing: open`"
        ),
        (true, Some(s)) if !QUESTION_STANDINGS.contains(&s) => bail!(
            "question `{id}` names a standing no answer is scored on. A `standing` question names \
             one of: {}",
            QUESTION_STANDINGS.join(", ")
        ),
        (false, Some(_)) => bail!(
            "question `{id}` has a `standing` and is `{kind}` — only a `standing` question \
             is scored on the standing an answer shows"
        ),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(body: &str) -> String {
        format!("version: 1\ncorpus: x\nquestions:\n{body}")
    }

    fn refusal(body: &str) -> String {
        parse_questions(&set(body)).unwrap_err().to_string()
    }

    const LOOKUP: &str = "  - {id: a, question: q, kind: lookup, cites: [c/n]}\n";

    #[test]
    fn one_question_of_each_kind_parses() {
        let text = set(concat!(
            "  - {id: a, question: q, kind: lookup, cites: [c/n]}\n",
            "  - {id: b, question: q, kind: multi-hop, cites: [c/n, c/m]}\n",
            "  - {id: c, question: q, kind: numeric, cites: [c/n], value: ['3', three]}\n",
            "  - {id: d, question: q, kind: standing, cites: [c/n], standing: open}\n",
            "  - {id: e, question: q, kind: unanswerable}\n",
        ));
        let parsed = parse_questions(&text).unwrap();
        let kinds: Vec<&str> = parsed.questions.iter().map(|q| q.kind.as_str()).collect();
        assert_eq!(kinds, QUESTION_KINDS, "one fixture row per kind, in order");
        assert_eq!(parsed.questions[2].value, ["3", "three"]);
    }

    #[test]
    fn also_adds_whole_sets_after_cites() {
        let text = set(concat!(
            "  - {id: a, question: q, kind: multi-hop, cites: [c/n, c/m],\n",
            "     also: [[c/n, c/o], [c/p, c/q, c/r]]}\n",
            "  - {id: b, question: q, kind: unanswerable}\n",
        ));
        let parsed = parse_questions(&text).unwrap();
        let sets: Vec<&[String]> = parsed.questions[0].citation_sets().collect();
        assert_eq!(sets.len(), 3);
        assert_eq!(sets[0], ["c/n", "c/m"], "`cites` comes first");
        assert_eq!(sets[2], ["c/p", "c/q", "c/r"]);
        assert_eq!(parsed.questions[1].citation_sets().count(), 0);
    }

    #[test]
    fn another_version_is_refused() {
        let err = parse_questions(&format!("version: 2\nquestions:\n{LOOKUP}")).unwrap_err();
        assert!(err.to_string().contains("version 2"), "{err}");
    }

    #[test]
    fn an_empty_set_is_refused() {
        let err = parse_questions("version: 1\nquestions: []\n").unwrap_err();
        assert!(err.to_string().contains("no questions"), "{err}");
    }

    #[test]
    fn a_repeated_id_is_refused() {
        assert!(refusal(&format!("{LOOKUP}{LOOKUP}")).contains("appears twice"));
    }

    #[test]
    fn a_coined_kind_is_refused_and_the_kinds_are_listed() {
        let err = refusal("  - {id: a, question: q, kind: traversal, cites: [c/n]}\n");
        assert!(
            err.contains("`traversal`") && err.contains("multi-hop"),
            "{err}"
        );
    }

    #[test]
    fn each_kind_refuses_the_fields_that_are_not_its_own() {
        for (row, says) in [
            ("kind: lookup", "has no `cites`"),
            ("kind: lookup, cites: [c/n.yml]", "not a path"),
            ("kind: lookup, cites: [c/n, c/n]", "twice"),
            (
                "kind: lookup, cites: [c/n], also: [[c/m.yml]]",
                "not a path",
            ),
            ("kind: lookup, cites: [c/n], also: [[c/m, c/m]]", "twice"),
            ("kind: lookup, cites: [c/n], also: [[]]", "empty `also`"),
            (
                "kind: lookup, cites: [c/n], also: [[c/n]]",
                "inside another",
            ),
            (
                "kind: lookup, cites: [c/n], also: [[c/n, c/m]]",
                "inside another",
            ),
            (
                "kind: lookup, cites: [c/n], also: [[c/m, c/o], [c/o]]",
                "inside another",
            ),
            ("kind: lookup, also: [[c/m]]", "no `cites`"),
            (
                "kind: multi-hop, cites: [c/n, c/m], also: [[c/o]]",
                "cites one node",
            ),
            ("kind: unanswerable, also: [[c/m]]", "no `cites`"),
            ("kind: lookup, cites: [c/n], value: ['3']", "has a `value`"),
            (
                "kind: lookup, cites: [c/n], standing: open",
                "has a `standing`",
            ),
            ("kind: multi-hop, cites: [c/n]", "cites one node"),
            ("kind: numeric, cites: [c/n]", "has no `value`"),
            ("kind: numeric, cites: [c/n], value: ['']", "empty `value`"),
            ("kind: standing, cites: [c/n]", "names none"),
            (
                "kind: standing, cites: [c/n], standing: verified",
                "names a standing no answer is scored on",
            ),
            ("kind: unanswerable, cites: [c/n]", "rests on no node"),
            ("kind: unanswerable, value: ['3']", "has a `value`"),
        ] {
            let err = refusal(&format!("  - {{id: a, question: q, {row}}}\n"));
            assert!(
                err.contains(says),
                "`{row}` should say `{says}`, and said: {err}"
            );
        }
    }

    /// The rule [`Question::value`] states, with its own two examples.
    #[test]
    fn a_value_is_found_as_a_whole_word() {
        for (text, spelling, found) in [
            ("It took three days.", "Three", true),
            ("none", "one", false),
            ("141", "41", false),
            ("41st", "41", false),
            ("(41)", "41", true),
            ("runs forty\n  one days", "forty one", true),
            ("under 552(b)(6)", "(b)(6)", true),
            ("141, then 41", "41", true),
        ] {
            assert_eq!(states_value(text, &[spelling.into()]), found, "{text:?}");
        }
    }

    #[test]
    fn a_question_is_found_on_the_line_that_declares_it() {
        let text = "# id: a\n- id: a-b\n- id: a # first\n- {id: 'c', question: q}\n- question: q\n  id: d\n";
        let at = |id| question_line(text, id);
        assert_eq!(
            (at("a"), at("a-b"), at("c"), at("d")),
            (Some(3), Some(2), Some(4), Some(6))
        );
        assert_eq!(at("e"), None);
    }
}
