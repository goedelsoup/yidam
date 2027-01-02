//! Turning findings into proposals, and the rule that decides which turn into what.
//!
//! Every function here is pure: it takes findings and file text and returns proposals. It
//! opens no repository, writes nothing, and knows nothing about git — that is
//! [`super::write`]'s job, and the split is what makes the interesting part testable
//! without a fixture repository.
//!
//! # Carriage, not composition
//!
//! RFC-0020's whole design is one constraint: **a proposal may assert only what the finding
//! already asserts.** `prelude/GRAPH.md` licenses exactly one epistemic commit written
//! outside a resolution event — `transport` — and licenses it on that ground: carriage
//! "introduces no node, edge or claim that its author did not hold".
//!
//! Here the constraint is mechanical rather than a matter of judgement. Every proposal's
//! commit body **quotes its finding's `detail` verbatim**, [`Proposal::carries`] is the
//! predicate, and a proposal failing it is dropped and reported rather than written.
//! Paraphrase is composition. Quotation is carriage.
//!
//! The prose a proposal adds beyond the quotation is a *fixed framing* — the same sentence
//! every time, naming the finding as unresolved — and deliberately not a per-check
//! narration. A table of bespoke explanations would be this module deciding what each
//! finding means, which is the thing it must not do.

use std::collections::{BTreeMap, BTreeSet};

use crate::cmd::lint::history::Age;
use crate::cmd::lint::model::{Check, Subject, Undecided, Violation};

/// How an appended paragraph identifies itself.
///
/// Two jobs, and both are load-bearing. A reader can tell generated prose from authored
/// prose without consulting the log — the principle [`crate::authorship`] argues for whole
/// regions, applied at the paragraph. And a later run can find its own paragraphs again,
/// which is the only thing that makes [`Verb::Close`] possible: `propose` closes a question
/// `propose` opened, and never one a person wrote.
pub const MARKER: &str = "Opened by `yidam propose` at ";

/// The four verbs, and the only four.
///
/// Each is in `GRAPH.md`'s closed epistemic vocabulary, so a proposal passes
/// `lint --commits` by construction rather than by luck. What is *not* here is the whole
/// argument: no `establish` (authoring a node), no `synthesize` and no `resolve`. `revise` is
/// here for a class declaration and nothing else (RFC-0096): never a claim retagged, never one
/// node split into two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verb {
    /// Deletes a node the corpus itself declared over-collected. Ordered first because a
    /// node being withdrawn must not also be asked a question.
    Withdraw,
    /// Records a finding's question against the node it is about.
    Open,
    /// Retires a question this command opened, whose finding stopped gating. See [`Closed`].
    Close,
    /// Adds to a class a declaration its instances already show it lacks. Drafted only by
    /// [`super::ontology`].
    Revise,
}

impl Verb {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Withdraw => "withdraw",
            Self::Open => "open",
            Self::Close => "close",
            Self::Revise => "revise",
        }
    }
}

/// One edit a proposed commit makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Replace this repo-relative path's content.
    Write { path: String, content: String },
    /// Delete this repo-relative path.
    Remove { path: String },
}

impl Change {
    pub fn path(&self) -> &str {
        match self {
            Self::Write { path, .. } | Self::Remove { path } => path,
        }
    }
}

/// One proposed epistemic commit.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub verb: Verb,
    /// The subject line after `<verb>: `.
    pub subject: String,
    pub body: String,
    /// The check this carries, and the file it is about, by the path `changes` writes. The
    /// baseline may know the finding by a line of that file ([`super::files`]).
    pub check: String,
    pub node: String,
    /// The finding's own words. Quoted into [`Self::body`], and the thing
    /// [`Self::carries`] tests for.
    pub detail: String,
    /// Ordered by path so a commit's tree is a function of its proposal and not of a
    /// hash map's iteration.
    pub changes: Vec<Change>,
}

impl Proposal {
    /// The full commit message: subject, body, trailers.
    pub fn message(&self, head: &str) -> String {
        format!(
            "{}: {}\n\n{}\n\nFinding: {} {}\nProposed-from: {}\n",
            self.verb.as_str(),
            self.subject,
            wrap_body(self.body.trim_end()),
            self.check,
            self.node,
            head
        )
    }

    /// Whether this proposal carries its finding rather than describing it.
    ///
    /// RFC-0020's constitutional rule as a predicate, and it is enforced at runtime rather
    /// than only in tests: a proposal that fails it is **not drafted**, and the finding is
    /// reported as skipped instead. Failing closed is the point — the cost of dropping a
    /// proposal is that somebody reads a report line, and the cost of writing one is an
    /// epistemic commit asserting something no finding did.
    pub fn carries(&self) -> bool {
        !self.detail.trim().is_empty() && self.body.contains(self.detail.trim())
    }
}

