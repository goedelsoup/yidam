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
//! as an open claim. The three tokens never appear as link text, so exact matching has no
//! false positives to trade against.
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

/// The ontology property type that marks a field as carrying an evidence tag.
pub const CLAIM_PROPERTY_TYPE: &str = "claim";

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

/// Which properties of each class carry an evidence tag.
///
/// Built once from the `.ont.yml` files and passed to the counters, because the answer is a
/// property of the class rather than of the file being read.
#[derive(Debug, Default, Clone)]
pub struct ClaimFields(std::collections::BTreeMap<String, Vec<String>>);

/// The properties one class declares as `type: claim`, in declaration order.
///
/// **The one reading of `type: claim`, and it was four.** `ClaimFields::load` had its own
/// `serde_yaml` struct over the class file; `pack` and `score` each wrote this filter out by
/// hand over an ontology they already held; `cmd/lint/history` parsed a class blob twice, once
/// for its edges and once for this. Four expressions deciding which fields carry an evidence
/// tag is how a corpus and its own history come to disagree about it — and that disagreement
/// surfaces as a question whose age is measured against an ontology that never applied to it
/// (#1116).
///
/// **A record's `claim` field is here too, as a path** (RFC-0050): `effects[].claim_tag` for
/// the `claim_tag` field of the `list` property `effects`. One list rather than two, because
/// every reader of these names already passes them to the counters in this file and nowhere
/// else — and those counters read a path as one claim per entry, scoped to the entry and not
/// to the node. See [`entry_field`].
pub(crate) fn declared_claim_fields(class: &crate::corpus::Class) -> Vec<String> {
    let mut out: Vec<String> = class
        .properties
        .iter()
        .filter(|p| p.r#type == CLAIM_PROPERTY_TYPE)
        .map(|p| p.name.clone())
        .collect();
    out.extend(class.properties.iter().flat_map(|p| {
        // Only a declaration the gate can hold an instance to: under one it reports, the
        // record has no reading, and its fields are no more a standing than a coined type's.
        let readable = p.r#type == crate::corpus::value::LIST_PROPERTY_TYPE
            && crate::corpus::value::list_declaration_problem(p).is_none();
        p.fields
            .iter()
            .filter(move |f| readable && f.r#type == CLAIM_PROPERTY_TYPE)
            .map(move |f| format!("{}{ENTRY_SEPARATOR}{}", p.name, f.name))
    }));
    out
}

/// What joins a `list` property to its record's `claim` field in a claim-field path.
const ENTRY_SEPARATOR: &str = "[].";

/// `(list, field)` when `path` names a record's claim field, `None` for a node's own.
#[must_use]
pub fn entry_field(path: &str) -> Option<(&str, &str)> {
    path.split_once(ENTRY_SEPARATOR)
}

impl ClaimFields {
    /// Read every class definition in a corpus directory.
    ///
    /// Through [`crate::corpus::read_classes`], so this is the corpus model's parse and not a
    /// second one. A caller that already holds an ontology — `lint`, `pack`, `score`, and the
    /// replay, which holds one that is not on disk at all — calls [`Self::from_classes`] and
    /// reads nothing.
    pub fn load(corpus: &std::path::Path) -> Self {
        Self::from_classes(crate::corpus::read_classes(corpus).iter())
    }

    /// The same declaration, from classes already parsed.
    ///
    /// **Keyed by [`crate::corpus::Class::name`], the file stem.** Until #1116 [`Self::load`]
    /// keyed by the file's declared `class:` where it had one while `pack`, `score` and the
    /// lint fixtures keyed by the stem — one corpus, two answers. The stem is the one that
    /// governs, and the argument is on `Class::name` along with the measurement that says no
    /// corpus on hand can tell the difference.
    pub fn from_classes<'a>(classes: impl IntoIterator<Item = &'a crate::corpus::Class>) -> Self {
        Self::from_declarations(
            classes
                .into_iter()
                .map(|c| (c.name.clone(), declared_claim_fields(c))),
        )
    }

    /// The map written out directly, for a caller whose declarations are not
    /// [`crate::corpus::Class`]es.
    ///
    /// Two of them: a test that wants one class and two field names, and
    /// [`crate::cmd::lint::edge_claims`]'s fixtures. Every reader of a real ontology goes
    /// through [`Self::from_classes`], which is what makes the key one thing.
    ///
    /// **The key is the `.ont.yml` stem**, which is the directory an instance must live in
    /// and the name [`crate::cmd::lint::checks::class_of`] resolves a node to. A caller
    /// keying on anything else gets a map the gate cannot look a node up in.
    pub fn from_declarations(
        declarations: impl IntoIterator<Item = (String, Vec<String>)>,
    ) -> Self {
        Self(
            declarations
                .into_iter()
                .filter(|(_, fields)| !fields.is_empty())
                .collect(),
        )
    }

    pub fn for_class(&self, class: &str) -> &[String] {
        self.0.get(class).map(Vec::as_slice).unwrap_or(&[])
    }
}

/// The tag a declared field's value carries, if any.
///
/// Both spellings are read: `open` is what a typed vocabulary stores, and `[open]` is what a
/// corpus writes after being told the scan needs brackets. Accepting both means nobody has
/// to reshape their data a second time when this lands.
pub fn tag_of(value: &str) -> Option<&'static str> {
    parse_tag(value).map(|t| t.standing)
}

/// What a bracketed tag spells: a standing, and the qualifier that narrows it.
///
/// `qualifier` is RFC-0031's **scope**, carried as free text. There is no vocabulary and no
/// second field: measured over the corpora, `[verified — as proposed]` is written 18 times and
/// `[verified — for the snapshot]` six, so the bracket is already where scope lives. What was
/// missing is not somewhere to put it — it is that a tag carrying one was read as no tag at all.
///
/// **`qualifier` is deliberately not called `scope`.** [`ClaimScope`] already means *statement
/// or property* on [`ServedClaim`], and two fields called scope meaning two things is how a
/// reader ends up reporting one for the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub standing: &'static str,
    /// The text that narrows what is asserted, or `None` for a bare tag.
    pub qualifier: Option<String>,
    /// For an `[open — unanswerable: …]` tag, the reason it gives (RFC-0061). `None` for every
    /// other tag, and always `None` unless `standing` is [`OPEN`].
    pub unanswerable: Option<Unanswerable>,
}

/// What an `[open — unanswerable: …]` tag says about its reason (RFC-0061 §2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unanswerable {
    /// One of [`UNANSWERABLE_REASONS`], in its canonical spelling. The claim is terminal.
    Reason(&'static str),
    /// A reason that is not one of the three, or none at all. The claim reads as a plain
    /// `[open]`, still owed, because a misspelt reason must not take a question out of view.
    Unknown,
}

/// The closed list of reasons an open claim may be unanswerable for (RFC-0061 §2.2).
///
/// Closed because a reason is something a reader filters on: an open list would make the count
/// by reason across corpora a count of spellings. Adding a fourth is a contract change.
pub const UNANSWERABLE_REASONS: &[&str] =
    &["not in the public record", "out of scope", "superseded"];

/// The word that marks an open claim's detail as a terminal reason.
const UNANSWERABLE: &str = "unanswerable";

/// The detail after `unanswerable` and its separators, when `detail` opens with the word.
///
/// The word is matched whole and without regard to case, so `[open — unanswerable-ish]` is not
/// read as one. `None` means the detail is not this form at all.
fn unanswerable_rest(detail: &str) -> Option<&str> {
    let head = detail.get(..UNANSWERABLE.len())?;
    if !head.eq_ignore_ascii_case(UNANSWERABLE) {
        return None;
    }
    let rest = &detail[UNANSWERABLE.len()..];
    if rest
        .chars()
        .next()
        .is_some_and(|c| !TAG_SEPARATORS.contains(&c) && !c.is_whitespace())
    {
        return None;
    }
    Some(rest.trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace()))
}

/// The reason a terminal detail names, matched case-insensitively and exactly.
///
/// Nothing may follow the reason inside the bracket: `superseded by Q12` is not `superseded`,
/// and a citation goes beside the tag, as it does for every other standing.
fn unanswerable_reason(rest: &str) -> Unanswerable {
    let reason = rest.trim().to_lowercase();
    UNANSWERABLE_REASONS
        .iter()
        .find(|r| **r == reason)
        .map_or(Unanswerable::Unknown, |r| Unanswerable::Reason(r))
}

/// The canonical reason, when a tag's terminal form names one of the three.
pub(crate) fn terminal_reason(u: Option<Unanswerable>) -> Option<&'static str> {
    match u {
        Some(Unanswerable::Reason(r)) => Some(r),
        _ => None,
    }
}

/// How an inner text misuses the terminal form, for `claim-tag-malformed` (RFC-0061 §2.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnanswerableMisuse {
    /// `[open — unanswerable: no filing exists]`: not one of the three reasons.
    UnknownReason,
    /// `[verified — unanswerable: …]`: only an open claim can be unanswerable.
    NotOpen,
}

/// Whether a collapsed inner text writes the terminal form wrongly, and how.
///
/// Read off [`tag_from_inner`]'s own parse where it is a tag, so the check and the counter
/// cannot disagree about which forms are valid.
pub(crate) fn unanswerable_misuse(inner: &str) -> Option<UnanswerableMisuse> {
    let standing = STANDING_WORDS.iter().find(|w| inner.starts_with(**w))?;
    let detail = inner[standing.len()..]
        .trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace());
    unanswerable_rest(detail)?;
    if *standing != "open" {
        return Some(UnanswerableMisuse::NotOpen);
    }
    match tag_from_inner(inner)?.unanswerable {
        Some(Unanswerable::Unknown) => Some(UnanswerableMisuse::UnknownReason),
        _ => None,
    }
}

/// The tag a value spells, bracketed or bare, or `None` when it spells none.
///
/// **Both spellings, because a declared claim field is written bare.** `claim_tag: open` is the
/// reported shape that `type: claim` exists for — `open-questions` returned 2 of 26 against a
/// corpus like that — and `claim_tag: "[open]"` is the same claim written the other way. A rule
/// that demanded brackets would stop reading the primary form.
///
/// **One bracket off each end, not `trim_matches`.** The greedy trim this replaces would eat the
/// inner bracket of `[verified for the composition; the basis effect is [open]]` and change the
/// answer. And a value that opens a bracket must close it: `"[open] — not computed"` is a
/// property holding a tag *and* a remark, not a qualified tag, and it is left to the prose pass
/// exactly as it was before this function existed.
pub fn parse_tag(value: &str) -> Option<Tag> {
    let t = value.trim();
    let inner = match t.strip_prefix('[') {
        Some(rest) => rest.strip_suffix(']')?,
        None => t,
    };
    tag_from_inner(&collapse_whitespace(inner))
}

/// The tag an already-unbracketed, whitespace-collapsed inner text spells.
///
/// **Three outcomes, and the two refusals are the design.**
///
/// - A bare standing is a tag with no qualifier, exactly as before this existed.
/// - A standing plus a detail that *narrows what is asserted* is a **scoped tag**: one claim, at
///   that standing, qualified. `[verified — as proposed]` says the proposal was checked, not that
///   it was adopted, and it was counted as nothing until #789.
/// - A standing plus a detail that **cites** — `[verified — Pearl 2009]` — is still not a tag.
///   The advice for those is to move the citation out, and since #787 there is a `references:`
///   field to move it into; counting them would remove the only pressure to do so.
/// - A detail carrying a **second standing** — `[verified for the arithmetic; inference for the
///   reading]` — is not a tag either. It asserts two things at two standings, which is
///   RFC-0031's problem and not one qualifier's. 79 of the 120 measured details are this shape,
///   27 of them also opening with a narrowing head, which is why the second-standing test has to
///   run even when the head test already matched.
///
/// The narrowing test is [`narrowing_detail`] — the same predicate `claim-tag-malformed` uses to
/// choose which of two fixes to advise, not a second reading of it. That check tells the author
/// of a narrowing detail that there is nothing to move; this is the other half of taking that
/// seriously.
fn tag_from_inner(inner: &str) -> Option<Tag> {
    let standing = STANDING_WORDS.iter().find(|w| inner.starts_with(**w))?;
    let standing_tag = match *standing {
        "verified" => VERIFIED,
        "inference" => INFERENCE,
        _ => OPEN,
    };
    let rest = &inner[standing.len()..];
    let detail =
        rest.trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace());
    if detail.is_empty() {
        // A bare tag — but only if the separator was all that followed. `[verified-ish]` has an
        // empty detail by that test and is not a tag, so the untrimmed remainder must be empty
        // too once its separators are gone.
        return rest
            .trim()
            .trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace())
            .is_empty()
            .then_some(Tag {
                standing: standing_tag,
                qualifier: None,
                unanswerable: None,
            });
    }
    // The terminal form (RFC-0061). Before the narrowing test, because `unanswerable` is no
    // narrowing head and the form would otherwise be refused as a citation. Only `open` takes
    // it; a verified or inferred claim marked unanswerable is not a tag.
    if let Some(rest) = unanswerable_rest(detail) {
        if standing_tag != OPEN {
            return None;
        }
        return Some(Tag {
            standing: OPEN,
            qualifier: Some(detail.to_string()),
            unanswerable: Some(unanswerable_reason(rest)),
        });
    }
    if !narrowing_detail(inner) {
        return None; // a citation, not a qualifier
    }
    if STANDING_WORDS.iter().any(|w| has_word(detail, w)) {
        return None; // two standings in one bracket
    }
    Some(Tag {
        standing: standing_tag,
        qualifier: Some(detail.to_string()),
        unanswerable: None,
    })
}

// ── where a tag is, and what its detail does ──────────────────────────────────
//
// Moved here from `cmd/lint/checks.rs` when the counter had to read a scoped tag (#789).
// The checker asks *is this bracket a tag with a detail, and does the detail narrow the
// claim or cite it?*; the counter now asks the same question to decide whether the tag is a
// claim at all. Two implementations of that would be two answers to "what did the author
// assert", which is the one thing Article V refuses to leave to a checker at all — so it is
// answered once, here, beside the standings it is about.

pub(crate) const TAG_SEPARATORS: &[char] = &['—', '–', '-', ':', ';', ',', '|', '/', '='];

/// The standings a near-miss tag may open with, as bare words.
pub(crate) const STANDING_WORDS: &[&str] = &["verified", "inference", "open"];

/// Heads that narrow *what* is asserted rather than naming where the evidence is.
///
/// Matched as whole words against the first word of the detail, so `[verified — Fordham]` is a
/// source and not a `for`.
pub(crate) const NARROWING_HEADS: &[&str] = &["as", "for", "which", "only", "not", "insofar"];

/// Whether a near-miss tag's detail narrows the claim rather than saying where the evidence is.
///
/// Takes the collapsed inner text, brackets already removed, so [`near_miss_tags`] and
/// [`claim_tag_malformed`] ask one question of one implementation — the first to decide whether
/// to report at all, the second to decide what to advise.
///
/// Two tells, and both are deliberately narrow. The default has to be the citation advice
/// because that advice is right for the large majority: ~89% of details across the population
/// name a source. A false diversion is the expensive error — it would tell an author to leave a
/// citation folded inside a bracket where no consumer can read it — so a detail diverts only on
/// evidence, never on the absence of evidence.
///
/// - **A second standing.** `[inference on the mechanism, [verified] on the measurement]` asserts
///   two things at two standings. No advice about citations applies, because there is no
///   citation and there are two claims.
/// - **A narrowing head.** `as`, `for`, `which`, `only`, `not`, `insofar` as the detail's first
///   word — `[verified as proposed]` says *what* is verified, and a reader who moved it out
///   would be left with a bare `[verified]` that claims the proposal was adopted.
pub(crate) fn narrowing_detail(inner: &str) -> bool {
    let Some(rest) = STANDING_WORDS
        .iter()
        .find_map(|word| inner.strip_prefix(*word))
    else {
        return false;
    };
    let body = rest.trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace());
    let mut words = body
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase);
    let Some(first) = words.next() else {
        return false;
    };
    NARROWING_HEADS.contains(&first.as_str())
        || std::iter::once(first)
            .chain(words)
            .any(|w| STANDING_WORDS.contains(&w.as_str()))
}

/// The `]` that closes the `[` at `open`, matched by depth and never past `bound`.
///
/// Depth rather than the first `]`, because the first one may be a nested link's. Bounded,
/// because an unbalanced `[` must cost the check one bracket and not the rest of the file.
pub(crate) fn matching_bracket(text: &str, open: usize, bound: usize) -> Option<usize> {
    let mut depth = 0usize;
    text[open..bound].char_indices().find_map(|(rel, c)| {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ => return None,
        }
        (depth == 0 && c == ']').then_some(open + rel)
    })
}

