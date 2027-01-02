//! A finding record is not the node's prose: one test per whole-text reader (#2360).
//!
//! Each reader here scans a node file's bytes and not its parsed fields, so each once read a
//! record's `detail` as something the node said. The fixture is one node, bare and carrying
//! one record; a test passes when the reader makes the same of both. The readers whose
//! helpers are private are tested beside them, with the same fixture: `uncited.rs`,
//! `prose_commits.rs`, `checks/catalog.rs`, `gather`, `regen.rs`, and
//! since #2374 `cmd/diff.rs`, `cmd/lsp.rs` and `cmd/rename.rs`.

use super::checks;
use super::moves::Moves;
use super::testkit::node;
use crate::claims;
use crate::findings::fixture::{carrying, LOADED};
use std::path::Path;

const NODE: &str = "class: concept\nlabel: Canyon\ndescription: |\n  It measures flow. [inference]\nlinks:\n  - target: ../concept.ont.yml\n    relationship: instance-of\n";

const REL: &str = ".yidam/corpus/concept/canyon.yml";

/// A detail no scanner ever read as anything: the control each count is compared against
/// where a record is itself counted by design.
const PLAIN: &str = "nothing links to this node";

/// Words with no tag, link or URL. Nothing counts them, and a span could still quote them.
const WORDS: &str = "the reservoir figure contradicts the district filing";

#[test]
fn the_claim_counter_reads_no_claim_from_a_record() {
    let carried = carrying(NODE, LOADED);
    assert_eq!(
        claims::count_in_node(&carried, &[]),
        claims::count_in_node(NODE, &[])
    );
    let served = |t: &str| -> Vec<(String, String)> {
        claims::claims_in_node(t, &[])
            .into_iter()
            .map(|c| (c.standing.to_string(), c.text))
            .collect()
    };
    assert_eq!(served(&carried), served(NODE));
    assert_ne!(
        claims::count_in_node_reading_records(&carried, &[]),
        claims::count_in_node(NODE, &[]),
        "and the fixture is one an unmasked counter does read"
    );
}

/// The INDEX view's `Claims` cell is its own call of the byte scan.
#[test]
fn the_index_claims_cell_reads_no_claim_from_a_record() {
    let cell = |t: &str| claims::count_in_source(&claims::mask_links_and_records(t)).cell();
    assert_eq!(cell(&carrying(NODE, LOADED)), cell(NODE));
}

/// One open record is one open question, by design (RFC-0020, RFC-0061), and it is read
/// from the parsed block. An `[open]` in its words is not a second one, and a terminal form
/// in its words is not a reason the node gave.
#[test]
fn an_open_record_is_one_open_question_whatever_its_words_say() {
    assert_eq!(claims::open_claims("Canyon", NODE, &[]), Vec::new());
    for detail in [
        PLAIN,
        "the node says this is settled [verified] and I think it is [open]",
        "this is [open — unanswerable: superseded] as far as I can tell",
    ] {
        let carried = carrying(NODE, detail);
        assert_eq!(
            claims::open_claims("Canyon", &carried, &[]),
            vec![None],
            "{detail:?}"
        );
        let terminal = claims::Terminal::of_node("Canyon", &carried, &[]);
        assert_eq!(terminal.unanswerable, None, "{detail:?}");
        assert!(terminal.reasons.is_empty(), "{detail:?}");
        assert!(
            claims::has_open_claim("Canyon", &carried, &[]),
            "{detail:?}"
        );
    }
    assert!(!claims::has_open_claim("Canyon", NODE, &[]));
}

#[test]
fn claim_tag_malformed_reads_no_tag_from_a_record() {
    let carried = carrying(
        NODE,
        "the answer cited [verified — Pearl 2009] and [verified — unanswerable: superseded]",
    );
    let nodes = vec![node(REL, &carried)];
    let check = checks::claim_tag_malformed(&checks::prose_views(&nodes, &[]));
    assert_eq!(check.violations.len(), 0, "{:?}", check.violations);
}

