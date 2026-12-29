//! Which nodes carry an open claim, and which of those claims are still owed.

use super::edges::{edge_claims_of, mask_links_and_records};
use super::fields::count_structural;
use super::serve::{claims_in_node, ServedClaim};
use super::tags::{
    detail_tags, tag_from_inner, unanswerable_misuse, unanswerable_rest, DetailTag,
    UnanswerableMisuse,
};
use super::{count_tag, is_narrated, OPEN};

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
/// [`edge_claims`](super::edges::edge_claims) is where that standing is answered for, and the surfaces call both.
pub fn has_open_claim(label: &str, text: &str, fields: &[String]) -> bool {
    let masked = crate::markdown::mask_fenced(&mask_links_and_records(text));
    open_in(label, text, &masked, || {
        count_structural(text, fields).open > 0
    })
}

pub(super) fn open_in(
    label: &str,
    text: &str,
    masked: &str,
    structural: impl FnOnce() -> bool,
) -> bool {
    // Delegated, not respelled. Splitting the name must not split the rule: two copies of
    // `starts_with('?')` is what RFC-0006 removed, and re-creating one inside the function
    // that was renamed for clarity would be the same defect wearing the repair's clothes.
    is_question_node(label)
        // Masked, for the same reason the counter is: a node explaining what `[open]` means
        // is not thereby an open question.
        || count_tag(masked, OPEN) > 0
        // The terminal form in prose (RFC-0061). A terminal claim is still an open claim, and
        // the bare-token arm above cannot see a bracket that carries a detail. Without this, an
        // author who marked their only `[open]` unanswerable would take the node off every
        // surface instead of moving it to the unanswerable heading. No corpus wrote the form
        // before the RFC, so no existing membership moves.
        || terminal_forms(masked) > 0
        || structural()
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
///   [`parse_tag`](super::tags::parse_tag), which tests [`STANDING_WORDS`](super::tags::STANDING_WORDS) by prefix, and a finding by its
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

#[cfg(test)]
mod tests {
    use super::super::edges::edge_claims;
    use super::super::fields::tests::corpus_named;
    use super::super::fields::ClaimFields;
    use super::super::tags::{parse_tag, Unanswerable};
    use super::*;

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