/// One bracketed tag whose detail says something, with the span it occupies.
///
/// **The one answer to "where is a tag with a detail?"** [`near_miss_tags`] reports them and
/// [`crate::cmd::migrate_references`] rewrites them, and a second scanner would be a second
/// opinion about which brackets are tags — the shape that put four copies of the open-question
/// predicate in the CLI before one of them was found under-reporting a corpus 26 to 2.
///
/// Byte offsets rather than the line alone, because the rewriter has to replace the tag and
/// **57 of the 211 it can collapse are wrapped across two lines**. Both maskers in
/// [`crate::markdown`] preserve byte offsets, so a caller may scan masked text and read the
/// original at the same span: the lint passes `mask_code` and gets the tag without its inline
/// code, the migration passes `mask_fenced` and gets the citation the code span holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailTag {
    /// Byte offset of the opening `[`.
    pub start: usize,
    /// Byte offset of the closing `]`.
    pub end: usize,
    /// 1-based line of `start`.
    pub line: usize,
    /// `verified`, `inference` or `open` — the standing, without its brackets.
    pub standing: &'static str,
    /// The bracketed text, brackets removed and whitespace collapsed.
    pub inner: String,
}

impl DetailTag {
    /// The detail: what follows the standing, with the separator that introduced it removed.
    ///
    /// Collapsed, like `inner` — so this is what the detail *says*, not the bytes it occupies.
    /// A rewriter locating a substring of it in the file must search the original span.
    pub fn detail(&self) -> &str {
        self.inner
            .strip_prefix(self.standing)
            .unwrap_or(&self.inner)
            .trim_start_matches(|c: char| TAG_SEPARATORS.contains(&c) || c.is_whitespace())
    }
}

/// Every bracketed tag with a detail, in source order. Links are not tags.
///
/// **Bracket depth over the block, not the first `]` on the line.** The line-scoped scan this
/// replaces reported 234 of 445 tags of exactly this shape in one derived corpus, and the
/// 211 it missed had two causes that share this one fix:
///
/// - *A tag that wraps was never closed.* `line[at..].find(']')` cannot find a `]` that is on
///   the next line, and wrapping is not an edge case — it is what happens whenever the
///   citation is a markdown link, because links are long. **Not one of 179 wrapped tags was
///   reported.**
/// - *A tag whose citation is a link closed on the wrong bracket.* In
///   `[verified — [`x`](x.yml)]` the first `]` is the inner link's; the character after it is
///   `(`, so the guard that exists to keep `[open questions](…)` from reading as a claim fired
///   on the tag it was meant to protect. The guard is right and its subject was wrong: it is
///   tested against the **outer** `]` here.
///
/// The bound is [`block_end`] — the boundary already measured for
/// `statement_around`. It is load-bearing rather than tidy: an unbounded depth scan drops
/// every tag below the corpus's first unbalanced `[` (one corpus has one, inside quoted source
/// text) and does it silently, with the finding count falling as the corpus grows.
pub(crate) fn detail_tags(text: &str) -> Vec<DetailTag> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut line = 1;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if bytes[i] != b'[' {
            i += 1;
            continue;
        }
        let Some(close) = matching_bracket(text, i, block_end(text, i)) else {
            // Unbalanced within its block: this bracket opens nothing, and the next one is
            // still worth asking about.
            i += 1;
            continue;
        };
        // `[text](target)` and `[text][ref]` are links; their label is not a claim.
        if matches!(text[close + 1..].chars().next(), Some('(') | Some('[')) {
            i += 1;
            continue;
        }
        // A tag's text may carry the wrap it was written across; what is reported should not.
        let inner = collapse_whitespace(&text[i + 1..close]);
        let hit = STANDING_WORDS.iter().find(|word| {
            if inner == **word {
                return false; // the tag itself, exactly as intended
            }
            inner.strip_prefix(**word).is_some_and(|rest| {
                rest.trim_start()
                    .starts_with(|c: char| TAG_SEPARATORS.contains(&c))
                    || narrowing_detail(&inner)
            })
        });
        if let Some(standing) = hit {
            out.push(DetailTag {
                start: i,
                end: close,
                line,
                standing,
                inner,
            });
            // Anything nested inside a reported tag is part of it, not a second finding.
            line += text[i..close].matches('\n').count();
            i = close + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The reserved key holding the graph. Never descended into by a *node's* counters.
///
/// A class may name its claim-typed property `claim_tag`, which is also the key a link writes
/// its standing under — so a walk that reads a declared field "at any depth" reads the edges'
/// tags as the node's, and reports one standing under two subjects. [`edge_claims`] owns what
/// is under here (#857).
const LINKS_KEY: &str = "links";

/// The key a node's own properties sit under.
const PROPERTIES_KEY: &str = "properties";

/// One value a declared claim field holds.
struct Declared {
    /// The property it came from — the list, for an entry's.
    property: String,
    /// The entry it came from, 1-based, or `None` for the node's own standing.
    entry: Option<usize>,
    value: String,
}

/// Every value held under one of `fields`, where the class declared it: at the top of
/// `properties:` or of the document, or in an entry of the `list` a path names.
///
/// **A top level and never inside a value, and that is the #1382 repair.** This was a walk over the whole
/// document at any depth, on the argument that "a projected corpus may put its typed fields
/// anywhere" and a declared name has no false positive. It had one: civic-infrastructure's
/// `parameters[].claim_tag: open`, an entry's standing, was read as the node's, beside a
/// declared top-level `inference`. Measured before narrowing, 2026-10-29, over the twenty
/// corpora on hand — 5,132 instance nodes — the any-depth walk found 1,921 declared claim
/// values and **every one of them was at the top of `properties:`**, so the reach this gives
/// up was reaching nothing a corpus wrote but the defect. The document's own top level is
/// kept, though no corpus on hand writes a claim there: it is a key beside `class:`, not
/// inside anything, and the fixtures that pin edge grading write one.
///
/// A list of tags is one claim each — a node carrying two is making two statements about
/// itself — and so is a list of entries: each is its own statement.
fn declared_values(doc: &yidam_core::yaml::Value, fields: &[String]) -> Vec<Declared> {
    let tags = |v: &yidam_core::yaml::Value| -> Vec<String> {
        match v {
            yidam_core::yaml::Value::String(s) => vec![s.clone()],
            yidam_core::yaml::Value::Sequence(items) => items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    };
    // The two levels a node's own fields are written at. `properties:` is a field nobody
    // would declare `type: claim`, so the root never shadows it.
    let levels = [doc.get(PROPERTIES_KEY), Some(doc)];
    let mut out = Vec::new();
    for path in fields {
        match entry_field(path) {
            None => out.extend(
                levels
                    .iter()
                    .flatten()
                    .filter_map(|level| level.get(path.as_str()))
                    .flat_map(tags)
                    .map(|value| Declared {
                        property: path.clone(),
                        entry: None,
                        value,
                    }),
            ),
            Some((list, field)) => {
                let Some(yidam_core::yaml::Value::Sequence(entries)) =
                    doc.get(PROPERTIES_KEY).and_then(|p| p.get(list))
                else {
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    out.extend(
                        entry
                            .get(field)
                            .into_iter()
                            .flat_map(tags)
                            .map(|value| Declared {
                                property: list.to_string(),
                                entry: Some(i + 1),
                                value,
                            }),
                    );
                }
            }
        }
    }
    out
}

/// The values alone, for the tallies.
fn structural_values(doc: &yidam_core::yaml::Value, fields: &[String], out: &mut Vec<String>) {
    out.extend(declared_values(doc, fields).into_iter().map(|d| d.value));
}

/// Markers a node declares structurally, in fields its class named.
pub fn count_structural(text: &str, fields: &[String]) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    if fields.is_empty() {
        return counts;
    }
    let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return counts;
    };
    let mut values = Vec::new();
    structural_values(&doc, fields, &mut values);
    for v in values {
        match tag_of(&v) {
            Some(VERIFIED) => counts.verified += 1,
            Some(INFERENCE) => counts.inference += 1,
            Some(OPEN) => counts.open += 1,
            _ => {}
        }
    }
    counts
}

