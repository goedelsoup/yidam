//! What was asked for and is not modeled: `yidam fit`'s other direction (#2135, RFC-0095).
//!
//! The rest of the report reads a corpus against its own declarations. This reads it against
//! its use: the consumption record a corpus opts into with `[serve] record` (#719). Four lists,
//! each one a thing asked for more than once and absent when it was asked for:
//!
//! - `words`: what `covers` could not place, kept only under `[serve] record_words`.
//! - `undeclared`: a class or relationship a query named that this corpus does not have.
//!   The same key keeps it, because it is the caller's text too.
//! - `gaps`: the reason an answer held nothing, with the declared class and relationship it
//!   was about.
//! - `empty`: a question that keeps coming back empty for a reason that names no declaration.
//!
//! # A row names its questions and never quotes one
//!
//! A question is its tool and its digest. A fold commits that digest keyed under a secret that
//! stays in the serving working tree (#2552), so a guess at the question cannot be checked
//! against the history. Where the secret is, this machine's own lines are keyed the same way and
//! one question is one row. Before the first fold there is no secret, and a digest is the plain
//! `args_digest` of the ignored record.
//!
//! # Recurrence is more than one call, ranked by how long
//!
//! No threshold is chosen here. A row needs a second call, because a thing asked for once has
//! not recurred. Rows are ordered by the days between the first call and the last, which is a
//! residence time. It ends at the last call and not at today, so a quiet corpus does not age.
//!
//! # A gap that has closed is not listed
//!
//! A record is about the corpus as it was. Where the present corpus can settle a row, it is
//! asked: a word a declaration now holds, a class that now has instances. Those are counted
//! under `modeled_since`. A row it cannot settle stays, with its last date to judge it by.

use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use super::{count, rows};
use crate::cmd::check_diff::near::same_word;
use crate::cmd::record::day;
use crate::cmd::record::fold::{self, Folded};
use crate::cmd::record::key::Key;
use crate::cmd::record::tally::{self, Line, Tally};
use crate::cmd::serve::covers::Names;
use crate::corpus::{fold_label, Corpus};

/// One question, as its tool and digest, and its calls.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Question {
    pub tool: String,
    /// The keyed digest a fold commits, or `args_digest` where this working tree has no secret.
    pub digest: String,
    pub calls: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
}

/// How often a row was asked for, over how long, and by which questions.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Recurrence {
    pub calls: usize,
    /// Days from the first call to the last. Absent where no line carried a time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// Most called first.
    pub questions: Vec<Question>,
}

/// A word `covers` could not place, with the forms of it that were asked.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct WordRow {
    /// The form asked most.
    pub word: String,
    /// Every form, sorted, `word` among them.
    pub forms: Vec<String>,
    #[serde(flatten)]
    pub asked: Recurrence,
}

/// A name a query used and this corpus does not have.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct NameRow {
    /// `class` or `relationship`.
    pub kind: &'static str,
    pub name: String,
    #[serde(flatten)]
    pub asked: Recurrence,
}

/// Why answers held nothing, and the declaration that reason is about.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct GapRow {
    /// The absence or rejection code the answer carried.
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Absent where the code is about a class, and where the relationship asked for is a name
    /// this corpus does not have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relationship: Option<String>,
    #[serde(flatten)]
    pub asked: Recurrence,
}

/// A question that kept coming back empty.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct EmptyRow {
    /// Absent where the answer gave no reason, or an older yidam wrote the line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(flatten)]
    pub asked: Recurrence,
}

/// What a record held, once there is one.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub(crate) struct Read {
    pub calls: usize,
    /// How many of `calls` this machine's own file holds. Words are read from it alone.
    pub calls_here: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    pub words: Vec<WordRow>,
    pub undeclared: Vec<NameRow>,
    pub gaps: Vec<GapRow>,
    pub empty: Vec<EmptyRow>,
    /// Rows of any list asked for by one call, and so not listed.
    pub asked_once: usize,
    /// Rows the present corpus answers, and so not listed.
    pub modeled_since: usize,
    /// Questions refused for how they were written, which no declaration would answer.
    pub refused: usize,
    /// Questions on this machine that reached past the vocabulary with no word kept.
    pub words_not_kept: usize,
    /// Calls an older yidam recorded, which kept no reason. An empty `query` among them
    /// cannot be told from one that answered.
    pub before_reasons: usize,
    /// Empty questions an older yidam folded without their calls, so whether they recurred is
    /// not known.
    pub uncounted: usize,
}

