//! A finding carried into the corpus, as a record rather than as a sentence.
//!
//! `yidam propose` opens a question by putting the finding where a reader of the node will
//! meet it. It used to do that by splicing a paragraph into the `description:` block, and
//! identifying it again on the way back out by searching the prose for the literal English
//! string `"Opened by \`yidam propose\` at "`. Four things followed, and none of them was a
//! bug in the code that implemented it:
//!
//! - **A reworded question could never be closed.** `close:` matched the marker, and editing
//!   a sentence sitting in the middle of your own argument is the likeliest thing an author
//!   does to it.
//! - **A finding could not be counted apart from a claim.** The paragraph ended in `[open]`,
//!   so it entered the corpus's own open-question tally beside the questions a person raised,
//!   and no corpus could ask how many of its open questions were its own.
//! - **Nothing could be asked of the set** — which questions are outstanding here, from which
//!   check, opened at which commit.
//! - The removal was line arithmetic over a block scalar, and it had already taken the rest
//!   of a node with it once.
//!
//! # The record
//!
//! ```yaml
//! yidam:
//!   findings:
//!     - id: 7f3a1c94b2e1
//!       check: orphan-in
//!       opened_at: 4f2a1c9
//!       detail: 'nothing links to this node — uncited since 2026-03-04, 3 commit(s)'
//!       standing: open
//! ```
//!
//! # Under `yidam:`, and not at the top level
//!
//! The obvious key is `findings:`, and it is taken. One derived corpus writes a top-level
//! `findings:` holding **prose** — its own research findings — and 117 nodes of 117 in
//! another carry keys this tool never declared. Claiming a bare noun at the top level would
//! collide with the corpus's own vocabulary in exactly the repositories that have one.
//!
//! So the tool claims one key, named after itself, and the corpus keeps the rest of the top
//! level. That also says what the block is: a reader meeting `yidam:` knows the contents are
//! the tool's record and not the corpus's content.
//!
//! # Re-serialized wholesale, which the prose could not be
//!
//! The prose form did textual surgery — locate the block scalar, measure its indent, splice
//! between lines — because re-emitting the document would rewrite key order, comments and
//! block style across a file somebody authored, and a proposal whose diff is the whole node
//! is not reviewable. That machinery is gone with the paragraphs it existed for.
//!
//! That argument does not reach here, and the difference is ownership. Everything under
//! `yidam:` was written by this tool, so nothing is lost by rendering it fresh: there are no
//! comments to drop and no author's line breaks to reflow. The surgery is therefore confined
//! to *finding the block* — the rest of the file is copied byte for byte.
//!
//! # The identity
//!
//! [`Finding::id`] is a digest of the check and the finding's own words, so the same finding
//! computes the same id at any HEAD. That is what makes a re-run additive rather than a
//! second copy of everything outstanding, and what lets `close:` retire a question whose
//! prose an author has since rewritten — the thing the marker could not survive.
//!
//! `opened_at` is recorded and deliberately **not** part of the id: the same finding opened
//! at a later commit is the same question, and keying on the commit would reopen it on every
//! run.

use sha2::{Digest, Sha256};

/// The container key. See the module note on why it is namespaced.
pub const CONTAINER: &str = "yidam";

/// The check name on a record a reader asked for, through the MCP `doubt` tool (RFC-0088).
///
/// **Not a lint check, and so never a live finding.** Every other record here was opened by
/// `propose` from a finding `lint` reported, and `propose` retires it when `lint` stops
/// reporting it. A reader's question has no check behind it to stop firing, so that rule
/// would close every one of them on the next run. `propose` skips this name; a person closes
/// a doubt, with a `close:` commit that removes the record.
pub const READER_DOUBT: &str = "reader-doubt";

/// One finding this tool carried into the corpus.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Finding {
    pub id: String,
    pub check: String,
    /// The commit the finding was computed against. Recorded, never part of [`Self::id`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub opened_at: String,
    /// The finding's own words, verbatim.
    ///
    /// RFC-0020's constraint is that a proposal may assert only what the finding already
    /// asserts, and the old design honoured it by quoting `detail` into a commit body. A
    /// record carries it in a field instead, which is strictly more faithful: there is no
    /// framing sentence around it to be composition.
    pub detail: String,
    /// `open` while the check still reports it.
    #[serde(default = "open_standing")]
    pub standing: String,
}

fn open_standing() -> String {
    "open".to_string()
}

impl Finding {
    /// A finding as this tool opens one.
    pub fn open(check: &str, detail: &str, opened_at: &str) -> Self {
        Self {
            id: id_for(check, detail),
            check: check.to_string(),
            opened_at: opened_at.to_string(),
            detail: detail.trim().to_string(),
            standing: open_standing(),
        }
    }

    /// Whether the record still asks something.
    pub fn is_open(&self) -> bool {
        self.standing.trim() == "open"
    }

