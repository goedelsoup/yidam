//! Counting the evidence markers in a node.
//!
//! Distinct from `yidam_core::corpus::extract_claims`, which parses whole *claims* —
//! line-oriented, one tag per line, returning the claim text. This counts *markers*
//! wherever they appear, which is a different question with a different answer.
//!
//! Properties are included because the corpus routinely records absence there rather than
//! in prose: `estimate: "[open] — not computed"` is a live open claim that a
//! description-only count misses entirely.
//!
//! Markers are matched as exact bracketed tokens. That is deliberately narrow — corpus
//! prose is dense with markdown links, and a looser match would read `[open questions](…)`
//! as an open claim. Even exact tokens can be Markdown link labels.
//!
//! # A mention is not a claim
//!
//! Exact was not narrow enough. A node that *discusses* the evidence vocabulary — a sentence
//! saying a claim is not verified, with the token in backticks as code — was counted as
//! carrying that claim. The count was correct about the bytes and wrong about the corpus.
//!
//! This is not a hypothetical for any corpus whose subject touches its own evidentiary
//! apparatus, and such a node has good reason to name the tags and no way to do so without
//! being counted. Reported from a derived repository where `yidam status` published **1
//! verified claim against a true 0** for four commits, inside a `REGEN` block in `README.md`
//! — which no human writes and everyone therefore trusts. It was found because a reader
//! happened to hold an expectation about the number, not by any check.
//!
//! The frozen MCP contract already described the predicate this way — "the body contains an
//! `[open]` **claim**" — so telling a mention from a claim is agreeing with words the
//! contract already promised rather than changing them. What it did **not** say was how, and
//! that gap is where this went wrong once already.
//!
//! ## The typographic rule, and why it is gone
//!
//! The first answer was that a tag in backticks is a mention. Inline code is markdown's
//! conventional signal for mention-rather-than-use, it costs a corpus nothing to say what it
//! means, and it is wrong.
//!
//! Measured against a mature derived corpus — 99 nodes, ~800 tagged claims — it moved that
//! repository's own generated self-description:
//!
//! | | before | after |
//! |---|---:|---:|
//! | open questions, on the README | 72 | **26** |
//! | counted `[open]` claims | **227** | **43** |
//!
//! Because of how tags are actually written: of that corpus's 230 `[open]` tags, **184 are
//! backticked and they are claims**. An open question is written mid-sentence with the token
//! set off from the prose around it — *"Whether the money and the vote are connected is
//! `[open]`"* — while `[verified]` terminates a sentence of fact and reads fine bare, at 4%
//! backticked. The asymmetry is not one repository's house style; it follows from what each
//! tag is for.
//!
//! So the rule made a corpus **understate its open questions fivefold**, in a generated
//! block, on its front page, with no diagnostic. That is the flattering direction, and it is
//! the one direction this vocabulary exists to prevent: anything computing a publication
//! permission from the weakest tag in a supporting chain would promote blocks that should not
//! travel. A derived repository implemented the same rule, measured it, and threw it out.
//!
//! ## Grammar instead
//!
//! [`is_narrated`] decides, on three shapes and no others — a plural or possessive, a
//! past-tense reporting verb, or a negation. Two candidate arms were cut *by measurement*
//! downstream (copulas, and the present tense), and the reasons are recorded there.
//!
//! The rule is written into `yidam/sdks/parity/mcp/tools.json` with the three arms it
//! serves, because a contract that freezes which arms exist and leaves *what counts as a
//! claim* unsaid lets two conforming implementations disagree fivefold — which is what
//! happened.
//!
//! The opposite failure is left to `lint`. A tag with its citation folded inside the
//! brackets — `[verified — <source>]` — matches no token and is counted as *nothing*, just
//! as silently; a reader who writes that has plainly intended a tag. Counting it would
//! guess, so `claim-tag-malformed` reports it instead.
//!
//! # And a node may say so structurally
//!
//! A bracketed token in serialized text is a property of a node's *serialization*, not of
//! the node. A corpus whose evidence markers are structured — `claim_tag: open` in a
//! property, because it has a typed claim vocabulary and stores the tag rather than prose
//! about the tag — was invisible to every count here.
//!
//! Measured, by a consumer running the real binary over its own mirror: `open-questions`
//! returned **2 nodes against that repository's own count of 26**. Not a rounding
//! difference. The other 24 were open, said so in a machine-readable field, and were
//! counted as nothing. It closed the gap by serializing `claim_tag: "[open]"` — a data-model
//! decision made to satisfy a `contains()` call, with every reader normalizing it back.
//!
//! So a class may now declare which of its properties carry an evidence tag, and a value in
//! one of those is read as the tag it is. The text scan stays, for prose-authored corpora
//! and for the markers that legitimately live in a sentence.
//!
//! **The ontology declares it and no key name is blessed.** Matching a bare `open` under any
//! key would read `status: open` on a ballot measure as an open claim, which is a false
//! positive a corpus cannot opt out of. A declared field has none: the corpus said which
//! field it is.
//!
//! # Where the rest is
//!
//! This file counts: the tokens, the grammar that tells a mention from a claim, and a node's
//! tally. The other questions asked of the same text each have a module, re-exported here:
//!
//! - `tags`: what a bracket spells, and where the brackets with a detail are.
//! - `fields`: the properties a class declares `type: claim`, and the values held in them.
//! - `edges`: an edge's standing, and the masks that keep its tags out of the node's prose.
//! - `statement`: where the sentence around a tag begins and ends.
//! - `place`: where in the node a declared value is written.
//! - `serve`: the claims themselves, each with its statement and standing.
//! - `open`: which nodes carry an open claim, and which of those are still owed.