/// What was asked for and is not modeled.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct Asked {
    /// Whether the corpus declares `[serve] record` now.
    pub recording: bool,
    /// Whether it declares `[serve] record_words` now.
    pub recording_words: bool,
    /// Absent where there is no record to read, which is not a corpus nobody asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Read>,
}

/// `(tool, args_digest)` → its calls.
type Questions = BTreeMap<(String, String), tally::Asked>;

/// Codes about what the corpus declares or holds, as against how the call was written or what
/// a filter excluded. `gaps` lists these even where the name they are about was not kept.
const MODEL_CODES: &[&str] = &[
    "class-unpopulated",
    "class-undeclared",
    "relationship-unknown",
    "relationship-unauthored",
    "no-edge-from-here",
    "edge-lands-elsewhere",
    "predicate-unsatisfied",
    "unknown-class",
    "unlicensed-hop",
    "undeclared-property",
];

/// The codes whose subject may be a name this corpus does not have, and what kind of name.
fn names_a(code: &str) -> Option<&'static str> {
    match code {
        "unknown-class" => Some("class"),
        "relationship-unknown" | "unlicensed-hop" => Some("relationship"),
        _ => None,
    }
}

/// Whether the class has an instance here.
pub(crate) fn populated(corpus: &Corpus, class: &str) -> bool {
    corpus.nodes().iter().any(|n| super::class_of(n) == class)
}

/// Whether an instance here authors the relationship.
pub(crate) fn authored(corpus: &Corpus, relationship: &str) -> bool {
    let (nodes, edges) = (corpus.nodes(), corpus.edges());
    nodes.iter().enumerate().any(|(i, n)| {
        edges
            .instance_links(i)
            .any(|(e, _)| e.written_as(n).relationship.as_deref() == Some(relationship))
    })
}

/// The corpus as it is now, asked whether it has since answered a row.
struct Now<'a> {
    read: &'a Corpus,
    names: Names,
}

impl Now<'_> {
    fn has_class(&self, name: &str) -> bool {
        let folded = fold_label(name);
        self.read.classes().iter().any(|c| {
            c.name == name
                || (!folded.is_empty() && c.kept_aliases().iter().any(|a| a.folded == folded))
        })
    }

    fn declares(&self, relationship: &str) -> bool {
        self.read
            .classes()
            .iter()
            .any(|c| c.edges.iter().any(|e| e.relationship == relationship))
    }

    /// Whether the gap this code names has closed. False where the corpus alone cannot say.
    fn closed(&self, code: &str, class: Option<&str>, relationship: Option<&str>) -> bool {
        match (code, class, relationship) {
            ("class-unpopulated", Some(class), _) => populated(self.read, class),
            ("class-undeclared", Some(class), _) => self.has_class(class),
            ("relationship-unauthored", _, Some(r)) => authored(self.read, r),
            ("relationship-unknown", _, Some(r)) => self.declares(r) || authored(self.read, r),
            // `unlicensed-hop` stays open. It is a relationship the class does not declare, or
            // one it declares toward another class, and the record does not hold which.
            _ => false,
        }
    }
}

/// Every call of `questions`, as a row's recurrence.
fn recurrence(questions: &Questions) -> Recurrence {
    let mut whole = tally::Asked::default();
    for asked in questions.values() {
        whole.merge(asked);
    }
    let mut questions: Vec<Question> = questions
        .iter()
        .map(|((tool, digest), a)| Question {
            tool: tool.clone(),
            digest: digest.clone(),
            calls: a.calls,
            first: a.first_at.map(day),
            last: a.last_at.map(day),
        })
        .collect();
    // Stable, so equal counts keep the map's order: by tool, then digest.
    questions.sort_by_key(|q| std::cmp::Reverse(q.calls));
    Recurrence {
        calls: whole.calls,
        days: whole
            .first_at
            .zip(whole.last_at)
            .map(|(first, last)| (last / 86_400).saturating_sub(first / 86_400)),
        first: whole.first_at.map(day),
        last: whole.last_at.map(day),
        questions,
    }
}

/// Longest-standing first, then most questions, then most calls. The sort is stable and every
/// caller builds its rows in name order, so a tie is read alphabetically.
fn longest_first<T>(rows: &mut [T], asked: impl Fn(&T) -> &Recurrence) {
    rows.sort_by_key(|r| {
        let a = asked(r);
        std::cmp::Reverse((a.days.unwrap_or(0), a.questions.len(), a.calls))
    });
}