    /// Whether the id is the one this tool gives these words.
    ///
    /// Not so for a record a person wrote, and no longer so for one whose words a person
    /// changed.
    pub fn id_is_ours(&self) -> bool {
        self.id == id_for(&self.check, &self.detail)
    }
}

/// The identity of a finding: a digest of the check and its words.
///
/// Twelve hex characters. Short enough to read in a diff, and 48 bits against a per-node
/// population in the low tens — a collision would have to be between two findings on one
/// node, which is the only place ids are compared.
pub fn id_for(check: &str, detail: &str) -> String {
    let mut h = Sha256::new();
    h.update(check.trim().as_bytes());
    h.update([0]);
    h.update(detail.trim().as_bytes());
    h.finalize()
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Default, serde::Deserialize)]
struct Container {
    #[serde(default)]
    findings: Vec<Finding>,
}

#[derive(Default, serde::Deserialize)]
struct Document {
    #[serde(default)]
    yidam: Option<Container>,
}

/// Where a document's YAML lives: the whole file, or the frontmatter inside it.
///
/// A node is YAML. A catalog entry is Markdown with a frontmatter block, and the record
/// belongs in the frontmatter for the same reason it belongs in the node: that is the part a
/// tool owns.
struct Region {
    /// Byte range of the YAML within `text`.
    start: usize,
    end: usize,
}

fn region(text: &str) -> Option<Region> {
    let trimmed_at = text.len() - text.trim_start_matches('\n').len();
    match crate::parse::split_frontmatter(&text[trimmed_at..]) {
        // Frontmatter: between the opening fence and the closing one, as the parser reads it.
        Ok(Some(split)) => {
            let start = trimmed_at + split.yaml_offset;
            Some(Region {
                start,
                end: start + split.yaml.len(),
            })
        }
        Ok(None) => Some(Region {
            start: 0,
            end: text.len(),
        }),
        Err(_) => None,
    }
}

/// Every finding recorded on this document.
///
/// The lenient form, for the callers that only want the set. Everything that decides anything
/// on the strength of the set being complete should read [`parse_reporting`] instead — see
/// there for why.
pub fn parse(text: &str) -> Vec<Finding> {
    parse_reporting(text).0
}

/// Every finding recorded on this document, and why the block did not read when it did not.
///
/// **A corpus's baseline is made of these**, which is what makes an unreported failure here
/// worse than it looks (#1081). [`parse`] read the block through `unwrap_or_default()`, so one
/// malformed entry lost *every* finding on the document, and nothing said so. What follows
/// from that is not a missing line in a report:
///
/// - `propose` reads the block to decide what is already open. A document whose block does not
///   read looks like a document with no outstanding questions, so every finding on it is
///   opened again — as a new record, with a fresh `opened_at`, and the ids the author had
///   already `close:`d come back.
/// - `close:` matches on [`Finding::id`]. A question retired at one commit is outstanding
///   again at the next, and the corpus cannot tell the difference between that and a check
///   re-reporting something genuinely unfixed.
/// - The count is the corpus's own answer to how many of its open questions are the tool's,
///   which was the whole reason the record is namespaced rather than prose.
///
/// **And the file parses.** That is why this is not
/// [`crate::cmd::lint::checks::malformed_yaml`]'s arm: [`crate::corpus::CorpusInstance`] carries
/// unknown top-level keys in a flattened `Mapping`, and a catalog entry's `Frontmatter` ignores
/// them, so a `yidam:` block that is well-formed YAML of the wrong *shape* — an entry with no
/// `check:`, a `findings:` that is a string — leaves both records reporting a clean parse. The
/// bytes are YAML; they are not this record. `crate::cmd::lint::checks::findings_malformed`
/// reports it.
///
/// Only a document that *has* a block is reported — see [`declares_container`] for how that is
/// decided, and why it is not decided by looking for the header line.
pub fn parse_reporting(text: &str) -> (Vec<Finding>, Option<String>) {
    let Some(r) = region(text) else {
        return (Vec::new(), None);
    };
    let yaml = &text[r.start..r.end];
    // A block needs its key, and the key is spelled out unless a double-quoted key escapes
    // it. A text with neither holds no block to read or to report, so it is not parsed: the
    // questions clock asks this of every revision in history (#2255).
    if !yaml.contains(CONTAINER) && !yaml.contains('\\') {
        return (Vec::new(), None);
    }
    match yidam_core::yaml::from_str::<Document>(yaml) {
        Ok(doc) => (doc.yidam.map(|c| c.findings).unwrap_or_default(), None),
        Err(e) => (Vec::new(), declares_container(yaml).then(|| e.to_string())),
    }
}