/// A finding eligible to be proposed about: one that gates right now.
///
/// Not every finding. A warn or info finding is one the check itself says is *frequently
/// fine* — `orphan-in`'s own rationale concedes that a node authored this morning
/// legitimately has no inbound edges — and drafting a question about each would bury the
/// ones that matter under the ones that do not. A finding the baseline forgives is debt the
/// corpus already looked at and dispositioned.
///
/// What is left is exactly the set a person is being told to fix today and may never come
/// back to, which is E4's whole subject.
#[derive(Debug, Clone)]
pub struct Eligible {
    pub check: String,
    pub node: String,
    pub detail: String,
    pub age: Option<Age>,
}

/// The findings `propose` asks about: what a question has to be about to be drafted or to stand.
///
/// By the finding and not by its check and node (#2883). One that fails the gate says nothing of
/// another beside it that the baseline forgives, or of one that was fixed.
#[derive(Debug, Clone, Default)]
pub struct Live {
    /// `(check, node, words)` of each, and how to know it in words recorded before its end changed.
    findings: BTreeMap<(String, String, String), Subject>,
    /// `(check, node)` of each whose words change with the clock. Such a check reports a node
    /// once, so a question about it is matched by these two alone.
    clocked: BTreeSet<(String, String)>,
    /// What each check could not decide on this machine, under the file it is on. A question
    /// about one stands, and no question is asked of one: nothing here says that it fails, or
    /// that it does not (#3354).
    undecided: Vec<(String, Undecided)>,
}

impl Live {
    /// Take in one finding, by its words and its subject. `clocked` is whether its words change with
    /// time.
    pub fn insert(
        &mut self,
        check: &str,
        node: &str,
        (detail, subject): (&str, &Subject),
        clocked: bool,
    ) {
        if clocked {
            self.clocked.insert((check.into(), node.into()));
        }
        self.findings
            .insert((check.into(), node.into(), detail.into()), subject.clone());
    }

    /// Take in one thing `check` could not decide.
    pub fn leave(&mut self, check: &str, node: &str, undecided: &Undecided) {
        let node = node.to_string();
        let says = undecided.says.clone();
        self.undecided
            .push((check.into(), Undecided { node, says }));
    }

    pub fn is_empty(&self) -> bool {
        self.findings.is_empty()
    }

    /// Whether any finding of `check` on `node` is among them.
    pub fn any(&self, check: &str, node: &str) -> bool {
        self.words(check, node).next().is_some()
    }

    fn words<'a>(
        &'a self,
        check: &'a str,
        node: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a Subject)> {
        let rows = self.findings.iter();
        rows.filter(move |((c, n, _), _)| c == check && n == node)
            .map(|((_, _, said), subject)| (said.as_str(), subject))
    }

    fn clocked(&self, check: &str, node: &str) -> bool {
        self.clocked.contains(&(check.into(), node.into()))
    }

    /// Whether the question `f` records on `node` is about one of them.
    ///
    /// A finding can end another way than it did when the question was asked: where the node it
    /// misses is now, for one. It is the same finding, and the question stands (#3468).
    ///
    /// A record whose words a person changed does not hold the finding's, so any finding of its
    /// check there keeps it. So does anything there that its check could not decide.
    pub fn holds_record(&self, node: &str, f: &crate::findings::Finding) -> bool {
        let mut undecided = self.undecided(&f.check, node);
        if self.clocked(&f.check, node) || !f.id_is_ours() {
            return self.any(&f.check, node) || undecided.next().is_some();
        }
        let asked = flat(&f.detail);
        self.words(&f.check, node)
            .any(|(said, subject)| flat(said) == asked || subject.is_of(&f.detail))
            || undecided.any(|u| (0..Undecided::PHRASES).any(|at| u.is_about(&asked, at)))
    }

    fn undecided<'a>(
        &'a self,
        check: &'a str,
        node: &'a str,
    ) -> impl Iterator<Item = &'a Undecided> {
        let rows = self.undecided.iter();
        rows.filter(move |(c, u)| c == check && u.node == node)
            .map(|(_, u)| u)
    }

    /// The same for a paragraph an earlier release wrote. One a person reworded is kept as such a
    /// record is.
    pub fn holds_paragraph(&self, node: &str, m: &Marked) -> bool {
        match reconstruct(m) {
            Some(f) => self.holds_record(node, &f),
            None => self.any(&m.check, node) || self.undecided(&m.check, node).next().is_some(),
        }
    }
}

/// The sentence a released binary wrapped every finding in, before a finding was a record (#712).
/// Nothing writes it now. It is here to recognise a paragraph that a corpus still carries.
const FRAMING: &str = "What follows from that is unresolved here: `yidam propose` carries \
                       findings into the corpus and does not answer them.";

/// The tag that ended that paragraph.
const OPEN: &str = "[open]";

/// The finding a paragraph carried, or `None` when it is no longer the tool's sentence.
///
/// `m.text` is the paragraph joined and whitespace-collapsed, which is what makes this a match
/// against one line rather than an unwrap of a wrapped block.
fn reconstruct(m: &Marked) -> Option<crate::findings::Finding> {
    let at = m.text.find(MARKER)?;
    let rest = &m.text[at + MARKER.len()..];
    let (opened_at, rest) = rest.split_once(" [")?;
    let (check, rest) = rest.split_once("] — ")?;
    // `marked` read the check out of the same bracket. Disagreement here means the shape is not
    // the one this understands, whatever else matched.
    if check != m.check {
        return None;
    }
    // `{detail}. {FRAMING} {OPEN}` — the generator's format string, read backwards. Nothing
    // else is accepted: a sentence somebody rewrote is theirs.
    let detail = rest.strip_suffix(&format!(". {FRAMING} {OPEN}"))?;
    if detail.trim().is_empty() {
        return None;
    }
    // `opened_at` is the commit the paragraph recorded, so the question keeps its age.
    Some(crate::findings::Finding::open(check, detail, opened_at))
}