/// Keep a row asked for by more than one call, and count the rest.
fn recurring(questions: &Questions, once: &mut usize) -> Option<Recurrence> {
    let asked = recurrence(questions);
    if asked.calls < 2 {
        *once += 1;
        return None;
    }
    Some(asked)
}

/// The words, grouped: two forms of one word are one row, by `check-diff`'s own rule.
fn grouped(words: &BTreeSet<String>) -> Vec<BTreeSet<String>> {
    let mut groups: Vec<BTreeSet<String>> = Vec::new();
    for word in words {
        let (joined, mut rest): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|g| g.iter().any(|w| same_word(w, word).is_some()));
        let mut group: BTreeSet<String> = joined.into_iter().flatten().collect();
        group.insert(word.clone());
        rest.push(group);
        groups = rest;
    }
    groups.sort();
    groups
}

/// A line as a question, or `None` for one with no digest to name it by.
fn question(line: &Line) -> Option<(String, String)> {
    Some((line.tool.clone(), line.digest.clone()?))
}

/// The words of this machine's own lines, as rows.
fn word_rows(lines: &[Line], now: &Now, out: &mut Read) {
    // What each `covers` line could not place, less what the corpus now holds.
    let mut asked: Vec<(BTreeSet<&str>, &Line)> = Vec::new();
    let mut open: BTreeSet<String> = BTreeSet::new();
    let mut closed: BTreeSet<&str> = BTreeSet::new();
    for line in lines.iter().filter(|l| l.tool == "covers" && !l.error) {
        let mut here = BTreeSet::new();
        for word in line.words.iter().flatten() {
            if now.names.hold(word) {
                closed.insert(word);
            } else {
                here.insert(word.as_str());
                open.insert(word.clone());
            }
        }
        if !here.is_empty() {
            asked.push((here, line));
        }
    }
    out.modeled_since += closed.len();

    for forms in grouped(&open) {
        let mut questions = Questions::new();
        let mut by_form: BTreeMap<&str, usize> = BTreeMap::new();
        for (words, line) in &asked {
            let used: Vec<&str> = words
                .iter()
                .copied()
                .filter(|w| forms.contains(*w))
                .collect();
            // One line is one call however many forms of the word it holds.
            if let (false, Some(q)) = (used.is_empty(), question(line)) {
                questions
                    .entry(q)
                    .or_default()
                    .merge(&tally::Asked::once(line.at));
            }
            for w in used {
                *by_form.entry(w).or_default() += 1;
            }
        }
        // `max_by_key` keeps the last of equals; reversed, that is the first by name.
        let Some(word) = by_form
            .iter()
            .rev()
            .max_by_key(|(_, n)| **n)
            .map(|(w, _)| w.to_string())
        else {
            continue;
        };
        if let Some(asked) = recurring(&questions, &mut out.asked_once) {
            out.words.push(WordRow {
                word,
                forms: forms.into_iter().collect(),
                asked,
            });
        }
    }
    longest_first(&mut out.words, |r| &r.asked);
}

