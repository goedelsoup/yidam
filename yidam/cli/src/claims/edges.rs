//! An edge is a claim, and this is what reads its standing.
//!
//! `lint/edge_claims.rs` grades an edge's `claim_tag` and stops there: two checks, and no
//! surface that answers *what is open here* or *how much of this is measured* has ever looked
//! at one (#857). Everything below is the reading half — the same `parse_tag` a node's
//! declared field goes through, applied to the one claim a traversal actually walks.
//!
//! **Counted apart from a node's claims, and served beside them.** `ClaimCounts` is
//! *measured against supposed* over one node's text; an edge is in no node's text and belongs
//! to two nodes at once, so folding the two into one figure would move every derived
//! repository's headline numbers to describe a denominator nobody chose. Two figures side by
//! side is the presentation, and the edge one renders only where a corpus tags edges — so a
//! corpus that tags none reads exactly as it did before this existed.

use super::fields::LINKS_KEY;
use super::serve::{claims_in_node, ClaimScope, ServedClaim};
use super::statement::indent_of;
use super::tags::{parse_tag, terminal_reason};
use super::{ClaimCounts, INFERENCE, OPEN, VERIFIED};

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

#[cfg(test)]
mod tests {
    use super::super::{
        count_in_node, count_in_source, has_open_claim, open_claim_state, open_claims, owes,
        OpenClaimState,
    };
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
