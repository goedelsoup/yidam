//! A question for a gap callers keep hitting (#1909, RFC-0020's amendment).
//!
//! The consumption record says why answers held nothing. Two of its reasons say it about the
//! corpus and name a declaration: a class with no instance, and a relationship no instance
//! authors. Past a number of calls the corpus wrote down, each becomes an `open:` record in the
//! class file that makes the declaration.
//!
//! # The licence is a number of calls
//!
//! `[propose] open_gap_after`. Absent, nothing here is drafted. Calls and not distinct
//! questions: a question's id is keyed per machine (#2552), so one question served from two
//! machines would count as two.
//!
//! # Read from the committed fold and nothing else
//!
//! `calls.jsonl` is one machine's and ignored by git. A draft made from it could not be made
//! again from the commit it names. [`write::require_committed_corpus`](super::write) has already
//! refused a fold that differs from `HEAD`.
//!
//! # Which reasons
//!
//! [`DRAFTED`] holds two of the codes a call can record. The others are left out because:
//!
//! - `no-edge-from-here` and `edge-lands-elsewhere` are said only of a relationship the corpus
//!   authors. They are about the nodes one question reached, which its anchor and predicate chose.
//! - `class-undeclared` is said only where nothing is declared. It cannot be told from a
//!   misspelling, and there is no class file to ask in.
//! - The rest are about a value, a name or how the call was written.
//!
//! # What a draft may say
//!
//! A code, a name read off the present ontology, and a count. The fold holds no question's text,
//! and the ids it holds are not repeated here.

use std::collections::BTreeMap;

use yidam_core::yaml::{Mapping, Value};

use super::draft::{self, Change, Proposal, Verb};
use super::Drafts;
use crate::cmd::fit::{authored, populated};
use crate::cmd::record::fold::COMMITTED;
use crate::cmd::record::tally::Tally;
use crate::corpus::{Class, Corpus};
use crate::findings::{self, Finding};

/// What the check of every record drafted here starts with.
///
/// The code and the declared name follow, as `usage/class-unpopulated/well`. That is the gap's
/// whole identity: the count is in the record's words, and a larger one is the same gap.
pub(super) const PREFIX: &str = "usage/";

/// The kind of declaration a code is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum About {
    Class,
    Relationship,
}

/// The codes a question is drafted from. See the module note for the ones that are not.
const DRAFTED: &[(&str, About)] = &[
    ("class-unpopulated", About::Class),
    ("relationship-unauthored", About::Relationship),
];

/// What the check of a usage record can be, with the declared name left open.
pub(super) fn checks() -> impl Iterator<Item = String> {
    DRAFTED
        .iter()
        .map(|(code, _)| format!("{PREFIX}{code}/<name>"))
}

/// One gap, and how many recorded calls hit it.
struct Gap<'a> {
    code: &'static str,
    about: About,
    name: &'a str,
    calls: usize,
}

