//! Where a document's frontmatter starts and stops.
//!
//! Moved here from the CLI's `parse` module (#2378) so that [`crate::findings::mask_findings`]
//! reads a catalog entry's header by the same rule the CLI's parser does, rather than by a
//! second copy of it. The CLI re-exports this module's items and decides nothing itself.
//!
//! # Outside the crate's compatibility promise
//!
//! This module is the `yidam` CLI's own library. It is published in `yidam-core` because the
//! CLI's publish to crates.io needs it there. It is `#[doc(hidden)]`, the crate's semver check
//! does not read it, and any release may change or remove anything in it (since 0.27.0).
//! `VERSIONING.md`, Layer 2, has the rule.

/// What [`split_frontmatter`] says about a header that opens and never closes.
pub const UNCLOSED: &str = "frontmatter opens with `---` and is never closed";

/// A document cut at its frontmatter fences. Every offset is a byte index into the text given
/// to [`split_frontmatter`], so `&text[yaml_offset..]` starts with `yaml` and
/// `&text[body_offset..]` is `body`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split<'a> {
    /// The lines between the fences, each with its own line ending — `\r\n` stays `\r\n`.
    /// Empty for an empty header (`---\n---\n`).
    pub yaml: &'a str,
    /// Everything after the closing fence's line ending.
    pub body: &'a str,
    /// Where `yaml` starts: just past the opening fence's line ending.
    pub yaml_offset: usize,
    /// Where `body` starts. The closing fence occupies `yaml_offset + yaml.len()..body_offset`.
    pub body_offset: usize,
}

/// Whether one line, without its `\n`, is a fence. A `\r` before the `\n` is part of the line
/// ending and trailing blanks are tolerated, so `---\r` and `--- ` are fences and `----` and
/// `---foo` are not. This is the rule `migrate locations` and `migrate pins` already read by.
pub fn is_fence(line: &str) -> bool {
    line.trim_end() == "---"
}

/// Where a document's frontmatter starts and stops: **the one place that is decided** (#1618).
///
/// The header opens on the first line, if that line is a fence and has a line ending, and
/// closes at the next line that is a fence. `\n` and `\r\n` are both line endings. A line that
/// only *starts* with three dashes does not close it, so a `----:` key at column zero is YAML.
///
/// `Ok(None)` for a document that opens no header, `Err(UNCLOSED)` for one that opens a header
/// and never closes it. The distinction is the CLI's `parse_frontmatter_reporting`'s and is
/// explained there.
///
/// It does not skip leading whitespace. The readers do, by passing `text.trim_start()`; an
/// editor that has to put back what it took apart does not.
///
/// Before this, modules found the fences themselves, by different rules. Each that ruled `---\r\n` out of
/// the opening fence read a CRLF catalog entry as a document with no header — a
/// `Frontmatter::default()` with `obtained` read as true — while another copy read the same
/// file's header, and `lint` said nothing.
pub fn split_frontmatter(text: &str) -> Result<Option<Split<'_>>, &'static str> {
    let Some(first) = text.find('\n') else {
        return Ok(None);
    };
    if !is_fence(&text[..first]) {
        return Ok(None);
    }
    let yaml_offset = first + 1;
    let mut at = yaml_offset;
    while at < text.len() {
        let newline = text[at..].find('\n').map(|i| at + i);
        let line_end = newline.unwrap_or(text.len());
        if is_fence(&text[at..line_end]) {
            let body_offset = newline.map_or(text.len(), |n| n + 1);
            return Ok(Some(Split {
                yaml: &text[yaml_offset..at],
                body: &text[body_offset..],
                yaml_offset,
                body_offset,
            }));
        }
        at = line_end + 1;
    }
    Err(UNCLOSED)
}