/// The undeclared names of this machine's own lines, as rows. Returns the questions they
/// account for, which `gaps` would otherwise list a second time without the name.
fn name_rows(lines: &[Line], now: &Now, out: &mut Read) -> BTreeSet<(String, String)> {
    let mut by_name: BTreeMap<(&'static str, &str), Questions> = BTreeMap::new();
    let mut named = BTreeSet::new();
    for line in lines.iter().filter(|l| !l.error) {
        let Some(kind) = line.reason.as_deref().and_then(names_a) else {
            continue;
        };
        for name in line.words.iter().flatten() {
            if let Some(q) = question(line) {
                named.insert(q.clone());
                by_name
                    .entry((kind, name))
                    .or_default()
                    .entry(q)
                    .or_default()
                    .merge(&tally::Asked::once(line.at));
            }
        }
    }
    for ((kind, name), questions) in by_name {
        let closed = match kind {
            "class" => now.has_class(name),
            _ => now.declares(name) || authored(now.read, name),
        };
        if closed {
            out.modeled_since += 1;
        } else if let Some(asked) = recurring(&questions, &mut out.asked_once) {
            out.undeclared.push(NameRow {
                kind,
                name: name.to_string(),
                asked,
            });
        }
    }
    longest_first(&mut out.undeclared, |r| &r.asked);
    named
}

/// The reasons in the tally, as `gaps` and `empty`.
fn gap_rows(t: &Tally, named: &BTreeSet<(String, String)>, now: &Now, out: &mut Read) {
    type Subject<'a> = (&'a str, Option<&'a str>, Option<&'a str>);
    let mut gaps: BTreeMap<Subject, Questions> = BTreeMap::new();
    let mut empty: BTreeMap<(Option<&str>, (String, String)), tally::Asked> = BTreeMap::new();
    let mut refused: BTreeSet<(String, String)> = BTreeSet::new();
    for gap in &t.gaps {
        let code = gap.code.as_deref();
        // An alias two classes claim is refused as `unknown-class` with a claimant beside it.
        // The corpus has the name, twice; the call has to say which.
        let ambiguous = code == Some("unknown-class") && gap.class.is_some();
        let of_model = code.filter(|c| MODEL_CODES.contains(c) && !ambiguous);
        for (digest, asked) in &gap.questions {
            let q = (gap.tool.clone(), digest.clone());
            match of_model {
                Some(_) if named.contains(&q) && gap.relationship.is_none() => {}
                Some(code) => gaps
                    .entry((code, gap.class.as_deref(), gap.relationship.as_deref()))
                    .or_default()
                    .entry(q)
                    .or_default()
                    .merge(asked),
                // A question of stopwords had nothing to look for, so its emptiness is not
                // about this corpus.
                None if gap.rejected || code == Some("query-no-terms") => {
                    refused.insert(q);
                }
                None => empty.entry((code, q)).or_default().merge(asked),
            }
        }
    }
    out.refused = refused.len();
    for ((code, class, relationship), questions) in gaps {
        if now.closed(code, class, relationship) {
            out.modeled_since += 1;
        } else if let Some(asked) = recurring(&questions, &mut out.asked_once) {
            out.gaps.push(GapRow {
                code: code.to_string(),
                class: class.map(str::to_string),
                relationship: relationship.map(str::to_string),
                asked,
            });
        }
    }
    longest_first(&mut out.gaps, |r| &r.asked);
    for ((code, q), asked) in empty {
        if let Some(asked) = recurring(&Questions::from([(q, asked)]), &mut out.asked_once) {
            out.empty.push(EmptyRow {
                code: code.map(str::to_string),
                asked,
            });
        }
    }
    longest_first(&mut out.empty, |r| &r.asked);
}

/// The record's text and the committed fold, read against the corpus as it is now.
fn read_record(folded: Option<&Folded>, text: &str, key: Option<&Key>, now: &Now) -> Read {
    let t = fold::total(folded, text, key);
    // Every line of the file, folded or not: a fold counts a line and keeps none of its words.
    // Its question is named as the tally names it, or `gaps` would list a named one again.
    let lines: Vec<Line> = text
        .lines()
        .filter_map(tally::parse)
        .map(|mut l| {
            if let (Some(key), Some(digest)) = (key, &l.digest) {
                l.digest = Some(key.id(digest));
            }
            l
        })
        .collect();

    let counted: BTreeSet<&String> = t.gaps.iter().flat_map(|g| g.questions.keys()).collect();
    let mut out = Read {
        calls: t.calls,
        calls_here: lines.len(),
        first: t.first_at.map(day),
        last: t.last_at.map(day),
        before_reasons: t.calls.saturating_sub(t.reasoned),
        uncounted: t
            .empty_questions
            .iter()
            .filter(|d| !counted.contains(d))
            .count(),
        ..Read::default()
    };
    // A question asked both before and after the key was set has its words, so it is not one of
    // these.
    let kept: BTreeSet<_> = lines
        .iter()
        .filter(|l| l.words.is_some())
        .filter_map(question)
        .collect();
    out.words_not_kept = lines
        .iter()
        .filter(|l| {
            let unnamed = l
                .reason
                .as_deref()
                .and_then(names_a)
                .is_some_and(|kind| match kind {
                    "class" => l.class.is_none(),
                    _ => l.relationship.is_none(),
                });
            l.words.is_none() && (l.unmatched.unwrap_or(0) > 0 || unnamed)
        })
        .filter_map(question)
        .filter(|q| !kept.contains(q))
        .collect::<BTreeSet<_>>()
        .len();
    word_rows(&lines, now, &mut out);
    let named = name_rows(&lines, now, &mut out);
    gap_rows(&t, &named, now, &mut out);
    out
}