/// Whether this YAML has a top-level `yidam:` key at all, whatever is under it.
///
/// This is the discrimination [`parse_reporting`] turns on, and it is a second parse rather
/// than a look at the text. A file whose YAML is broken *somewhere else entirely* fails the
/// typed parse too, and naming `yidam:` about it would name the wrong key — that file is
/// [`crate::cmd::lint::checks::malformed_yaml`]'s. So: a document that is not YAML is not this
/// reader's, and a document that is YAML and has the key failed the typed parse on the shape of
/// the block, which is exactly the finding.
///
/// **Not [`block_lines`].** That looks for a line that is exactly `yidam:`, because it exists to
/// find a block this tool *wrote* and this tool writes it that way. It is the wrong question
/// here: `yidam: {findings: [{id: abc}]}` is a document with the key and no such line, and the
/// first cut of this function used it and left that document unreported — the same shape of
/// hole as the one #1081 is about, one level down.
fn declares_container(yaml: &str) -> bool {
    yidam_core::yaml::from_str::<yidam_core::yaml::Value>(yaml).is_ok_and(|v| {
        v.as_mapping()
            .is_some_and(|m| m.iter().any(|(k, _)| k.as_str() == Some(CONTAINER)))
    })
}

/// Render the block, at the indentation the container implies.
fn render(findings: &[Finding]) -> String {
    use std::fmt::Write as _;
    let mut out = format!("{CONTAINER}:\n  findings:\n");
    for f in findings {
        let _ = writeln!(out, "    - id: {}", f.id);
        let _ = writeln!(out, "      check: {}", f.check);
        if !f.opened_at.is_empty() {
            let _ = writeln!(out, "      opened_at: {}", f.opened_at);
        }
        let _ = writeln!(
            out,
            "      detail: {}",
            crate::yaml_text::single_quoted(&f.detail)
        );
        let _ = writeln!(out, "      standing: {}", f.standing);
    }
    out
}

/// The line range of an existing top-level `yidam:` block within `yaml`, if any.
fn block_lines(yaml: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = yaml.split('\n').collect();
    let header = format!("{CONTAINER}:");
    let start = lines.iter().position(|l| l.trim_end() == header)?;
    let mut end = start + 1;
    while end < lines.len() {
        let l = lines[end];
        // Anything at column zero that is not blank ends the block.
        if !l.trim().is_empty() && !l.starts_with([' ', '\t']) {
            break;
        }
        end += 1;
    }
    while end > start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    Some((start, end))
}

/// `text` with its top-level `yidam:` block blanked to spaces, every byte offset kept.
///
/// **What a whole-text reader of a node reads instead of the node's bytes** (#2360). A record's
/// `detail` is the gate's sentence about the node, or a reader's doubt about it (RFC-0088); it
/// is not something the node says. A scanner that reads the file's bytes cannot tell: an
/// evidence tag in a `detail` was a claim the node made, a link in one cited a catalog entry,
/// a URL in one was a source, and plain words in one were prose a `refuses:` span could quote.
/// So every such reader masks first, with this, and the record is read by [`parse`] alone.
///
/// Blanked rather than removed, as [`crate::claims::mask_links`] blanks the `links:` block and
/// for the same reason: a line number or a byte span found in the masked text is one in the
/// file. Borrowed when the document holds no block, which is nearly every document.
///
/// The implementation is `yidam_core::findings::mask_findings` since #2378, so the SDKs'
/// callers mask by the same rule this tool reads by; the tests below grade it.
pub(crate) fn mask(text: &str) -> std::borrow::Cow<'_, str> {
    yidam_core::findings::mask_findings(text)
}

/// Write `findings` onto `text`, replacing any block already there.
///
/// An empty list removes the block rather than writing `findings: []`, so a node that has no
/// outstanding questions looks like a node that never had one.
///
/// `None` when the document has no YAML region to write into — a catalog entry with no
/// closing frontmatter fence. That is a refusal rather than a failure: putting the record
/// somewhere a reader would not find it is worse than reporting that it could not be put.
pub fn write(text: &str, findings: &[Finding]) -> Option<String> {
    let r = region(text)?;
    let yaml = &text[r.start..r.end];
    let mut lines: Vec<String> = yaml.split('\n').map(str::to_string).collect();
    // New lines end as the file's own first line does, so a CRLF file is not left with two
    // endings. Not the line before the YAML: a `.yml` node has none (#2573).
    let first = text
        .trim_start_matches(['\r', '\n'])
        .split_inclusive('\n')
        .next();
    let cr = if first.is_some_and(|l| l.ends_with("\r\n")) {
        "\r"
    } else {
        ""
    };
    let rendered = || -> Vec<String> {
        render(findings)
            .trim_end()
            .split('\n')
            .map(|l| format!("{l}{cr}"))
            .collect()
    };

    if let Some((start, end)) = block_lines(yaml) {
        // A block that ran to the last byte had no newline after it, and gets none back.
        let unterminated = end == lines.len();
        lines.drain(start..end);
        if !findings.is_empty() {
            for (i, l) in rendered().into_iter().enumerate() {
                lines.insert(start + i, l);
            }
        }
        if unterminated {
            // A `\r` with no `\n` after it is not a line ending.
            if let Some(last) = lines.last_mut() {
                last.truncate(last.len() - usize::from(last.ends_with('\r')));
            }
        }
    } else if !findings.is_empty() {
        // Append at the end of the mapping, after any trailing blank lines.
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        // A last line with no newline is about to get one.
        if let Some(last) = lines.last_mut().filter(|l| !l.ends_with(cr)) {
            last.push_str(cr);
        }
        lines.extend(rendered());
        lines.push(String::new());
    }

    let rebuilt = lines.join("\n");
    Some(format!("{}{}{}", &text[..r.start], rebuilt, &text[r.end..]))
}