mod edges;
pub(crate) use edges::count_edges_of;
mod fields;
mod open;
mod place;
mod serve;
mod statement;
mod tags;

pub use edges::{
    bare_standing, count_in_edges, edge_claims, edge_claims_of, node_standing, standing_rank,
    WEAKEST_FIRST,
};
pub(crate) use edges::{
    link_tag_spellings, mask_links, mask_links_and_records, mask_outside_links,
};
#[cfg(test)]
pub use fields::count_structural;
pub(crate) use fields::declared_claim_fields;
pub use fields::{entry_field, undeclared_structural_tags, ClaimFields, CLAIM_PROPERTY_TYPE};
pub(crate) use open::unanswerable_misuses;
pub use open::{has_open_claim, is_question_node, owes, Terminal};
#[cfg(test)]
pub use open::{open_claim_state, open_claims, OpenClaimState};
pub use serve::{claims_in_node, ClaimScope, ServedClaim};
pub(crate) use statement::collapse_whitespace;
pub(crate) use tags::{
    detail_tags, narrowing_detail, tags_as_link_labels, unanswerable_misuse, UnanswerableMisuse,
};
use tags::{has_word, tag_from_inner};
pub use tags::{parse_tag, tag_of, UNANSWERABLE_REASONS};

/// How much of a node is measured against how much is supposed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClaimCounts {
    pub verified: usize,
    pub inference: usize,
    pub open: usize,
}

impl ClaimCounts {
    pub fn total(&self) -> usize {
        self.verified + self.inference + self.open
    }

    pub fn add(&mut self, other: Self) {
        self.verified += other.verified;
        self.inference += other.inference;
        self.open += other.open;
    }

    /// Compact rendering for an index cell: `12v / 3i / 1o`, or `—` when untagged.
    pub fn cell(&self) -> String {
        if self.total() == 0 {
            return "—".to_string();
        }
        format!("{}v / {}i / {}o", self.verified, self.inference, self.open)
    }
}

/// The tokens defined by `prelude/guidelines/agent-conduct.md`.
pub const VERIFIED: &str = "[verified]";
pub const INFERENCE: &str = "[inference]";
pub const OPEN: &str = "[open]";

/// The three tags, their bare spellings, and what each means.
///
/// **The prose stays.** `prelude/guidelines/agent-conduct.md` carries the *reasoning* —
/// which is what makes the vocabulary arguable and revisable — and this carries the
/// *content*, which is what makes it cheap for an agent to obey without holding a document
/// in context. Neither is a substitute for the other.
///
/// The glosses are the one piece of prose duplicated from that file, so they are pinned to
/// it by test rather than trusted: `agent_conduct_defines_exactly_these_tags` asserts the
/// document names these three and no fourth. Parsing it at runtime was the alternative and
/// is worse — it would make a tool's answer depend on a vendored file that may be absent.
pub const TAG_MEANINGS: [(&str, &str, &str); 3] = [
    (
        "verified",
        VERIFIED,
        "supported by a committed primary source linked from this node or its catalog entry",
    ),
    (
        "inference",
        INFERENCE,
        "a reasonable conclusion drawn from verified facts; not directly witnessed",
    ),
    (
        "open",
        OPEN,
        "a live question; the answer is unknown, contested, or under investigation",
    ),
];

/// Every marker in a node: prose and structure both.
///
/// A structural tag whose value already carries brackets is counted once, not twice — the
/// text scan would otherwise see the same tag in the serialized bytes. That is the case a
/// corpus lands in after reshaping its data to satisfy the old scan, which is most of the
/// corpora this feature exists for.
pub fn count_in_node(text: &str, fields: &[String]) -> ClaimCounts {
    // See [`claims_in_node`]: the edges' tags are the edges', and [`count_in_edges`] is the
    // tally that owns them. A finding record's words are not the node's either.
    count_in_masked_node(&mask_links_and_records(text), text, fields)
}