/// Read what this corpus was asked for and does not model.
pub(super) fn asked(root: &Path, read: &Corpus) -> Result<Asked> {
    let config = crate::config::Config::at(root);
    let serve = &config.strict()?.serve;
    let text = crate::cmd::record::text(root)?;
    let folded = fold::load(root)?;
    let record = match (&text, &folded) {
        // The corpus is not loaded a second time to say there is nothing to read.
        (None, None) => None,
        _ => {
            let now = Now {
                read,
                names: Names::of_corpus(root)?,
            };
            Some(read_record(
                folded.as_ref(),
                text.as_deref().unwrap_or_default(),
                Key::load(root)?.as_ref(),
                &now,
            ))
        }
    };
    Ok(Asked {
        recording: serve.record,
        recording_words: serve.record_words,
        read: record,
    })
}

/// How many questions one text row names. The JSON names every one.
const NAMED: usize = 3;

fn recurrence_text(a: &Recurrence) -> String {
    let mut out = format!(
        "{} from {}",
        count(a.calls, "call", "calls"),
        count(a.questions.len(), "question", "questions")
    );
    match (&a.first, &a.last) {
        (Some(first), Some(last)) if first == last => {
            let _ = write!(out, " on {first}");
        }
        (Some(first), Some(last)) => {
            let _ = write!(out, ", {first} to {last}");
        }
        _ => {}
    }
    let named: Vec<String> = a
        .questions
        .iter()
        .take(NAMED)
        .map(|q| {
            let hex = q.digest.rsplit(':').next().unwrap_or(&q.digest);
            format!("{} {}", q.tool, hex.get(..12).unwrap_or(hex))
        })
        .collect();
    let _ = write!(out, "  [{}", named.join(", "));
    if a.questions.len() > NAMED {
        let _ = write!(out, ", {} more", a.questions.len() - NAMED);
    }
    out.push(']');
    out
}

/// What a gap is about, in the notation a query writes it in.
fn subject(r: &GapRow) -> String {
    match (r.class.as_deref(), r.relationship.as_deref()) {
        (Some(class), Some(rel)) if r.code == "edge-lands-elsewhere" => {
            format!("{rel} reaching {class}")
        }
        (Some(class), Some(rel)) => format!("{class} {rel}"),
        (None, Some(rel)) => rel.to_string(),
        (class, None) => match (names_a(&r.code), class) {
            (Some("relationship"), Some(class)) => format!("{class}, a name not kept"),
            (Some(_), _) => "a name not kept".to_string(),
            (None, Some(class)) => class.to_string(),
            (None, None) => "any class".to_string(),
        },
    }
}