/// Keys holding a value that spells a standing, in fields the class did **not** declare
/// `type: claim`.
///
/// The inverse of [`count_structural`], over the same document with the same reach, and that is
/// the whole point of it: a pair returned here is a claim this corpus wrote that the counter
/// would begin counting the moment the declaration existed, and counts as nothing until it does.
/// `(key, value)` per occurrence, in document order.
///
/// **One walk, inverted, rather than a second reading.** Writing this as its own traversal is
/// how a finding and a count come to disagree about which fields a declaration reaches — and the
/// reach is not obvious: [`structural_values`] recurses to any depth and skips
/// [`LINKS_KEY`], because a link's standing belongs to an edge and
/// [`crate::cmd::lint::edge_claims`] grades it there.
///
/// **Bare spellings only, and the exclusion is the measurement.** A bracketed `[open]` in an
/// undeclared field is already counted — the prose arm scans the file's bytes and a bracket is
/// what it looks for — so it is visible, wherever it sits. A bare `open` is read by nothing.
/// The exclusion was measured by running this walk with the bracket test inverted over the
/// sixteen committed corpora: **4 values, in 4 class properties of 2 corpora**, and every one
/// of the four is the literal string `[open]` standing in for a value the corpus does not have
/// yet — `precinct.registered_voters`, `precinct.polling_location`, `election.margin`,
/// `election.turnout`. Reporting those would be telling two corpora to declare a turnout figure
/// as a claim. (A seventeenth repository, `watermark-directory`, gitignores its whole `.yidam/`
/// tree and is outside the population; its uncommitted corpus holds 107 more, and 105 of them
/// are one genuinely undeclared claim field — `record.claim_standings` — which is evidence for
/// the check and not against the exclusion, since those are bracketed and therefore counted.)
///
/// **The reach is the counter's, so a declared name is skipped only where it is counted:** at
/// the top of `properties:` or of the document, and in the entries of a `list` whose record declares it. A
/// `claim_tag` anywhere else — in the entries of a list that declares no fields, nested in a
/// mapping — is a standing [`count_structural`] does not read, and so is reported here, with
/// the top-level property that holds it: the third element, `Some("parameters")`. That one's
/// repair is a `list` with a `claim` field rather than a top-level declaration (RFC-0050).
pub fn undeclared_structural_tags(
    text: &str,
    declared: &[String],
) -> Vec<(String, String, Option<String>)> {
    let Ok(mut doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return Vec::new();
    };
    // Lift out what is counted, then walk what is left: the inverse of the reader by
    // construction rather than by a second statement of where it reads.
    if let Some(root) = doc.as_mapping_mut() {
        for path in declared.iter().filter(|p| entry_field(p).is_none()) {
            root.remove(path.as_str());
        }
    }
    if let Some(properties) = doc
        .get_mut(PROPERTIES_KEY)
        .and_then(yidam_core::yaml::Value::as_mapping_mut)
    {
        for path in declared {
            match entry_field(path) {
                None => {
                    properties.remove(path.as_str());
                }
                Some((list, field)) => {
                    if let Some(yidam_core::yaml::Value::Sequence(entries)) =
                        properties.get_mut(list)
                    {
                        for entry in entries {
                            if let Some(m) = entry.as_mapping_mut() {
                                m.remove(field);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    undeclared_tags_in(&doc, None, false, 0, &mut out);
    out
}

/// `holder` is the top-level property a nested value sits under, once the walk is inside one;
/// `in_properties` is whether `value` is the `properties:` mapping itself.
fn undeclared_tags_in(
    value: &yidam_core::yaml::Value,
    holder: Option<&str>,
    in_properties: bool,
    depth: usize,
    out: &mut Vec<(String, String, Option<String>)>,
) {
    match value {
        yidam_core::yaml::Value::Mapping(map) => {
            for (k, v) in map {
                let key = k.as_str().unwrap_or_default();
                // `links:` and `yidam:` are the two blocks a node carries that are not the
                // corpus speaking: an edge's standing belongs to the edge, and a carried
                // finding's `standing: open` was written by `yidam propose` and is counted
                // as nothing the corpus claims. Telling a corpus to declare `standing` as a
                // claim property because a tool wrote one into its node would be this walk's
                // worst finding.
                if depth == 0 && (key == LINKS_KEY || key == crate::findings::CONTAINER) {
                    continue;
                }
                let scalars: Vec<&str> = match v {
                    yidam_core::yaml::Value::String(s) => vec![s.as_str()],
                    yidam_core::yaml::Value::Sequence(items) => items
                        .iter()
                        .filter_map(yidam_core::yaml::Value::as_str)
                        .collect(),
                    _ => Vec::new(),
                };
                for s in scalars {
                    if !s.trim().starts_with('[') && parse_tag(s).is_some() {
                        out.push((
                            key.to_string(),
                            s.trim().to_string(),
                            holder.map(str::to_string),
                        ));
                    }
                }
                // A key of `properties:` is the holder of everything beneath it.
                let next = if in_properties { Some(key) } else { holder };
                let entering = depth == 0 && key == PROPERTIES_KEY;
                undeclared_tags_in(v, next, entering, depth + 1, out);
            }
        }
        yidam_core::yaml::Value::Sequence(items) => {
            for item in items {
                undeclared_tags_in(item, holder, false, depth + 1, out);
            }
        }
        _ => {}
    }
}

// ── an edge is a claim, and this is what reads its standing ───────────────────
//
// `lint/edge_claims.rs` grades an edge's `claim_tag` and stops there: two checks, and no
// surface that answers *what is open here* or *how much of this is measured* has ever looked
// at one (#857). Everything below is the reading half — the same `parse_tag` a node's
// declared field goes through, applied to the one claim a traversal actually walks.
//
// **Counted apart from a node's claims, and served beside them.** `ClaimCounts` is
// *measured against supposed* over one node's text; an edge is in no node's text and belongs
// to two nodes at once, so folding the two into one figure would move every derived
// repository's headline numbers to describe a denominator nobody chose. Two figures side by
// side is the presentation, and the edge one renders only where a corpus tags edges — so a
// corpus that tags none reads exactly as it did before this existed.

/// The spellings a link's `claim_tag` holds — one, or one per list entry.
///
/// **Held untyped and read here, once.** The class schema admits a bare standing and a list
/// of them, so [`crate::parse::CorpusLink::claim_tag`] is a [`yidam_core::yaml::Value`] rather than
/// a guess at which a corpus meant. [`crate::cmd::lint::edge_claims`] grades these spellings
/// and this module serves them; a second extraction is how a lint finding and a report come
/// to disagree about how many tags an edge wrote.
pub(crate) fn link_tag_spellings(value: Option<&yidam_core::yaml::Value>) -> Vec<String> {
    let scalars: Vec<String> = match value {
        None | Some(yidam_core::yaml::Value::Null) => return Vec::new(),
        Some(yidam_core::yaml::Value::Sequence(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string).unwrap_or_default())
            .collect(),
        Some(v) => vec![v.as_str().map(str::to_string).unwrap_or_default()],
    };
    scalars
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect()
}

/// How an edge's claim reads as a sentence: `flows-into → ../place/tailwater.yml`.
///
/// `agent-conduct.md` is why this is the statement and not a stand-in for one — *`a
/// →[requires]→ b` asserts that a requires b, as flatly as a sentence would*. The triple **is**
/// the assertion, so a served edge claim needs no text invented for it.
///
/// The relationship and the target both, for [`crate::cmd::lint::edge_claims`]'s reason: a node
/// may author several edges of one relationship, and an address naming half of the pair sends
/// the reader looking.
pub(crate) fn edge_statement(link: &crate::parse::CorpusLink) -> String {
    format!(
        "{} → {}",
        link.relationship.as_deref().unwrap_or("(none)"),
        link.target.as_deref().unwrap_or("(none)")
    )
}

/// Every claim the node's **edges** make, with the standing each is made at.
///
/// Read through [`parse_tag`], so an edge's field is graded by exactly the rule a node's
/// declared field is: both spellings, and a qualifier kept rather than discarded.
///
/// **No exemption for a structural relationship, and that is deliberate.** The exemption
/// `universal.yml` declares is from being *asked* for a standing; it is not a rule that a
/// standing written there means nothing. `edge-verified-unsourced` fires on a structural edge
/// for the same reason — an edge that wrote a tag opted in by writing it.
pub fn edge_claims(text: &str) -> Vec<ServedClaim> {
    edge_claims_of(&crate::parse::parse_instance(text))
}

/// [`edge_claims`] of a node already parsed, for a reader that holds the instance anyway.
///
/// The history replay parses each revision once and asks several things of it (#2255). A
/// second parse here was a fifth of the questions clock.
pub fn edge_claims_of(inst: &crate::parse::CorpusInstance) -> Vec<ServedClaim> {
    let mut out = Vec::new();
    for (i, link) in inst.links.iter().flatten().enumerate() {
        for spelling in link_tag_spellings(link.claim_tag.as_ref()) {
            let Some(parsed) = parse_tag(&spelling) else {
                continue;
            };
            let Some(standing) = bare_standing(parsed.standing) else {
                continue;
            };
            out.push(ServedClaim {
                text: edge_statement(link),
                standing,
                scope: ClaimScope::Edge,
                property: None,
                qualifier: parsed.qualifier,
                unanswerable: terminal_reason(parsed.unanswerable),
                relationship: link.relationship.clone(),
                target: link.target.clone(),
                // Link order, not a byte offset. An edge claim is never sorted against a
                // prose one — the two are counted and served as separate populations — and
                // the position a reader needs to find it by is the triple, which `text` holds.
                at: i,
                wording: Default::default(),
            });
        }
    }
    out
}

/// The list form of [`edge_claims`], as a tally.
pub fn count_in_edges(text: &str) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    for claim in edge_claims(text) {
        match claim.standing {
            "verified" => counts.verified += 1,
            "inference" => counts.inference += 1,
            "open" => counts.open += 1,
            _ => {}
        }
    }
    counts
}

/// The three standings, weakest first. `[open]` rests on nothing, `[verified]` on evidence.
///
/// **One ordering, named once.** Weakest-first is not a presentation choice — it is the
/// direction `agent-conduct.md` computes a derived assertion's tier in, and every comparison of
/// two standings in this repository has to agree about which way is up. It was private to
/// `lint/local_citations`, which is where the first such comparison landed; the second one
/// (#858) is in a different module, and two copies of an ordering is how two checks come to
/// disagree about whether `inference` outranks `open`.
pub const WEAKEST_FIRST: [&str; 3] = ["open", "inference", "verified"];

/// How strong a bare standing is: `0` for the weakest, `2` for `verified`.
///
/// A spelling that is no standing ranks weakest rather than panicking. Nothing reaches here
/// with one — [`parse_tag`] is the gate — and ranking an unknown as the strongest is the one
/// failure that would let a check flatter an edge.
#[must_use]
pub fn standing_rank(standing: &str) -> usize {
    WEAKEST_FIRST
        .iter()
        .position(|w| *w == standing)
        .unwrap_or(0)
}

/// The bare spelling of a bracketed standing: `[verified]` → `verified`.
///
/// [`parse_tag`] answers in the bracketed constants a prose scan works in, and a
/// [`ServedClaim`] carries the bare word. The conversion was written inline at each place that
/// crosses that line, and #858's comparison of an edge's standing to its endpoints' needed it at
/// one more — so it is one function, and the two served-claim builders read it too.
#[must_use]
pub fn bare_standing(standing: &str) -> Option<&'static str> {
    match standing {
        VERIFIED => Some("verified"),
        INFERENCE => Some("inference"),
        OPEN => Some("open"),
        _ => None,
    }
}

/// The standing a node declares **about itself**, or `None` where it declares none.
///
/// # A node's standing is not the weakest tag in it
///
/// This is the definition #858 had to settle before an edge's standing could be contradicted,
/// and the obvious reading is wrong. [`count_in_node`] returns counts, not a verdict, and the
/// weakest marker anywhere in a node's prose is not that node's grade: a synthesis node carries
/// all three tags by design and is *meant* to, so reading its weakest would say every well-made
/// node in the corpus is `[open]`. A rule like that reports a contradiction against the corpora
/// that follow the guidelines most closely.
///
/// So the only reading that survives is the one the vocabulary already provides for exactly this
/// purpose: a property the class declared `type: claim`, whose value *is* the node's standing.
/// [`ClaimScope::Node`]'s own documentation says so — *the standing is the node's, not one
/// sentence's*. A node that only tags prose has no standing under this definition and is
/// compared to nothing, which is the honest answer rather than a gap.
///
/// Where a node declares several such properties the weakest of them is the node's standing.
/// That is [`WEAKEST_FIRST`], for the reason a derived assertion's tier is computed that way:
/// a node that says it has verified one thing about a subject and left another open has not
/// verified the subject.
#[must_use]
pub fn node_standing(text: &str, fields: &[String]) -> Option<&'static str> {
    claims_in_node(text, fields)
        .into_iter()
        .filter(|c| c.scope == ClaimScope::Node)
        .map(|c| c.standing)
        .min_by_key(|s| standing_rank(s))
}

/// Blank the top-level `links:` block, keeping every byte offset.
///
/// **The node's prose scan must not read the graph.** A link writing `claim_tag: "[open]"` —
/// the bracketed spelling a corpus adopts after being told the scan needs brackets — was
/// counted by [`count_in_source`] as an `[open]` in the node's own prose, because the scan
/// reads the file's bytes and the link's bytes are in the file. So the edge's standing was
/// already being reported, under the wrong subject and with nothing able to say which edge it
/// belonged to. Masking here is what lets [`edge_claims`] own it without counting it twice.
///
/// Blanked rather than removed, exactly as [`crate::markdown::mask_fenced`] blanks a fence:
/// every offset a caller reports stays meaningful in the original bytes.
pub(crate) fn mask_links(text: &str) -> String {
    mask_around_links(text, true)
}

/// [`mask_links`], and the node's finding records blanked with it (#2360).
///
/// **What every node-scoped claim reading scans.** A link's `claim_tag` is the edge's claim; a
/// record's `detail` is the gate's sentence about the node, or a reader's doubt about it, and
/// an evidence tag written in one is nobody's claim at all. Both sit in the node's bytes, and a
/// byte scan cannot tell either from the node's prose, so both are blanked before it runs.
/// The record still counts as the one open question it is: [`has_open_claim`] and
/// [`open_claims`] read that from the parsed block, not from here.
pub(crate) fn mask_links_and_records(text: &str) -> String {
    mask_links(&crate::findings::mask(text))
}

/// The complement of [`mask_links`]: blank everything *outside* the top-level `links:` block.
///
/// Same offsets, opposite survivor. A reader looking for where an *edge* finding belongs wants
/// the one region [`mask_links`] throws away, and wants the rest thrown away for the same
/// reason: a token that names a link — a relationship verb, a target path, a `claim_tag` — can
/// appear in the node's own prose, and a search over the whole file answers with whichever came
/// first rather than with the edge. See `lint::json::span_for`, which asks both questions.
pub(crate) fn mask_outside_links(text: &str) -> String {
    mask_around_links(text, false)
}

/// Blank one side of the top-level `links:` block, keeping every byte offset.
///
/// `blank_inside` picks the side: `true` blanks the block, `false` blanks everything else.
/// Blanked rather than removed, exactly as [`crate::markdown::mask_fenced`] blanks a fence —
/// every offset a caller reports stays meaningful in the original bytes, which is the whole
/// reason either direction is useful for locating something.
fn mask_around_links(text: &str, blank_inside: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for raw in text.split_inclusive('\n') {
        let (line, nl) = match raw.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (raw, ""),
        };
        // A top-level key closes the block. Only a top-level one: every line of the block is
        // indented, and a blank line inside it is still inside it.
        if inside && !line.trim().is_empty() && indent_of(line) == 0 {
            inside = false;
        }
        if !inside && line.trim_end().strip_suffix(':') == Some(LINKS_KEY) {
            inside = true;
        }
        if inside == blank_inside {
            crate::markdown::blank_into(line, &mut out);
        } else {
            out.push_str(line);
        }
        out.push_str(nl);
    }
    out
}

// ── serving claims, not counting them ─────────────────────────────────────────
//
// The counter answers *how many*. An agent needs *which*, with the standing attached, and
// that is a different return type over the same discrimination. Everything below reuses
// `is_narrated`, `mask_fenced` and `tag_of` rather than re-deriving them: a second reading
// of what counts as a claim is how a corpus comes to be described two ways at once, and
// this module exists because that already happened once.
//
// The invariant is asserted rather than assumed — see `served_claims_match_the_count`.

/// Where a served claim was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaimScope {
    /// A tagged statement in the node's prose or in a property value.
    Statement,
    /// A property the class declared `type: claim`, whose value is the tag itself. The
    /// standing is the *node's*, not one sentence's.
    Node,
    /// A link's `claim_tag`. The standing is the *edge's* — it belongs to two nodes at once
    /// and to neither's prose, which is why it is counted as its own population rather than
    /// folded into the node's (#857).
    Edge,
}

/// One assertion a node makes, with the standing it makes it at.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ServedClaim {
    /// The statement, tag removed. For a node-level standing, the property that carries it.
    pub text: String,
    /// `verified`, `inference`, or `open` — never inferred, only read.
    pub standing: &'static str,
    pub scope: ClaimScope,
    /// The declared `type: claim` property this came from, when it came from one.
    pub property: Option<String>,
    /// The scope the tag carries, as free text — `as proposed`, `for the snapshot`. `None` for a
    /// bare tag, which is the large majority. See [`Tag::qualifier`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifier: Option<String>,
    /// For an open claim marked `unanswerable` with one of the three reasons, that reason
    /// (RFC-0061). Not served by the claims surface, whose contract this does not change; the
    /// `open-questions` entry is where a reader meets it.
    #[serde(skip)]
    pub unanswerable: Option<&'static str>,
    /// For [`ClaimScope::Edge`]: the relationship the edge asserts. `None` otherwise.
    ///
    /// Beside `text` rather than parsed back out of it, because a consumer that wants the
    /// graph wants the two halves and a renderer wants the sentence, and splitting a
    /// formatted string is how those two come to disagree about an arrow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relationship: Option<String>,
    /// For [`ClaimScope::Edge`]: the target, as the node wrote it. `None` otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Byte offset of the marker, so two passes can tell one occurrence from another.
    /// Not part of the served contract; used to dedupe.
    #[serde(skip)]
    at: usize,
    /// Where the statement's words sit in the node's bytes, the marker excluded: the sentence
    /// up to the marker, and the rest of it after the marker when the marker was written
    /// inside the sentence (empty when it followed the full stop). Both empty for a claim not
    /// read from prose.
    ///
    /// `text` is these two joined and collapsed, so it is not in the node when the marker sat
    /// inside the sentence. A reader asking which claims a verbatim quotation of the node
    /// covers asks it of these ranges, not of `text` — see `citation::local::governing`.
    /// Not part of the served contract.
    #[serde(skip)]
    pub(crate) wording: [std::ops::Range<usize>; 2],
}

/// The line `at` sits at the end of, and the one that follows it.
///
/// `at` is the index of a `\n`, so `at + 1` is always a char boundary and always in range.
fn line_before(text: &str, at: usize) -> &str {
    let from = text[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
    &text[from..at]
}

fn line_after(text: &str, at: usize) -> &str {
    let rest = &text[at + 1..];
    rest.split('\n').next().unwrap_or(rest)
}

/// One bare word usable as a YAML key: `description`, `state_share`, `note.2`.
fn is_key_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `description: |`, `notes: >-` — the line that *opens* a block scalar and holds none of it.
///
/// The prose starts on the next line, so the break after this one ends a statement even
/// though what follows is ordinary wrapped prose. Without this arm a claim in the first
/// sentence of a `description:` block reaches back over the header and serves `class: gage
/// label: Riffle description: |` as part of what the corpus asserted.
fn is_block_scalar_header(line: &str) -> bool {
    line.trim().split_once(':').is_some_and(|(key, rest)| {
        is_key_token(key) && matches!(rest.trim(), "|" | "|-" | "|+" | ">" | ">-" | ">+")
    })
}

/// A list marker at the head of a line: `- `, `* `, `+ `.
///
/// **Numbered markers are not here, and were.** `1. ` is indistinguishable from a wrapped line
/// beginning with a year, and the corpora are full of sentences that end in one: reading the
/// marker cost 26 of 12,739 served claims, each truncated to the four digits and the stop —
/// *"adopted 29 September\n2023. [verified]"* served as `2023.`. Nothing is lost by leaving them
/// out, because `1. ` already ends the item above it as an ordinary full stop; the `1)` spelling
/// occurs in none of the seven corpora measured.
fn starts_with_list_marker(line: &str) -> bool {
    line.strip_prefix(['-', '*', '+'])
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// `key:` or `key: value` — the shape of a YAML mapping key.
///
/// A shape and not a fact: wrapped prose has it too, which is what [`continues_prose`] is for.
fn has_key_shape(line: &str) -> bool {
    line.split_once(':').is_some_and(|(key, rest)| {
        is_key_token(key) && (rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

/// A line's leading whitespace, in bytes.
///
/// Bytes rather than columns, and they are the same number here: YAML forbids a tab in
/// indentation, so every byte this counts is one space.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Whether the key-shaped `next` is a sentence wrapped onto this line rather than a new key.
///
/// **Prose wraps, and a wrapped line is often exactly the shape of a key.** Reading
/// `decades:` below as a key ends the statement at the wrap and serves the claim without its
/// subject:
///
/// ```text
///   The oats outlasted the horses by
///   decades: there were still 22,498 acres of them in 1954. [verified]
/// ```
///
/// That is the defect [`ends_statement`] was rewritten to remove — *a wrap column is not a
/// sentence length* — surviving in the one case where the break carries a colon with it.
/// Across sixteen derived corpora, 2,765 nodes and 16,297 served claims, **125 claims (0.77%)
/// are truncated this way**, and every repair is a claim getting longer: not one served claim
/// in the population loses text.
///
/// **Deleting the arm instead is not available.** It changes 1,559 of the 16,297 (9.57%),
/// nearly all by letting a statement run back over a real key — `class: gage label: Riffle
/// description: |` served as part of what the corpus asserted. So the job is to tell the two
/// apart, and the answer is that a wrapped line is known by **what stands above it and where**.
///
/// Ground truth for that is the YAML tokenizer, which says exactly which lines carry a real
/// key. Of 41,248 key-shaped lines in the population, **404 are not keys**; the two tests
/// below leave 35, and misread **no real key as prose**:
///
/// - **Structure above means structure here.** A sentence can only wrap onto this line if the
///   line above it was prose. A blank line, a key, a list item and a `#` comment are each a
///   line no sentence continues from. This alone takes 404 down to 31 — and calls 6,209 real
///   keys prose, because a key's predecessor is often a plain multi-line scalar.
/// - **A dedent is a key.** Block-scalar content is indented past the header that opened it,
///   so a line standing to the left of the one above it has left the block the prose was in.
///   That is what separates a wrap from `still_in_force:` returning to the mapping, and it
///   costs 4 of the 35: 31 to 35, and 6,209 real keys misread to none.
///
/// A third rule was measured and dropped: vetoing a predecessor that ends in `.`, `!` or `?`
/// on the ground that its sentence is already over. It is sound and it is redundant — the
/// scan in [`statement_around`] stops at that stop anyway — and it costs 19 of the 35 repairs
/// for no served claim either way.
///
/// The residue is 35 lines, and it is one shape: a paragraph that genuinely opens
/// `Sources: […]` or `Corollary: …`, below a blank line or below a display equation indented
/// further than it is. Both predecessors are the ones that say "structure", and a rule that
/// read them as prose would give back the 6,209.
fn continues_prose(prev: &str, next: &str) -> bool {
    let above = prev.trim();
    if above.is_empty()
        || has_key_shape(above)
        || starts_with_list_marker(above)
        || above.starts_with('#')
    {
        return false;
    }
    indent_of(next) >= indent_of(prev)
}

/// Whether `next` opens a new block rather than continuing the one above it.
///
/// **A heading, a table row and a block quote are deliberately not here.** They were, and
/// measurement removed them: across seven derived corpora the arm changed 12 of 12,739 served
/// claims, and in most of those it was wrong. A wrapped block quote prefixes *every* one of its
/// lines with `>`, and a wrapped comment every line with `#`, so those characters mark a
/// continuation at least as often as a start — the arm cut sentences in half mid-clause
/// (`> and equipment sufficient for all students…`). What made it nearly inert is that a real
/// heading or table almost always has a blank line above it, which the arm below already reads.
///
/// **`prev` is read, and only for the key arm.** A list marker is decidable from its own line;
/// a key is not. See [`continues_prose`].
fn starts_a_block(prev: &str, next: &str) -> bool {
    let line = next.trim_start();
    starts_with_list_marker(line) || (has_key_shape(line) && !continues_prose(prev, next))
}

/// Whether the stop at `at` is part of a word rather than the end of a sentence.
///
/// #562 recorded this residue as blocked: "fixing it means a word list." Measurement
/// overturned that. Across 18 derived corpora — 16,096 served claims — 179 statements were
/// truncated at a stop that ends no sentence, and **146 of the 179 (82%) are decidable from
/// the text alone**, no dictionary of English abbreviations required. Four rules, in the
/// order of how much each one bought:
///
/// - **A period between single letters is not a terminator.** `U.S.` and `A.B.L.E.` are
///   `(letter .)+`: the letter before the stop is single — its own predecessor is a stop —
///   so the stop closes the initialism, not the sentence. 129 of the 179, and it reads
///   `e.g.` and `i.e.` for free because the shape carries no case.
/// - **An ellipsis is not a terminator.** Three stops in a row are one mark; only the last
///   ever sees following whitespace, so two stops behind this one veto it. 21 of 179.
/// - **A stop inside a Markdown link target is not a terminator.** `](…/orc/3317.)` — the
///   stop lives inside `](…)`. A target contains no whitespace, so scanning back to the
///   nearest whitespace and finding `](` still open means the stop is part of the URL.
///   9 of 179, and the same argument holds for a `?` in a query string.
/// - **A single capital before the stop, and a capitalised word after it, is an initial in
///   a name.** `Saul E. Allen`. 6 of 179.
///
/// The remaining 14 — `Supp.`, `Jr.`, `No.`, `Corp.` — are short capitalised abbreviations
/// that **only a word list can tell from a sentence end, and there deliberately is none.**
/// A word list is English compiled into the binary and applied to every corpus in every
/// domain; it is wrong for the first corpus written in another register or another
/// language. That residue is 0.09% of all served claims, is pinned by a test below as a
/// recorded boundary, and stays.
fn stop_is_lexical(text: &str, at: usize) -> bool {
    let before = &text[..at];
    if text.as_bytes()[at] == b'.' {
        if before.ends_with("..") {
            return true;
        }
        let mut rev = before.chars().rev();
        let prev = rev.next();
        let second = rev.next();
        if prev.is_some_and(char::is_alphabetic) && second == Some('.') {
            return true;
        }
        if prev.is_some_and(char::is_uppercase)
            && second.is_none_or(|c| !c.is_alphanumeric())
            && text[at + 1..]
                .trim_start()
                .starts_with(|c: char| c.is_uppercase())
        {
            return true;
        }
    }
    // Backwards to the nearest whitespace: a `](` still open at the stop puts it inside a
    // link target. A `)` on the way closes any target the token opened.
    let bytes = before.as_bytes();
    let mut i = before.len();
    while i > 0 {
        match bytes[i - 1] {
            b')' => return false,
            b'(' if i >= 2 && bytes[i - 2] == b']' => return true,
            b if b.is_ascii_whitespace() => return false,
            _ => i -= 1,
        }
    }
    false
}

/// Where the sentence ends if the terminator at `at` ends one, and `None` if it does not.
///
/// A full stop only does when what follows it closes rather than continues. `agent-conduct.md)`
/// and `3.5` are one token each, and reading the dot inside them as a boundary starts a served
/// claim at `md) says it exists to catch …` — a fragment beginning mid-word. Rare while
/// statements were clipped at every line break, because a nearer `\n` usually won; common once
/// they are not.
///
/// Closing markup does not continue it. This prose ends emphasised sentences `**like this.**`
/// and parenthesised ones `(like this.)`, and a rule that demanded whitespace immediately after
/// the stop read a whole paragraph as one unterminated sentence — which is how a served claim
/// reached 1,586 characters before this arm existed.
///
/// And what follows is not the whole story: a stop that closes an abbreviation rather than a
/// sentence — `U.S. Census` — is followed by exactly the whitespace this test asks for. See
/// [`stop_is_lexical`] for the four shapes that veto it.
fn sentence_end(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at + 1..];
    let trimmed = rest.trim_start_matches(['*', '_', '`', ')', ']', '"', '\'']);
    let closes = trimmed.chars().next().is_none_or(char::is_whitespace);
    (closes && !stop_is_lexical(text, at))
        // Past the markup, not merely past the stop: it closed the sentence before, and
        // leaving it in front of the next one serves `** The gauge is read weekly.`
        .then_some(at + 1 + (rest.len() - trimmed.len()))
}

/// Whether the line break at `at` ends the statement before it.
///
/// **A bare line break does not.** Corpus prose lives in `description: |` blocks and is hard
/// wrapped at whatever column its author writes to, so a `\n` inside a paragraph is a soft
/// wrap that no one chose the position of. Treating it as a sentence boundary — which this
/// did — truncated **8,565 of 14,250 claims (60%)** across twelve derived corpora to whatever
/// happened to fall on the tag's own line, and gave the same claim two different texts in two
/// nodes that wrapped it differently. The tell is in the shape of the old distribution: its
/// 95th percentile was 87 characters and its longest was 206, which is a wrap column and not
/// a sentence length.
///
/// What ends a statement is a **block** boundary, in the sense markdown already means: a blank
/// line, a new list item, a heading, a table row, a block quote, a new YAML key — or, looking
/// backwards, the block-scalar header that opened the block this statement is in.
///
/// **A new YAML key is not decidable from its own line**, because wrapped prose is shaped like
/// one, so the line above is read too. That is [`continues_prose`], and it is where the wrap
/// column was still deciding 125 of the population's claims after the rewrite above.
fn ends_statement(text: &str, at: usize) -> bool {
    let prev = line_before(text, at);
    if is_block_scalar_header(prev) {
        return true;
    }
    let next = line_after(text, at);
    next.trim_start().is_empty() || starts_a_block(prev, next)
}

/// Where the block containing `from` ends: the first line break that closes it, or the end
/// of the text.
///
/// **The bound a forward scan needs, in the same terms as the backward one.** A scanner that
/// crosses lines to find a construct's end has to stop somewhere, and an unbounded scan is a
/// worse bug than the line-scoped one it replaces: a single unbalanced `[` anywhere in a file
/// then blinds the scanner for everything below it, with the finding count going *down* as a
/// corpus grows. One derived corpus has exactly that, in quoted source text —
/// `as_written: "against 37 on the [Cupp"`.
///
/// The boundary is [`ends_statement`]'s, unchanged and for the same measured reasons, so a
/// construct may cross a soft wrap and may not cross into the next list item, YAML key or
/// paragraph. [`super::cmd::lint::checks`] is the second caller.
pub(crate) fn block_end(text: &str, from: usize) -> usize {
    let mut at = from;
    while let Some(rel) = text[at..].find('\n') {
        let nl = at + rel;
        if ends_statement(text, nl) {
            return nl;
        }
        at = nl + 1;
    }
    text.len()
}

/// Drop what introduces a statement rather than being part of it.
///
/// The block boundary above stops *at* a list marker or a YAML key rather than skipping over
/// it, which is what makes it a boundary; both then have to come off the front.
/// One line of prose.
///
/// A statement that spans a wrapped paragraph carries the file's line breaks and its block
/// indentation, and neither is part of what the corpus asserted — without this the same
/// sentence wrapped at two columns is two different strings, which is the defect one layer
/// down from the one this function exists to fix.
pub(crate) fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = false;
    for c in s.chars() {
        if c.is_whitespace() {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
            }
            pending = false;
            out.push(c);
        }
    }
    out
}

/// `out` less a list marker or YAML key at its front.
///
/// A suffix of `out`, uncollapsed, so a caller can tell how many bytes of the source the
/// lead-in took.
fn strip_lead_in(out: &str) -> &str {
    let out = match out.strip_prefix(['-', '*', '+']) {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => out,
    };
    // A claim written on the same line as its YAML key — `description: Finding a node. [open]`
    // — starts at the line boundary, so the key comes with it. The key is not part of what
    // the corpus asserted. Stripped only for a real key: one token, no spaces, then `: `.
    let key_len = out
        .find(": ")
        .filter(|i| !out[..*i].contains(char::is_whitespace) && *i > 0);
    match key_len {
        Some(i) => out[i + 2..].trim(),
        None => out,
    }
}

/// The sentence a marker sits in, with the marker removed.
///
/// Two shapes occur and both are in the corpus. A tag usually *follows* a completed
/// sentence — `"…converted by a rating curve. [verified]"` — and sometimes sits inside one:
/// `"Whether the money and the vote are connected is `[open]`"`. Reading only the first
/// would truncate every mid-sentence claim to its opening clause.
///
/// See [`ends_statement`] for what a sentence is bounded by, which is not the line it is
/// written on.
///
/// Also returns where that sentence's words sit in `text` — see [`ServedClaim::wording`].
fn statement_around(text: &str, start: usize, end: usize) -> (String, [std::ops::Range<usize>; 2]) {
    // A tag is often written `[open]`, and *those* backticks belong to the marker rather than
    // to the sentence. Both sides are required before either is taken: a lone backtick before
    // the tag usually closes a code span — `the `reach` [verified]` — and eating it corrupts
    // the text. Where the pair is real, taking it is what uncovers the full stop underneath;
    // leaving it hidden made the sentence read as unterminated, and **191 of those 14,250
    // claims were served as the empty string** because the only thing after the last full stop
    // was the marker's own opening backtick.
    let wrapped = text[..start].ends_with('`') && text[end..].starts_with('`');
    let (start, end) = if wrapped {
        (start - 1, end + 1)
    } else {
        (start, end)
    };

    let before = text[..start].trim_end();
    // A terminator immediately before the marker belongs to the claim's own sentence, so the
    // search for where that sentence began has to start behind it.
    //
    // **Under closing markup too.** This prose ends emphasised sentences `**like this.**`, and
    // reading only the last byte of `before` called them unterminated — so the scan looked for
    // the sentence's start *behind* a full stop it had already passed, landed just after the
    // `**`, and returned nothing. 68 of 14,250 real claims came back as the empty string.
    let stem = before
        .trim_end_matches(['*', '_', '`', ')', ']', '"', '\''])
        .trim_end();
    let terminated = stem.ends_with(['.', '!', '?']);
    // Only the *search* starts behind the stop. The text keeps the markup that closed it, or a
    // statement opening `**` would be served without the `**` that shuts it.
    let head_end = if terminated {
        stem.len() - 1
    } else {
        before.len()
    };
    let head_start = text[..head_end]
        .char_indices()
        .rev()
        .find_map(|(i, c)| match c {
            '.' | '!' | '?' => sentence_end(text, i),
            '\n' if ends_statement(text, i) => Some(i + 1),
            _ => None,
        })
        .unwrap_or(0);
    let head = &text[head_start..before.len()];
    let mut out = head.trim().to_string();
    let mut tail = end..end;
    if !terminated {
        let stop = text[end..]
            .char_indices()
            .find_map(|(i, c)| match c {
                '.' | '!' | '?' => sentence_end(text, end + i).map(|e| e - end),
                '\n' if ends_statement(text, end + i) => Some(i + 1),
                _ => None,
            })
            .unwrap_or(text.len() - end);
        out.push_str(&text[end..end + stop]);
        tail = end..end + stop;
    }
    let full = out.trim();
    let kept = strip_lead_in(full);
    // Where the words are in `text`: the head less its lead-in, and the rest of the sentence
    // when the marker sat inside it. The marker itself is in neither.
    let words = head_start + (head.len() - head.trim_start().len()) + (full.len() - kept.len());
    let wording = [words.min(before.len())..before.len(), tail];
    (collapse_whitespace(kept), wording)
}

/// Every asserted marker in `text`, as a claim.
///
/// Masked exactly as the counter masks — fenced blocks only. Inline code is **not** a
/// mention signal: 80% of a mature corpus's `[open]` tags are backticked and are claims, and
/// treating backticks as narration understated that repository's open questions fivefold.
fn prose_claims(text: &str) -> Vec<ServedClaim> {
    let masked = crate::markdown::mask_fenced(text);
    let mut out = Vec::new();
    for (tag, standing) in [
        (VERIFIED, "verified"),
        (INFERENCE, "inference"),
        (OPEN, "open"),
    ] {
        for (i, _) in masked.match_indices(tag) {
            if is_narrated(&masked, i, i + tag.len()) {
                continue;
            }
            let (text, wording) = statement_around(&masked, i, i + tag.len());
            out.push(ServedClaim {
                text,
                standing,
                scope: ClaimScope::Statement,
                property: None,
                qualifier: None,
                unanswerable: None,
                relationship: None,
                target: None,
                at: i,
                wording,
            });
        }
    }
    // …and the scoped ones, by the same rules the counter uses, so the list and the tally
    // cannot disagree about what the node claims.
    for tag in detail_tags(&masked) {
        let Some(parsed) = tag_from_inner(&tag.inner) else {
            continue;
        };
        let Some(qualifier) = parsed.qualifier else {
            continue;
        };
        if is_narrated(&masked, tag.start, tag.end + 1) {
            continue;
        }
        let (text, wording) = statement_around(&masked, tag.start, tag.end + 1);
        out.push(ServedClaim {
            text,
            standing: match parsed.standing {
                VERIFIED => "verified",
                INFERENCE => "inference",
                _ => "open",
            },
            scope: ClaimScope::Statement,
            property: None,
            qualifier: Some(qualifier),
            unanswerable: terminal_reason(parsed.unanswerable),
            relationship: None,
            target: None,
            at: tag.start,
            wording,
        });
    }
    out.sort_by_key(|c| c.at);
    out
}

/// The standings a node declares structurally, in properties its class typed `claim` — and
/// the standings of its entries, in the `claim` field of a `list`'s record.
///
/// A value that is *already bracketed* is visible to the prose pass too. The counter
/// subtracts a tally to correct for that; a list cannot, because it has to know *which*
/// occurrence is the duplicate — so this pass reports the byte offset of the value and the
/// caller drops the prose claim that sits inside it.
///
/// **An entry's standing is a statement, not the node's** (RFC-0050). It is served
/// [`ClaimScope::Statement`] — a tagged statement "in a property value", which is what an
/// entry is — so [`node_standing`], which reads [`ClaimScope::Node`] alone, does not take an
/// `[open]` entry as the standing of a node that may itself be `[verified]`. That is the
/// half of #1382 the narrowed reach in [`declared_values`] does not cover: a corpus that
/// *declared* the field still has it counted, as one claim per entry.
fn structural_claims(text: &str, fields: &[String]) -> Vec<ServedClaim> {
    if fields.is_empty() {
        return Vec::new();
    }
    let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return Vec::new();
    };
    // Where each value sits in the raw bytes, so a bracketed one can be matched against the
    // prose pass's finding. Searched forward from the last sighting of the same string,
    // because entries repeat their tags: five `[open]` entries are five offsets, and all
    // five at the first would leave four prose sightings undropped.
    let mut from: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    declared_values(&doc, fields)
        .into_iter()
        .filter_map(|d| {
            // Through `parse_tag` and not `tag_of`, so a structural value that carries a
            // qualifier — `status: "[verified — as proposed]"` — keeps it. `tag_of` is that
            // function's standing half; reading the value twice would let the two disagree.
            let parsed = parse_tag(&d.value)?;
            let standing = bare_standing(parsed.standing)?;
            let needle = d.value.trim().to_string();
            let start = from.get(&needle).copied().unwrap_or(0);
            let at = text
                .get(start..)
                .and_then(|rest| rest.find(&needle))
                .map_or(start, |i| start + i);
            from.insert(needle.clone(), at + needle.len().max(1));
            let (text, scope) = match d.entry {
                None => (d.property.clone(), ClaimScope::Node),
                Some(n) => (format!("{} item {n}", d.property), ClaimScope::Statement),
            };
            Some(ServedClaim {
                text,
                standing,
                scope,
                property: Some(d.property),
                qualifier: parsed.qualifier,
                unanswerable: terminal_reason(parsed.unanswerable),
                relationship: None,
                target: None,
                at,
                wording: Default::default(),
            })
        })
        .collect()
}

/// Every claim a node makes, prose and structure both.
///
/// The list form of [`count_in_node`], and held to it: the two must agree tag for tag, or
/// the corpus is described one way by `status` and another way by the agent surface.
pub fn claims_in_node(text: &str, fields: &[String]) -> Vec<ServedClaim> {
    // The links block is masked out of the prose pass and not out of the structural one: a
    // link's `claim_tag` is the *edge's* claim and [`edge_claims`] serves it, while a class
    // that declared a claim-typed property is entitled to have it read wherever it wrote it.
    let masked = mask_links_and_records(text);
    let structural = structural_claims(text, fields);
    let mut prose = prose_claims(&masked);

    // Drop the prose sighting of a structural value that was written bracketed. Matched by
    // position rather than by count: `claim_tag: "[open]"` and a genuine `[open]` elsewhere
    // in the same node are two claims, and subtracting one from a tally cannot tell them
    // apart.
    for s in &structural {
        if let Some(i) = prose
            .iter()
            .position(|p| p.standing == s.standing && p.at >= s.at && p.at < s.at + 64)
        {
            prose.remove(i);
        }
    }

    let mut all = structural;
    all.extend(prose);
    all.sort_by_key(|c| c.at);
    all
}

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
    count_in_masked_node(&mask_links(text), text, fields)
}

/// The tally of a node whose prose pass reads `masked` and whose structural pass reads `text`.
fn count_in_masked_node(masked: &str, text: &str, fields: &[String]) -> ClaimCounts {
    let mut counts = count_in_source(masked);
    let structural = count_structural(text, fields);
    let bracketed = count_bracketed_structural(text, fields);
    counts.add(structural);
    // Subtract what both passes saw.
    counts.verified -= bracketed.verified.min(counts.verified);
    counts.inference -= bracketed.inference.min(counts.inference);
    counts.open -= bracketed.open.min(counts.open);
    counts
}

/// Structural values that are *also* visible to the text scan, i.e. already bracketed.
fn count_bracketed_structural(text: &str, fields: &[String]) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    if fields.is_empty() {
        return counts;
    }
    let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return counts;
    };
    let mut values = Vec::new();
    structural_values(&doc, fields, &mut values);
    for v in values {
        let trimmed = v.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        match tag_of(trimmed) {
            Some(VERIFIED) => counts.verified += 1,
            Some(INFERENCE) => counts.inference += 1,
            Some(OPEN) => counts.open += 1,
            _ => {}
        }
    }
    counts
}