/// Why `e` gets no question in a file whose standing questions of its check are about other
/// findings. `None` where `held`, the file on disk, has none of its check, or has its own.
///
/// A class file is matched by check and file (RFC-0020), so the question that stands there is
/// neither retired nor joined by another. The report names it instead (#2922).
pub fn asked_of_another(live: &Live, e: &Eligible, held: &str) -> Option<String> {
    let held = crate::findings::parse(held);
    let held: Vec<_> = held.iter().filter(|f| f.check == e.check).collect();
    // One whose words the clock or a person changed cannot be shown to be about another.
    let own = |f: &crate::findings::Finding| {
        live.clocked(&e.check, &e.node)
            || !f.id_is_ours()
            || flat(&f.detail) == flat(&e.detail)
            || live
                .words(&e.check, &e.node)
                .any(|(said, subject)| said == e.detail && subject.is_of(&f.detail))
    };
    if held.iter().any(|f| own(f)) {
        return None;
    }
    let f = held.first()?;
    Some(format!(
        "this finding fails and has no question: {}. The file holds one question for each check, \
         and `{}` already stands there about another finding: {}. Once that finding is fixed and \
         its record is removed, the next run asks about this one",
        flat(&e.detail),
        f.id,
        flat(&f.detail)
    ))
}

/// The findings of a run that are in `live`, as [`Eligible`] rows.
///
/// `live` is computed by the caller, because deciding what the gate forgives is the baseline's
/// job and not this module's.
pub fn eligible(checks: &[Check], live: &Live) -> Vec<Eligible> {
    let mut out: Vec<Eligible> = checks
        .iter()
        .flat_map(|c| c.violations.iter().map(move |v| (c, v)))
        .filter(|(c, v)| live.words(c.id, &v.node).any(|(said, _)| said == v.detail))
        .map(|(c, v)| Eligible {
            check: c.id.to_string(),
            node: v.node.clone(),
            detail: v.detail.clone(),
            age: v.age.clone(),
        })
        .collect();
    out.sort_by(|a, b| (&a.node, &a.check).cmp(&(&b.node, &b.check)));
    out
}

/// Every `orphan-in` finding with a clock, gating or not.
///
/// Withdrawal is licensed by the corpus's own `withdraw_uncited_after` and not by the gate,
/// so it reads the check directly. A corpus may reasonably declare that an uncited node is
/// over-collection after 400 commits without also declaring that it should fail the build,
/// and this is what lets it.
pub fn uncited(checks: &[Check]) -> Vec<Eligible> {
    let mut out: Vec<Eligible> = checks
        .iter()
        .filter(|c| c.id == "orphan-in")
        .flat_map(|c| c.violations.iter().map(move |v| (c, v)))
        .filter(|(_, v)| v.age.is_some())
        .map(|(c, v)| Eligible {
            check: c.id.to_string(),
            node: v.node.clone(),
            detail: v.detail.clone(),
            age: v.age.clone(),
        })
        .collect();
    out.sort_by(|a, b| a.node.cmp(&b.node));
    out
}

/// The node's stem, for a subject line: `.yidam/corpus/concept/low-flow.yml` → `low-flow`.
fn stem(node: &str) -> &str {
    node.rsplit('/')
        .next()
        .unwrap_or(node)
        .trim_end_matches(".yml")
        .trim_end_matches(".md")
}

/// A subject line's tail, cut to something a `git log --oneline` can hold.
///
/// The verb and stem are already spent, so this is what remains of 72 columns. Cut on a word
/// boundary: a subject ending mid-word reads as truncated output rather than as a sentence
/// somebody meant.
pub(super) fn subject_tail(detail: &str, spent: usize) -> String {
    let flat = detail.split_whitespace().collect::<Vec<_>>().join(" ");
    let room = 72usize.saturating_sub(spent);
    if flat.chars().count() <= room {
        return flat;
    }
    let mut cut = String::new();
    for word in flat.split(' ') {
        if cut.chars().count() + word.chars().count() + 2 > room {
            break;
        }
        if !cut.is_empty() {
            cut.push(' ');
        }
        cut.push_str(word);
    }
    format!(
        "{}…",
        cut.trim_end()
            .trim_end_matches([',', ';', ':', '—', '-'])
            .trim_end()
    )
}

/// Column a commit message body wraps at.
///
/// Not [`WRAP`]: a message is read through `git log`, which indents it by four, and the
/// conventional 72 is what keeps that inside eighty. A body left unwrapped renders as one
/// line per paragraph and is unreadable in exactly the place it is meant to be reviewed.
const MESSAGE_WRAP: usize = 72;