/// Add one finding, or leave the document alone when it already carries that id.
///
/// `None` too when the record would not be read back. Markdown with no frontmatter is the case:
/// [`write`] takes the whole text for YAML and puts the record at the end of the prose, where
/// nothing reads it and the next run adds it again (#2937).
pub fn add(text: &str, f: &Finding) -> Option<String> {
    let mut all = parse(text);
    if all.iter().any(|x| x.id == f.id) {
        return None;
    }
    all.push(f.clone());
    write(text, &all).filter(|written| parse(written).len() == all.len())
}

/// Drop the finding with this id.
pub fn remove(text: &str, id: &str) -> Option<String> {
    let all = parse(text);
    let kept: Vec<Finding> = all.iter().filter(|f| f.id != id).cloned().collect();
    (kept.len() != all.len()).then(|| write(text, &kept))?
}

/// What the per-scanner tests of #2360 share: a record whose `detail` holds everything a
/// whole-text scanner looks for, and the node carrying it.
#[cfg(test)]
pub(crate) mod fixture {
    use super::{add, Finding, READER_DOUBT};

    /// An evidence tag, a markdown link and a URL, in one reader's sentence.
    pub(crate) const LOADED: &str = "the node calls this [verified], against [the entry](../../catalog/nwis.md) and https://example.org/doubt/figure.html";