/// **The** open-claim predicate: does this node carry a claim nobody has closed?
///
/// One function, because it was three: inlined at three call sites in `cmd/` and again in
/// the MCP server, each spelling `label.starts_with('?') || text.contains("[open]")` for
/// itself. RFC-0006 names the copies, and a fourth is where the next divergence goes.
///
/// # It was called `is_open_question`, and that was the wrong name
///
/// Renamed by RFC-0037 (#569) on a measurement. Over the 16 corpora in 18 derived
/// repositories — 2,770 tracked instance nodes — this predicate matches **1,665, or 60.1%**.
/// Per corpus that runs **0% to 92.0%**, and the floor is a ten-node prototype: the fifteen
/// corpora past that size run 17.3% to 92.0%. Sixty percent of a corpus is not a set of
/// questions; it is the ordinary state of a corpus that tags its evidence, and the tags are
/// the point. What the four arms measure is *a claim's standing inside a node*, and three of
/// them say nothing whatever about what the node **is**. One corpus declares a `type: claim`
/// property called `attestation_standing`, and its `technique/blast-beat.yml` — labelled
/// *"Blast Beat"* — reads `open`, because how well the technique is attested is genuinely
/// unsettled. That is the field working exactly as designed, on a node that is not a
/// question.
///
/// The old name asserted the other thing, and four surfaces called it believing the other
/// thing. Only **31 of the 1,665 — 1.9%** are instances of a class named for a question at
/// all, and three corpora have built such a class (`question` twice, `inquiry` once); read
/// against just those three, where the class exists to be used, it is **4.9%**. Either
/// reading is wrong by more than a factor of twenty as a statement about node identity.
/// [`is_question_node`] is that statement, and it is a different function with a different
/// population.
///
/// The arms, the command, the report field and the MCP tool are all still called
/// `open_questions`: nothing about the computation changed here, so contract 0.24.0 does not
/// bump. Only this symbol moved, and only so that a caller has to choose.
///
/// # Three arms, and the contract says so
///
/// The arms are frozen in `yidam/sdks/parity/mcp/tools.json` (`open_questions`), because
/// this function and a conforming MCP server elsewhere must answer identically over the same
/// corpus. When the structural arm landed here it did not land there: the contract still
/// said two and forbade a third by name, so `yidam open-questions` and a server that
/// implemented the contract *correctly* disagreed — which is the exact failure the freeze
/// exists to prevent, with the CLI as the one that moved. Reported from a repository holding
/// both.
///
/// A change to the arms is a change to that file and a bump of its `contract` version. It is
/// not a local decision, and the compiler will not tell you.
///
/// # And an edge's `open` is not one of them
///
/// Contract 0.21.0 added an edge arm to the *tool*, and it is not here: an open edge is a
/// question in its own right, listed beside the node ones rather than promoting the node that
/// authors it (#857). So the `links:` block is masked out of the prose arm below, where a
/// bracketed `claim_tag: "[open]"` used to be read as an `[open]` in the node's own sentences.
/// [`edge_claims`] is where that standing is answered for, and the surfaces call both.
pub fn has_open_claim(label: &str, text: &str, fields: &[String]) -> bool {
    // Delegated, not respelled. Splitting the name must not split the rule: two copies of
    // `starts_with('?')` is what RFC-0006 removed, and re-creating one inside the function
    // that was renamed for clarity would be the same defect wearing the repair's clothes.
    is_question_node(label)
        // Masked, for the same reason the counter is: a node explaining what `[open]` means
        // is not thereby an open question.
        || count_tag(&crate::markdown::mask_fenced(&mask_links_and_records(text)), OPEN) > 0
        // The terminal form in prose (RFC-0061). A terminal claim is still an open claim, and
        // the bare-token arm above cannot see a bracket that carries a detail. Without this, an
        // author who marked their only `[open]` unanswerable would take the node off every
        // surface instead of moving it to the unanswerable heading. No corpus wrote the form
        // before the RFC, so no existing membership moves.
        || terminal_forms(&crate::markdown::mask_fenced(&mask_links_and_records(text))) > 0
        || count_structural(text, fields).open > 0
        // A question `yidam propose` carried here. RFC-0020 put it where this predicate
        // looks, deliberately, and moving it out of the prose must not move it out of view:
        // the whole point of carriage is that somebody meets the finding on the node.
        //
        // **Discoverable here and not counted as a claim.** [`count_in_node`] does not read
        // records, and that asymmetry is the correction rather than an oversight — *is this
        // node carrying an open question* and *what does this corpus assert* are different
        // questions, and the paragraph form could only answer them the same way.
        || crate::findings::parse(text)
            .iter()
            .any(|f| f.standing.trim() == "open")
}

