//! The markdown links a reader finds in prose, and the `#L` line fragment one may carry.
//!
//! Below the command layer (#1635). `lint`'s `broken-prose-link` and line-citation checks read
//! links through this, and so does [`crate::coupling`], which is not a command. One reading of
//! what a link is, shared by the checks that judge a link and the readers that only follow it,
//! keeps a link one of them finds from being a link the other misses.

use std::path::{Path, PathBuf};

/// A `#L<n>` or `#L<n>-L<m>` fragment, 1-indexed and inclusive at both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineFragment {
    pub start: usize,
    pub end: usize,
}

/// Parse a link fragment as a line range, or `None` for anything else.
///
/// Only the two forms the house style writes are read. Every other fragment is a heading
/// anchor and stays what it always was: not ours to verify.
pub(crate) fn parse_fragment(frag: &str) -> Option<LineFragment> {
    let rest = frag.strip_prefix('L')?;
    let (a, b) = match rest.split_once("-L") {
        Some((a, b)) => (a, b),
        None => (rest, rest),
    };
    if a.is_empty() || b.is_empty() {
        return None;
    }
    if !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(LineFragment {
        start: a.parse().ok()?,
        end: b.parse().ok()?,
    })
}

/// One markdown link found in prose.
pub struct ProseLink {
    pub file: String,
    pub line: usize,
    /// The target exactly as written, for the message.
    pub target: String,
    /// Where it resolves from the directory of the file it sits in — which is what a
    /// reader's markdown client does, and the whole reason a repo-root-relative link in
    /// a nested file is broken.
    pub resolved: PathBuf,
    /// A `#L<n>` / `#L<n>-L<m>` fragment, when the link carries one. A heading anchor
    /// is `None`: the file is what exists, the heading is not ours to verify. A line
    /// range is ours — see [`crate::cmd::lint::line_citations`].
    pub fragment: Option<LineFragment>,
    /// The key values of a `#row=` fragment (RFC-0059 §2.5), decoded, when the link carries
    /// one. Resolved against the entry's declared table by `broken-prose-link`.
    pub row: Option<Vec<String>>,
    /// Byte columns of the whole `[label](target)` on its line, for finding the quoted
    /// passage beside it. Valid into the raw line: the mask that found the link keeps
    /// byte offsets.
    pub span: (usize, usize),
    /// Byte columns of the target's path alone, without a title, angle brackets or fragment:
    /// the bytes `target` was read from, and the ones a repair of the path replaces.
    pub path: (usize, usize),
}

/// Whether a link target points outside the filesystem and is therefore not ours to check.
fn is_external(target: &str) -> bool {
    target.is_empty()
        || target.starts_with('#')
        || target.contains("://")
        || target.starts_with("mailto:")
        || target.starts_with("tel:")
        // Root-relative. In a repository these are ambiguous — repo root or site root —
        // and resolving them either way produces findings nobody can act on.
        || target.starts_with('/')
}

/// Strip a markdown title and any angle-bracket wrapper: `<a b> "title"` → `a b`, and
/// split off the fragment.
///
/// A heading anchor is dropped — the file is what exists, the heading is not ours to
/// verify. A `#L<n>` line fragment is different in kind: it names lines in a file this
/// repository owns and is decidable, so it is kept for the line-citation checks rather
/// than falling with the anchors (#563).
fn link_parts(raw: &str) -> (String, Option<LineFragment>) {
    let (start, end, frag) = link_path_bounds(raw);
    (raw[start..end].to_string(), frag.and_then(parse_fragment))
}

/// Where [`link_parts`] finds the path inside the text between a link's parentheses, as a
/// byte range of `raw`, and the fragment after it.
///
/// One reading of the target, shared by the checks that resolve it and by `rename`, which
/// must put the new path in the same bytes the old one was read from (#1691).
fn link_path_bounds(raw: &str) -> (usize, usize, Option<&str>) {
    let t = raw.trim();
    let lead = raw.len() - raw.trim_start().len();
    let (inner, at) = match (t.strip_prefix('<'), t.find('>')) {
        (Some(_), Some(end)) => (&t[1..end], lead + 1),
        _ => (t.split_whitespace().next().unwrap_or(t), lead),
    };
    let (path, frag) = match inner.split_once('#') {
        Some((path, frag)) => (path, Some(frag)),
        None => (inner, None),
    };
    let start = at + path.len() - path.trim_start().len();
    (start, start + path.trim().len(), frag)
}

/// One `[label](target)` on a line, as [`prose_links`] reads it.
pub(crate) struct LineLink {
    /// Byte column of the `[` that opens the label.
    pub label_start: usize,
    /// Byte column just past the closing `)`.
    pub end: usize,
    /// The byte range of the target's path: the part [`prose_links`] resolves, without a
    /// title, angle brackets, or fragment.
    pub path: (usize, usize),
    /// The text between the parentheses, as written.
    target_raw: (usize, usize),
}