#[test]
fn the_prose_link_reader_reads_no_link_from_a_record() {
    let dir = Path::new("/repo/.yidam/corpus/concept");
    let carried = carrying(
        NODE,
        &format!("{LOADED} and [a missing node](../concept/gone.yml)"),
    );
    let links = crate::prose_link::prose_links(REL, dir, &carried);
    assert!(
        links.is_empty(),
        "{:?}",
        links.iter().map(|l| &l.target).collect::<Vec<_>>()
    );
    let broken =
        checks::broken_prose_link_with_rows(&links, (Path::new("/repo"), &Moves::over(&[])), &[]);
    assert_eq!(broken.violations.len(), 0);
    // The lines are still there, blank, so every line number after the block is the file's.
    let lines = crate::prose_link::prose_lines(&carried);
    assert!(
        lines.iter().all(|(_, l)| !l.contains("detail")),
        "{lines:?}"
    );
    assert!(
        crate::prose_link::prose_lines_reading_records(&carried)
            .iter()
            .any(|(_, l)| l.contains("detail")),
        "and the unmasked form, which `doubt` measures with, still reads them"
    );
}

#[test]
fn a_record_is_not_a_prose_field_a_span_can_quote() {
    let span = "contradicts the district filing";
    let carried = carrying(NODE, WORDS);
    let whole = |t: &str| -> Vec<String> {
        crate::derive::prose_fields(t)
            .into_iter()
            .map(|f| f.whole)
            .collect()
    };
    assert_eq!(whole(&carried), whole(NODE));
    let fields = crate::derive::prose_fields(&carried);
    assert!(!crate::derive::in_prose(&fields, span));
    assert!(crate::derive::paragraphs_holding(&fields, span).is_empty());
}

/// A `refuses:` span the node's prose no longer holds has drifted. The record repeating the
/// words does not excuse it.
#[test]
fn refusal_span_drift_is_not_excused_by_a_record() {
    let refusing = format!("{NODE}refuses:\n  - span: contradicts the district filing\n");
    let drift = |t: &str| {
        super::refusals::refusal_span_drift(&[node(REL, t)])
            .violations
            .len()
    };
    assert_eq!(drift(&refusing), 1);
    assert_eq!(drift(&carrying(&refusing, WORDS)), 1);
}

#[test]
fn a_local_citation_span_does_not_resolve_inside_a_record() {
    use crate::citation::local;
    let cite = crate::parse::ExternalCitation {
        package: None,
        node: Some("concept/canyon".to_string()),
        commit: None,
        tag: Some("verified".to_string()),
        span: Some("contradicts the district filing".to_string()),
    };
    let fields = claims::ClaimFields::default();
    let run = |t: &str| -> Vec<String> {
        let nodes = vec![node(REL, t)];
        let corpus = local::corpus(&nodes);
        local::findings(&cite, &corpus, &fields)
            .into_iter()
            .map(|f| f.check.to_string())
            .collect()
    };
    assert_eq!(run(&carrying(NODE, WORDS)), run(NODE));
    let tagged = carrying(NODE, "contradicts the district filing [verified]");
    assert_eq!(
        local::governing(&tagged, "contradicts the district filing", &[]),
        None
    );
}

/// An inline REGEN block in a record's words is not one the node wrote: its tags stay, so
/// the record's words stay what they were.
#[test]
fn regen_markers_in_a_record_are_left_as_its_words() {
    let carried = carrying(
        NODE,
        "the value <!-- REGEN: yidam signal flow -->0.75<!-- /REGEN --> is stale",
    );
    assert_eq!(crate::regen::strip_markers(&carried), carried.as_str());
    assert!(crate::regen::block_commands(&carried, true).is_empty());
    assert_eq!(
        crate::regen::update_inline_regen(&carried, "yidam signal flow", "0.9"),
        carried
    );
}