/// Every terminal form `text` writes wrongly, with how, for `claim-tag-malformed`.
///
/// Read over the text the counter reads: fenced blocks masked and inline code kept, because a
/// backticked tag is a claim like any other and a backticked misuse is still owed. A tag the
/// sentence only reports is skipped, as the counter skips it: "an earlier draft said
/// `[open — unanswerable: no filing exists]`" counts as nothing, so it is not "still owed".
pub(crate) fn unanswerable_misuses(text: &str) -> Vec<(DetailTag, UnanswerableMisuse)> {
    let masked = crate::markdown::mask_fenced(text);
    detail_tags(&masked)
        .into_iter()
        .filter(|t| !is_narrated(&masked, t.start, t.end + 1))
        .filter_map(|t| unanswerable_misuse(&t.inner).map(|m| (t, m)))
        .collect()
}

/// Prose `[open — unanswerable: …]` tags in already-masked text, valid reason or not.
fn terminal_forms(masked: &str) -> usize {
    detail_tags(masked)
        .iter()
        .filter(|t| {
            tag_from_inner(&t.inner).is_some_and(|p| p.unanswerable.is_some())
                && !is_narrated(masked, t.start, t.end + 1)
        })
        .count()
}

/// What the open claims on a node leave owed (RFC-0061 §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenClaimState {
    /// The node has no open claim: [`has_open_claim`] is false.
    None,
    /// At least one open claim on the node is not terminal, so the node is owed.
    Open,
    /// Every open claim on the node is terminal; the reason is the first in [`open_claims`]'s
    /// order.
    Unanswerable(&'static str),
}

/// The open claims on a node, each with its terminal reason or `None` when it is owed.
///
/// **The order is fixed because the arms have no common file order** (RFC-0061 §2.3): properties
/// declared `type: claim` first, in document order, then prose by byte offset, then the findings
/// carried under `yidam.findings`, which are never terminal. A `?` label is one owed claim, and
/// only when nothing else is open: a question node whose body marks its question unanswerable is
/// a terminal question, and the label is how the reader knew it was a question.
///
/// Empty exactly when [`has_open_claim`] is false. The prose it reads is that predicate's: the
/// bare `[open]` token and the terminal form, not every scoped `[open — …]`, so the state and
/// the membership it qualifies cannot disagree.
pub fn open_claims(label: &str, text: &str, fields: &[String]) -> Vec<Option<&'static str>> {
    let claims = claims_in_node(text, fields);
    let (structural, prose): (Vec<_>, Vec<_>) = claims
        .into_iter()
        .filter(|c| c.standing == "open")
        .partition(|c| c.property.is_some());
    let mut out: Vec<Option<&'static str>> = structural.iter().map(|c| c.unanswerable).collect();
    out.extend(
        prose
            .iter()
            .filter(|c| {
                c.qualifier
                    .as_deref()
                    .is_none_or(|q| unanswerable_rest(q).is_some())
            })
            .map(|c| c.unanswerable),
    );
    out.extend(
        crate::findings::parse(text)
            .iter()
            .filter(|f| f.standing.trim() == "open")
            .map(|_| None),
    );
    if out.is_empty() && is_question_node(label) {
        out.push(None);
    }
    out
}