/// Wrap `text` to `width` columns at `indent` spaces.
pub(super) fn wrap_at(text: &str, indent: usize, width: usize) -> String {
    let mut out = String::new();
    let mut line = " ".repeat(indent);
    let base = line.len();
    for word in text.split_whitespace() {
        if line.len() > base && line.chars().count() + 1 + word.chars().count() > width {
            out.push_str(line.trim_end());
            out.push('\n');
            line = " ".repeat(indent);
        }
        if line.len() > base {
            line.push(' ');
        }
        line.push_str(word);
    }
    if line.len() > base {
        out.push_str(line.trim_end());
    }
    out
}

/// Wrap a commit body, paragraph by paragraph, leaving the blank lines between them.
fn wrap_body(text: &str) -> String {
    text.split("\n\n")
        .map(|para| wrap_at(para, 0, MESSAGE_WRAP))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One paragraph this command wrote, found in a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    /// The check whose finding it carried.
    pub check: String,
    /// Line range within the file, for removal.
    pub from: usize,
    pub to: usize,
    /// The paragraph as it stands, joined — quoted into the `close:` commit body so the
    /// commit still carries what it retires.
    pub text: String,
}

/// Every paragraph in `text` that this command wrote.
///
/// Identified by [`MARKER`] and nothing else. A paragraph a person typed the marker into by
/// hand would be matched, and that is acceptable: the failure mode is a proposal to remove a
/// line claiming to be generated, which a reviewer reads and rejects.
pub fn marked(text: &str) -> Vec<Marked> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(at) = lines[i].find(MARKER) else {
            i += 1;
            continue;
        };
        let rest = &lines[i][at + MARKER.len()..];
        // `<sha> [<check>] — …`. A marker whose check id is unreadable is left alone rather
        // than guessed at: this command must not remove a line it cannot account for.
        let Some(check) = rest
            .split_once('[')
            .and_then(|(_, r)| r.split_once(']'))
            .map(|(c, _)| c.to_string())
        else {
            i += 1;
            continue;
        };
        let from = i;
        // The paragraph ends at a blank line *or* at the end of the block scalar holding it.
        // Stopping only on the blank was wrong in the one case that always occurs: an
        // appended paragraph is the last thing in `description:`, so the next non-blank line
        // is `properties:` — and the removal took the rest of the node with it.
        let indent = lines[i].chars().take_while(|c| *c == ' ').count();
        let mut to = i + 1;
        while to < lines.len() {
            let l = lines[to];
            if l.trim().is_empty() || l.chars().take_while(|c| *c == ' ').count() < indent {
                break;
            }
            to += 1;
        }
        out.push(Marked {
            check,
            from,
            to,
            text: lines[from..to]
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        });
        i = to;
    }
    out
}

/// Remove one marked paragraph, and the blank line that separated it from what precedes it.
pub fn strip(text: &str, m: &Marked) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    // The paragraph was appended after a blank; take that blank with it so the block does
    // not accumulate an empty line per closed question.
    let from = if m.from > 0 && lines[m.from - 1].trim().is_empty() {
        m.from - 1
    } else {
        m.from
    };
    let mut out: Vec<&str> = lines[..from].to_vec();
    out.extend(&lines[m.to..]);
    out.join("\n")
}

/// The `open:` proposal for an expired source record.
///
/// The second thing `propose` can append a question to, and the reason the surface needed a
/// second one: a source record's expiry is a finding about a *file that is not a node*, and
/// RFC-0020 scoped the first `open:` to instances. What does not change is the rule — the
/// body quotes the finding, the paragraph marks itself, and nothing is re-tagged.
///
/// Licensed by the corpus's own `ttl_days`, exactly as a withdrawal is licensed by
/// `withdraw_uncited_after`: no finding says a source should be refreshed, and this corpus
/// said how long a record may stand before it wants to be asked.
pub fn open_source_proposal(head: &str, e: &Eligible, text: &str) -> Option<Proposal> {
    let f = crate::findings::Finding::open(&e.check, &e.detail, head);
    let content = crate::findings::add(text, &f)?;
    let subject = format!(
        "{} — {}",
        stem(&e.node),
        subject_tail(&e.detail, stem(&e.node).chars().count() + 9)
    );
    let body = format!(
        "{}\n\nRecorded on `{}` itself as finding `{}`, in its frontmatter, because the \
         question is about the source rather than about any one node that draws on it. \
         Nothing was refreshed and no claim was re-tagged: whether the record still holds is \
         a knowledge event, and this commit is not one.",
        e.detail.trim(),
        e.node,
        f.id
    );
    Some(Proposal {
        verb: Verb::Open,
        subject,
        body,
        check: e.check.clone(),
        node: e.node.clone(),
        detail: e.detail.clone(),
        changes: vec![Change::Write {
            path: e.node.clone(),
            content,
        }],
    })
}