/// [`count_in_node`] with the finding records left in: what a scanner that did not skip the
/// `yidam:` block would count.
///
/// **For `doubt`'s measurement and nothing else** (RFC-0088 §4). `doubt` refuses words that
/// would move a count, by measuring the node before and after. Since #2360 no scanner reads the
/// block, so measured with [`count_in_node`] nothing would ever move and the refusal would be
/// dead code that still looked like a guard. Measured with this, it holds whether or not every
/// scanner goes on skipping the block.
pub(crate) fn count_in_node_reading_records(text: &str, fields: &[String]) -> ClaimCounts {
    count_in_masked_node(&edges::claim_prose(text, false), text, fields)
}

/// The tally of a node whose prose pass reads `masked` and whose structural pass reads `text`.
fn count_in_masked_node(masked: &str, text: &str, fields: &[String]) -> ClaimCounts {
    let counts = count_in_source(masked);
    let (structural, bracketed) = fields::structural_counts(text, fields);
    combine(counts, structural, bracketed)
}

/// The claims a node makes, under the properties its class declares `type: claim`.
///
/// **The one count both forms of `corpus-index` print** (#3271), and the one `status` adds up,
/// through [`status_counts`]. The table scanned the prose alone while the JSON read the declared
/// properties too, so one node of an example read `2v / 0i / 1o` in one and 2 / 0 / 2 in the
/// other. It takes the node and the whole ontology, so a caller has no class to look up for
/// itself and no second way to ask.
///
/// A node whose class has no class file, or that does not parse, is counted by its prose.
pub(crate) fn node_claims(node: &crate::corpus::Node, fields: &ClaimFields) -> ClaimCounts {
    let class = node.inst.class.as_deref().unwrap_or_default();
    Reading::of(node, fields.for_class(class)).counts
}

/// Status needs both answers. Share the masked prose and structural parse,
/// keeping finding records in the open predicate alone.
pub(crate) fn status_counts(node: &crate::corpus::Node, fields: &[String]) -> (bool, ClaimCounts) {
    let label = node.inst.label.as_deref().unwrap_or_default();
    let read = Reading::of(node, fields);
    let open = open::open_in(label, &node.text, &read.masked, || read.structural_open);
    (open, read.counts)
}

/// One reading of a parsed node: its prose with everything masked that is not the node's, and
/// its tally over that prose and its declared properties.
struct Reading {
    masked: String,
    structural_open: bool,
    counts: ClaimCounts,
}

impl Reading {
    fn of(node: &crate::corpus::Node, fields: &[String]) -> Self {
        let masked = crate::markdown::mask_fenced(&mask_links_and_records(&node.text));
        let (structural, bracketed) = fields::node_counts(node, fields);
        let mut prose = ClaimCounts::default();
        tally(&masked, &mut prose);
        Self {
            masked,
            structural_open: structural.open > 0,
            counts: combine(prose, structural, bracketed),
        }
    }
}

fn combine(
    mut counts: ClaimCounts,
    structural: ClaimCounts,
    bracketed: ClaimCounts,
) -> ClaimCounts {
    counts.add(structural);
    // Subtract what both passes saw.
    counts.verified -= bracketed.verified.min(counts.verified);
    counts.inference -= bracketed.inference.min(counts.inference);
    counts.open -= bracketed.open.min(counts.open);
    counts
}

/// Past-tense transitive reporting verbs. A tag that is the object of one is being reported,
/// not made: *"an earlier version said they were `[open]`"*.
///
/// **Past tense only, and no copulas.** Both cuts are measurements, not taste. `carries` and
/// `records` are the corpus *applying* a tag — "this node now carries `[open]`" asserts it —
/// and reading the present tense as narration produced three false positives. `was`, `were`,
/// `remains` and `held` produced five more, every one a live claim: *"Why the appointment was
/// made is `[open]`"*. All eight were in the promoting direction.
const REPORTING_VERBS: &[&str] = &[
    "carried", "said", "stated", "called", "wrote", "written", "tagged", "marked", "read",
];

/// Negations. The sentence denies the tag rather than applying it.
///
/// `no`, `nobody` and `nothing` are here for the same reason `written` is on the verb list:
/// English negates with more than the word `not`, and a rule that reads *"this claim is not
/// `[verified]`"* but not *"no claim here is `[verified]`"* has not implemented the arm it
/// claims to. They are completions of one shape, not extra shapes.
const NEGATIONS: &[&str] = &["not", "never", "no", "nobody", "nothing", "none", "neither"];

/// How far back a narrating construction may sit. Measured downstream at ~18 characters;
/// beyond that the verb belongs to a different clause.
const NARRATION_WINDOW: usize = 18;