/// The terminal reasons among [`open_claims`], in its order, repeats kept.
pub fn unanswerable_reasons(claims: &[Option<&'static str>]) -> Vec<&'static str> {
    claims.iter().flatten().copied().collect()
}

/// Whether a node is owed, unanswerable, or carries no open claim (RFC-0061 §2.3).
pub fn open_claim_state(claims: &[Option<&'static str>]) -> OpenClaimState {
    match claims.first() {
        None => OpenClaimState::None,
        Some(_) if claims.iter().any(Option::is_none) => OpenClaimState::Open,
        Some(first) => first.map_or(OpenClaimState::Open, OpenClaimState::Unanswerable),
    }
}

/// The two fields an `open-questions` entry carries for its terminal claims (RFC-0061 §2.5).
///
/// One value for the CLI's JSON, the MCP tool and the text output, so the three cannot disagree
/// about which entries are unanswerable.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Terminal {
    /// The state's reason when every open claim on the entry is terminal. Absent when it is owed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unanswerable: Option<&'static str>,
    /// Every terminal claim's reason, in [`open_claims`]'s order, repeats kept. Present whenever
    /// at least one claim is terminal, including on an entry that is still owed, so no terminal
    /// claim is left on no surface at all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<&'static str>,
}

impl Terminal {
    /// A node entry's fields, from the open claims on it.
    pub fn of_node(label: &str, text: &str, fields: &[String]) -> Self {
        let claims = open_claims(label, text, fields);
        Self {
            unanswerable: match open_claim_state(&claims) {
                OpenClaimState::Unanswerable(reason) => Some(reason),
                OpenClaimState::None | OpenClaimState::Open => None,
            },
            reasons: unanswerable_reasons(&claims),
        }
    }

    /// An edge entry's fields. An edge is its own entry and carries one claim.
    pub fn of_edge(claim: &ServedClaim) -> Self {
        Self {
            unanswerable: claim.unanswerable,
            reasons: claim.unanswerable.into_iter().collect(),
        }
    }
}

/// Whether anything a node's file lists in `open-questions` is still owed (RFC-0061 §2.4).
///
/// The questions clock's predicate: the node entry when it is open and not wholly terminal,
/// or any edge entry the node authors that is open and not terminal. The clock lists owed
/// entries by node path, so the age it reads must hold exactly while one of them does. An
/// age read off [`has_open_claim`] would count the commits a node spent wholly terminal, and
/// an edge question would have no age at all.
///
/// `inst` is `text` as [`crate::parse::parse_instance`] reads it. The caller parsed it already
/// and the edges are read from it rather than from a second parse.
pub fn owes(
    label: &str,
    text: &str,
    inst: &crate::parse::CorpusInstance,
    fields: &[String],
) -> bool {
    if !could_owe(label, text) {
        return false;
    }
    open_claim_state(&open_claims(label, text, fields)) == OpenClaimState::Open
        || edge_claims_of(inst)
            .iter()
            .any(|c| c.standing == "open" && c.unanswerable.is_none())
}

/// Whether [`owes`] could be true of this text at all. False only where it cannot be.
///
/// The questions clock asks [`owes`] of every revision of every node in history, and most
/// of them hold no question (#2255). Every route to an owed entry needs one of four things,
/// so a text with none of them is answered without reading it:
///
/// - **A `?` label.** [`is_question_node`], the one arm that reads no standing.
/// - **The word `open`.** Every standing is matched as written and in lower case: a prose
///   tag by [`OPEN`] and [`detail_tags`], a declared value or an edge's `claim_tag` by
///   [`parse_tag`], which tests [`STANDING_WORDS`] by prefix, and a finding by its
///   `standing:`. YAML folds a line break into a space, so a plain or block scalar cannot
///   join `op` and `en` into the word.
/// - **The word `yidam`.** A finding with no `standing:` is open by default, so a `yidam:`
///   block can owe a question without spelling the word.
/// - **A backslash.** A double-quoted scalar can spell either word by escape (`"\x6fpen"`)
///   or join a line without a space. Such a text is read in full.
fn could_owe(label: &str, text: &str) -> bool {
    is_question_node(label)
        || text.contains("open")
        || text.contains("yidam")
        || text.contains('\\')
}

/// Whether the node **is** a question the corpus has not closed, rather than a node that
/// happens to carry an open claim.
///
/// One arm: a label beginning `?`. It is [`has_open_claim`]'s first arm and the only one of
/// the four that is a statement about the node's identity — the other three read a claim's
/// standing, and a node may hold twenty open claims without being a question itself.
///
/// # The convention, and where it is written down
///
/// `GRAPH.md` declares it and `PROTOCOL.md` step 5 tells a resolution to write it. Before
/// RFC-0037 neither did: the rule lived in `docs/information-architecture.md`, in the frozen
/// contract's prose, and in this function — which is how a downstream re-implementer came to
/// discover it by being silently under-reported (RFC-0001).
///
/// # One surface asks it, and nothing gates on it
///
/// [`has_open_claim`] calls this for its first arm, so the `?` rule has exactly one spelling
/// in the tree. RFC-0037 ratifies the convention and deliberately gates nothing on it, because
/// it is written on **10 nodes of 2,770, in 2 of 16 corpora** — a reader's convention, not a
/// writer's contract, and holding fourteen corpora to a rule nobody told them about is how a
/// permanently non-empty report gets built. The name exists so the concept has one, and so
/// the next surface that wants *is this a question* does not reach for [`has_open_claim`] the
/// way four already did.
///
/// `edge-standing-unheld` is that surface (#2051). It reads a `?` end as no ground at all,
/// because a question's grade says whether it is answered, not what an edge into it rests on.
/// That only withdraws a finding: no check reports a missing `?`, so the convention still
/// asks nothing of a corpus that does not write it. RFC-0037's falsifier still reads the count
/// a quarter on — if it is still at 10 nodes, the convention was declared and not adopted.
pub fn is_question_node(label: &str) -> bool {
    label.trim_start().starts_with('?')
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

fn has_word(hay: &str, word: &str) -> bool {
    hay.split(|c: char| !c.is_alphanumeric()).any(|w| w == word)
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

    // ── unanswerable open claims (RFC-0061) ───────────────────────────────────

    /// The form, any separator, any case: one open claim, terminal, with its canonical reason.
    #[test]
    fn the_terminal_form_is_an_open_tag_with_its_reason() {
        for (value, reason) in [
            (
                "[open — unanswerable: not in the public record]",
                "not in the public record",
            ),
            ("[open: unanswerable — out of scope]", "out of scope"),
            ("[open - Unanswerable;  SUPERSEDED]", "superseded"),
            ("open — unanswerable: superseded", "superseded"),
        ] {
            let tag = parse_tag(value).unwrap_or_else(|| panic!("{value:?} is a tag"));
            assert_eq!(tag.standing, OPEN, "{value:?}");
            assert_eq!(
                tag.unanswerable,
                Some(Unanswerable::Reason(reason)),
                "{value:?}"
            );
        }
        let c = count_in_source("Who paid is [open — unanswerable: superseded].");
        assert_eq!((c.open, c.total()), (1, 1));
    }

    /// A reason off the list, or anything after one, still reads as open and owed.
    #[test]
    fn an_unknown_reason_reads_as_a_plain_open() {
        for value in [
            "[open — unanswerable: no filing exists]",
            "[open — unanswerable: superseded by Q12]",
            "[open — unanswerable]",
        ] {
            let tag = parse_tag(value).unwrap_or_else(|| panic!("{value:?} is a tag"));
            assert_eq!(tag.unanswerable, Some(Unanswerable::Unknown), "{value:?}");
            assert_eq!(
                unanswerable_misuse(&value[1..value.len() - 1]),
                Some(UnanswerableMisuse::UnknownReason),
                "{value:?}"
            );
        }
        let claims = open_claims(
            "x",
            "Who paid is [open — unanswerable: no filing exists].",
            &[],
        );
        assert_eq!(open_claim_state(&claims), OpenClaimState::Open);
        assert!(unanswerable_reasons(&claims).is_empty());
    }

    /// Only `open` takes it, and `unanswerable` must be the whole word.
    #[test]
    fn only_an_open_claim_can_be_unanswerable() {
        for inner in [
            "verified — unanswerable: superseded",
            "inference: unanswerable — out of scope",
        ] {
            assert_eq!(parse_tag(&format!("[{inner}]")), None, "{inner:?}");
            assert_eq!(
                unanswerable_misuse(inner),
                Some(UnanswerableMisuse::NotOpen)
            );
        }
        assert_eq!(parse_tag("[open — unanswerableish: superseded]"), None);
        assert_eq!(unanswerable_misuse("open — unanswerable: superseded"), None);
        assert_eq!(unanswerable_misuse("open — as proposed"), None);
    }

    /// The state over the arms: none, owed, or terminal with the first reason in order.
    #[test]
    fn the_state_is_terminal_only_when_every_open_claim_is() {
        assert_eq!(
            open_claim_state(&open_claims("x", "Nothing open.", &[])),
            OpenClaimState::None
        );
        let both = "A [open — unanswerable: superseded]. B [open].";
        let claims = open_claims("x", both, &[]);
        assert_eq!(open_claim_state(&claims), OpenClaimState::Open);
        assert_eq!(unanswerable_reasons(&claims), vec!["superseded"]);

        let two = "A [open — unanswerable: out of scope]. B [open — unanswerable: superseded]. \
                   C [open — unanswerable: out of scope].";
        let claims = open_claims("x", two, &[]);
        assert_eq!(
            open_claim_state(&claims),
            OpenClaimState::Unanswerable("out of scope")
        );
        assert_eq!(
            unanswerable_reasons(&claims),
            vec!["out of scope", "superseded", "out of scope"]
        );
        assert!(has_open_claim("x", two, &[]));
    }

    /// A `?` label is owed only when nothing else is open; a scoped non-terminal tag is not read.
    #[test]
    fn a_question_label_defers_to_a_terminal_body() {
        let body = "Who paid is [open — unanswerable: not in the public record].";
        assert_eq!(
            open_claim_state(&open_claims("?who paid", body, &[])),
            OpenClaimState::Unanswerable("not in the public record")
        );
        assert_eq!(
            open_claim_state(&open_claims("?who paid", "Nothing tagged.", &[])),
            OpenClaimState::Open
        );
        // `has_open_claim` does not read `[open — which …]`, so neither does the state.
        let scoped = "It is [open — which of the six, not whether].";
        assert!(!has_open_claim("x", scoped, &[]));
        assert_eq!(
            open_claim_state(&open_claims("x", scoped, &[])),
            OpenClaimState::None
        );
    }

    /// Declared properties come before prose, whatever the byte order.
    #[test]
    fn declared_properties_come_before_prose() {
        let text = "label: x\nnotes: \"Earlier [open — unanswerable: superseded].\"\n\
                    claim_tag: \"open — unanswerable: out of scope\"\n";
        let fields = vec!["claim_tag".to_string()];
        let claims = open_claims("x", text, &fields);
        assert_eq!(
            unanswerable_reasons(&claims),
            vec!["out of scope", "superseded"]
        );
        assert_eq!(
            Terminal::of_node("x", text, &fields),
            Terminal {
                unanswerable: Some("out of scope"),
                reasons: vec!["out of scope", "superseded"],
            }
        );
    }

    /// A finding carried as open is never terminal.
    #[test]
    fn a_carried_open_finding_keeps_the_node_owed() {
        let text = "label: x\nnotes: \"[open — unanswerable: superseded]\"\nyidam:\n  \
                    findings:\n    - id: 7f3a1c94b2e1\n      check: orphan-in\n      \
                    detail: nothing links here\n      standing: open\n";
        assert_eq!(
            crate::findings::parse(text).len(),
            1,
            "the fixture carries one finding"
        );
        let claims = open_claims("x", text, &[]);
        assert_eq!(open_claim_state(&claims), OpenClaimState::Open);
        assert_eq!(unanswerable_reasons(&claims), vec!["superseded"]);
    }

    // ── scoped tags (#789) ────────────────────────────────────────────────────

    /// The 39 details this exists for: a qualifier, not a citation.
    #[test]
    fn a_qualified_tag_is_one_claim_at_its_standing() {
        for (text, q) in [
            (
                "The bill raises the base [verified — as proposed].",
                "as proposed",
            ),
            (
                "The row holds [verified — for the snapshot].",
                "for the snapshot",
            ),
            (
                "The list is short [verified — as far as those sections go].",
                "as far as those sections go",
            ),
        ] {
            let c = count_in_source(text);
            assert_eq!(c.verified, 1, "{text:?}");
            assert_eq!(c.total(), 1, "{text:?}");
            let served = claims_in_node(text, &[]);
            assert_eq!(served.len(), 1, "{text:?}");
            assert_eq!(served[0].qualifier.as_deref(), Some(q), "{text:?}");
        }
        // …and an open one, which is the shape `which of the six, not whether` takes.
        let c =
            count_in_source("Whether it is one of six is [open — which of the six, not whether].");
        assert_eq!((c.open, c.total()), (1, 1));
    }

    /// A citation folded into the bracket stays uncounted, because #787 gave it somewhere to go.
    #[test]
    fn a_citation_in_the_bracket_is_still_not_a_tag() {
        assert_eq!(
            count_in_source("The estimate is [verified — Pearl 2009].").total(),
            0
        );
        assert_eq!(parse_tag("[verified — Pearl 2009]"), None);
    }

    /// 79 of the 120 measured details, and the reason the second-standing test runs even after
    /// the narrowing-head test has already matched.
    #[test]
    fn two_standings_in_one_bracket_is_not_one_qualified_claim() {
        for text in [
            "It holds [verified — for the arithmetic; inference for the reading].",
            "It holds [verified — for the figures; open for the ordering].",
            "It holds [verified — for the ratio; inference for the conclusion].",
        ] {
            assert_eq!(count_in_source(text).total(), 0, "{text:?}");
            assert_eq!(parse_tag(&text[9..text.len() - 1]), None, "{text:?}");
        }
        // A nested *bare* tag is a different thing and counts, as it did before any of this: the
        // author wrote `[verified]` in there, and the byte scan is right to see it. What does not
        // happen is the outer bracket also counting as one qualified claim — the total is the
        // nested tag alone.
        let nested = "It holds [inference on the mechanism, [verified] on the measurement].";
        let c = count_in_source(nested);
        assert_eq!((c.verified, c.inference, c.total()), (1, 0, 1), "{c:?}");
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

    #[test]
    fn a_bare_tag_carries_no_qualifier() {
        let t = parse_tag("[verified]").unwrap();
        assert_eq!(t.standing, VERIFIED);
        assert_eq!(t.qualifier, None);
        // and a word that merely starts with a standing is not one
        assert_eq!(parse_tag("[verified-ish]"), None);
        assert_eq!(parse_tag("[openness]"), None);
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

    /// The stated invariant: the list form and the tally agree tag for tag.
    #[test]
    fn the_list_and_the_tally_agree_about_qualified_claims() {
        let text = "One [verified — as proposed]. Two [open]. Three [verified — Pearl 2009]. \
                    Four [verified — for the ratio; inference for the conclusion].";
        let c = count_in_source(text);
        let served = claims_in_node(text, &[]);
        assert_eq!(c.total(), served.len(), "{c:?} vs {served:?}");
        assert_eq!(
            c.total(),
            2,
            "the citation and the two-standing bracket count for nothing"
        );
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

    /// A node explaining the vocabulary is not thereby an instance of it.
    #[test]
    fn a_node_naming_open_in_code_is_not_an_open_question() {
        let text = "class: c\ndescription: The `[open]` tag marks an unanswered claim.\n";
        assert!(!has_open_claim("Evidence tags", text, &[]));
        // And the used form still is.
        assert!(has_open_claim(
            "Evidence tags",
            "description: Unresolved. [open]\n",
            &[]
        ));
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

    // ── serving claims ────────────────────────────────────────────────────────

    /// **The invariant.** The list and the tally are one extraction seen two ways, and a
    /// corpus described one way by `status` and another by the agent surface is the exact
    /// failure this module was written to end.
    ///
    /// Asserted per tag, not on the total: two errors in opposite directions cancel in a
    /// sum, and cancelling is how a disagreement survives a test.
    fn assert_served_matches_counted(text: &str, fields: &[String]) {
        let served = claims_in_node(text, fields);
        let counted = count_in_node(text, fields);
        for (standing, n) in [
            ("verified", counted.verified),
            ("inference", counted.inference),
            ("open", counted.open),
        ] {
            assert_eq!(
                served.iter().filter(|c| c.standing == standing).count(),
                n,
                "{standing}: served {served:#?} against count {counted:?} for:\n{text}"
            );
        }
    }

    #[test]
    fn served_claims_match_the_count() {
        let fields = vec!["claim_tag".to_string()];
        for text in [
            "description: |\n  A fact. [verified]\n  A guess. [inference]\n  A question. [open]\n",
            "description: plain prose with no markers\n",
            "description: |\n  Whether it holds is `[open]` — nobody has checked.\n",
            // Structural, bare: one claim, from the property.
            "class: gage\nproperties:\n  claim_tag: inference\n",
            // Structural, bracketed: seen by both passes, and still ONE claim.
            "class: gage\nproperties:\n  claim_tag: \"[open]\"\n",
            // Both arms at once.
            "class: gage\ndescription: |\n  A fact. [verified]\nproperties:\n  claim_tag: open\n",
            // A node discussing the vocabulary rather than using it.
            "description: |\n  The `[open]` tag marks an unanswered claim.\n  This claim is not [verified]\n",
            // A fenced block is masked in both.
            "description: |\n  ```\n  [verified]\n  ```\n  A real one. [verified]\n",
        ] {
            assert_served_matches_counted(text, &fields);
        }
    }

    /// The text is the statement, not the tag and not the whole node.
    #[test]
    fn a_served_claim_carries_the_statement_it_tags() {
        let c = claims_in_node(
            "description: |\n  Stage is converted by a rating curve. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].standing, "verified");
        assert_eq!(c[0].text, "Stage is converted by a rating curve.");
    }

    /// A tag written mid-sentence carries the whole sentence, not the half before it.
    #[test]
    fn a_mid_sentence_tag_keeps_the_rest_of_the_sentence() {
        let c = claims_in_node(
            "description: |\n  Whether the two are connected is `[open]` and nobody has checked.\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert!(
            c[0].text.contains("nobody has checked"),
            "truncated at the tag: {:?}",
            c[0].text
        );
    }

    /// **A line break inside a paragraph is a soft wrap and not a sentence end.**
    ///
    /// The case the whole rule exists for. Corpus prose is hard wrapped, so before this the
    /// served text was whatever fell on the tag's own line — here, four words of a
    /// twenty-word sentence. Measured across twelve derived corpora, 8,565 of 14,250 claims
    /// were cut this way.
    #[test]
    fn a_claim_wrapped_across_lines_is_served_whole() {
        let c = claims_in_node(
            "description: |\n  The journal prints the whole membership beside both tallies, so the\n  \
             figure is computed rather than supplied. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The journal prints the whole membership beside both tallies, so the figure is \
             computed rather than supplied."
        );
    }

    /// The same claim, wrapped at two different columns, is the same text.
    ///
    /// This is the property that made claim *text* unusable as an identity — see RFC-0008 —
    /// and the one a rule keyed on line breaks cannot have.
    #[test]
    fn where_the_line_breaks_fall_does_not_change_the_claim() {
        let early = claims_in_node(
            "description: |\n  The reach is regulated and the gauge\n  is read weekly. [verified]\n",
            &[],
        );
        let late = claims_in_node(
            "description: |\n  The reach is regulated\n  and the gauge is read weekly. [verified]\n",
            &[],
        );
        assert_eq!(early[0].text, late[0].text, "wrapping changed the claim");
        assert_eq!(
            early[0].text,
            "The reach is regulated and the gauge is read weekly."
        );
    }

    /// A statement stops at the block above it, and never reaches into a sibling key.
    ///
    /// `description: |` holds none of the prose it opens, so the break after it bounds the
    /// first sentence of the block. Without that arm the first claim in every node reached
    /// back over the header and served the node's scalar fields as part of the assertion.
    #[test]
    fn a_statement_does_not_reach_past_the_key_that_opened_it() {
        let c = claims_in_node(
            "class: gage\nlabel: Riffle station\ndescription: |\n  A gauge sits at the riffle. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "A gauge sits at the riffle.");
    }

    /// A blank line ends a statement.
    ///
    /// **One boundary only.** An earlier version of this test put a blank line *and* a list
    /// marker in front of the claim, so either arm could bound it and neither was pinned:
    /// disabling one on purpose left the test green. The paragraph below is ordinary prose,
    /// so the blank line is the only thing that can stop the scan.
    #[test]
    fn a_blank_line_ends_a_statement() {
        let c = claims_in_node(
            "description: |\n  An earlier paragraph runs on\n  for two lines\n\n  the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// A new list item ends the one above it, and the marker is not part of what was
    /// asserted. No blank line here, so the item boundary is the only one available.
    #[test]
    fn a_list_item_ends_the_item_above_it() {
        let c = claims_in_node(
            "description: |\n  - an earlier item with no full stop\n  - the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// **A colon in prose is not a key.** `for that is simple: nobody funds…` splits on a colon
    /// like any YAML line does, and a rule that took the left half for a key would end the
    /// statement there — cutting a sentence in half at a piece of ordinary punctuation. What
    /// distinguishes them is that a key is one bare token.
    #[test]
    fn a_colon_in_prose_does_not_end_a_statement() {
        let c = claims_in_node(
            "description: |\n  The gauge is read weekly and the reason\n  for that is simple: nobody funds a second visit. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The gauge is read weekly and the reason for that is simple: nobody funds a second visit."
        );
    }

    /// **A wrapped prose line beginning `word:` is not a key**, and reading it as one served
    /// this claim without its subject — `there were still 22,498 acres of them in 1954`, with
    /// *the oats* on the line above. 125 of 16,297 claims in sixteen corpora were cut here.
    ///
    /// The fixture is the shape and not merely the text: the line above `decades:` is prose
    /// that stops mid-clause, and no rule that reads `decades:` alone can tell it from a key.
    #[test]
    fn a_wrapped_line_beginning_with_a_word_and_a_colon_is_not_a_key() {
        let c = claims_in_node(
            "description: |\n  The oats outlasted the horses by\n  decades: there were still 22,498 acres of them in 1954. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The oats outlasted the horses by decades: there were still 22,498 acres of them in 1954."
        );
    }

    /// The counterweight, and the one the arm exists for: a key standing to the *left* of the
    /// prose above it has left the block, so it still ends the statement.
    ///
    /// Without this the fix above misreads 6,209 real keys as wrapped prose, and a served
    /// claim runs back over the structure of the node it came from.
    #[test]
    fn a_key_that_dedents_out_of_a_block_still_ends_it() {
        let c = claims_in_node(
            "properties:\n  finding: |\n    the reach is regulated and the gauge is read\n    weekly by the district [verified]\n  standing: open\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "the reach is regulated and the gauge is read weekly by the district"
        );
    }

    /// A key is a key below anything that is **not** prose: a blank line, another key, a list
    /// item, a comment.
    ///
    /// Each of the four is load-bearing, and what each is worth was measured over the
    /// population's 41,248 key-shaped lines by asking a YAML tokenizer which of them carry a
    /// real key. Dropping one arm misreads that many real keys as wrapped prose:
    ///
    /// | arm | real keys misread without it |
    /// |---|---|
    /// | another key above | 20,974 |
    /// | a list item above | 12,219 — a `- target:` item's own `relationship:` |
    /// | a blank line above | 207 |
    /// | a comment above | 2 |
    ///
    /// **Pinned at the boundary and not through a served claim**, because the mistake each
    /// one prevents is at a break no marker sits near: every one of these fixtures serves the
    /// same claim under a rule that gets the boundary wrong, and a test that passes under
    /// both rules pins neither.
    #[test]
    fn a_key_is_a_key_below_anything_that_is_not_prose() {
        for (above, text, key) in [
            (
                "a key",
                "first: a gauge sits at the riffle\nsecond: the reach is regulated\n",
                "\nsecond:",
            ),
            (
                "a list item",
                "links:\n  - target: ../place/lima.yml\n    relationship: nested-in\n",
                "\n    relationship:",
            ),
            (
                "a blank line",
                "description: |\n  the reach is regulated\n\nproperties:\n",
                "\nproperties:",
            ),
            (
                "a comment",
                "properties:\n  # `measured` names the property that carries the total.\n  property: measured\n",
                "\n  property:",
            ),
        ] {
            let at = text.find(key).unwrap();
            assert!(
                ends_statement(text, at),
                "a key below {above} did not end the statement above it"
            );
        }

        // And the counterexample the four are held against: the same key shape, at the same
        // indent, below prose — a wrap, and not a boundary.
        let wrapped = "properties:\n  the total is carried by the\n  property: measured\n";
        let at = wrapped.find("\n  property").unwrap();
        assert!(!ends_statement(wrapped, at));
    }

    /// A sibling key ends the value above it. Neither line carries a full stop, so the key is
    /// the only boundary in reach.
    #[test]
    fn a_sibling_key_ends_the_value_above_it() {
        let c = claims_in_node(
            "first: a gauge sits at the riffle\nsecond: the reach is regulated [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the reach is regulated");
    }

    /// **A backticked tag after a completed sentence used to serve nothing at all.**
    ///
    /// The opening backtick hid the full stop, so the statement read as unterminated and the
    /// text became everything after the previous stop — which was the backtick, and then
    /// nothing. 191 of 14,250 real claims were served as the empty string.
    #[test]
    fn a_backticked_tag_after_a_sentence_serves_the_sentence() {
        let c = claims_in_node("description: The reach is regulated. `[verified]`\n", &[]);
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "The reach is regulated.");
    }

    /// Both sides or neither: a lone backtick before the tag is closing a code span, and
    /// taking it corrupts the text rather than uncovering a full stop.
    ///
    /// The second case is the one that pins the rule. In the first the backtick is a word
    /// away from the tag and no rule would reach it; in the second it is flush against the
    /// marker, which is exactly where a one-sided rule would eat it.
    #[test]
    fn a_code_span_ending_beside_a_tag_keeps_its_backtick() {
        let spaced = claims_in_node("description: The `reach` is regulated [verified]\n", &[]);
        assert_eq!(spaced.len(), 1, "{spaced:#?}");
        assert_eq!(spaced[0].text, "The `reach` is regulated");

        let flush = claims_in_node("description: The gauge reads `stage`[verified] here\n", &[]);
        assert_eq!(flush.len(), 1, "{flush:#?}");
        assert_eq!(flush[0].text, "The gauge reads `stage` here");
    }

    /// **A sentence that ends under emphasis is terminated.**
    ///
    /// `…for seventy years.** [inference]` does not end with a stop as its last byte, so the
    /// scan treated it as mid-sentence and looked for its start *behind* the stop it had
    /// already passed — landing just after the `**` and serving nothing. 68 of 14,250 claims
    /// in twelve corpora came back empty this way.
    #[test]
    fn a_sentence_ending_under_emphasis_is_terminated() {
        let c = claims_in_node(
            "description: |\n  The gauge is read weekly. **A place and its corporation can carry\n  different names for seventy years.** [inference]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "**A place and its corporation can carry different names for seventy years.**"
        );
    }

    /// A numbered item is bounded by its own full stop rather than by a marker rule — which is
    /// why there is no marker rule for it.
    #[test]
    fn a_numbered_list_item_ends_the_item_above_it() {
        let c = claims_in_node(
            "description: |\n  1. an earlier item\n  2. the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// **A year at the head of a wrapped line is not a numbered list.**
    ///
    /// `2023. ` matches `<digits>. ` exactly, and reading it as a marker truncated 26 of the
    /// 12,739 claims in seven corpora to the year and its full stop. The sentence below is the
    /// shape that did it: a date carried onto the next line by the wrap, with the tag after it.
    #[test]
    fn a_year_ending_a_wrapped_line_is_not_a_list_marker() {
        let c = claims_in_node(
            "description: |\n  The district votes under the map now in force, adopted 29 September\n  2023. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The district votes under the map now in force, adopted 29 September 2023."
        );
    }

    /// A dot inside a token is not a sentence end, and a dot under closing markup is.
    #[test]
    fn a_terminator_is_read_by_what_follows_it() {
        let filename = claims_in_node(
            "description: |\n  The rule in agent-conduct.md says so, and this corpus follows it. [verified]\n",
            &[],
        );
        assert!(
            filename[0].text.starts_with("The rule in"),
            "started mid-token: {:?}",
            filename[0].text
        );

        let emphasised = claims_in_node(
            "description: |\n  **The earlier finding stands.** The gauge is read weekly. [verified]\n",
            &[],
        );
        assert_eq!(
            emphasised[0].text, "The gauge is read weekly.",
            "a stop under `**` did not end the sentence before it"
        );
    }

    /// **An initialism's period does not end a sentence.** `U.S.` is `(letter .)+`, and its
    /// last stop is followed by exactly the whitespace a terminator wants — so before this
    /// rule the claim below served as `Census count of each district.` 129 of the 179 false
    /// terminators measured across 18 corpora were this one shape.
    #[test]
    fn an_initialisms_period_does_not_end_a_sentence() {
        let c = claims_in_node(
            "description: |\n  Funding follows the U.S. Census count of each district. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "Funding follows the U.S. Census count of each district."
        );

        let long = claims_in_node(
            "description: |\n  The A.B.L.E. account shields the deposit from the asset test. [verified]\n",
            &[],
        );
        assert_eq!(
            long[0].text, "The A.B.L.E. account shields the deposit from the asset test.",
            "an initialism longer than two letters was read as a sentence end"
        );
    }

    /// **An ellipsis is not a terminator.** Three stops are one mark: only the last of them
    /// sees whitespace, and reading it as a full stop served the claim below from
    /// `exclusive` onward — the elision itself became a sentence boundary.
    #[test]
    fn an_ellipsis_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  The boundary of a county ... exclusive of islands follows the shore. [open]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The boundary of a county ... exclusive of islands follows the shore."
        );
    }

    /// **A stop inside a Markdown link target is not a terminator.** A target holds no
    /// whitespace, so a stop with `](` still open behind it is part of the URL — here a
    /// statute path that ends in its own citation dot, which the whitespace test alone
    /// read as a sentence end and served `for the amounts.` as the whole claim.
    #[test]
    fn a_stop_inside_a_link_target_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  See [the funding statute](https://codes.ohio.gov/orc/3317.) for the amounts. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "See [the funding statute](https://codes.ohio.gov/orc/3317.) for the amounts."
        );
    }

    /// **An initial in a personal name is not a terminator.** A single capital before the
    /// stop and a capitalised word after it — `Saul E. Allen` — is the one shape where a
    /// name reads as a sentence end, and it served `Allen sponsored the amendment.`
    #[test]
    fn an_initial_in_a_name_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  Senator Saul E. Allen sponsored the amendment. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "Senator Saul E. Allen sponsored the amendment.");
    }

    /// **A short capitalised abbreviation still ends the sentence, and that is the recorded
    /// boundary.** `Supp.` and `No.` are multi-letter, lowercase after their capital, and
    /// followed by whitespace — every structural rule passes them by, and only a word list
    /// could catch them. There deliberately is none: a list of English abbreviations
    /// compiled into the binary is wrong for the first corpus in another language or
    /// register, and this residue is 14 of 16,096 served claims (0.09%). This test pins the
    /// truncation so the boundary is a decision, not a surprise; whoever changes the served
    /// text below is adding the word list and owes the argument #568 asked for.
    #[test]
    fn a_short_abbreviations_stop_still_ends_the_sentence() {
        let c = claims_in_node(
            "description: |\n  The rate table sits in Supp. No. 4 of the code. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "4 of the code.");
    }

    /// Narration is not assertion, and the four shapes are the counter's — not a fifth
    /// invented to make a case pass.
    #[test]
    fn a_named_tag_is_not_served_as_a_claim() {
        for text in [
            "description: The `[open]` tag marks an unanswered claim.\n",
            "description: An earlier version said they were [open]\n",
            "description: This claim is not [verified]\n",
        ] {
            assert!(
                claims_in_node(text, &[]).is_empty(),
                "narrated tag served as a claim: {text}"
            );
        }
    }

    /// **Backticks are not a mention signal.** Measured: 80% of a mature corpus's `[open]`
    /// tags are backticked and are claims. A tool that filtered them would pass its own
    /// tests and understate that corpus fivefold.
    #[test]
    fn a_backticked_tag_is_still_a_claim() {
        let c = claims_in_node("description: The reach is regulated. `[verified]`\n", &[]);
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].standing, "verified");
    }

    /// A declared `type: claim` property gives the NODE its standing, and says so.
    #[test]
    fn a_structural_tag_is_scoped_to_the_node() {
        let c = claims_in_node(
            "class: gage\nproperties:\n  claim_tag: inference\n",
            &["claim_tag".to_string()],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].scope, ClaimScope::Node);
        assert_eq!(c[0].property.as_deref(), Some("claim_tag"));
        assert_eq!(c[0].standing, "inference");
    }

    /// Only a property the class DECLARED as a claim field counts. A bare `open` under an
    /// undeclared key is a word.
    #[test]
    fn an_undeclared_property_holding_a_bare_token_is_not_a_claim() {
        assert!(claims_in_node("properties:\n  status: open\n", &[]).is_empty());
    }

    /// Both spellings, because the counter accepts both.
    #[test]
    fn both_spellings_of_a_structural_tag_are_served_once() {
        for value in ["open", "\"[open]\""] {
            let c = claims_in_node(
                &format!("class: g\nproperties:\n  claim_tag: {value}\n"),
                &["claim_tag".to_string()],
            );
            assert_eq!(c.len(), 1, "{value}: {c:#?}");
            assert_eq!(c[0].standing, "open");
        }
    }

    /// There is no untagged arm. An unmarked sentence is prose, and prose is `get_node`'s
    /// job — inventing a fourth standing for it would turn every aside in the corpus into a
    /// weakly-evidenced claim.
    #[test]
    fn untagged_prose_is_not_served_as_a_claim() {
        assert!(claims_in_node(
            "description: |\n  Randomization eliminates confounding by design.\n",
            &[]
        )
        .is_empty());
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

    // ── is_question_node ──────────────────────────────────────────────────────

    /// The narrow predicate reads the label and nothing else.
    ///
    /// Leading whitespace is skipped because the label's *own content* may begin with it —
    /// `label: " ? Whether …"` is a reader's slip, not a different node, and a block scalar
    /// can introduce the space without anyone typing it. It is emphatically **not** skipped
    /// to tolerate the unquoted spelling: that one never reaches here, because it does not
    /// parse. The test below is what holds that distinction.
    #[test]
    fn a_question_node_is_one_whose_label_begins_with_a_question_mark() {
        assert!(is_question_node(
            "? Whether the money and the vote are connected"
        ));
        assert!(is_question_node(
            "  ? Leading space is not a different node"
        ));
        assert!(!is_question_node(
            "Whether the money and the vote are connected?"
        ));
        assert!(!is_question_node(""));
    }

    /// The marker only survives if the label is quoted, and this is the test that says so.
    ///
    /// A bare `?` followed by a space is YAML's explicit-key indicator: the unquoted spelling
    /// does not parse, and [`yidam_core::corpus::parse_instance`] is
    /// `from_str(..).unwrap_or_default()`, so what a reader gets back is not an error but an
    /// **empty instance** — no label, no class, no properties. `lint` does catch it as
    /// `malformed-yaml`, and every report that runs before lint does not: the node is listed
    /// with a blank label and the `?` is gone.
    ///
    /// So the two spellings are asserted together. GRAPH.md shows the quoted form, and this
    /// pins the reason it has to.
    #[test]
    fn the_marker_survives_a_quoted_label_and_is_lost_without_the_quotes() {
        const LABEL: &str = "? Whether the 1987 gage relocation broke the rating curve";

        let quoted = format!("class: reach\nlabel: \"{LABEL}\"\n");
        let inst = crate::parse::parse_instance(&quoted);
        assert_eq!(inst.label.as_deref(), Some(LABEL));
        assert!(is_question_node(inst.label.as_deref().unwrap_or_default()));

        let bare = format!("class: reach\nlabel: {LABEL}\n");
        let inst = crate::parse::parse_instance(&bare);
        assert_eq!(
            inst.label, None,
            "the bare `?` must be the parse failure this test documents, not a parsed label"
        );
        assert_eq!(
            inst.class, None,
            "the whole instance is lost, not just the label"
        );
        assert!(!is_question_node(inst.label.as_deref().unwrap_or_default()));
    }

    /// The converse, and the reason the `?` arm is delegated rather than respelled: a question
    /// node with no tag anywhere is still found by the broad predicate, through this one.
    #[test]
    fn a_question_node_with_no_tag_is_still_found_by_the_broad_predicate() {
        let node = "class: inquiry\nlabel: \"? Which urban truths survive being made playable\"\n";
        assert!(is_question_node(
            "? Which urban truths survive being made playable"
        ));
        assert!(has_open_claim(
            "? Which urban truths survive being made playable",
            node,
            &[]
        ));
    }
}

#[cfg(test)]
mod structural_tests {
    use super::*;
    use tempfile::TempDir;

    /// One class, named by its file. The stem is what [`ClaimFields`] keys by, so a fixture
    /// whose `class:` says something else is still filed under `class` (#1116) — which is
    /// why this takes the name rather than letting the YAML supply it.
    fn corpus_named(class: &str, ont: &str) -> (TempDir, std::path::PathBuf) {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join(class)).unwrap();
        std::fs::write(corpus.join(format!("{class}.ont.yml")), ont).unwrap();
        (tmp, corpus)
    }

    fn corpus_with(ont: &str) -> (TempDir, std::path::PathBuf) {
        corpus_named("lead", ont)
    }

    const TYPED: &str = "class: lead\nlabel: Lead\nproperties:\n  \
                         - name: claim_tag\n    type: claim\n    description: The tag.\n";

    /// The reported case, reproduced: a node whose tag is a structured value.
    ///
    /// `open-questions` returned 2 of 26 against a corpus shaped like this, because the
    /// bracketed token never appears in the bytes.
    #[test]
    fn a_structured_tag_is_seen() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        assert_eq!(fields.for_class("lead"), ["claim_tag"]);

        let node = "class: lead\nlabel: A lead\nproperties:\n  claim_tag: open\n";
        assert_eq!(count_in_source(node).open, 0, "the text scan sees nothing");
        assert!(has_open_claim("A lead", node, fields.for_class("lead")));
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 1);
    }

    /// The workaround a consumer adopted to satisfy the old scan must not now count twice.
    ///
    /// `claim_tag: "[open]"` is visible to both passes. A corpus that reshaped its data to be
    /// seen at all should not be penalised for it the moment the fix lands.
    #[test]
    fn a_bracketed_structured_tag_counts_once() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: A lead\nproperties:\n  claim_tag: \"[open]\"\n";
        assert_eq!(count_in_source(node).open, 1, "the text scan sees it");
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 1);
    }

    /// Prose and structure both, on one node, are two claims.
    #[test]
    fn prose_and_structure_are_separate_claims() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: A lead\ndescription: Unresolved. [open]\n\
                    properties:\n  claim_tag: open\n";
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 2);
    }

    /// The reason the ontology declares *which* field, rather than any bare `open` counting.
    ///
    /// A ballot measure with `status: open` is not an open claim, and a corpus cannot opt out
    /// of a false positive it never asked for.
    ///
    /// The class here declares **both** kinds of property, which is the version that bites: a
    /// first draft of this test used a class declaring nothing, so removing the `type: claim`
    /// filter entirely still passed it. A guarantee about which fields are read cannot be
    /// tested by a corpus with no fields.
    #[test]
    fn a_declared_non_claim_field_holding_the_word_open_is_not_a_claim() {
        let (_t, corpus) = corpus_with(
            "class: lead\nlabel: Lead\nproperties:\n  \
             - name: status\n    type: string\n    description: Procedural state.\n  \
             - name: claim_tag\n    type: claim\n    description: The tag.\n",
        );
        let fields = ClaimFields::load(&corpus);
        assert_eq!(
            fields.for_class("lead"),
            ["claim_tag"],
            "only the claim-typed one"
        );

        let node = "class: lead\nlabel: A measure\nproperties:\n  status: open\n";
        assert!(!has_open_claim("A measure", node, fields.for_class("lead")));
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 0);
    }

    /// A corpus declaring no claim field at all reads exactly as it did before.
    #[test]
    fn a_class_declaring_no_claim_field_contributes_none() {
        let (_t, corpus) = corpus_with("class: lead\nlabel: Lead\n");
        // Zero declared fields is the common case, and means this reads exactly as it did
        // before — which is what makes the feature additive rather than a migration.
        assert!(ClaimFields::load(&corpus).for_class("lead").is_empty());
    }

    /// A corpus that declares nothing behaves exactly as it did. That is what makes this
    /// additive rather than a migration.
    #[test]
    fn a_prose_corpus_is_unaffected() {
        let node = "class: lead\nlabel: A lead\ndescription: Unresolved. [open]\n";
        assert!(has_open_claim("A lead", node, &[]));
        assert_eq!(count_in_node(node, &[]), count_in_source(node));
        assert!(has_open_claim("? A question", "class: lead\n", &[]));
    }

    /// Both spellings, so nobody reshapes their data a second time.
    #[test]
    fn either_spelling_of_the_value_is_read() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        for value in ["open", "\"[open]\"", " open "] {
            let node = format!("class: lead\nlabel: L\nproperties:\n  claim_tag: {value}\n");
            assert!(has_open_claim("L", &node, f.for_class("lead")), "{value:?}");
        }
    }

    /// A node making two statements about itself is two claims.
    #[test]
    fn a_list_of_tags_is_one_claim_each() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag:\n    - verified\n    - open\n";
        let counts = count_in_node(node, f.for_class("lead"));
        assert_eq!((counts.verified, counts.open), (1, 1));
    }

    /// #1382: a declared name nested inside a property's value is an entry's standing, not
    /// the node's, and the reader no longer reaches it. It was found "wherever the corpus put
    /// it", and where civic-infrastructure put it was `parameters[].claim_tag: open` beside
    /// a node whose own standing was `inference`. Nothing is counted there now — the
    /// corpus's repair is a `list` with a `claim` field, which `claim-property-undeclared`
    /// names.
    #[test]
    fn a_nested_declared_field_is_not_the_nodes() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag: inference\n  evidence:\n    - claim_tag: open\n";
        assert!(!has_open_claim("L", node, f.for_class("lead")));
        assert_eq!(count_in_node(node, f.for_class("lead")).total(), 1);
        assert_eq!(node_standing(node, f.for_class("lead")), Some("inference"));
        assert_eq!(
            undeclared_structural_tags(node, f.for_class("lead")),
            [(
                "claim_tag".to_string(),
                "open".to_string(),
                Some("evidence".to_string())
            )]
        );
    }

    const RECORDS: &str = "class: lead\nlabel: Lead\nproperties:\n  \
                           - name: claim_tag\n    type: claim\n    description: The tag.\n  \
                           - name: effects\n    type: list\n    description: Effects.\n    \
                           fields:\n      - { name: label, type: string }\n      \
                           - { name: claim_tag, type: claim }\n";

    /// RFC-0050: a record's `claim` field is one claim per entry, served as a statement, and
    /// none of them is the node's standing — an `[open]` entry of a `[verified]` node leaves
    /// the node verified and the entry open, which is the sentence #1391 could not write.
    #[test]
    fn an_entrys_claim_is_counted_once_per_entry_and_is_not_the_nodes() {
        let (_t, corpus) = corpus_with(RECORDS);
        let f = ClaimFields::load(&corpus);
        assert_eq!(f.for_class("lead"), ["claim_tag", "effects[].claim_tag"]);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag: verified\n  effects:\n    - { label: short, claim_tag: open }\n    - { label: long, claim_tag: \"[open]\" }\n    - { label: none }\n";
        let fields = f.for_class("lead");
        let counts = count_in_node(node, fields);
        assert_eq!((counts.verified, counts.inference, counts.open), (1, 0, 2));
        assert_eq!(node_standing(node, fields), Some("verified"));
        assert!(
            has_open_claim("L", node, fields),
            "an open entry is an open question"
        );
        let entries: Vec<_> = claims_in_node(node, fields)
            .into_iter()
            .filter(|c| c.scope == ClaimScope::Statement)
            .map(|c| (c.text, c.property))
            .collect();
        assert_eq!(
            entries,
            [
                ("effects item 1".to_string(), Some("effects".to_string())),
                ("effects item 2".to_string(), Some("effects".to_string())),
            ],
            "the bracketed entry is one claim, not also a prose sighting"
        );
        assert!(undeclared_structural_tags(node, fields).is_empty());
    }

    /// A record under a declaration the gate reports has no reading: its `claim` field is not
    /// a path, so it is neither counted nor exempted from the finding.
    #[test]
    fn an_unreadable_list_declares_no_entry_claims() {
        let (_t, corpus) = corpus_with(
            "class: lead\nlabel: Lead\nproperties:\n  - name: effects\n    type: list\n    description: E.\n    items: string\n    fields:\n      - { name: claim_tag, type: claim }\n",
        );
        assert!(ClaimFields::load(&corpus).for_class("lead").is_empty());
    }

    /// The class name comes from the filename when the field is absent, matching every other
    /// reader of an `.ont.yml`.
    #[test]
    fn a_class_is_named_by_its_file_when_it_does_not_say() {
        let (_t, corpus) = corpus_with(
            "label: Lead\nproperties:\n  - name: claim_tag\n    type: claim\n    description: x\n",
        );
        assert_eq!(ClaimFields::load(&corpus).for_class("lead"), ["claim_tag"]);
    }

    /// And when it says something else. Until #1116 this reader keyed by the declared
    /// `class:` where there was one, so a class whose field disagreed with its file was
    /// filed under a name `class_of` can never resolve a node to — the map was there and
    /// every lookup missed it.
    #[test]
    fn a_class_declaring_another_name_is_keyed_by_its_file() {
        let (_t, corpus) = corpus_with(
            "class: measure\nlabel: Lead\nproperties:\n  \
             - name: claim_tag\n    type: claim\n    description: x\n",
        );
        let f = ClaimFields::load(&corpus);
        assert_eq!(f.for_class("lead"), ["claim_tag"]);
        assert!(f.for_class("measure").is_empty());
    }

    /// **The distinction the rename exists for.** A node stuffed with open claims — in prose,
    /// in a declared field, and in a carried finding — is not thereby a question, and the two
    /// predicates must disagree about it. Measured downstream at 60.1% against 0.36%: if this
    /// test ever passes with one predicate standing in for the other, the twenty-fold error
    /// RFC-0037 documents is back.
    ///
    /// The shape is taken from a real node rather than invented. One corpus declares
    /// `attestation_standing` as a `type: claim` property, and its `technique/blast-beat.yml`
    /// reads `open` there — how well the technique is attested is unsettled, and the node is
    /// still a technique. The carried finding is the one arm no corpus exercises: **0 of 2,770
    /// nodes** across sixteen corpora carry one, so this fixture is the only place it is read
    /// alongside the other three.
    #[test]
    fn a_node_full_of_open_claims_is_not_a_question_node() {
        let (_t, corpus) = corpus_named(
            "technique",
            "class: technique\nlabel: Technique\nproperties:\n  \
             - name: attestation_standing\n    type: claim\n    description: How attested.\n",
        );
        let fields = ClaimFields::load(&corpus);
        let node = "class: technique\nlabel: Blast Beat\nproperties:\n  \
                    attestation_standing: open\ndescription: |\n  \
                    Who played it first is [open].\nyidam:\n  findings:\n    \
                    - id: 7f3a1c94b2e1\n      check: orphan-in\n      opened_at: 4f2a1c9\n      \
                    detail: 'nothing links to this node'\n      standing: open\n";

        // All three non-label arms, so a regression in any one of them still leaves the test
        // asserting the distinction rather than silently resting on the survivors.
        assert!(
            count_structural(node, fields.for_class("technique")).open > 0,
            "the declared field is read"
        );
        assert!(
            crate::findings::parse(node)
                .iter()
                .any(|f| f.standing == "open"),
            "the carried finding is read — the arm no real corpus supplies"
        );
        assert!(
            has_open_claim("Blast Beat", node, fields.for_class("technique")),
            "so it carries an open claim"
        );
        assert!(
            !is_question_node("Blast Beat"),
            "and it is still a technique, not a question"
        );
    }
}

