//! The tag grammar: what a bracket spells, and where the brackets with a detail are.

use super::statement::{block_end, collapse_whitespace};
use super::{INFERENCE, OPEN, VERIFIED};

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
/// **`qualifier` is deliberately not called `scope`.** [`ClaimScope`](super::serve::ClaimScope) already means *statement
/// or property* on [`ServedClaim`](super::serve::ServedClaim), and two fields called scope meaning two things is how a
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
pub(super) fn unanswerable_rest(detail: &str) -> Option<&str> {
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
pub(super) fn tag_from_inner(inner: &str) -> Option<Tag> {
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
/// every reader of a detail asks here, and a second scanner would be a second
/// opinion about which brackets are tags — the shape that put four copies of the open-question
/// predicate in the CLI before one of them was found under-reporting a corpus 26 to 2.
///
/// Byte offsets rather than the line alone, because a tag can wrap across two lines. The maskers
/// in [`crate::markdown`] preserve byte offsets, so a caller may scan masked text and read the
/// original at the same span.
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

/// Both inline and reference-style Markdown links can have a standing as their label.
pub(super) fn is_link_label(text: &str, end: usize) -> bool {
    text[end..].starts_with(['(', '['])
}

/// Each evidence tag written as a link's label where an author would put a tag, in source order.
///
/// `[verified](source.md)` looks like a claim with its source attached, and [`is_link_label`]
/// makes it count as nothing. Measured over 24 derived corpora, a bare standing was a link's
/// label once, and that author meant a claim.
///
/// `verified` and `inference` are reported wherever they are a label: neither is what a sentence
/// calls the page it links to. `open` is an ordinary word, so "the register is `[open](…)` to the
/// public" stays unreported, and `open` is reported only where a sentence has just ended.
pub(crate) fn tags_as_link_labels(text: &str) -> Vec<DetailTag> {
    let mut out: Vec<_> = STANDING_WORDS
        .iter()
        .flat_map(|word| {
            let tag = format!("[{word}]");
            text.match_indices(&tag)
                .map(|(start, _)| (start, start + tag.len()))
                .filter(|(start, end)| {
                    is_link_label(text, *end)
                        && (*word != "open" || ends_a_sentence(&text[..*start]))
                })
                .map(|(start, end)| DetailTag {
                    start,
                    end: end - 1,
                    line: text[..start].matches('\n').count() + 1,
                    standing: word,
                    inner: (*word).to_string(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    out.sort_by_key(|t| t.start);
    out
}

/// Whether `before` stops at the end of a sentence, looking past emphasis, quotes and brackets.
fn ends_a_sentence(before: &str) -> bool {
    before
        .trim_end_matches(|c: char| c.is_whitespace() || "*_\"')\u{2019}\u{201d}".contains(c))
        .ends_with(['.', '?', '!'])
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
        if is_link_label(text, close + 1) {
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

pub(super) fn has_word(hay: &str, word: &str) -> bool {
    hay.split(|c: char| !c.is_alphanumeric()).any(|w| w == word)
}

#[cfg(test)]
mod tests {
    use super::super::count_in_source;
    use super::super::serve::claims_in_node;
    use super::*;

    /// A tag written as a link is reported where it stands as a tag, and `open` as a word is not.
    #[test]
    fn a_tag_that_labels_a_link_is_found_where_a_tag_would_stand() {
        let found = |text: &str| -> Vec<(usize, &str)> {
            tags_as_link_labels(text)
                .into_iter()
                .map(|t| (t.line, t.standing))
                .collect()
        };
        assert_eq!(
            found("Paid in March.\n[verified](c.md) Two."),
            [(2, "verified")]
        );
        assert_eq!(found("Paid in March [inference][log]"), [(1, "inference")]);
        assert_eq!(found("Who paid? [open](c.md)"), [(1, "open")]);
        assert_eq!(found("He said **\"no.\"** [open](c.md)"), [(1, "open")]);
        assert_eq!(
            found("One. [open](a) Two. [verified](b)"),
            [(1, "open"), (1, "verified")]
        );
        for quiet in [
            "The register is [open](c.md) to the public.",
            "See the [open questions](c.md).",
            "Paid in March. [verified] ([log](c.md))",
            "[open](c.md)",
        ] {
            assert_eq!(found(quiet), [], "{quiet}");
        }
    }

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

    #[test]
    fn a_bare_tag_carries_no_qualifier() {
        let t = parse_tag("[verified]").unwrap();
        assert_eq!(t.standing, VERIFIED);
        assert_eq!(t.qualifier, None);
        // and a word that merely starts with a standing is not one
        assert_eq!(parse_tag("[verified-ish]"), None);
        assert_eq!(parse_tag("[openness]"), None);
    }
}