pub(super) fn render(a: &Asked) -> String {
    let title = "asked for and not modeled";
    let Some(r) = &a.read else {
        return if a.recording {
            format!("{title}: no call has been recorded yet")
        } else {
            format!(
                "{title}: not known, because this corpus records no calls\n  \
                 `[serve] record = true` in .yidam/config.toml records them"
            )
        };
    };
    if r.calls == 0 {
        return format!("{title}: the record holds no calls");
    }
    let mut out = format!("{title}  ({}", count(r.calls, "call", "calls"));
    if let (Some(first), Some(last)) = (&r.first, &r.last) {
        let _ = write!(out, ", {first} to {last}");
    }
    out.push_str(")\n");

    let words: Vec<(String, String)> = r
        .words
        .iter()
        .map(|w| (w.forms.join(", "), recurrence_text(&w.asked)))
        .collect();
    rows(&mut out, "words no declaration holds", &words);
    let names: Vec<(String, String)> = r
        .undeclared
        .iter()
        .map(|n| (format!("{} {}", n.kind, n.name), recurrence_text(&n.asked)))
        .collect();
    rows(&mut out, "names queries used that nothing declares", &names);
    let gaps: Vec<(String, String)> = r
        .gaps
        .iter()
        .map(|g| {
            (
                format!("{}: {}", g.code, subject(g)),
                recurrence_text(&g.asked),
            )
        })
        .collect();
    rows(&mut out, "declarations that answered nothing", &gaps);
    let empty: Vec<(String, String)> = r
        .empty
        .iter()
        .map(|e| {
            (
                e.code.as_deref().unwrap_or("no reason given").to_string(),
                recurrence_text(&e.asked),
            )
        })
        .collect();
    rows(&mut out, "questions that keep coming back empty", &empty);
    if words.len() + names.len() + gaps.len() + empty.len() == 0 {
        let _ = writeln!(
            out,
            "  nothing was asked for more than once and found missing"
        );
    }

    let mut tail: Vec<String> = Vec::new();
    if r.asked_once > 0 {
        tail.push(format!("{} asked for once", r.asked_once));
    }
    if r.modeled_since > 0 {
        tail.push(format!("{} modeled since", r.modeled_since));
    }
    if r.refused > 0 {
        tail.push(format!(
            "{} no declaration would answer",
            count(r.refused, "question", "questions")
        ));
    }
    if !tail.is_empty() {
        let _ = writeln!(out, "  not listed: {}", tail.join(" · "));
    }
    if r.words_not_kept > 0 {
        let _ = writeln!(
            out,
            "  {} used a name this corpus does not have, and the name was not kept{}",
            count(r.words_not_kept, "question", "questions"),
            if a.recording_words {
                ""
            } else {
                "\n    `[serve] record_words = true` keeps it, on this machine only"
            }
        );
    }
    if r.calls_here < r.calls {
        let _ = writeln!(
            out,
            "  words are read from this machine's own record, which holds {} of {}",
            r.calls_here,
            count(r.calls, "call", "calls")
        );
    }
    if r.before_reasons > 0 {
        let _ = writeln!(
            out,
            "  {} recorded by an older yidam, which kept no reason for an empty answer",
            count(r.before_reasons, "call was", "calls were")
        );
    }
    if r.uncounted > 0 {
        let _ = writeln!(
            out,
            "  {} empty in that record with no count of calls, so may have recurred",
            count(r.uncounted, "question came back", "questions came back")
        );
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;
    /// 2026-01-01T00:00:00Z.
    const T0: u64 = 1_767_225_600;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Two classes, `well` with no instances, and one authored relationship.
    fn corpus() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            ".yidam/corpus/gage.ont.yml",
            "class: gage\nlabel: Gage\ndescription: An instrument on a river.\nedges:\n  \
             - relationship: measures\n    target: well\n    direction: out\n",
        );
        write(
            root,
            ".yidam/corpus/well.ont.yml",
            "class: well\nlabel: Well\ndescription: A hole.\n",
        );
        write(
            root,
            ".yidam/corpus/gage/riffle.yml",
            "class: gage\nlabel: Riffle\ndescription: One gage.\nlinks:\n  \
             - target: ../gage.ont.yml\n    relationship: instance-of\n",
        );
        tmp
    }

    /// One record line: a tool, a digest, the day it was asked, and the keys under test.
    fn line(tool: &str, digest: &str, day: u64, extra: serde_json::Value) -> String {
        let mut v = serde_json::json!({
            "at": T0 + day * DAY, "commit": "c", "tool": tool,
            "args_digest": format!("sha256:{digest}"), "outcome": "ok", "results": null,
            "rejected": false, "reason": null, "class": null, "relationship": null,
            "words": null, "ms": 1,
        });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v.to_string()
    }

    fn covers(digest: &str, day: u64, words: &[&str]) -> String {
        line(
            "covers",
            digest,
            day,
            serde_json::json!({"unmatched": words.len(), "words": words}),
        )
    }

    fn read_lines(root: &Path, folded: Option<&Folded>, lines: &[String]) -> Read {
        let read = Corpus::open(root);
        let now = Now {
            read: &read,
            names: Names::of_corpus(root).unwrap(),
        };
        read_record(folded, &lines.join("\n"), None, &now)
    }

    #[test]
    fn a_word_asked_twice_is_a_row_naming_its_questions() {
        let tmp = corpus();
        let r = read_lines(
            tmp.path(),
            None,
            &[
                covers("a", 0, &["hospital", "beds"]),
                covers("b", 9, &["hospitals"]),
                covers("b", 10, &["hospitals"]),
            ],
        );
        assert_eq!(r.words.len(), 1, "{r:#?}");
        let w = &r.words[0];
        assert_eq!(w.word, "hospitals", "the form asked most");
        assert_eq!(w.forms, ["hospital", "hospitals"]);
        assert_eq!((w.asked.calls, w.asked.days), (3, Some(10)));
        assert_eq!(w.asked.first.as_deref(), Some("2026-01-01"));
        let digests: Vec<_> = w
            .asked
            .questions
            .iter()
            .map(|q| (q.digest.as_str(), q.calls))
            .collect();
        assert_eq!(digests, [("sha256:b", 2), ("sha256:a", 1)]);
        // `beds` was asked once.
        assert_eq!(r.asked_once, 1);
    }

    /// A word standing for ten days outranks one asked five times in an afternoon.
    #[test]
    fn rows_are_ranked_by_how_long_and_not_how_often() {
        let tmp = corpus();
        let mut lines: Vec<String> = (0..5).map(|_| covers("a", 3, &["turbine"])).collect();
        lines.push(covers("b", 0, &["hospital"]));
        lines.push(covers("b", 10, &["hospital"]));
        let r = read_lines(tmp.path(), None, &lines);
        let order: Vec<_> = r.words.iter().map(|w| w.word.as_str()).collect();
        assert_eq!(order, ["hospital", "turbine"]);
    }

    /// A word a declaration now holds is answered, and is counted and not listed.
    #[test]
    fn a_gap_that_closed_is_counted_and_not_listed() {
        let tmp = corpus();
        let unpopulated = |class: &str, digest: &str, day| {
            line(
                "query",
                digest,
                day,
                serde_json::json!({"reason": "class-unpopulated", "class": class}),
            )
        };
        let r = read_lines(
            tmp.path(),
            None,
            &[
                covers("a", 0, &["riffle"]),
                covers("a", 1, &["riffle"]),
                unpopulated("gage", "g", 0),
                unpopulated("gage", "g", 1),
                unpopulated("well", "w", 0),
                unpopulated("well", "w", 1),
            ],
        );
        assert!(r.words.is_empty(), "{r:#?}");
        assert_eq!(r.modeled_since, 2);
        assert_eq!(r.gaps.len(), 1);
        assert_eq!(r.gaps[0].class.as_deref(), Some("well"));
    }

    /// A class that declares the word as another name for itself has answered it (#3098).
    #[test]
    fn a_word_a_class_declares_as_another_name_has_closed() {
        let tmp = corpus();
        let asked = [covers("a", 0, &["borehole"]), covers("a", 1, &["borehole"])];
        assert_eq!(read_lines(tmp.path(), None, &asked).words.len(), 1);
        write(
            tmp.path(),
            ".yidam/corpus/well.ont.yml",
            "class: well\nlabel: Well\ndescription: A hole.\naliases:\n  - borehole\n",
        );
        let r = read_lines(tmp.path(), None, &asked);
        assert!(r.words.is_empty(), "{r:#?}");
        assert_eq!(r.modeled_since, 1);
    }

    /// `gage` declares `measures` toward `well`, and a query asked for it toward `gage`. The
    /// declaration standing there now is the one that refused it, so nothing has closed.
    #[test]
    fn a_hop_refused_for_its_target_is_not_called_modeled() {
        let tmp = corpus();
        let hop = line(
            "query",
            "h",
            0,
            serde_json::json!({
                "reason": "unlicensed-hop", "class": "gage", "relationship": "measures",
                "rejected": true,
            }),
        );
        let r = read_lines(tmp.path(), None, &[hop.clone(), hop]);
        assert_eq!((r.modeled_since, r.gaps.len()), (0, 1), "{r:#?}");
        assert_eq!(r.gaps[0].relationship.as_deref(), Some("measures"));
    }

    /// An undeclared relationship is a row by name, and its question is not also a gap row
    /// with the name missing. The same question without the key is the gap row.
    #[test]
    fn an_undeclared_name_is_listed_once() {
        let tmp = corpus();
        let asked = |words: serde_json::Value, day| {
            line(
                "query",
                "q",
                day,
                serde_json::json!({
                    "reason": "relationship-unknown", "class": "gage", "words": words,
                }),
            )
        };
        let kept = read_lines(
            tmp.path(),
            None,
            &[
                asked(serde_json::json!(["feeds"]), 0),
                asked(serde_json::json!(["feeds"]), 2),
            ],
        );
        assert_eq!(kept.undeclared.len(), 1, "{kept:#?}");
        assert_eq!(kept.undeclared[0].kind, "relationship");
        assert_eq!(kept.undeclared[0].name, "feeds");
        assert!(kept.gaps.is_empty(), "{kept:#?}");
        assert_eq!(kept.words_not_kept, 0);

        let null = serde_json::Value::Null;
        let not = read_lines(tmp.path(), None, &[asked(null.clone(), 0), asked(null, 2)]);
        assert!(not.undeclared.is_empty());
        assert_eq!(not.gaps.len(), 1, "{not:#?}");
        assert_eq!(not.gaps[0].class.as_deref(), Some("gage"));
        assert_eq!(not.words_not_kept, 1);
    }

    /// A refusal about how a call was written is not something to model. An alias two classes
    /// claim is refused as `unknown-class` too, and the corpus has that name twice.
    #[test]
    fn a_refusal_is_counted_and_a_quiet_answer_is_listed() {
        let tmp = corpus();
        let refuse = |code: &str, class: Option<&str>, digest: &str| {
            line(
                "retrieve",
                digest,
                0,
                serde_json::json!({"reason": code, "class": class, "rejected": true}),
            )
        };
        let quiet = line(
            "retrieve",
            "n",
            0,
            serde_json::json!({"reason": "no-match", "results": 0}),
        );
        let r = read_lines(
            tmp.path(),
            None,
            &[
                refuse("unknown-class", Some("gage"), "x"),
                refuse("unknown-class", Some("gage"), "x"),
                refuse("query-no-terms", None, "y"),
                refuse("query-no-terms", None, "y"),
                quiet.clone(),
                quiet,
            ],
        );
        assert_eq!(r.refused, 2, "{r:#?}");
        assert!(r.gaps.is_empty(), "{r:#?}");
        assert_eq!(r.empty.len(), 1, "{r:#?}");
        assert_eq!(r.empty[0].code.as_deref(), Some("no-match"));
    }

    /// Half the calls in the fold and half in the file reads as all of them in the file. The
    /// words are the exception: a fold holds none.
    #[test]
    fn a_fold_and_a_file_are_one_record() {
        let tmp = corpus();
        let gap = |day| {
            line(
                "query",
                "w",
                day,
                serde_json::json!({"reason": "class-unpopulated", "class": "well"}),
            )
        };
        let whole = read_lines(tmp.path(), None, &[gap(0), gap(4)]);
        let folded = Folded {
            tally: Tally::of_text(&gap(0)),
            ..Folded::default()
        };
        let split = read_lines(tmp.path(), Some(&folded), &[gap(4)]);
        assert_eq!(whole.gaps, split.gaps);
        assert_eq!((split.calls, split.calls_here), (2, 1));

        // The fold's half is keyed and the file's is plain, and it is still one question.
        let key = Key::fixed(7);
        let mut keyed = folded.clone();
        keyed.tally.key(&key);
        let read = Corpus::open(tmp.path());
        let now = Now {
            read: &read,
            names: Names::of_corpus(tmp.path()).unwrap(),
        };
        let r = read_record(Some(&keyed), &gap(4), Some(&key), &now);
        let questions = &r.gaps[0].asked.questions;
        assert_eq!(questions.len(), 1, "{questions:#?}");
        assert_eq!(questions[0].calls, 2);
        assert!(questions[0].digest.starts_with("hmac-sha256:"));
    }

    /// A line and a fold from before reasons were kept say what they cannot, and list nothing
    /// they do not know.
    #[test]
    fn an_older_record_says_what_it_cannot() {
        let tmp = corpus();
        let old = r#"{"at":1767225600,"commit":"c","tool":"query","args_digest":"sha256:q","outcome":"ok","results":null,"rejected":null,"ms":1}"#;
        let tally: Tally = serde_json::from_value(serde_json::json!({
            "calls": 3, "empty": 3, "empty_questions": ["sha256:e"],
        }))
        .unwrap();
        let folded = Folded {
            tally,
            ..Folded::default()
        };
        let r = read_lines(tmp.path(), Some(&folded), &[old.to_string()]);
        assert_eq!((r.calls, r.before_reasons, r.uncounted), (4, 4, 1));
        assert!(r.gaps.is_empty() && r.empty.is_empty(), "{r:#?}");
        let text = render(&Asked {
            recording: true,
            recording_words: false,
            read: Some(r),
        });
        assert!(
            text.contains("4 calls were recorded by an older yidam"),
            "{text}"
        );
        assert!(text.contains("1 question came back empty"), "{text}");
    }

    /// No record is three different answers, and none of them is a zero.
    #[test]
    fn a_corpus_with_no_record_says_which_kind_of_nothing_it_has() {
        let none = |recording| {
            render(&Asked {
                recording,
                recording_words: false,
                read: None,
            })
        };
        assert!(none(false).contains("records no calls"), "{}", none(false));
        assert!(
            none(true).contains("no call has been recorded"),
            "{}",
            none(true)
        );
        let empty = render(&Asked {
            recording: true,
            recording_words: false,
            read: Some(Read::default()),
        });
        assert!(empty.contains("holds no calls"), "{empty}");
    }

    #[test]
    fn a_text_row_names_three_questions_and_counts_the_rest() {
        let tmp = corpus();
        let lines: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|d| covers(d, 0, &["hospital"]))
            .collect();
        let r = read_lines(tmp.path(), None, &lines);
        let text = render(&Asked {
            recording: true,
            recording_words: true,
            read: Some(r),
        });
        assert!(
            text.contains(
                "5 calls from 5 questions on 2026-01-01  [covers a, covers b, covers c, 2 more]"
            ),
            "{text}"
        );
    }
}