/// The `open:` proposal for one gating finding, or `None` when the node cannot take one.
///
/// `None` is the node whose `description:` is a plain scalar. It is a refusal and not a
/// failure — the document has no YAML to write into — and the run reports it rather than swallowing
/// it, because a finding silently not proposed about is the failure mode this command exists
/// to remove.
pub fn open_proposal(head: &str, e: &Eligible, text: &str) -> Option<Proposal> {
    let f = crate::findings::Finding::open(&e.check, &e.detail, head);
    let content = crate::findings::add(text, &f)?;
    let subject = format!(
        "{} — {}",
        stem(&e.node),
        subject_tail(&e.detail, stem(&e.node).chars().count() + 9)
    );
    let body = format!(
        "{}\n\nRecorded against `{}` as finding `{}`, under the node's `yidam:` key. The \
         finding's own words are the record's `detail`, so this commit carries what the check \
         said and composes nothing. Nothing else in the node was touched, and no claim was \
         re-tagged: a question this tool carried is not a claim the corpus makes, and it is no \
         longer counted as one.",
        e.detail.trim(),
        e.node,
        f.id
    );
    Some(Proposal {
        verb: Verb::Open,
        subject,
        body,
        check: e.check.clone(),
        node: e.node.clone(),
        detail: e.detail.clone(),
        changes: vec![Change::Write {
            path: e.node.clone(),
            content,
        }],
    })
}

/// The `open:` proposal recording what a reader said about a node, or `None` when the node
/// already holds this record or has no YAML to hold one (RFC-0088).
///
/// The same record [`open_proposal`] writes, with one difference that is the whole of the
/// tool: `words` came from the caller and not from a check. So the body says whose they are,
/// and the check is [`crate::findings::READER_DOUBT`], which no lint run reports and
/// `propose` never retires. Carriage holds as it does for a finding — the words are the
/// record's `detail` and the body's first paragraph, unaltered.
///
/// It lives here, beside the drafter it mirrors, because the subject and the wrapped body
/// are this module's and a second copy of either would drift.
pub fn doubt_proposal(head: &str, node: &str, words: &str, text: &str) -> Option<Proposal> {
    let check = crate::findings::READER_DOUBT;
    let f = crate::findings::Finding::open(check, words, head);
    let content = crate::findings::add(text, &f)?;
    let subject = doubt_subject(node, words);
    let body = format!(
        "{}\n\nRecorded against `{node}` as finding `{}`, under the node's `yidam:` key. These \
         are a reader's words, carried as they were given through the MCP `doubt` tool, and \
         the commit composes nothing. They say what a reader asked of this node at `{head}`. \
         They are not a claim the corpus makes and they establish nothing: no claim was \
         re-tagged, and nothing else in the node was touched. No tool closes this record. A \
         person answers it, with a `close:` commit that removes it.",
        words.trim(),
        f.id
    );
    Some(Proposal {
        verb: Verb::Open,
        subject,
        body,
        check: check.to_string(),
        node: node.to_string(),
        detail: words.trim().to_string(),
        changes: vec![Change::Write {
            path: node.to_string(),
            content,
        }],
    })
}

/// The subject a doubt's commit carries after `open: `, which is a function of the node and
/// the words alone — so the tool can say it for a doubt that is already recorded.
pub fn doubt_subject(node: &str, words: &str) -> String {
    let lead = "a reader asks: ";
    format!(
        "{} — {lead}{}",
        stem(node),
        subject_tail(words, stem(node).chars().count() + 9 + lead.chars().count())
    )
}

/// The `withdraw:` proposal for an uncited node past the corpus's declared threshold.
///
/// It removes the node and edits nothing else. A catalog entry does not list what cites it
/// (RFC-0053), so the citation leaves with the node.
pub fn withdraw_proposal(head: &str, e: &Eligible, threshold: usize) -> Option<Proposal> {
    let age = e.age.as_ref()?;
    if age.commits < threshold {
        return None;
    }
    let changes = vec![Change::Remove {
        path: e.node.clone(),
    }];
    let _ = head;
    let subject = format!(
        "{} — uncited for {} corpus commit(s)",
        stem(&e.node),
        age.commits
    );
    let body = format!(
        "{}\n\n`.yidam/config.toml` declares `[propose] withdraw_uncited_after = {threshold}`, \
         and this finding has held for {}. That declaration is what licenses the deletion: no \
         finding says a node should go, and this corpus said it about itself.\n\nNothing \
         replaces it. If that is wrong, the fix is an edge, and not this commit.",
        e.detail.trim(),
        age.commits
    );
    Some(Proposal {
        verb: Verb::Withdraw,
        subject,
        body,
        check: e.check.clone(),
        node: e.node.clone(),
        detail: e.detail.clone(),
        changes,
    })
}

/// A finding's words on one line, as [`Marked::text`] holds a paragraph, and without the full
/// stop an earlier release left out of the paragraph it wrote.
fn flat(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.trim_end_matches('.').to_string()
}

/// Why a node's question is closed: what became of the finding that raised it.
///
/// `close` measures a node against the gate, so blessing a finding closes its question. The
/// baseline is where this corpus answered it, and an entry past `expire_after` gates again and
/// opens it again (RFC-0020's amendment of 2026-12-23). So `lint` can still be reporting the
/// finding, and the commit says which of these it is (#2735).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// No check reports it.
    Gone,
    /// Its words are not reported, and other words of its check on the node are.
    ///
    /// That is a different finding, or this one changed: many findings name or count other
    /// nodes. Nothing here can tell which, so the commit says neither. `fails` is whether
    /// one of them fails the gate.
    Another { fails: bool },
    /// It is reported as an error, and the baseline holds it.
    Forgiven,
    /// It is reported below an error, so nothing fails on it.
    Quiet,
}

