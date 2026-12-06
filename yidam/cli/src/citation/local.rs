//! Reading a citation of a node in **this** corpus — RFC-0034's predicate.
//!
//! The reading half of the local-citation family: what a package-less `cites:` entry resolves
//! to, whether its span is still there, and what standing this corpus holds it at. The four
//! `lint` checks of that family are filters over [`findings`], and `derive` is its second
//! caller. Neither the check specs nor their registration live here; this module names the
//! ids they report under, once, and the specs take them from here.

use std::collections::BTreeMap;
use std::path::Path;

use super::{flatten, truncate, Finding};
use crate::corpus::Node;
use crate::parse::ExternalCitation;
use crate::severity::Severity;

/// The four check ids, named once. A filter keyed on a literal would drift from the id the
/// baseline records the moment either was reworded.
pub const UNRESOLVED: &str = "local-citation-unresolved";
pub const SPAN_DRIFT: &str = "local-citation-span-drift";
pub const TAG_DRIFT: &str = "local-citation-tag-drift";
pub const UNTAGGED: &str = "local-citation-untagged";

/// The corpus as a citation needs to see it: `<class>/<name>` → that node's bytes.
///
/// Keyed without the extension because that is how `cites:` spells a node — `node:
/// concept/base-flow`, the same identity the external form uses on the far side. A citation
/// that writes `.yml` anyway is resolved too; see [`key_of`].
pub type Corpus = BTreeMap<String, String>;

/// Every node in this corpus, keyed as a citation would name it.
///
/// Keyed off the **prefix**, not off the last occurrence of `corpus/`: a corpus is free to have
/// a class called `corpus`, and `rsplit_once` would then key `.yidam/corpus/corpus/x.yml` as `x`
/// and quietly answer a citation of `corpus/x` with nothing.
#[must_use]
pub fn corpus(nodes: &[Node]) -> Corpus {
    nodes
        .iter()
        .filter_map(|n| {
            let key = crate::corpus::NodeId::of_rel(&crate::paths::slash_str(&n.rel))?;
            Some((key.into_string(), n.text.clone()))
        })
        .collect()
}

/// `node:` as a corpus key, read by [`crate::corpus::NodeId::typed`] as `neighbors` reads an id.
///
/// A node reference is written `class/name` in the `cites:` grammar and `class/name.yml`
/// everywhere a markdown link points at one. Both spellings name the same node, and a check
/// that read only the first would report the second unresolved against a file it can see.
/// The corpus directory is [`crate::corpus::CORPUS_DIR`], which [`corpus`] keys on too.
pub(crate) fn key_of(node: &str) -> String {
    crate::corpus::NodeId::typed(node, crate::corpus::CORPUS_DIR).into_string()
}

/// The `.ont.yml` stem a corpus key's node belongs to: its first directory.
///
/// [`crate::paths::class_of_path`] over the key, which is the node's path under the corpus
/// root less its extension, so both answer the same for the same node — that directory, never
/// the `class:` the file declares.
pub(crate) fn class_of_key(key: &str) -> String {
    crate::paths::class_of_path(Path::new(key))
}

/// The three standings, weakest first — [`crate::claims::WEAKEST_FIRST`].
///
/// Aliased rather than restated. This ordering was declared here, where the first comparison of
/// two standings landed; #858's comparison of an edge's standing to its endpoints' is in a
/// different module, and an ordering with two homes is how two checks come to disagree about
/// which way is up.
use crate::claims::WEAKEST_FIRST;

/// The bare standing a `tag:` value spells, or `None` when it spells none.
///
/// Both spellings, because both are written: `tag: verified` is the form
/// `agent-conduct.md` documents and `tag: "[verified]"` is the same claim with the corpus's
/// prose brackets left on. [`crate::claims::parse_tag`] reads either and is the one reader of
/// what a tag spells; a second one here would be a second answer to that question.
fn declared_standing(tag: &str) -> Option<&'static str> {
    let bracketed = crate::claims::tag_of(tag)?;
    WEAKEST_FIRST
        .into_iter()
        .find(|w| bracketed.trim_matches(['[', ']']) == *w)
}