    /// `text` carrying one open `reader-doubt` record whose `detail` is `detail`.
    pub(crate) fn carrying(text: &str, detail: &str) -> String {
        add(text, &Finding::open(READER_DOUBT, detail, "4f2a1c9")).expect("the block is written")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2703: the detail was written between single quotes with nothing escaped, so one holding
    /// a line break ended its scalar on the next line and the whole block stopped reading.
    #[test]
    fn a_detail_holding_a_line_break_or_a_control_character_reads_back() {
        for detail in [
            "one\ntwo",
            "a\tb",
            "it's\r\nhere",
            "bell\u{7}",
            "plain 'words'",
        ] {
            let f = Finding::open("orphan-in", detail, "4f2a1c9");
            let out = write("class: x\n", std::slice::from_ref(&f)).unwrap();
            assert_eq!(parse(&out), [f], "{out}");
        }
        // What needs no escape is written as it always was.
        let out = write(
            "class: x\n",
            &[Finding::open("orphan-in", "it's so", "4f2a1c9")],
        )
        .unwrap();
        assert!(out.contains("      detail: 'it''s so'\n"), "{out}");
    }

    const NODE: &str = "class: gage\nlabel: Canyon\ndescription: |\n  It measures flow.\nproperties:\n  claim_tag: verified\nlinks:\n  - target: ../gage.ont.yml\n    relationship: instance-of\n";

    fn open(check: &str, detail: &str) -> Finding {
        Finding::open(check, detail, "4f2a1c9")
    }

    #[test]
    fn a_finding_round_trips_through_the_document() {
        let f = open("orphan-in", "nothing links to this node");
        let text = add(NODE, &f).expect("written");
        assert_eq!(parse(&text), vec![f]);
    }

    /// The whole point of the id: nothing else in the node is touched, so a diff a reviewer
    /// opens is the record and not the file.
    #[test]
    fn writing_a_record_leaves_every_other_byte_alone() {
        let text = add(NODE, &open("orphan-in", "nothing links here")).unwrap();
        assert!(text.starts_with(NODE.trim_end_matches('\n')), "{text}");
        assert!(text.contains("description: |\n  It measures flow."));
        assert!(text.contains("      check: orphan-in"));
    }

    /// A re-run at a later HEAD is additive, not a second copy of everything outstanding.
    #[test]
    fn the_same_finding_is_not_added_twice() {
        let text = add(NODE, &open("orphan-in", "nothing links here")).unwrap();
        assert!(add(&text, &open("orphan-in", "nothing links here")).is_none());
    }

    /// Opened at a later commit is the same question. Keying the id on the commit would
    /// reopen every question on every run.
    #[test]
    fn the_commit_is_recorded_and_is_not_part_of_the_identity() {
        let a = Finding::open("orphan-in", "d", "aaaaaaa");
        let b = Finding::open("orphan-in", "d", "bbbbbbb");
        assert_eq!(a.id, b.id);
        assert_ne!(a.opened_at, b.opened_at);
    }

    #[test]
    fn two_findings_on_one_node_have_different_ids() {
        assert_ne!(id_for("orphan-in", "d"), id_for("dangling-edge", "d"));
        assert_ne!(id_for("orphan-in", "one"), id_for("orphan-in", "two"));
    }

    /// The failure the marker could not survive.
    #[test]
    fn a_record_is_closable_after_the_nodes_prose_is_rewritten() {
        let f = open("orphan-in", "nothing links here");
        let text = add(NODE, &f).unwrap();
        let edited = text.replace("It measures flow.", "Rewritten entirely by a person.");
        let closed = remove(&edited, &f.id).expect("closable");
        assert!(parse(&closed).is_empty());
        assert!(closed.contains("Rewritten entirely by a person."));
    }

    /// A node with nothing outstanding looks like a node that never had anything.
    #[test]
    fn removing_the_last_finding_removes_the_block() {
        let f = open("orphan-in", "d");
        let text = add(NODE, &f).unwrap();
        let closed = remove(&text, &f.id).unwrap();
        assert!(!closed.contains("yidam:"), "{closed}");
        assert_eq!(closed.trim_end(), NODE.trim_end());
    }

    #[test]
    fn removing_one_of_two_keeps_the_other() {
        let a = open("orphan-in", "one");
        let b = open("dangling-edge", "two");
        let text = add(&add(NODE, &a).unwrap(), &b).unwrap();
        let closed = remove(&text, &a.id).unwrap();
        assert_eq!(parse(&closed), vec![b]);
    }

    #[test]
    fn removing_an_id_that_is_not_there_changes_nothing() {
        assert!(remove(NODE, "deadbeefcafe").is_none());
    }

    /// A catalog entry is markdown with frontmatter, and the record belongs inside it —
    /// not appended to the prose below, where nothing structured would find it.
    #[test]
    fn a_catalog_entry_takes_the_record_in_its_frontmatter() {
        let entry = "---\nname: usgs-nwis\ntype: api\n---\n\nWhat the source holds.\n";
        let f = open("catalog-expired", "the record is older than its ttl");
        let text = add(entry, &f).expect("written");
        assert_eq!(parse(&text), vec![f]);
        let (fm, body) = text.split_once("\n---\n").unwrap();
        assert!(
            fm.contains("yidam:"),
            "the record is in the frontmatter: {text}"
        );
        assert!(
            !body.contains("yidam:"),
            "and not in the prose below it: {text}"
        );
        assert!(body.contains("What the source holds."));
    }

    /// The same entry saved with CRLF (#1618). The header was not found, so the whole file
    /// was taken for YAML: the record was appended to the prose, and never read back.
    #[test]
    fn a_crlf_catalog_entry_takes_the_record_in_its_frontmatter_in_its_own_line_ending() {
        let entry = "---\r\nname: usgs-nwis\r\ntype: api\r\n---\r\n\r\nWhat the source holds.\r\n";
        let f = open("catalog-expired", "the record is older than its ttl");
        let text = add(entry, &f).expect("written");
        assert_eq!(parse(&text), vec![f.clone()]);
        let (fm, body) = text.split_once("\r\n---\r\n").unwrap();
        assert!(fm.contains("yidam:"), "{text:?}");
        assert_eq!(body, "\r\nWhat the source holds.\r\n");
        assert!(
            !text.replace("\r\n", "").contains('\n'),
            "no bare LF: {text:?}"
        );
        assert_eq!(remove(&text, &f.id).as_deref(), Some(entry));
    }

    /// An empty header is a header: the record goes inside it.
    #[test]
    fn an_empty_header_takes_the_record() {
        let f = open("catalog-expired", "d");
        let text = add("---\n---\nBody.\n", &f).expect("written");
        assert_eq!(parse(&text), vec![f]);
        assert!(
            text.starts_with("---\nyidam:\n") && text.ends_with("\n---\nBody.\n"),
            "{text}"
        );
    }

    /// Putting the record where a reader would not find it is worse than saying it could
    /// not be put.
    #[test]
    fn an_entry_with_no_closing_fence_is_refused() {
        assert!(add("---\nname: half-written\n", &open("c", "d")).is_none());
    }

    /// The detail is the finding's own words and may hold anything YAML would read as
    /// structure.
    #[test]
    fn a_detail_carrying_quotes_and_colons_survives_verbatim() {
        let detail = "target does not exist: '../gone.yml' — it's gone";
        let f = open("dangling-edge", detail);
        let text = add(NODE, &f).unwrap();
        assert_eq!(parse(&text)[0].detail, detail);
    }

    /// The consequence the paragraph could not avoid, and the reason it matters most.
    ///
    /// The appended paragraph ended in `[open]`, so a question this tool carried entered the
    /// corpus's own open-question tally beside the questions a person raised — and no corpus
    /// could ask how many of its open questions were its own. A record carries the same
    /// finding and is counted as nothing.
    #[test]
    fn a_carried_finding_is_not_counted_as_a_claim_the_corpus_makes() {
        let before = crate::claims::count_in_node(NODE, &[]);
        let text = add(NODE, &open("orphan-in", "nothing links to this node")).unwrap();
        assert_eq!(
            crate::claims::count_in_node(&text, &[]),
            before,
            "carrying a question must not change what the corpus is counted as claiming"
        );
    }

    /// And it stays visible where RFC-0020 put it.
    ///
    /// The separation is between *what the corpus claims* and *what is outstanding here*,
    /// not between visible and hidden. Carrying a finding into the corpus and then hiding it
    /// would defeat the reason `propose` writes to the node at all.
    #[test]
    fn a_carried_finding_is_still_an_open_question_on_the_node() {
        let text = add(NODE, &open("orphan-in", "nothing links to this node")).unwrap();
        assert!(crate::claims::has_open_claim("Canyon", &text, &[]));
        assert!(
            !crate::claims::has_open_claim("Canyon", NODE, &[]),
            "and the node without one is not"
        );
    }

    /// And the finding is still legible as a question — by asking the record, which is the
    /// thing the prose form could not be asked.
    #[test]
    fn the_set_of_carried_questions_is_answerable() {
        let text = add(NODE, &open("orphan-in", "nothing links here")).unwrap();
        let text = add(&text, &open("dangling-edge", "target does not exist")).unwrap();
        let mut checks: Vec<String> = parse(&text).into_iter().map(|f| f.check).collect();
        checks.sort();
        assert_eq!(checks, ["dangling-edge", "orphan-in"]);
        assert!(parse(&text).iter().all(|f| f.opened_at == "4f2a1c9"));
    }

    /// A block written by an earlier run is replaced, not duplicated.
    #[test]
    fn a_second_finding_extends_the_existing_block() {
        let text = add(NODE, &open("orphan-in", "one")).unwrap();
        let text = add(&text, &open("dangling-edge", "two")).unwrap();
        assert_eq!(text.matches("yidam:").count(), 1, "{text}");
        assert_eq!(parse(&text).len(), 2);
    }

    // ── the file's own line ending (#2573) ─────────────────────────────────

    fn crlf(text: &str) -> String {
        text.replace('\n', "\r\n")
    }

    /// A `.yml` node is all YAML, so there is no line before it to copy the ending from.
    #[test]
    fn a_crlf_node_takes_the_block_in_crlf_and_gives_its_bytes_back() {
        let node = crlf(NODE);
        let f = open("orphan-in", "nothing links here");
        let text = add(&node, &f).expect("written");
        assert_eq!(text, crlf(&add(NODE, &f).unwrap()), "{text:?}");
        assert_eq!(parse(&text), vec![f.clone()]);
        assert_eq!(remove(&text, &f.id), Some(node));
    }

    #[test]
    fn a_crlf_block_is_found_and_rewritten_in_crlf() {
        let (a, b) = (open("orphan-in", "one"), open("dangling-edge", "two"));
        let lf = add(&add(NODE, &a).unwrap(), &b).unwrap();
        let text = add(&add(&crlf(NODE), &a).unwrap(), &b).unwrap();
        assert_eq!(text, crlf(&lf), "{text:?}");
        assert_eq!(
            remove(&text, &a.id).unwrap(),
            crlf(&remove(&lf, &a.id).unwrap())
        );
    }

    /// A key a hand put after the block, with a blank line between.
    #[test]
    fn a_crlf_block_in_the_middle_of_a_node_keeps_what_follows_it() {
        let f = open("orphan-in", "one");
        let lf = format!("{}\nlabel: after\n", add("class: c\n", &f).unwrap());
        let g = open("dangling-edge", "two");
        assert_eq!(add(&crlf(&lf), &g), Some(crlf(&add(&lf, &g).unwrap())));
        assert_eq!(
            remove(&crlf(&lf), &f.id),
            Some(crlf("class: c\n\nlabel: after\n"))
        );
    }

    /// The last line had no newline. It gets the file's own, and `remove` returns what the LF
    /// file does: the original with one newline after it.
    #[test]
    fn a_crlf_node_with_no_final_newline_takes_the_block_in_crlf() {
        let lf = NODE.trim_end();
        let node = crlf(lf);
        let f = open("orphan-in", "d");
        let text = add(&node, &f).expect("written");
        assert_eq!(text, crlf(&add(lf, &f).unwrap()), "{text:?}");
        assert_eq!(remove(&text, &f.id), Some(format!("{node}\r\n")));
    }

    /// A block that ends the file with no newline is rewritten with none, and no `\r` is
    /// left on its own.
    #[test]
    fn a_crlf_block_with_no_final_newline_leaves_no_bare_carriage_return() {
        let (a, b) = (open("orphan-in", "one"), open("dangling-edge", "two"));
        let lf = add(NODE, &a).unwrap().trim_end().to_string();
        let text = crlf(&lf);
        assert_eq!(add(&text, &b), Some(crlf(&add(&lf, &b).unwrap())));
        assert_eq!(
            remove(&text, &a.id),
            Some(crlf(&remove(&lf, &a.id).unwrap()))
        );
    }

    #[test]
    fn a_crlf_entry_with_an_empty_header_takes_the_record_in_crlf() {
        let f = open("catalog-expired", "d");
        let lf = "---\n---\nBody.\n";
        assert_eq!(add(&crlf(lf), &f), Some(crlf(&add(lf, &f).unwrap())));
    }

    // ── the block that does not read (#1081) ─────────────────────────────────

    /// The case the whole check exists for, asserted where it is counter-intuitive: the block
    /// is broken and **the file is not**. Both records read these bytes as a clean parse, so
    /// without this reader nothing anywhere knows the findings were lost.
    #[test]
    fn a_block_of_the_wrong_shape_is_reported_and_the_file_still_parses() {
        // Valid YAML throughout. The entry simply is not a `Finding`: no `check:`, no `detail:`.
        let text = "class: concept\nyidam:\n  findings:\n    - id: 7f3a1c94b2e1\n";

        let (found, why) = parse_reporting(text);
        assert!(found.is_empty(), "the lenient read is still what happens");
        let why = why.expect("an entry that is not a finding");
        assert!(why.contains("check"), "the reason names the field: {why}");

        // And the two records that are supposed to catch unreadable files do not catch this
        // one, which is the reason it needs a check of its own.
        let n = crate::corpus::Node::parse(std::path::PathBuf::from("c/x.yml"), "c/x.yml", text);
        assert_eq!(n.malformed, None, "the instance parses");
        assert_eq!(n.inst.class.as_deref(), Some("concept"));
        let (_, fm_malformed) =
            crate::parse::parse_frontmatter_reporting(&format!("---\n{text}---\nbody\n"));
        assert_eq!(fm_malformed, None, "the catalog entry parses");
    }

    /// Every shape but the record, including the two that put the key on one line. The header
    /// line is the only form this tool writes and was the only one [`declares_container`] could
    /// see at first; a hand-edited or machine-generated document has no reason to use it.
    #[test]
    fn a_block_of_any_shape_but_the_record_is_reported() {
        for text in [
            "yidam: findings\n",
            "yidam:\n  findings: three\n",
            "yidam: {findings: [{id: abc}]}\n",
            "class: concept\nyidam: {findings: [{id: abc}]}\n",
            "yidam:\n  findings:\n    - 'a sentence, not a record'\n",
        ] {
            assert!(parse_reporting(text).1.is_some(), "{text:?}");
        }
    }

    /// Every shape a document legitimately has, including the one the block is written in.
    /// A false positive here fires on nearly every node in every corpus.
    #[test]
    fn a_document_with_no_block_or_a_sound_one_is_not_reported() {
        let sound = add("class: concept\n", &open("orphan-in", "nothing links here")).unwrap();
        for text in [
            "",
            "\n",
            "class: concept\n",
            "yidam: {}\n",
            "yidam:\n  findings: []\n",
            &sound,
            "---\nobtained: true\n---\nbody\n",
        ] {
            assert_eq!(parse_reporting(text).1, None, "{text:?}");
        }
    }

    /// A file broken somewhere else entirely is **not** this check's, and naming `yidam:` about
    /// it would name the wrong key. `malformed-yaml` reports that file, and the suppression
    /// there would drop this finding about it in any case — so the discrimination is here, at
    /// the reader, rather than left to the thing downstream that happens to hide it.
    #[test]
    fn a_file_broken_away_from_the_block_is_not_attributed_to_the_block() {
        let text = "label: \"unclosed\nclass: concept\n";
        assert_eq!(
            parse_reporting(text).1,
            None,
            "no `yidam:` block here to blame"
        );
        assert!(
            crate::corpus::Node::parse(std::path::PathBuf::from("c/x.yml"), "c/x.yml", text)
                .malformed
                .is_some(),
            "and the record that owns this file does report it"
        );
    }

    /// Inside a catalog entry's frontmatter, which is the other half of the population.
    #[test]
    fn the_block_is_read_from_a_catalog_entry_too() {
        let text = "---\nobtained: true\nyidam:\n  findings:\n    - id: abc\n---\nbody\n";
        assert!(parse_reporting(text).1.is_some());
    }

    // ── the mask every whole-text reader reads through (#2360) ────────────────

    /// Blanked, not removed: a line number or a byte span found in the masked text is one in
    /// the file, and everything outside the block is the file's own bytes.
    #[test]
    fn the_mask_blanks_the_block_and_moves_no_byte_outside_it() {
        let text = fixture::carrying(NODE, fixture::LOADED);
        let masked = mask(&text);
        assert_eq!(masked.len(), text.len());
        assert_eq!(masked.lines().count(), text.lines().count());
        assert!(
            masked.starts_with(NODE),
            "the node's own lines are untouched"
        );
        for needle in [CONTAINER, "detail", "[verified]", "](", "https://"] {
            assert!(
                !masked[NODE.len()..].contains(needle),
                "{needle:?} survives: {masked}"
            );
        }
        assert!(masked[NODE.len()..].chars().all(|c| c == ' ' || c == '\n'));
        assert_eq!(
            parse(&masked),
            Vec::new(),
            "and the mask is not what reads records"
        );
    }

    /// Nearly every document, and nearly every one names `.yidam/` somewhere.
    #[test]
    fn a_document_with_no_block_is_borrowed() {
        for text in [
            NODE,
            "class: c\ndescription: |\n  See .yidam/corpus/c/x.yml and the yidam: key.\n",
            "---\nname: a\n---\n\nyidam: a tool for keeping a corpus.\n  It reads YAML.\n",
            "# A page\n\nyidam: a sentence at column zero.\n  Its continuation.\n",
        ] {
            assert!(
                matches!(mask(text), std::borrow::Cow::Borrowed(_)),
                "{text:?}"
            );
        }
    }

    /// The block need not be last: a hand may put a key after it, and that key is the node's.
    #[test]
    fn the_mask_ends_where_the_next_top_level_key_begins() {
        let text = "class: c\nyidam:\n  findings:\n    - id: abc\n# a note at column zero\n      detail: '[verified]'\n\nlinks:\n  - target: ../c.ont.yml\n";
        let masked = mask(text);
        assert_eq!(masked.len(), text.len());
        assert!(masked.starts_with("class: c\n"));
        assert!(
            masked.ends_with("\nlinks:\n  - target: ../c.ont.yml\n"),
            "{masked}"
        );
        assert!(
            !masked.contains("[verified]") && !masked.contains("a note"),
            "{masked}"
        );
    }

    /// A block a hand wrote on one line has no header line of its own, and is a block.
    #[test]
    fn the_mask_finds_a_block_written_in_flow_form() {
        let text =
            "class: c\nyidam: {findings: [{id: abc, detail: 'it is [verified]'}]}\nlabel: C\n";
        let masked = mask(text);
        assert_eq!(masked.len(), text.len());
        assert!(!masked.contains("[verified]"), "{masked}");
        assert!(masked.starts_with("class: c\n") && masked.ends_with("\nlabel: C\n"));
    }

    /// A catalog entry carries the block in its frontmatter. The prose below it is the
    /// entry's, whatever it says at column zero.
    #[test]
    fn the_mask_reaches_a_catalog_entrys_frontmatter_and_stops_at_its_fence() {
        let body =
            "\nWhat the source holds. [verified]\n\nyidam:\n  is the key a record sits under.\n";
        for nl in ["\n", "\r\n"] {
            let entry = format!("---\nname: usgs-nwis\ntype: api\n---\n{body}").replace('\n', nl);
            let text = fixture::carrying(&entry, fixture::LOADED);
            let masked = mask(&text);
            assert_eq!(masked.len(), text.len(), "{nl:?}");
            let fence = format!("{nl}---{nl}");
            let (fm, below) = masked
                .split_once(&fence)
                .expect("the closing fence is kept");
            assert!(fm.contains("name: usgs-nwis"), "{masked:?}");
            assert!(
                !fm.contains("detail") && !fm.contains("https://"),
                "{masked:?}"
            );
            assert_eq!(below, body.replace('\n', nl), "{nl:?}");
        }
    }

    /// A header that never closes gives the parser nothing, and its records are still not
    /// prose.
    #[test]
    fn the_mask_reads_an_unclosed_header_as_yaml() {
        let text = "---\nname: a\nyidam:\n  findings:\n    - detail: '[verified]'\n";
        assert!(!mask(text).contains("[verified]"));
    }

    /// A text that never spells the container key is read as having no block, and one that
    /// spells it only by escape is still read (#2255).
    #[test]
    fn a_block_is_found_by_its_key_or_by_an_escape() {
        assert_eq!(parse_reporting("label: a\nopen: 1\n"), (Vec::new(), None));
        let escaped = "label: a\n\"yid\\x61m\":\n  findings:\n    - id: abc\n      check: x\n      detail: y\n";
        let (found, error) = parse_reporting(escaped);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].standing, "open");
        assert_eq!(error, None);
    }
}