/// The clause immediately before `start`, lowercased, at most [`NARRATION_WINDOW`] chars.
///
/// Stops at a clause boundary, which is what keeps *"does not assert either figure as the
/// reconciled one. `[open]`"* from reading as a negation: the `not` is in the sentence
/// before, and narration does not reach across a full stop.
fn preceding_clause(text: &str, start: usize) -> String {
    let head = &text[..start];
    let from = head
        .char_indices()
        .rev()
        .take(NARRATION_WINDOW)
        .last()
        .map_or(0, |(i, _)| i);
    let tail = &head[from..];
    match tail.rfind(['.', ';', ':', '\n', '!', '?', ',']) {
        Some(i) => tail[i + 1..].to_lowercase(),
        None => tail.to_lowercase(),
    }
}

/// Metalinguistic nouns. A tag immediately followed by one is being named: *"the `[open]`
/// tag marks an unanswered claim"*, *"a `[verified]` claim about provenance"*.
///
/// A determiner *before* the tag was tried first and cut. It reads correctly on the corpus
/// that motivated this — seven occurrences, seven mentions — but only because that corpus
/// happens never to write *"A [verified] fact"*, which is an ordinary assertion the arm
/// killed. Being right on one corpus and wrong on plausible prose is how a word list starts
/// getting tuned; the noun is the part that actually carries the naming.
const NAMING_NOUNS: &[&str] = &[
    "tag", "tags", "claim", "claims", "marker", "markers", "token", "tokens",
];

/// Whether the word immediately after the tag names it rather than being described by it.
fn followed_by_naming_noun(after: &str) -> bool {
    let word: String = after
        .trim_start_matches('`')
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .collect();
    NAMING_NOUNS.contains(&word.to_lowercase().as_str())
}

/// Whether the tag occupying `start..end` is being named rather than asserted.
///
/// Grammar, not typography. The typographic rule this replaced — a tag in backticks is a
/// mention — was measured against a mature corpus and failed in the one direction the
/// evidence vocabulary exists to prevent: 80% of that corpus's `[open]` tags are backticked
/// and are claims, because an open question is usually written mid-sentence with the token
/// set off from the prose (*"Whether the money and the vote are connected is `[open]`"*),
/// while `[verified]` terminates a sentence of fact and reads fine bare. Applying it made a
/// repository understate its open questions fivefold, on its front page, with no diagnostic.
///
/// Four shapes and no others:
fn is_narrated(text: &str, start: usize, end: usize) -> bool {
    if tags::is_link_label(text, end) {
        return true;
    }

    // 1. Pluralised — the tag is a noun being counted, not a tag being made.
    //    "Two of those three `[open]`s are closed."
    let after = text[end..].trim_start_matches('`');
    if after.starts_with('s') || after.starts_with("'s") || after.starts_with('\u{2019}') {
        return true;
    }

    // 2. Named by the noun that follows it — "the `[open]` tag", "a `[verified]` claim".
    if followed_by_naming_noun(after) {
        return true;
    }

    let clause = preceding_clause(text, start);

    // 3. Object of a past-tense reporting verb.
    if REPORTING_VERBS.iter().any(|v| has_word(&clause, v)) {
        return true;
    }

    // 4. Negated — the sentence denies the tag rather than applying it. "This claim is not
    //    `[verified]`" and "The three-fifths requirement is no longer `[open]`" are the two
    //    forms seen in a real corpus. This arm is not in the downstream rule; without it,
    //    dropping the typographic rule reintroduces the defect that motivated it, and does so
    //    on `[verified]`, where over-counting is the unsafe direction.
    NEGATIONS.iter().any(|n| has_word(&clause, n)) || clause.contains("no longer")
}

/// Occurrences of `tag` in `text` that are asserted rather than named.
fn count_tag(text: &str, tag: &str) -> usize {
    text.match_indices(tag)
        .filter(|(i, _)| !is_narrated(text, *i, i + tag.len()))
        .count()
}

/// Scoped tags in `text`, by standing — a second pass over the same bytes.
///
/// **It cannot double-count the bare tokens.** `count_tag` matches the literal `[verified]`, and
/// a scoped tag's bracket holds a qualifier after the standing, so no span is seen by both.
///
/// The mention arms are [`is_narrated`]'s, applied to the whole bracket. That is the load-bearing
/// reuse: a scoped tag can be named rather than asserted just as a bare one can — *"we write
/// `[verified — as proposed]` when the bill has not passed"* — and this module's history is a
/// counter that published claims nobody made. A second set of arms here would be a second answer
/// to whether a sentence asserts a thing.
fn count_scoped(text: &str) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    for tag in detail_tags(text) {
        let Some(parsed) = tag_from_inner(&tag.inner) else {
            continue;
        };
        if parsed.qualifier.is_none() || is_narrated(text, tag.start, tag.end + 1) {
            continue;
        }
        match parsed.standing {
            VERIFIED => counts.verified += 1,
            INFERENCE => counts.inference += 1,
            _ => counts.open += 1,
        }
    }
    counts
}