/// The weakest standing among the claims that overlap `span`, or `None` when none does.
///
/// **Overlap in either direction, not containment.** A cited span is as often two sentences as
/// half of one, and [`crate::claims::claims_in_node`] serves a claim per *statement*. Requiring
/// the claim to contain the span reports "nothing licenses this" against a citation that quotes
/// a whole tagged paragraph; requiring the span to contain the claim misses the citation that
/// quotes a clause. Both readings count, and where several claims overlap the answer is the
/// weakest of them — the same direction `agent-conduct.md` computes a derived assertion's tier
/// in, and the only direction that cannot flatter a citation.
///
/// **And overlap where the span sits in the node, not only in the strings** — #1847. A claim
/// is served as its sentence with the tag taken out, and a span is the node's words as written,
/// tag included. Where the tag follows the full stop the two still nest; where it sits inside
/// the sentence — `…by the district [verified].` — neither string contains the other, and
/// neither does a span that takes the end of one sentence and the start of the next in either
/// shape. So a claim also governs every place the span occurs in the node that shares a word
/// with that claim's [`wording`](crate::claims::ServedClaim::wording). A word, not a byte: a
/// span that reaches a neighbour's tag or full stop and none of its sentence is not governed
/// by that neighbour.
pub(crate) fn governing(text: &str, span: &str, fields: &[String]) -> Option<&'static str> {
    let needle = flatten(span);
    // The cited node's prose, without its finding records: a span is the node's words, and a
    // `detail` is a sentence about them (#2360). Offsets are kept, so a place is still one in
    // `text`.
    let text = &*crate::findings::mask(text);
    let places = places_of(text, &needle);
    let mut found: Option<&'static str> = None;
    for claim in crate::claims::claims_in_node(text, fields) {
        let statement = flatten(&claim.text);
        if statement.is_empty() {
            continue;
        }
        let nested = statement.contains(&needle) || needle.contains(&statement);
        let shares_a_word = || {
            places.iter().any(|place| {
                claim.wording.iter().any(|words| {
                    let (from, to) = (place.start.max(words.start), place.end.min(words.end));
                    from < to
                        && text
                            .get(from..to)
                            .is_some_and(|both| both.chars().any(char::is_alphanumeric))
                })
            })
        };
        if !nested && !shares_a_word() {
            continue;
        }
        let rank = crate::claims::standing_rank;
        found = Some(match found {
            Some(prev) if rank(prev) <= rank(claim.standing) => prev,
            _ => WEAKEST_FIRST
                .into_iter()
                .find(|w| *w == claim.standing)
                .unwrap_or("open"),
        });
    }
    found
}

/// Every place `needle`, already [`flatten`]ed, occurs in `text` once whitespace is flattened
/// the same way — as byte ranges of `text` itself, so they can be laid against a claim's
/// [`wording`](crate::claims::ServedClaim::wording). Overlapping occurrences included.
fn places_of(text: &str, needle: &str) -> Vec<std::ops::Range<usize>> {
    // `flatten(text)`, built a char at a time so each byte remembers where it came from.
    let mut flat = String::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len());
    let mut pending = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            pending = !flat.is_empty();
            continue;
        }
        if pending {
            flat.push(' ');
            origin.push(i);
        }
        pending = false;
        flat.push(c);
        origin.extend(i..i + c.len_utf8());
    }
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let mut from = 0;
    while let Some(at) = flat.get(from..).and_then(|rest| rest.find(needle)) {
        let start = from + at;
        let last = start + needle.len() - 1;
        if let (Some(&a), Some(&z)) = (origin.get(start), origin.get(last)) {
            out.push(a..z + 1);
        }
        from = start
            + flat
                .get(start..)
                .and_then(|rest| rest.chars().next())
                .map_or(1, char::len_utf8);
    }
    out
}