impl Closed {
    /// What became of the finding `f` records on `node`, which is not in `live`.
    pub fn of_record(
        checks: &[Check],
        live: &Live,
        node: &str,
        f: &crate::findings::Finding,
    ) -> Self {
        let asked = flat(&f.detail);
        Self::read(checks, live, &f.check, node, |v| {
            asked == flat(&v.detail) || v.subject().is_of(&f.detail)
        })
    }

    /// The same for a paragraph, which holds the finding's words among its own.
    pub fn of_paragraph(checks: &[Check], live: &Live, node: &str, m: &Marked) -> Self {
        let carried = reconstruct(m);
        Self::read(checks, live, &m.check, node, |v| {
            m.text.contains(&flat(&v.detail))
                || carried
                    .as_ref()
                    .is_some_and(|f| v.subject().is_of(&f.detail))
        })
    }

    /// `asked` is whether a finding is the one the question carried.
    ///
    /// A dated check is matched by node alone. It reports a node once, and its words count the
    /// commits since, so they are never the ones the question was opened with.
    fn read(
        checks: &[Check],
        live: &Live,
        check: &str,
        node: &str,
        asked: impl Fn(&Violation) -> bool,
    ) -> Self {
        let found: Vec<_> = checks
            .iter()
            .filter(|c| c.id == check)
            .flat_map(|c| c.violations.iter().map(move |v| (c, v)))
            .filter(|(_, v)| v.node == node)
            .collect();
        let mut same = found
            .iter()
            .filter(|(c, v)| c.escalation_eligible || asked(v))
            .peekable();
        match same.peek().is_some() {
            false if found.is_empty() => Self::Gone,
            false => Self::Another {
                fails: live.any(check, node),
            },
            true if same.any(|(c, v)| c.gates(v)) => Self::Forgiven,
            true => Self::Quiet,
        }
    }

    fn subject(self, node: &str, check: &str) -> String {
        let said = match self {
            Self::Gone => format!("the [{check}] finding this question carried is gone"),
            Self::Another { .. } => {
                format!("lint no longer reports this [{check}] finding in these words")
            }
            Self::Forgiven => format!("the baseline now forgives this [{check}] finding"),
            Self::Quiet => format!("this [{check}] finding no longer fails the gate"),
        };
        format!("{} — {said}", stem(node))
    }

    fn body(self, node: &str, check: &str) -> String {
        let still = format!(
            "`yidam lint` still reports the [{check}] finding this question carried at `{node}`"
        );
        match self {
            Self::Gone => format!(
                "The [{check}] finding this question carried is no longer reported at `{node}`."
            ),
            Self::Another { fails } => format!(
                "`yidam lint` no longer reports the [{check}] finding at `{node}` in the words \
                 this question carried. It reports a [{check}] finding there in other words, \
                 which may be the same one changed. {} [{check}] finding there fails the gate.",
                if fails { "A" } else { "No" }
            ),
            Self::Forgiven => format!(
                "{still}, and `.yidam/lint-baseline.yml` now forgives it. If its entry expires, \
                 `yidam propose` asks again."
            ),
            Self::Quiet => format!("{still}, below an error, so it no longer fails the gate."),
        }
    }
}

/// The `close:` proposal retiring one finding record.
///
/// Keyed by [`crate::findings::Finding::id`] rather than by a sentence, which is the whole
/// of what changed: the record survives an author rewriting every word of the node's prose,
/// and the paragraph did not.
///
/// It says what it is doing and what it is not, exactly as its predecessor did: the finding
/// stopped gating, which is not the same event as somebody answering the question.
pub fn close_record_proposal(
    node: &str,
    text: &str,
    f: &crate::findings::Finding,
    why: Closed,
) -> Option<Proposal> {
    let content = crate::findings::remove(text, &f.id)?;
    Some(Proposal {
        verb: Verb::Close,
        subject: why.subject(node, &f.check),
        body: format!(
            "{}\n\n{} Removing finding `{}` retires the question `yidam propose` opened. It \
             does not decide that the question was answered, and it never touches prose a person \
             wrote.",
            f.detail,
            why.body(node, &f.check),
            f.id
        ),
        check: f.check.clone(),
        node: node.to_string(),
        detail: f.detail.clone(),
        changes: vec![Change::Write {
            path: node.to_string(),
            content,
        }],
    })
}

