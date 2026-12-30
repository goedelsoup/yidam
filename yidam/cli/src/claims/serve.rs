//! Serving claims, not counting them.
//!
//! The counter answers *how many*. An agent needs *which*, with the standing attached, and
//! that is a different return type over the same discrimination. Everything below reuses
//! `is_narrated`, `mask_fenced` and `tag_of` rather than re-deriving them: a second reading
//! of what counts as a claim is how a corpus comes to be described two ways at once, and
//! this module exists because that already happened once.
//!
//! The invariant is asserted rather than assumed — see `served_claims_match_the_count`.

use super::edges::{bare_standing, mask_links_and_records};
use super::fields::declared_values;
use super::place::{places, Sought};
use super::statement::statement_around;
use super::tags::{detail_tags, parse_tag, tag_from_inner, terminal_reason};
use super::{is_narrated, INFERENCE, OPEN, VERIFIED};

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
    /// bare tag, which is the large majority. See [`Tag::qualifier`](super::tags::Tag::qualifier).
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
    pub(super) at: usize,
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
/// occurrence is the duplicate. So this pass takes the prose pass's claims, finds the one that
/// is the value itself, and removes it.
///
/// **An entry's standing is a statement, not the node's** (RFC-0050). It is served
/// [`ClaimScope::Statement`] — a tagged statement "in a property value", which is what an
/// entry is — so [`node_standing`](super::edges::node_standing), which reads [`ClaimScope::Node`] alone, does not take an
/// `[open]` entry as the standing of a node that may itself be `[verified]`. That is the
/// half of #1382 the narrowed reach in [`declared_values`] does not cover: a corpus that
/// *declared* the field still has it counted, as one claim per entry.
fn structural_claims(
    text: &str,
    fields: &[String],
    prose: &mut Vec<ServedClaim>,
) -> Vec<ServedClaim> {
    if fields.is_empty() {
        return Vec::new();
    }
    let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return Vec::new();
    };
    // Through `parse_tag` and not `tag_of`, so a structural value that carries a qualifier —
    // `status: "[verified — as proposed]"` — keeps it. `tag_of` is that function's standing
    // half; reading the value twice would let the two disagree.
    let standing_of = |value: &str| {
        let parsed = parse_tag(value)?;
        Some((bare_standing(parsed.standing)?, parsed))
    };
    let declared = declared_values(&doc, fields);
    let sought: Vec<Sought> = declared
        .iter()
        .map(|d| {
            let Some((standing, _)) = standing_of(&d.value) else {
                return Sought::none();
            };
            let same = prose.iter().filter(|p| p.standing == standing);
            Sought::new(text, &d.value, same.map(|p| p.at).collect())
        })
        .collect();
    let found = places(text, fields, &declared, &sought);
    declared
        .into_iter()
        .zip(sought)
        .zip(found)
        .filter_map(|((d, sought), found)| {
            let (standing, parsed) = standing_of(&d.value)?;
            let at = found.or(sought.candidates.first().copied()).unwrap_or(0);
            // Only a bracketed value was also read as prose. Matched by place rather than by
            // count: `claim_tag: "[open]"` and a genuine `[open]` elsewhere in the same node are
            // two claims, and subtracting one from a tally cannot tell them apart.
            if sought.bracketed {
                let same = prose
                    .iter()
                    .position(|p| p.at == at && p.standing == standing);
                same.map(|i| prose.remove(i));
            }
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
/// The list form of [`count_in_node`](super::count_in_node), and held to it: the two must agree tag for tag, or
/// the corpus is described one way by `status` and another way by the agent surface.
pub fn claims_in_node(text: &str, fields: &[String]) -> Vec<ServedClaim> {
    // The links block is masked out of the prose pass and not out of the structural one: a
    // link's `claim_tag` is the *edge's* claim and [`edge_claims`] serves it, while a class
    // that declared a claim-typed property is entitled to have it read wherever it wrote it.
    let masked = mask_links_and_records(text);
    let mut prose = prose_claims(&masked);
    let structural = structural_claims(text, fields, &mut prose);

    let mut all = structural;
    all.extend(prose);
    all.sort_by_key(|c| c.at);
    all
}

#[cfg(test)]
mod tests {
    use super::super::{count_in_node, count_in_source};
    use super::*;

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

    /// The words of each open statement served, for a node whose class declares `fields`.
    fn open_statements(text: &str, fields: &[&str]) -> Vec<String> {
        let fields: Vec<String> = fields.iter().map(|f| f.to_string()).collect();
        assert_served_matches_counted(text, &fields);
        claims_in_node(text, &fields)
            .into_iter()
            .filter(|c| c.scope == ClaimScope::Statement && c.property.is_none())
            .map(|c| c.text)
            .collect()
    }

    /// The property's own sighting is what is dropped, however the property is spelled and
    /// whatever the prose around it says (#3177). `open` was placed at its first use in the
    /// node, and the tagged sentence after that was dropped.
    #[test]
    fn only_the_property_itself_is_dropped_from_the_prose() {
        let before = "description: |\n  Is it open? First. [open]\n\n  Second. [open]\n";
        let after = "notes: |\n  Third. [open]\n\n  Still open. [open]\n";
        for value in [
            "open",
            "\"open\"",
            "'open'",
            "\"[open]\"",
            "'[open]'",
            "\"[open — for the reach]\"",
            ">-\n    [open —\n    for the reach]",
            "[\"[open]\"]",
            "\n    - \"[open]\"",
        ] {
            let property = format!("properties:\n  claim_tag: {value}\n");
            let node = |parts: &[&str]| open_statements(&parts.concat(), &["claim_tag"]);
            let said = node(&["class: g\n", before, &property]);
            assert_eq!(said, ["First.", "Second."], "{value}, prose first");
            let said = node(&["class: g\n", &property, after]);
            assert_eq!(said, ["Third.", "Still open."], "{value}, prose last");
            let said = node(&["class: g\n", before, &property, after]);
            assert_eq!(
                said,
                ["First.", "Second.", "Third.", "Still open."],
                "{value}, both"
            );
        }
        // Beside its key in a flow mapping.
        let flow = format!("class: g\n{before}properties: {{claim_tag: \"[open]\"}}\n");
        assert_eq!(
            open_statements(&flow, &["claim_tag"]),
            ["First.", "Second."]
        );
    }

    /// A word that holds the standing is not the standing, and a key is not a value.
    #[test]
    fn a_standing_inside_another_word_or_a_key_is_not_the_property() {
        let node = "class: g\ndescription: |\n  Reopened, open-ended. First. [open]\n\
                    properties:\n  open_since: 2020\n  open: yes\n  open_tag: open\n";
        assert_eq!(open_statements(node, &["open_tag"]), ["First."]);
        let served = claims_in_node(node, &["open_tag".to_string()]);
        assert_eq!(served[1].at, node.rfind("open").unwrap());
    }

    /// Two properties and a list's entries each keep their own place, and are served in the
    /// order the node writes them.
    #[test]
    fn values_that_repeat_a_standing_each_drop_their_own() {
        let node = "class: g\ndescription: |\n  First. [open]\nproperties:\n  \
                    later: open\n  parameters:\n    - {name: a, standing: \"[open]\"}\n    \
                    - {name: b, standing: open}\n    - {name: c, standing: \"[open]\"}\n  \
                    claim_tag: \"[open]\"\nnotes: Last. [open]\n";
        let fields = ["claim_tag", "later", "parameters[].standing"];
        assert_eq!(open_statements(node, &fields), ["First.", "Last."]);
        let served = claims_in_node(node, &fields.map(str::to_string));
        let order: Vec<&str> = served.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            order,
            [
                "First.",
                "later",
                "parameters item 1",
                "parameters item 2",
                "parameters item 3",
                "claim_tag",
                "Last."
            ]
        );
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
}