/// Whether the tag occupying `start..=end` of a node's **raw** text is a claim.
///
/// The counter's answer, asked over the text the counter reads. `claim-tag-malformed` has to ask
/// it that way rather than working it out for itself: the check masks inline code and the counter
/// does not, and `narrowing_detail` gives different answers to the two. Measured on the corpora,
/// three tags of the shape ``[verified — `crates/x`, as introduced]`` were **neither reported nor
/// counted** — the check saw a blanked span and read `as` as a narrowing head, the counter saw the
/// code span and did not. A tag that is silently neither is the exact failure this check exists to
/// prevent, so the question is asked once, here.
///
/// Both maskers in [`crate::markdown`] preserve byte offsets, so a span found in either view
/// indexes the raw text and this one.
pub(crate) fn is_scoped_claim(text: &str, start: usize, end: usize) -> bool {
    let masked = crate::markdown::mask_fenced(text);
    if end >= masked.len() || !masked.is_char_boundary(start) || !masked.is_char_boundary(end + 1) {
        return false;
    }
    let inner = match masked[start..=end].strip_prefix('[') {
        Some(rest) => match rest.strip_suffix(']') {
            Some(i) => i,
            None => return false,
        },
        None => return false,
    };
    tag_from_inner(&collapse_whitespace(inner)).is_some_and(|t| t.qualifier.is_some())
        && !is_narrated(&masked, start, end + 1)
}

fn tally(text: &str, counts: &mut ClaimCounts) {
    counts.verified += count_tag(text, VERIFIED);
    counts.inference += count_tag(text, INFERENCE);
    counts.open += count_tag(text, OPEN);
    counts.add(count_scoped(text));
}