/// An edge is a claim, and #857 is the surfaces learning to read one.
#[cfg(test)]
mod edge_tests {
    use super::*;

    const NODE: &str = r#"class: person
label: Aldermanic clerk
description: |
  Clerk to the ninth ward board. [verified]
links:
  - target: ../person.ont.yml
    relationship: instance-of
  - target: ../place/ward-nine.yml
    relationship: resided-in
    claim_tag: inference
  - target: ../place/city-hall.yml
    relationship: worked-at
    claim_tag: verified
    source: 1889-municipal-register
  - target: ../place/the-annex.yml
    relationship: worked-at
    claim_tag: "[open]"
"#;

    #[test]
    fn an_edges_tag_is_read_by_the_rule_a_nodes_is() {
        let claims = edge_claims(NODE);
        assert_eq!(
            claims.len(),
            3,
            "the untagged `instance-of` asserts nothing"
        );
        assert_eq!(
            count_in_edges(NODE),
            ClaimCounts {
                verified: 1,
                inference: 1,
                open: 1
            }
        );
    }

    /// Both spellings, because `parse_tag` is the one reader: `inference` is what a typed
    /// vocabulary stores and `"[open]"` is what a corpus writes after being told the prose
    /// scan needs brackets.
    #[test]
    fn both_spellings_are_the_same_standing() {
        let standings: Vec<&str> = edge_claims(NODE).iter().map(|c| c.standing).collect();
        assert_eq!(standings, ["inference", "verified", "open"]);
    }