/// Everything the four checks would say about one local citation, in check order.
///
/// Shaped like the external family's `findings` in `lint` and for the same reason: the predicate
/// is here and the checks are filters over it, so a surface that wants to ask whether a citation
/// *would* hold before writing it gets the same answer the gate will give afterwards.
///
/// **`fields` is the whole map, and the class is resolved here from the cited node** — #1147.
/// The claims being read are the cited node's, so the prose keys are its class's. The slice
/// used to be chosen by the caller, and the gate chose it from the *citing* node's declared
/// `class:`: the wrong node, and the key #1116 retired. A citation from a `claim` node into a
/// `reach` node read the reach node through `claim`'s declarations and reported "nothing
/// licenses" a tag that was correct.
#[must_use]
pub fn findings(
    cite: &ExternalCitation,
    corpus: &Corpus,
    fields: &crate::claims::ClaimFields,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut report = |check, severity, message| {
        out.push(Finding {
            check,
            severity,
            message,
        })
    };

    // ── unresolved: the citation names nothing, or names something that is not here ──
    let target = cite
        .node
        .as_deref()
        .map(key_of)
        .filter(|n: &String| !n.is_empty());
    let Some(target) = target else {
        report(
            UNRESOLVED,
            Severity::Error,
            "a citation with no `package:` names a node in this corpus, and this one names no \
             `node:` either — give it the `<class>/<name>` it rests on, or `package:` if it \
             meant a dependency"
                .to_string(),
        );
        return out;
    };
    let Some(text) = corpus.get(&target) else {
        report(
            UNRESOLVED,
            Severity::Error,
            format!(
                "cites `{target}` and this corpus has no such node — it was renamed or removed, \
                 and the claim resting on it was not read when it was"
            ),
        );
        return out;
    };

    // ── span drift: it is there and says something else ──────────────────────
    let span = cite
        .span
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(span) = span else {
        report(
            SPAN_DRIFT,
            Severity::Error,
            format!(
                "cites `{target}` with no `span:` — a node reference alone rots invisibly, \
                 because the node keeps its name while its content is rewritten"
            ),
        );
        return out;
    };
    if !flatten(&crate::findings::mask(text)).contains(&flatten(span)) {
        report(
            SPAN_DRIFT,
            Severity::Error,
            format!(
                "cites `{target}` for a span that is no longer in it, even ignoring line \
                 wrapping — this node's own corpus revised the text this claim rests on. Read \
                 the node and decide whether the claim still holds; do not re-quote it to make \
                 the check pass. Span: {}",
                truncate(span)
            ),
        );
        return out;
    }

    // ── tag: the standing declared for a span this corpus itself holds ───────
    match cite.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        None => report(
            UNTAGGED,
            Severity::Info,
            format!(
                "cites `{target}` with no `tag:` — the span is there and nothing records what \
                 it was worth when it was read, so a demotion on the far side of this citation \
                 moves nothing here"
            ),
        ),
        Some(raw) => {
            let Some(declared) = declared_standing(raw) else {
                report(
                    TAG_DRIFT,
                    Severity::Error,
                    format!(
                        "cites `{target}` at `{raw}`, which is not a standing — expected \
                         verified, inference or open"
                    ),
                );
                return out;
            };
            let fields = fields.for_class(&class_of_key(&target));
            match governing(text, span, fields) {
                Some(found) if found == declared => {}
                Some(found) => report(
                    TAG_DRIFT,
                    Severity::Error,
                    format!(
                        "cites `{target}` at [{declared}] and this corpus holds that span at \
                         [{found}] — the citation is a claim about a node in the same tree, so \
                         the two cannot honestly disagree. Change the citation, or change the \
                         node and say why."
                    ),
                ),
                None => report(
                    TAG_DRIFT,
                    Severity::Error,
                    format!(
                        "cites `{target}` at [{declared}] and no claim in that node governs the \
                         span, so nothing licenses [{declared}] — quote text a tagged claim \
                         covers, or tag the claim being rested on"
                    ),
                ),
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::governing;

    #[test]
    fn a_span_across_two_claims_of_different_standings_takes_the_weaker() {
        // A claim's text is its sentence with the tag taken out, so a span that covers both
        // sentences has the first tag in the middle of it.
        let strong_first = "class: reach\nlabel: Tailwater\ndescription: |\n  \
                            The gauge sits at the riffle. [verified] Discharge below the dam \
                            tracks the release schedule. [inference]\n";
        let span = "The gauge sits at the riffle. [verified] Discharge below the dam \
                    tracks the release schedule.";
        assert_eq!(governing(strong_first, span, &[]), Some("inference"));

        let weak_first = "class: reach\nlabel: Tailwater\ndescription: |\n  \
                          Discharge below the dam tracks the release schedule. [inference] \
                          The gauge sits at the riffle. [verified]\n";
        let span = "Discharge below the dam tracks the release schedule. [inference] \
                    The gauge sits at the riffle.";
        assert_eq!(governing(weak_first, span, &[]), Some("inference"));
    }
}