/// The links on one line, in order. `line` is what [`prose_lines`] hands out, with inline
/// code blanked; a line that has not been through it reads a link inside a code span.
pub(crate) fn line_links(line: &str) -> Vec<LineLink> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut j = 0;
    while j < bytes.len() {
        let Some(open) = line[j..].find("](") else {
            break;
        };
        let at = j + open;
        j = at + 2;
        let Some(close_rel) = line[j..].find(')') else {
            break;
        };
        let target_raw = (j, j + close_rel);
        j += close_rel + 1;
        // Walk back to the `[` that opens the label, for the link's full extent.
        let label_start = {
            let mut depth = 1usize;
            let mut k = at;
            loop {
                let Some(prev) = line[..k].rfind(['[', ']']) else {
                    break at;
                };
                k = prev;
                match bytes[k] {
                    b']' => depth += 1,
                    _ => {
                        depth -= 1;
                        if depth == 0 {
                            break k;
                        }
                    }
                }
            }
        };
        let (s, e, _) = link_path_bounds(&line[target_raw.0..target_raw.1]);
        out.push(LineLink {
            label_start,
            end: j,
            path: (target_raw.0 + s, target_raw.0 + e),
            target_raw,
        });
    }
    out
}

/// The lines of `text` a reader takes as prose: each with its 1-based number, and with inline
/// code spans blanked to spaces so byte offsets into it are offsets into the raw line.
///
/// Fenced blocks are left out whole. The marker is remembered, so a ```` ``` ```` inside a
/// `~~~` block does not close it.
///
/// [`prose_links`] reads these lines, and so does `source-unregistered` (#1068). One reading
/// of "what is an example" is what keeps a URL in a shell command from being a finding there
/// when a link in the same command is not one here.
///
/// **A finding record is not prose** (#2360). The top-level `yidam:` block is blanked first, by
/// [`crate::findings::mask`]: a link in a record's `detail` cited a catalog entry and broke
/// when its target moved, a URL in one was an unregistered source, and `rename` rewrote a path
/// inside one. Its lines are still returned, blank, so every line keeps its number.
pub(crate) fn prose_lines(text: &str) -> Vec<(usize, String)> {
    prose_lines_reading_records(&crate::findings::mask(text))
}

/// [`prose_lines`] with the finding records left in: what a reader that did not skip the
/// `yidam:` block would take as prose.
///
/// **For `doubt`'s measurement and nothing else**, for the reason
/// [`crate::claims::count_in_node_reading_records`] gives.
pub(crate) fn prose_lines_reading_records(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for (i, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        if let Some(open) = &fence {
            if trimmed.starts_with(open.as_str()) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = Some(trimmed.chars().take(3).collect());
            continue;
        }
        out.push((i + 1, crate::markdown::mask_code_spans(raw)));
    }
    out
}

/// Every checkable markdown link in one file.
///
/// `dir` is the directory the file sits in — links resolve against it, not against the
/// repository root.
///
/// **Fenced code blocks are skipped.** A path inside a fence is an example, a shell
/// command, or a directory tree drawing; these documents are full of them and every one
/// would be a false positive. Inline code spans are skipped for the same reason.
pub(crate) fn prose_links(file: &str, dir: &Path, text: &str) -> Vec<ProseLink> {
    let mut out = Vec::new();
    for (number, line) in prose_lines(text) {
        for link in line_links(&line) {
            let target_raw = &line[link.target_raw.0..link.target_raw.1];
            let (target, fragment) = link_parts(target_raw);
            if is_external(&target) {
                continue;
            }
            let row = target_raw
                .split_whitespace()
                .next()
                .and_then(|t| t.split_once('#'))
                .and_then(|(_, frag)| crate::table::row_fragment(frag.trim_end_matches('>')));
            out.push(ProseLink {
                file: file.to_string(),
                line: number,
                target: target.clone(),
                resolved: dir.join(&target),
                fragment,
                row,
                span: (link.label_start, link.end),
                path: link.path,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frag(s: &str) -> Option<(usize, usize)> {
        parse_fragment(s).map(|f| (f.start, f.end))
    }

    #[test]
    fn the_two_house_forms_parse_and_nothing_else_does() {
        assert_eq!(frag("L42"), Some((42, 42)));
        assert_eq!(frag("L42-L50"), Some((42, 50)));
        assert_eq!(frag("some-heading"), None);
        assert_eq!(frag("L42-50"), None, "not the house form");
        assert_eq!(frag("L"), None);
        assert_eq!(frag("L42x"), None);
        assert_eq!(frag(""), None);
    }
}
