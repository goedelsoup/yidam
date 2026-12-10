//! The finding records a node carries, kept out of what the node says.
//!
//! `yidam propose` and a reader's `doubt` (RFC-0088) write records under a top-level `yidam:`
//! key — in a node, which is YAML, or in a catalog entry's frontmatter. A record's `detail` is
//! the gate's sentence about the node, or a reader's question about it; it is not something
//! the node says. A scanner that reads the file's bytes cannot tell, so it reads through
//! [`mask_findings`] first.
//!
//! The CLI had this alone until #2378. The SDKs' marker scanners took a node's whole text and
//! had nothing to mask with, so a REGEN block quoted in a `detail` was a block to them, and
//! `update_regen` wrote a value into a record's words — after which the record no longer
//! answered to its id, a hash of its check and its `detail`.

use std::borrow::Cow;

/// The top-level key the records sit under.
pub const CONTAINER: &str = "yidam";

/// Byte range of a document's YAML: the whole file, or the frontmatter inside it.
///
/// A node is YAML. A catalog entry is Markdown with a frontmatter block, and the record
/// belongs in the frontmatter for the same reason it belongs in the node: that is the part a
/// tool owns. `None` for a header that opens and never closes.
fn yaml_region(text: &str) -> Option<std::ops::Range<usize>> {
    let trimmed_at = text.len() - text.trim_start_matches('\n').len();
    match crate::frontmatter::split_frontmatter(&text[trimmed_at..]) {
        // Frontmatter: between the opening fence and the closing one, as the parser reads it.
        Ok(Some(split)) => {
            let start = trimmed_at + split.yaml_offset;
            Some(start..start + split.yaml.len())
        }
        Ok(None) => Some(0..text.len()),
        Err(_) => None,
    }
}

/// Whether `line` opens a top-level `yidam:` block, in any form a hand may have written it.
///
/// What follows the key has to be nothing, a comment or a flow mapping: `yidam: a tool for…`
/// at column zero of a Markdown page is a sentence, and the indented lines under it are its
/// own. `yidam: {findings: [{detail: …}]}` is a block with no header line of its own.
fn opens_block(line: &str) -> bool {
    line.strip_prefix(CONTAINER)
        .and_then(|rest| rest.strip_prefix(':'))
        .map(str::trim)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['{', '#']))
}

/// `text` with its top-level `yidam:` block blanked to spaces, every byte offset kept.
///
/// **What a whole-text reader of a node reads instead of the node's bytes** (#2360, #2378).
/// Pass a node file's text through this before [`crate::markers::scan_markers`] or
/// [`crate::markers::parse_markers`]; write with [`crate::markers::update_node_regen`], which
/// masks for you.
///
/// Blanked rather than removed, so a line number or a byte span found in the masked text is
/// one in the file. Each byte of the block becomes one space and line endings are kept, a
/// `\r` included. Borrowed when the document holds no block, which is nearly every document.
///
/// The block is found as text and not by parsing, so a file whose YAML is broken somewhere
/// else still has its records kept out of its prose. A header with no closing fence gives no
/// region; the whole text is then read as the YAML, because a block a parser cannot reach is
/// still not prose. A comment at column zero does not end the block, as it does not in YAML;
/// any other non-blank line at column zero does.
pub fn mask_findings(text: &str) -> Cow<'_, str> {
    let at_line_start = |i: usize| i == 0 || text.as_bytes()[i - 1] == b'\n';
    let keyed = |i: usize| text[i + CONTAINER.len()..].starts_with(':');
    if !text
        .match_indices(CONTAINER)
        .any(|(i, _)| at_line_start(i) && keyed(i))
    {
        return Cow::Borrowed(text);
    }
    let range = yaml_region(text).unwrap_or(0..text.len());
    let (from, to) = (range.start, range.end);
    let mut out: Option<String> = None;
    let (mut at, mut inside) = (from, false);
    for raw in text[from..to].split_inclusive('\n') {
        // A CRLF file keeps its `\r`: blanked, a line would end ` \n` and the fence below a
        // catalog entry's block would no longer follow a line ending of its own kind.
        let line = raw.trim_end_matches(['\r', '\n']);
        let nl = &raw[line.len()..];
        let top_level = !line.trim().is_empty() && !line.starts_with([' ', '\t', '#']);
        if inside && top_level {
            inside = false;
        }
        if !inside && opens_block(line) {
            inside = true;
        }
        if inside {
            let out = out.get_or_insert_with(|| text[..at].to_string());
            crate::markdown::blank_into(line, out);
            out.push_str(nl);
        } else if let Some(out) = out.as_mut() {
            out.push_str(raw);
        }
        at += raw.len();
    }
    match out {
        Some(mut out) => {
            out.push_str(&text[to..]);
            Cow::Owned(out)
        }
        None => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record #2366's own CLI test uses, and the one #2378 measured the SDKs against.
    const RECORDED: &str = "class: c\ndescription: 'flow is <!-- REGEN: yidam signal flow -->0.75<!-- /REGEN -->'\nyidam:\n  findings:\n    - id: 4f2a1c9d0e11\n      check: reader-doubt\n      detail: 'the value <!-- REGEN: yidam signal flow -->0.75<!-- /REGEN --> is stale'\n      standing: open\n";

    #[test]
    fn a_quoted_block_is_masked_and_the_nodes_own_is_not() {
        let masked = mask_findings(RECORDED);
        assert_eq!(masked.len(), RECORDED.len());
        assert_eq!(masked.lines().count(), RECORDED.lines().count());
        let spans = crate::markers::scan_markers(&masked).regen;
        assert_eq!(spans.len(), 1, "{masked}");
        assert!(spans[0].open < RECORDED.find("yidam:").unwrap());
    }

    #[test]
    fn a_document_with_no_block_is_borrowed() {
        for text in [
            "class: c\ndescription: |\n  See .yidam/corpus/c/x.yml and the yidam: key.\n",
            "---\nname: a\n---\n\nyidam: a tool for keeping a corpus.\n  It reads YAML.\n",
            "# A page\n\nyidam: a sentence at column zero.\n  Its continuation.\n",
        ] {
            assert!(matches!(mask_findings(text), Cow::Borrowed(_)), "{text:?}");
        }
    }
}