/// Count markers in a whole instance file.
///
/// Reads the raw YAML rather than the parsed struct so that markers in property values are
/// seen regardless of how the property is shaped — the corpus puts them in scalars, lists,
/// and nested maps, and a typed walk would have to anticipate each.
///
/// # An **instance** file, and that is a decision (#603)
///
/// Every caller that *counts* — `yidam status`, `corpus`, `verified-unsourced` — passes a node.
/// A class file is not counted, and until #603 that was an accident: `claim-tag-malformed` took
/// `&[Node]` because the check was written for nodes, `yidam status` counts what nodes say, and
/// nobody had asked whether a class's own prose was in scope. A reader downstream could only
/// find the boundary by porting the matcher and noticing which files had to be excluded for the
/// numbers to agree. The one caller that passes a class — `class-claim-uncounted` — reports the
/// number and adds it to nothing, which is the distinction this section is about.
///
/// The scan widened; the count did not. **Measured before deciding**: taking this rule to the
/// 26 class files this repository tracks finds 6 tags in 2 of the 4 example corpora
/// (`examples/incidents/…/remediation.ont.yml`, `examples/journalism/…/finding.ont.yml`), and
/// all six are a class explaining its own vocabulary — *"`[verified]` means somebody confirmed
/// the change shipped and held"*. They survive [`is_narrated`] because it is past-tense-only
/// and the word after every one of them is "means". Widening the counter would therefore
/// publish six claims nobody made, on a front page, which is the failure mode this module's
/// header opens with in the other direction.
///
/// Article V is the reason it stays that way rather than being tuned until it works. A claim
/// is "a statement in a node, held at a standing", and whether a sentence asserts a thing is
/// left with the synthesizer and explicitly *not* delegated to a checker. So the boundary is
/// reported instead of moved: `class-claim-uncounted` shows the tags a class file asserts, at
/// `Info`, gating on nothing.
pub fn count_in_source(text: &str) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    tally(&crate::markdown::mask_fenced(text), &mut counts);
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_status_agrees_with_the_individual_claim_readers() {
        for (text, field) in [
            ("description: '[open] one'\n", "standing"),
            ("standing: '[verified]'\n", "standing"),
            ("standing: open\n", "standing"),
            ("standing: [", "standing"),
            ("links:\n  - claim_tag: open\n", "claim_tag"),
            (
                "description: '[open — unanswerable: superseded] text'\n",
                "standing",
            ),
            (
                "standing: open\nproperties: {standing: [verified, inference]}\n",
                "standing",
            ),
            (
                "properties: {effects: [{tag: open}, {tag: ['[verified]', inference]}]}\n",
                "effects[].tag",
            ),
            ("label: open\n", "label"),
            ("links: invalid\nproperties: {standing: open}\n", "standing"),
            (
                "standing: '<!-- REGEN: yidam signal x -->open<!-- /REGEN -->'\n",
                "standing",
            ),
        ] {
            for prefix in ["", "label: '? question'\n"] {
                let node =
                    crate::corpus::Node::parse("x.yml".into(), "x.yml", format!("{prefix}{text}"));
                let label = node.inst.label.as_deref().unwrap_or_default();
                let fields = [field.to_owned()];
                assert_eq!(
                    status_counts(&node, &fields),
                    (
                        has_open_claim(label, &node.text, &fields),
                        count_in_node(&node.text, &fields)
                    ),
                    "{}",
                    node.text
                );
            }
        }
    }

    /// The arms that keep this module from publishing claims nobody made, on a scoped tag.
    ///
    /// Written as a **parity** assertion rather than a list of expected zeroes. What has to hold
    /// is that a qualified tag is narrated exactly when the same sentence with a bare tag is —
    /// that is the whole point of routing it through [`is_narrated`] instead of writing a second
    /// set of arms. Asserting zeroes instead once had this test demanding that *"We write
    /// `[verified — as proposed]` when the bill has not passed"* be a mention, which no arm
    /// claims: the negation is after the tag, not in the clause before it, and a bare
    /// `[verified]` counts there too. That is a gap in the arms, shared by both spellings, and
    /// not something this change should quietly close on one of them.
    #[test]
    fn a_qualified_tag_is_narrated_exactly_when_a_bare_one_is() {
        for frame in [
            "We write TAG when the bill has not passed.",
            "The TAG tag says less than it looks like.",
            "An earlier draft said the section was TAG.",
            "Two of those three TAGs are closed.",
            "This section is not TAG; nobody has read it.",
            "The base is TAG and the schedule holds.",
        ] {
            let bare = count_in_source(&frame.replace("TAG", "`[verified]`")).total();
            let scoped =
                count_in_source(&frame.replace("TAG", "`[verified — as proposed]`")).total();
            assert_eq!(bare, scoped, "{frame:?} — bare {bare}, qualified {scoped}");
        }
        // And at least one of those frames is a mention and one is a claim, so the parity above
        // is not the parity of two zeroes.
        assert_eq!(
            count_in_source(
                "The TAG tag says less."
                    .replace("TAG", "`[verified — as proposed]`")
                    .as_str()
            )
            .total(),
            0
        );
        assert_eq!(
            count_in_source("The base is `[verified — as proposed]` and the schedule holds.")
                .total(),
            1
        );
    }

    /// A qualified structural value counts once, not once per pass.
    #[test]
    fn a_qualified_structural_value_is_not_counted_twice() {
        let yaml = "properties:\n  status: \"[verified — as proposed]\"\n";
        let fields = vec!["status".to_string()];
        let c = count_in_node(yaml, &fields);
        assert_eq!((c.verified, c.total()), (1, 1), "{c:?}");
        let served = claims_in_node(yaml, &fields);
        assert_eq!(served.len(), 1, "{served:?}");
        assert_eq!(served[0].qualifier.as_deref(), Some("as proposed"));
        assert_eq!(served[0].property.as_deref(), Some("status"));
    }

    #[test]
    fn counts_each_marker_in_prose() {
        let c = count_in_source("A [verified] and a [inference] and an [open].");
        assert_eq!(c.verified, 1);
        assert_eq!(c.inference, 1);
        assert_eq!(c.open, 1);
        assert_eq!(c.total(), 3);
    }

    #[test]
    fn counts_markers_in_property_values() {
        // The single most load-bearing open claim in a real corpus lives here, not in prose.
        let yaml =
            "description: no markers here\nproperties:\n  estimate: \"[open] — not computed\"\n";
        assert_eq!(count_in_source(yaml).open, 1);
    }

    #[test]
    fn a_markdown_link_is_not_an_open_claim() {
        let c = count_in_source("see [open questions](../q/index.md) for more");
        assert_eq!(c.open, 0, "matching must be exact-token, not substring");
    }

    /// The reported case: a node that names the vocabulary rather than using it.
    ///
    /// `yidam status` published 1 verified claim against a true 0 for four commits on a
    /// sentence shaped like this one. The negation arm is what keeps it fixed — this is a
    /// denial, not a plural, a naming noun, or a reporting verb, so dropping the typographic
    /// rule without it would have reinstated the defect on `[verified]`, where over-counting
    /// is the unsafe direction.
    #[test]
    fn a_negated_token_is_a_mention_and_is_not_counted() {
        let c = count_in_source("This claim is not `[verified]`; nobody has checked it.");
        assert_eq!(c.verified, 0, "a denial is not an assertion");
        assert_eq!(c.total(), 0);
    }

    /// Backticks decide nothing. This is the whole change: the corpus that reported the
    /// defect writes 80% of its `[open]` claims in inline code, because an open question is
    /// written mid-sentence with the token set off from the prose around it.
    #[test]
    fn a_backticked_tag_is_counted_when_it_is_asserted() {
        let c = count_in_source("Whether the money and the vote are connected is `[open]`.");
        assert_eq!(c.open, 1, "typography is not the signal");
    }

    /// Narration: the tag is the object of a past-tense reporting verb.
    #[test]
    fn a_reported_tag_is_not_counted() {
        assert_eq!(
            count_in_source("An earlier version said they were `[open]` in the same breath.").open,
            0
        );
    }

    /// The present tense is the corpus *applying* a tag, not reporting one. Cut from the verb
    /// list by measurement downstream — three false positives, all promoting.
    #[test]
    fn the_present_tense_asserts_and_is_counted() {
        assert_eq!(count_in_source("This node now carries [open].").open, 1);
        assert_eq!(count_in_source("The node carried [open].").open, 0);
    }

    /// Copulas were cut for the same reason — five false positives, every one a live claim.
    #[test]
    fn a_copula_is_not_narration() {
        assert_eq!(
            count_in_source("Why the appointment was made is `[open]`.").open,
            1,
            "`was` earlier in the clause must not silence a live claim"
        );
    }

    /// Narration does not reach across a full stop, which is what keeps a negation in the
    /// previous sentence from silencing the next one's claim.
    #[test]
    fn narration_stops_at_a_clause_boundary() {
        let c = count_in_source("This corpus does not assert either figure. `[open]`");
        assert_eq!(c.open, 1, "the `not` belongs to the sentence before");
    }

    /// A tag being counted as a noun is a tag being discussed.
    #[test]
    fn a_pluralised_tag_is_not_counted() {
        assert_eq!(
            count_in_source("Two of those three `[open]`s are now closed.").open,
            0
        );
    }

    /// Both halves, in one sentence, because a corpus that discusses its own vocabulary
    /// writes both — and silencing the wrong one is how a fix becomes the next defect.
    #[test]
    fn a_mention_and_a_use_on_one_line_are_told_apart() {
        let c = count_in_source("The `[open]` tag is named here. This one is settled. [verified]");
        assert_eq!((c.verified, c.open), (1, 0));
    }

    /// A mention no arm reaches, recorded rather than legislated for.
    ///
    /// *"Unlike `[open]`, …"* names the tag and is counted as making it. Adding a
    /// comparative-preposition arm would fix this sentence and nothing else — it appears
    /// nowhere in any corpus measured, and a rule extended to satisfy a test it was not
    /// derived from is how a word list starts being tuned until the build goes green.
    ///
    /// It is left because the direction is right: an uncaught mention **over**-counts
    /// `[open]`, which overstates how much is unsettled. The failure this replaced ran the
    /// other way, and that is the one the vocabulary exists to prevent.
    #[test]
    fn an_uncaught_mention_fails_toward_caution() {
        let c = count_in_source("Unlike `[open]`, this one is settled.");
        assert_eq!(c.open, 1, "counted — and counting open is the safe error");
    }

    /// A fenced example is shown, not said.
    #[test]
    fn a_fenced_example_is_not_counted() {
        let yaml = "description: |\n  Write it like this:\n  ```\n  estimate: \"[open]\"\n  ```\n";
        assert_eq!(count_in_source(yaml).open, 0);
    }

    /// Nor is one shown after a list marker, and the claims after the item still are (#3137).
    #[test]
    fn an_example_after_a_list_marker_hides_only_itself() {
        let text = "description: |\n  - ```md\n    Shown. [open]\n    ```\n\n  Said. [open]\n  \
                    1. - ~~~\n       Shown. [verified]\n  Said. [inference]\n";
        let counts = count_in_source(text);
        assert_eq!((counts.open, counts.inference, counts.verified), (1, 1, 0));
    }

    /// Nor is one shown inside a fence that is itself shown (#3085).
    #[test]
    fn an_example_inside_a_longer_fence_is_not_counted() {
        let yaml =
            "description: |\n  ````md\n  ```md\n  Shown. [open]\n  ```\n  ````\n  Said. [open]\n";
        assert_eq!(count_in_source(yaml).open, 1);
    }

    #[test]
    fn repeated_markers_all_count() {
        let c = count_in_source("[verified] one. [verified] two.");
        assert_eq!(c.verified, 2);
    }

    #[test]
    fn an_untagged_node_renders_as_a_dash() {
        assert_eq!(ClaimCounts::default().cell(), "—");
    }

    #[test]
    fn a_tagged_node_renders_compactly() {
        let c = ClaimCounts {
            verified: 12,
            inference: 3,
            open: 1,
        };
        assert_eq!(c.cell(), "12v / 3i / 1o");
    }

    #[test]
    fn source_counting_sees_markers_anywhere_in_the_file() {
        let yaml = "class: c\ndescription: |\n  A [verified] fact.\nproperties:\n  estimate: \"[open] — not computed\"\n";
        let c = count_in_source(yaml);
        assert_eq!(c.verified, 1);
        assert_eq!(c.open, 1);
    }

    #[test]
    fn totals_accumulate() {
        let mut a = ClaimCounts::default();
        a.add(count_in_source("[verified]"));
        a.add(count_in_source("[open] [open]"));
        assert_eq!(a.verified, 1);
        assert_eq!(a.open, 2);
    }

    /// The glosses `claim_tags` serves are copied from the guidelines, so they are pinned
    /// to them. Not the wording — that would make the document unrevisable — but the SET:
    /// this asserts the guidelines define exactly these three tokens and no fourth, which
    /// is the fact a tool serving them would otherwise silently outlive.
    #[test]
    fn agent_conduct_defines_exactly_these_tags() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../prelude/guidelines/agent-conduct.md");
        let text = std::fs::read_to_string(&path).expect("agent-conduct.md");

        // The definition list: a bullet opening with the bracketed token and an em dash.
        let defined: Vec<String> = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix("- `["))
            .filter(|r| r.contains("]` — "))
            .filter_map(|r| r.split("]`").next().map(str::to_string))
            .collect();

        assert_eq!(
            defined,
            TAG_MEANINGS.iter().map(|(b, _, _)| *b).collect::<Vec<_>>(),
            "the guidelines and the served tags have come apart: {defined:?}"
        );
    }

    #[test]
    fn yaml_sequence_brackets_never_assert_statements() {
        for (value, expected) in [
            ("[verified]", 1),
            ("[verified, open]", 2),
            ("['[verified]', open]", 2),
        ] {
            let text = format!("properties: {{grade: {value}}}\ndescription: A fact. [verified]\n");
            let fields = ["grade".to_string()];
            let claims = claims_in_node(&text, &fields);
            assert_eq!(claims.len(), expected + 1, "{claims:?}");
            assert_eq!(
                claims
                    .iter()
                    .filter(|c| c.scope == ClaimScope::Node)
                    .count(),
                expected
            );
            assert_eq!(count_in_node(&text, &fields).total(), expected + 1);
            assert_eq!(count_in_node(&text, &fields).verified, 2);
        }
        let entries = "properties: {rows: [{grade: [open]}]}\n";
        let fields = ["rows[].grade".to_string()];
        assert_eq!(claims_in_node(entries, &fields).len(), 1);
        assert_eq!(count_in_node(entries, &fields).open, 1);
    }

    #[test]
    fn citation_tags_and_spans_belong_to_the_cited_node() {
        for cites in [
            "cites:\n  - tag: inference\n    span: A fact. [open]",
            "cites:\n- package: registry\n  tag: '[open]'\n  span: |\n    A fact. [verified]",
            "'cites': [{tag: '[open]', span: 'A fact. [verified]'}]",
        ] {
            let text = format!("{cites}\ndescription: Local. [inference]\n");
            let c = claims_in_node(&text, &[]);
            assert_eq!(c.len(), 1, "{c:?}");
            assert_eq!(c[0].text, "Local.");
            assert_eq!(c[0].at, text.rfind("[inference]").unwrap());
            assert_eq!(count_in_node(&text, &[]).total(), 1);
            assert!(!has_open_claim("", &text, &[]));
            assert!(undeclared_structural_tags(&text, &[]).is_empty());
        }
        let ordinary = "properties: {cites: {tag: open}}\n";
        assert_eq!(undeclared_structural_tags(ordinary, &[]).len(), 1);
    }

    #[test]
    fn comments_are_distinct_from_hashes_in_prose() {
        let text = "# [verified]\r\nlabel: Café # [open]\r\ndescription: |\r\n  #362. [inference]\r\nnotes: 'See #362. [verified]'\r\n";
        let claims = claims_in_node(text, &[]);
        assert_eq!(claims.len(), 2, "{claims:?}");
        assert_eq!(claims[0].at, text.find("[inference]").unwrap());
        assert_eq!(claims[1].at, text.rfind("[verified]").unwrap());
        assert_eq!(count_in_node(text, &[]).total(), 2);
        assert!(!has_open_claim("", text, &[]));
    }

    #[test]
    fn exact_markdown_link_labels_are_not_claims() {
        let text = "description: See [open](url), [inference][note] and [verified](source). Real. [verified]\n";
        assert_eq!(count_in_source(text).total(), 1);
        assert_eq!(claims_in_node(text, &[]).len(), 1);
        assert!(!has_open_claim("", text, &[]));
    }
}