impl Gap<'_> {
    fn check(&self) -> String {
        format!("{PREFIX}{}/{}", self.code, self.name)
    }

    /// Whether the corpus has filled it since the calls were recorded.
    fn filled(&self, corpus: &Corpus) -> bool {
        match self.about {
            About::Class => populated(corpus, self.name),
            About::Relationship => authored(corpus, self.name),
        }
    }

    /// The one class that makes the declaration, or why there is not one.
    fn class<'c>(&self, corpus: &'c Corpus) -> Result<&'c Class, String> {
        let name = self.name;
        let declaring: Vec<&Class> = corpus
            .classes()
            .iter()
            .filter(|c| match self.about {
                About::Class => c.name == name,
                About::Relationship => c.edges.iter().any(|e| e.relationship == name),
            })
            .collect();
        match declaring[..] {
            [class] => Ok(class),
            [] => Err(match self.about {
                About::Class => format!("no class file declares `{name}` now"),
                About::Relationship => format!("no class declares `{name}` now"),
            }),
            _ => Err(format!(
                "{} classes declare `{name}` ({}), and choosing which to ask is a person's",
                declaring.len(),
                declaring
                    .iter()
                    .map(|c| format!("`{}`", c.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    /// The question, which the record holds and the commit quotes.
    fn detail(&self, class: &str) -> String {
        let n = self.calls;
        let calls = format!("{n} recorded call{}", if n == 1 { "" } else { "s" });
        let name = self.name;
        match self.about {
            About::Class => format!(
                "Raised from usage, and asked by nobody in these words: {calls} came back empty \
                 because `{name}` is declared and holds no instance. Should it hold one?"
            ),
            About::Relationship => format!(
                "Raised from usage, and asked by nobody in these words: {calls} came back empty \
                 because `{class}` declares `{name}` and no instance authors it. Should one?"
            ),
        }
    }

    fn subject(&self, class: &str) -> String {
        let missing = match self.about {
            About::Class => "instance".to_string(),
            About::Relationship => format!("`{}`", self.name),
        };
        // The name before the count, because a long subject is cut from its end.
        let n = self.calls;
        let s = if n == 1 { "" } else { "s" };
        let tail = format!("raised from usage: no {missing} in {n} call{s}");
        format!(
            "{class} — {}",
            draft::subject_tail(&tail, class.chars().count() + 9)
        )
    }
}

/// Whether the gap a usage record names has been filled, or `None` where the check names no gap
/// this drafts.
///
/// Asked of the corpus alone. The fold and `open_gap_after` say whether to ask a question, and
/// neither says it was answered.
pub(super) fn filled(corpus: &Corpus, check: &str) -> Option<bool> {
    let (code, name) = check.strip_prefix(PREFIX)?.split_once('/')?;
    let (code, about) = DRAFTED.iter().copied().find(|(c, _)| *c == code)?;
    let gap = Gap {
        code,
        about,
        name,
        calls: 0,
    };
    Some(gap.filled(corpus))
}

/// Every gap a question could be drafted from, its calls summed over tools and questions.
fn gaps(tally: &Tally) -> Vec<Gap<'_>> {
    let mut sums: BTreeMap<(usize, &str), usize> = BTreeMap::new();
    for gap in &tally.gaps {
        let Some(at) = DRAFTED
            .iter()
            .position(|(code, _)| gap.code.as_deref() == Some(code))
        else {
            continue;
        };
        // A line that kept no name is about no declaration, so there is nowhere to ask it.
        // `yidam fit` lists it.
        let name = match DRAFTED[at].1 {
            About::Class => gap.class.as_deref(),
            About::Relationship => gap.relationship.as_deref(),
        };
        if let Some(name) = name {
            *sums.entry((at, name)).or_default() +=
                gap.questions.values().map(|q| q.calls).sum::<usize>();
        }
    }
    sums.into_iter()
        .map(|((at, name), calls)| Gap {
            code: DRAFTED[at].0,
            about: DRAFTED[at].1,
            name,
            calls,
        })
        .collect()
}

/// Draft a question for every gap `after` calls hit and the corpus has not filled.
///
/// `tally` is the committed fold's, or `None` where none is committed.
pub(super) fn questions(
    corpus: &Corpus,
    tally: Option<&Tally>,
    after: Option<usize>,
    head: &str,
    drafts: &mut Drafts,
) {
    let Some(after) = after.map(|n| n.max(1)) else {
        return;
    };
    let Some(tally) = tally else {
        drafts.skip(
            PREFIX.trim_end_matches('/'),
            COMMITTED,
            "`[propose] open_gap_after` reads the committed fold, and there is none. \
             `yidam record --fold` commits one from the calls `[serve] record` keeps",
        );
        return;
    };
    for gap in gaps(tally) {
        if gap.calls >= after && !gap.filled(corpus) {
            question(corpus, &gap, after, head, drafts);
        }
    }
}

fn question(corpus: &Corpus, gap: &Gap, after: usize, head: &str, drafts: &mut Drafts) {
    let check = gap.check();
    let class = gap.class(corpus);
    let node = class.as_ref().map_or(COMMITTED, |c| c.rel.as_str());
    // Before the skips, so that a person can also settle a gap no single class file holds.
    if drafts.declined(&check, node) {
        return;
    }
    let class = match class {
        Ok(class) => class,
        Err(why) => return drafts.skip(&check, node, why),
    };
    // The check is a plain word in the record and in the `Finding:` trailer, which is read up to
    // its first space.
    if !gap
        .name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return drafts.skip(
            &check,
            node,
            "its name holds a character a finding's check cannot",
        );
    }
    let text = drafts.text(node);
    if findings::parse(&text).iter().any(|f| f.check == check) {
        return;
    }
    let detail = gap.detail(&class.name);
    let record = Finding::open(&check, &detail, head);
    let Some(content) = add(&text, &record) else {
        return drafts.skip(
            &check,
            node,
            "the class file is written in a shape the question cannot be added to without \
             changing something else",
        );
    };
    let proposal = Proposal {
        verb: Verb::Open,
        subject: gap.subject(&class.name),
        body: format!(
            "{detail}\n\nCounted in `{COMMITTED}`, which holds no question's text. \
             `[propose] open_gap_after = {after}` licenses asking. Recorded in `{node}` as \
             finding `{}`, under its `yidam:` key. No declaration changed and no claim was \
             re-tagged.\n\nTo decline it on the record, name it in a decision record's \
             `declines:` as `node: {node}` and `finding: {check}`. It is then not drafted again, \
             however many calls follow.",
            record.id
        ),
        check: check.clone(),
        node: node.into(),
        detail,
        changes: vec![Change::Write {
            path: node.into(),
            content,
        }],
    };
    drafts.push(proposal);
}

/// `text` holding `record`, or `None` where the lines cannot be shown to hold exactly that.
///
/// The record goes in as text, so comments and wrapping stay. The result is then read back as
/// data: every key a person wrote has its value, and the records are the old ones and this one.
fn add(text: &str, record: &Finding) -> Option<String> {
    let mut before: Mapping = yidam_core::yaml::from_str(text).ok()?;
    let (mut want, malformed) = findings::parse_reporting(text);
    let ours = before.remove(findings::CONTAINER);
    // The writer renders the block whole, so anything else in it would be lost.
    let only_findings = ours.is_none_or(|v| {
        v.as_mapping()
            .is_some_and(|m| m.keys().all(|k| k.as_str() == Some("findings")))
    });
    if malformed.is_some() || !only_findings {
        return None;
    }
    let written = findings::add(text, record)?;
    let mut after: Mapping = yidam_core::yaml::from_str::<Value>(&written)
        .ok()?
        .as_mapping()?
        .clone();
    after.remove(findings::CONTAINER);
    want.push(record.clone());
    (after == before && findings::parse(&written) == want).then_some(written)
}

#[cfg(test)]
mod tests;