    /// The triple is the statement — `agent-conduct.md` says so — and both halves are carried
    /// beside it for a consumer that wants the graph rather than the sentence.
    #[test]
    fn the_triple_is_the_statement_and_the_halves_are_kept() {
        let open = edge_claims(NODE)
            .into_iter()
            .find(|c| c.standing == "open")
            .expect("the annex edge is open");
        assert_eq!(open.text, "worked-at → ../place/the-annex.yml");
        assert_eq!(open.relationship.as_deref(), Some("worked-at"));
        assert_eq!(open.target.as_deref(), Some("../place/the-annex.yml"));
        assert_eq!(open.scope, ClaimScope::Edge);
    }

    /// **The count this change exists to stop.** A bracketed link tag is in the file's bytes,
    /// so the node's byte scan saw it and reported the edge's standing as the node's prose.
    #[test]
    fn a_bracketed_edge_tag_is_the_edges_claim_and_not_the_nodes() {
        assert_eq!(
            count_in_source(NODE),
            ClaimCounts {
                verified: 1,
                inference: 0,
                open: 1
            },
            "the raw scan still sees the link's `[open]` — this is the defect"
        );
        assert_eq!(
            count_in_node(NODE, &[]),
            ClaimCounts {
                verified: 1,
                inference: 0,
                open: 0
            },
            "and the node's counter no longer does"
        );
        assert!(
            !claims_in_node(NODE, &[])
                .iter()
                .any(|c| c.standing == "open"),
            "nor does the list form"
        );
    }

    /// And the node is not promoted to an open question by an edge's tag: the edge is listed
    /// in its own right instead, which is the whole point of asking the edge.
    #[test]
    fn an_open_edge_does_not_make_its_node_an_open_question() {
        assert!(!has_open_claim("Aldermanic clerk", NODE, &[]));
        assert_eq!(count_in_edges(NODE).open, 1);
    }

    /// A claim-typed property named `claim_tag` on the **node** still counts. The mask covers
    /// the `links:` block and nothing else.
    #[test]
    fn masking_the_links_block_leaves_the_node_alone() {
        let node = "class: concept\nproperties:\n  claim_tag: open\nlinks:\n  \
                    - target: ../concept.ont.yml\n    relationship: instance-of\n    \
                    claim_tag: open\n";
        let fields = ["claim_tag".to_string()];
        assert_eq!(count_in_node(node, &fields).open, 1, "the node's own field");
        assert_eq!(count_in_edges(node).open, 1, "and the edge's, separately");
    }

    #[test]
    fn masking_preserves_every_byte_offset() {
        let masked = mask_links(NODE);
        assert_eq!(masked.len(), NODE.len());
        assert_eq!(masked.lines().count(), NODE.lines().count());
        assert!(masked.contains("Clerk to the ninth ward board. [verified]"));
        assert!(!masked.contains("worked-at"));
    }

    /// The complement keeps the same offsets and the opposite half, which is what lets a
    /// caller locating an edge report a line number in the original file.
    #[test]
    fn the_complement_keeps_the_other_half_at_the_same_offsets() {
        let masked = mask_outside_links(NODE);
        assert_eq!(masked.len(), NODE.len());
        assert_eq!(masked.lines().count(), NODE.lines().count());
        assert!(masked.contains("worked-at"));
        assert!(!masked.contains("Clerk to the ninth ward board. [verified]"));
        // Every line survives in exactly one of the two halves.
        let body = mask_links(NODE);
        for (i, ((a, b), orig)) in body
            .lines()
            .zip(masked.lines())
            .zip(NODE.lines())
            .enumerate()
        {
            assert!(
                (a == orig) ^ (b == orig) || orig.trim().is_empty(),
                "line {} belongs to neither half or to both: {orig:?}",
                i + 1
            );
        }
    }

    /// A qualifier narrows an edge's standing as it narrows a node's, and is kept.
    #[test]
    fn a_qualified_edge_tag_keeps_its_qualifier() {
        let node = "links:\n  - target: ../a.yml\n    relationship: within\n    \
                    claim_tag: \"[verified — as surveyed]\"\n";
        let claims = edge_claims(node);
        assert_eq!(claims.len(), 1);
        assert_eq!(claims[0].standing, "verified");
        assert_eq!(claims[0].qualifier.as_deref(), Some("as surveyed"));
    }

    /// A list of standings is a list of claims, exactly as it is on a node's field.
    #[test]
    fn a_list_of_tags_is_one_claim_each() {
        let node = "links:\n  - target: ../a.yml\n    relationship: within\n    \
                    claim_tag:\n      - verified\n      - open\n";
        assert_eq!(count_in_edges(node).total(), 2);
    }

    /// A spelling that names no standing is `edge-untagged`'s finding and is no claim here.
    /// Serving it would invent a fourth standing out of a typo.
    #[test]
    fn a_tag_that_spells_no_standing_is_served_as_nothing() {
        let node = "links:\n  - target: ../a.yml\n    relationship: within\n    \
                    claim_tag: verifed\n";
        assert!(edge_claims(node).is_empty());
    }

    /// A structural relationship is exempt from being *asked* for a standing. One that wrote
    /// a standing anyway opted in by writing it — the same argument `edge-verified-unsourced`
    /// runs on, and the reason it is unconditional.
    #[test]
    fn a_structural_relationship_that_wrote_a_tag_is_read_on_it() {
        let node = "links:\n  - target: ../a.ont.yml\n    relationship: instance-of\n    \
                    claim_tag: open\n";
        assert_eq!(count_in_edges(node).open, 1);
    }

    /// A node with no links, and one whose bytes do not parse, are both nothing rather than
    /// a panic: every surface here reads a corpus it does not control.
    #[test]
    fn a_node_with_no_edges_and_one_that_does_not_parse_count_nothing() {
        assert_eq!(
            count_in_edges("class: place\nlabel: Ward nine\n").total(),
            0
        );
        assert_eq!(count_in_edges("class: [unterminated\n").total(), 0);
    }

    /// `owes` without its shortcut: the predicate as it read before #2255.
    fn owes_in_full(label: &str, text: &str, fields: &[String]) -> bool {
        open_claim_state(&open_claims(label, text, fields)) == OpenClaimState::Open
            || edge_claims(text)
                .iter()
                .any(|c| c.standing == "open" && c.unanswerable.is_none())
    }

    /// The shortcut in [`owes`] skips only texts the full reading finds owe nothing.
    ///
    /// Each case is a route to an owed question that does or does not spell `open`, and
    /// the escaped and the defaulted ones are the routes a word scan alone would miss.
    #[test]
    fn owes_skips_reading_only_a_text_that_cannot_owe() {
        let fields = vec!["claim_tag".to_string()];
        let cases: &[(&str, bool)] = &[
            ("label: A\ndescription: settled `[verified]`\n", false),
            (
                "label: A\ndescription: an opened matter, `[verified]`\n",
                false,
            ),
            (
                "label: A\ndescription: whether it holds is `[open]`\n",
                true,
            ),
            ("label: A\nproperties:\n  claim_tag: open\n", true),
            // `\x6f` is `o`: the parse reads `open` where the text never spells it.
            ("label: A\nproperties:\n  claim_tag: \"\\x6fpen\"\n", true),
            ("label: A\nproperties:\n  claim_tag: \"[\\x6fpen]\"\n", true),
            // A finding is open unless it says otherwise.
            (
                "label: A\nyidam:\n  findings:\n    - id: abc\n      check: x\n      detail: y\n",
                true,
            ),
            ("label: '?does it hold'\n", true),
            (
                "label: A\nlinks:\n  - target: b.yml\n    relationship: r\n    claim_tag: open\n",
                true,
            ),
        ];
        for (text, owed) in cases {
            let inst = crate::parse::parse_instance(text);
            let label = inst.label.clone().unwrap_or_default();
            assert_eq!(
                owes_in_full(&label, text, &fields),
                *owed,
                "full reading of {text:?}"
            );
            assert_eq!(owes(&label, text, &inst, &fields), *owed, "{text:?}");
        }
    }
}