/// The `close:` proposal retiring one paragraph an earlier release wrote.
///
/// **Legacy.** Questions are recorded structurally now — see [`close_record_proposal`] — and
/// this path exists so that a corpus carrying paragraphs from before that can still have them
/// retired. Removing it would strand every question opened by a released binary in the file
/// it was written into, closable by nothing.
///
/// It says what it is doing and what it is not: the finding stopped gating, which is
/// not the same event as somebody answering the question. Conflating them would be this
/// command deciding a question is settled, which is the resolution event Article V confines
/// to a sangha.
pub fn close_proposal(node: &str, text: &str, m: &Marked, why: Closed) -> Proposal {
    let body = format!(
        "{}\n\n{} Removing the paragraph retires the question `yidam propose` opened. It does \
         not decide that the question was answered, and it never touches prose a person wrote.",
        m.text,
        why.body(node, &m.check)
    );
    Proposal {
        verb: Verb::Close,
        subject: why.subject(node, &m.check),
        body,
        check: m.check.clone(),
        node: node.to_string(),
        detail: m.text.clone(),
        changes: vec![Change::Write {
            path: node.to_string(),
            content: strip(text, m),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::lint::model::Severity;

    fn aged(node: &str, detail: &str, commits: usize) -> Violation {
        Violation {
            node: node.into(),
            detail: detail.into(),
            severity: None,
            span_scope: None,
            fix: Vec::new(),
            about: None,
            phrase: None,
            age: Some(Age {
                sha: "abc1234".into(),
                ts: 1_700_000_000,
                commits,
            }),
        }
    }

    fn check(id: &'static str, violations: Vec<Violation>) -> Check {
        Check::unregistered(id, "T", Severity::Error, "r", violations)
    }

    /// Take in a finding that says `words` and names nothing it measured.
    fn insert(live: &mut Live, check: &str, node: &str, words: &str, clocked: bool) {
        let subject = Violation::new(node, words).subject();
        live.insert(check, node, (words, &subject), clocked);
    }

    const NODE: &str = "class: concept\nlabel: Low flow\ndescription: |\n  \
                        A statistic of the low end of the record. [verified]\n\n  \
                        It is only as meaningful as the record beneath it. [inference]\nproperties:\n  \
                        claim_tag: verified\nlinks:\n  - target: ../concept.ont.yml\n    \
                        relationship: instance-of\n";

    /// RFC-0088: a reader's words reach the commit as they were given, and the record says
    /// whose they are by its check name.
    #[test]
    fn a_doubt_carries_the_readers_words_and_names_them_as_a_readers() {
        let words = "The record is thirty years, but the statistic needs fifty.";
        let node = ".yidam/corpus/concept/low-flow.yml";
        let p = doubt_proposal("abc1234", node, words, NODE).expect("the node takes a record");

        assert_eq!(p.verb, Verb::Open);
        assert_eq!(p.check, crate::findings::READER_DOUBT);
        assert!(p.carries(), "the body holds the words verbatim");
        assert!(
            p.subject.starts_with("low-flow — a reader asks: "),
            "{}",
            p.subject
        );
        assert!(
            format!("open: {}", p.subject).chars().count() <= 72,
            "{}",
            p.subject
        );
        let Change::Write { path, content } = &p.changes[0] else {
            panic!("a doubt writes")
        };
        assert_eq!(path, node);
        let found = crate::findings::parse(content);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].detail, words);
        assert_eq!(found[0].standing, "open");
        assert_eq!(
            crate::claims::count_in_node(content, &[]),
            crate::claims::count_in_node(NODE, &[]),
            "a doubt is not a claim the corpus makes"
        );
        // Asked twice, it is one record: the id is the check and the words.
        assert!(doubt_proposal("def5678", node, words, content).is_none());
    }

    #[test]
    fn only_gating_findings_are_eligible() {
        let checks = vec![check(
            "orphan-in",
            vec![
                aged("a.yml", "nothing links to this node", 200),
                aged("a.yml", "another the baseline forgives", 200),
                aged("b.yml", "nothing links to this node", 3),
            ],
        )];
        let mut live = Live::default();
        insert(
            &mut live,
            "orphan-in",
            "a.yml",
            "nothing links to this node",
            false,
        );
        let e = eligible(&checks, &live);
        assert_eq!(
            e.len(),
            1,
            "a finding the baseline forgives is not proposed about"
        );
        assert_eq!(e[0].node, "a.yml");
        assert_eq!(e[0].detail, "nothing links to this node");
    }

    /// The words decide, with or without the full stop a paragraph lost. Where the clock or a
    /// person changed them, the check and the node do.
    #[test]
    fn a_question_is_live_by_its_findings_words() {
        let f = |said: &str| crate::findings::Finding::open("x", said, "abc1234");
        let mut live = Live::default();
        insert(&mut live, "x", "a.yml", "It says so.", false);
        assert!(live.holds_record("a.yml", &f("It says so.")));
        assert!(live.holds_record("a.yml", &f("It says so")));
        assert!(!live.holds_record("a.yml", &f("It says other")));
        assert!(!live.holds_record("b.yml", &f("It says so.")));
        let mut edited = f("It says so.");
        edited.detail = "I looked".into();
        assert!(live.holds_record("a.yml", &edited));
        assert!(!live.holds_record("b.yml", &edited));
        insert(&mut live, "x", "b.yml", "9 commit(s)", true);
        assert!(live.holds_record("b.yml", &f("2 commit(s)")));
    }

    /// Withdrawal reads the check and not the gate: a corpus may declare that an uncited
    /// node is over-collection without declaring that it should fail the build.
    #[test]
    fn withdrawal_candidates_do_not_depend_on_the_gate() {
        let checks = vec![check(
            "orphan-in",
            vec![aged("a.yml", "nothing links to this node", 500)],
        )];
        assert_eq!(eligible(&checks, &Live::default()).len(), 0);
        assert_eq!(uncited(&checks).len(), 1);
    }

    /// A finding with no clock cannot be withdrawn on a residence threshold, because there
    /// is nothing for the threshold to read.
    #[test]
    fn an_undated_orphan_is_not_a_withdrawal_candidate() {
        let checks = vec![check(
            "orphan-in",
            vec![Violation::new("a.yml", "nothing links to this node")],
        )];
        assert!(uncited(&checks).is_empty());
    }

    /// A paragraph as a released binary actually wrote one.
    ///
    /// A literal fixture, not one this crate composes: the machinery that wrote these is
    /// gone, and the point of what remains is to read what is already in derived corpora.
    /// Building the fixture from surviving helpers would test the helpers against
    /// themselves.
    fn legacy(check: &str, detail: &str) -> String {
        NODE.replace(
            "properties:",
            &format!(
                "\n  {MARKER}8d35441 [{check}] — {detail}. What follows from that is\n  \
                 unresolved here: `yidam propose` carries findings into the corpus and does\n  \
                 not answer them. [open]\nproperties:"
            ),
        )
    }

    #[test]
    fn a_legacy_paragraph_is_found_and_removed_and_leaves_the_node_as_it_was() {
        let with = legacy("orphan-in", "nothing links to this node");
        let found = marked(&with);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].check, "orphan-in");
        assert!(found[0].text.contains("nothing links to this node"));
        assert_eq!(strip(&with, &found[0]), NODE, "the round trip is exact");
    }

    /// Prose a person wrote is not this command's to remove, however much it looks like a
    /// question.
    #[test]
    fn an_unmarked_question_is_not_matched() {
        let node = NODE.replace(
            "[inference]",
            "[inference]\n\n  Whether this belongs here is unresolved. [open]",
        );
        assert!(marked(&node).is_empty());
    }

    #[test]
    fn two_legacy_paragraphs_are_found_separately() {
        let one = legacy("orphan-in", "first finding");
        let two = one.replace(
            "properties:",
            &format!("\n  {MARKER}bbb2222 [dangling-edge] — second finding. [open]\nproperties:"),
        );
        let found = marked(&two);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].check, "orphan-in");
        assert_eq!(found[1].check, "dangling-edge");
        // Removing the second restores the first exactly.
        assert_eq!(strip(&two, &found[1]), one);
    }

    /// A question is about one finding, so what became of another on its node is not what the
    /// commit says (#2735). Both forms a question is held in are read.
    #[test]
    fn what_became_of_a_finding_is_read_from_its_own_words() {
        let said = |detail: &str| check("dangling-edge", vec![Violation::new("a.yml", detail)]);
        let read = |checks: &[Check], detail: &str| {
            let f = crate::findings::Finding::open("dangling-edge", detail, "abc1234");
            let m = marked(&legacy("dangling-edge", detail)).remove(0);
            let live = Live::default();
            let of = Closed::of_record(checks, &live, "a.yml", &f);
            assert_eq!(of, Closed::of_paragraph(checks, &live, "a.yml", &m));
            of
        };
        let mut quiet = said("no b.yml");
        quiet.severity = Severity::Warn;
        assert_eq!(read(&[], "no b.yml"), Closed::Gone);
        assert_eq!(read(&[said("no b.yml")], "no b.yml"), Closed::Forgiven);
        assert_eq!(read(&[quiet], "no b.yml"), Closed::Quiet);
        assert_eq!(
            read(&[said("no a.yml")], "no b.yml"),
            Closed::Another { fails: false }
        );
    }

    /// An orphan's words count the commits it has stood for, so they change at every one.
    #[test]
    fn a_dated_finding_is_the_same_one_at_a_later_age() {
        let checks = [check("orphan-in", vec![aged("a.yml", "uncited, 9 commit(s)", 9)]).dated()];
        let f = crate::findings::Finding::open("orphan-in", "uncited, 2 commit(s)", "abc1234");
        let of = Closed::of_record(&checks, &Live::default(), "a.yml", &f);
        assert_eq!(of, Closed::Forgiven);
    }

    #[test]
    fn a_subject_is_cut_on_a_word_boundary() {
        let long = "nothing links to this node and the sentence continues well past the room a subject line has";
        let tail = subject_tail(long, 20);
        assert!(tail.ends_with('…'));
        assert!(!tail.contains("  "));
        assert!(tail.chars().count() <= 72 - 20);
        assert!(long.starts_with(tail.trim_end_matches('…').trim_end()));
    }

    #[test]
    fn stems_drop_the_directory_and_the_extension() {
        assert_eq!(stem(".yidam/corpus/concept/low-flow.yml"), "low-flow");
        assert_eq!(stem(".yidam/catalog/usgs-nwis.md"), "usgs-nwis");
    }
}
