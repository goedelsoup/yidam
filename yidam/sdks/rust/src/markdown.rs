//! Telling what a document *says* from what it *shows*.
//!
//! A corpus is prose, and prose about a vocabulary contains the vocabulary. A node
//! explaining that a claim is not verified writes the token to name it — in backticks,
//! which is markdown's conventional signal for *mention rather than use*. A scanner reading
//! bytes cannot tell that apart from an assertion, and every scanner here reads bytes.
//!
//! This was found twice independently, in two checks that share no code: the claim-tag
//! counter behind `yidam status` counted a backticked `[verified]` as a verified claim, and
//! the link checker read a `[label](path)` shown as an example as a link that ought to
//! resolve. Two failures of one assumption is the argument for one implementation of the
//! answer, which is what this module is.
//!
//! It lives in the SDK since #2378, because the node-file regen writer reads through it and
//! the CLI and the SDKs have to agree on what a node shows rather than says.
//!
//! Masking rather than stripping: every byte offset, line number, and line count survives,
//! so a caller can report a position in the masked text and have it mean something in the
//! original. That is why the delimiters stay and only their contents go.

use std::borrow::Cow;

/// Replace the contents of `` `…` `` spans on one line with spaces.
///
/// The backticks remain, so the result is the same length and a subsequent scan still sees
/// where the code was — only not what it said.
///
/// **An unmatched backtick is literal and masks nothing.** That is CommonMark's own rule,
/// and it is here because the obvious alternative — a toggle reset at the head of every
/// line — reads a *closing* backtick as an opening one whenever a span wraps, and inverts
/// the mask on the line that closes it:
///
/// ```text
/// …the formula was `ADM × base
/// cost × valuation`. [verified — ¶18]
/// ```
///
/// The tail of the second line is the span's *end* and ordinary prose after it; the toggle
/// blanked all of it, so `[verified — ¶18]` vanished four words from a `¶17` that was
/// reported. Under the rule below neither line holds a pair, so neither is touched, and the
/// tag survives. 42 lines across 14 files of one derived corpus carry an odd backtick, and
/// the count only grows with the corpus.
///
/// The interior of a wrapping span is not masked either, and that is the deliberate half of
/// the trade. Carrying `in_code` from line to line would mask it, and measures identically
/// — 399 findings both ways on the corpus that reported this — but it buys a failure with no
/// bound: one stray backtick anywhere then inverts the mask for the rest of the file. The
/// paired rule has no such tail, and under-masking is the direction a *scanner* can survive:
/// a mention read as prose is a finding a reader can dismiss, where prose read as a mention
/// is a finding nobody ever sees.
pub fn mask_code_spans(line: &str) -> String {
    let ticks: Vec<usize> = line.match_indices('`').map(|(i, _)| i).collect();
    let mut out = String::with_capacity(line.len());
    let mut cursor = 0;
    // `chunks_exact` drops a trailing odd tick on the floor, which is the rule: it pairs
    // with nothing, so it delimits nothing.
    for pair in ticks.chunks_exact(2) {
        let (open, close) = (pair[0], pair[1]);
        out.push_str(&line[cursor..=open]);
        for c in line[open + 1..close].chars() {
            // Keep the byte count identical so offsets stay meaningful.
            for _ in 0..c.len_utf8() {
                out.push(' ');
            }
        }
        out.push('`');
        cursor = close + 1;
    }
    out.push_str(&line[cursor..]);
    out
}

/// Which lines of a document belong to a fenced block. Give it every line in order.
///
/// CommonMark's rule for the fence itself (#3085). A block opens at three or more backticks or
/// tildes, and closes at a run of the same character at least as long, with nothing after it.
/// So a block of four backticks can show one of three. A backtick fence with another backtick
/// after it on its line is a code span, and opens nothing.
///
/// A fence may follow a list marker on its line, or several (#3137). It then closes at the
/// indentation of the item's text, give or take three spaces. A block in a list item ends with
/// the item if nothing closes it first: at the first line that is indented less than the item's
/// text and is not blank.
///
/// Four things here are not CommonMark's:
///
/// - **A fence on a line of its own may have any indentation.** The text is often a YAML block
///   scalar inside a node, and nothing here knows how far the scalar is indented. CommonMark's
///   limit of three spaces would find no fence in one. The same goes for a list marker.
/// - **Indented code is not read as shown.** Five spaces after a marker start some, so a fence
///   there opens nothing, and neither does the one that would have closed it.
/// - **A fence in a block quote is not read**, so an example in one counts as prose. Nothing
///   after the quote is lost, because the line that would close the block starts with `>` too.
/// - **A paragraph is not tracked.** So a list may start inside one at any number, and a line
///   that wraps to the left of its item's text ends the item.
///
/// A block outside a list that nothing closes runs to the end of the text.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Fences {
    /// The column each open list item's text starts at, outermost first.
    items: Vec<usize>,
    /// The fence that opened the block this is inside.
    open: Option<Fence>,
    /// Where the indented code that a marker's line started is indented to.
    code: Option<usize>,
}

/// An opening fence: what closes it is as long, of the same character, and no deeper.
#[derive(Debug, Clone)]
struct Fence {
    mark: char,
    run: usize,
    deepest: usize,
}

impl Fences {
    /// Whether `line` is shown rather than said: a line of a fenced block, or either fence.
    pub fn shows(&mut self, line: &str) -> bool {
        let line = expand_tabs(line);
        let mut text = line.trim_start_matches(' ');
        if text.trim().is_empty() {
            return self.is_open();
        }
        let mut column = line.len() - text.len();
        while self.items.last().is_some_and(|item| column < *item) {
            self.items.pop();
            self.open = None;
        }
        if let Some(open) = &self.open {
            let (mark, run, rest) = fence_run(text);
            if mark == open.mark && run >= open.run && rest.is_empty() && column <= open.deepest {
                self.open = None;
            }
            return true;
        }
        if self.code.is_some_and(|code| column >= code) {
            return false;
        }
        self.code = None;
        let mut deepest = usize::MAX;
        while let Some(width) = marker_width(text) {
            let rest = text[width..].trim_start_matches(' ');
            let gap = text.len() - width - rest.len();
            if gap > 4 || rest.trim().is_empty() {
                let item = column + width + 1;
                self.items.push(item);
                self.code = opens(rest).then_some(item + 4);
                return false;
            }
            column += width + gap;
            self.items.push(column);
            deepest = column + 3;
            text = rest;
        }
        if opens(text) {
            let (mark, run, _) = fence_run(text);
            self.open = Some(Fence { mark, run, deepest });
        }
        self.is_open()
    }

    /// Whether the last line given left a block open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// `line` with each tab taken to the next multiple of four columns, as CommonMark counts them.
fn expand_tabs(line: &str) -> Cow<'_, str> {
    if !line.contains('\t') {
        return Cow::Borrowed(line);
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut column = 0;
    for c in line.chars() {
        let width = if c == '\t' { 4 - column % 4 } else { 1 };
        if c == '\t' {
            out.extend(std::iter::repeat_n(' ', width));
        } else {
            out.push(c);
        }
        column += width;
    }
    Cow::Owned(out)
}

/// The length of the list marker `text` starts with: `-`, `+`, `*`, or up to nine digits and a
/// `.` or `)`. A space or the end of the line follows it.
fn marker_width(text: &str) -> Option<usize> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let width = match text.as_bytes().get(digits)? {
        b'-' | b'+' | b'*' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let rest = &text[width..];
    (rest.starts_with(' ') || rest.trim().is_empty()).then_some(width)
}

/// The run of backticks or tildes `text` starts with: its character, its length and the rest.
/// The length is 0 where it starts with neither.
fn fence_run(text: &str) -> (char, usize, &str) {
    let text = text.trim();
    match text.chars().next() {
        Some(mark @ ('`' | '~')) => {
            let rest = text.trim_start_matches(mark);
            (mark, text.len() - rest.len(), rest)
        }
        _ => (' ', 0, text),
    }
}

/// Whether `text` starts with an opening fence.
fn opens(text: &str) -> bool {
    let (mark, run, rest) = fence_run(text);
    run >= 3 && !(mark == '`' && rest.contains('`'))
}

/// Replace the contents of fenced blocks and inline code spans with spaces.
///
/// Fenced lines are blanked whole, delimiters included: a fence's content is shown, not
/// said, and so is the fence. Line count and byte offsets are preserved.
///
/// Applied to YAML as readily as to markdown, because a corpus node is YAML whose
/// `description` is markdown, and the tokens this exists to protect live in that field.
pub fn mask_code(text: &str) -> String {
    mask(text, true)
}

/// Blank fenced blocks only, leaving inline code spans intact.
///
/// The claim counter wants this and not [`mask_code`]. A fenced block is shown rather than
/// said and holds no claims; an inline span is ordinary prose punctuation, and treating it as
/// a mention marker cost a derived corpus 80% of its `[open]` claims — see
/// the CLI's `claims` module, which decides mention-versus-claim grammatically instead.
pub fn mask_fenced(text: &str) -> String {
    mask(text, false)
}

fn mask(text: &str, spans: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fences = Fences::default();
    for raw in text.split_inclusive('\n') {
        let (line, nl) = match raw.strip_suffix('\n') {
            Some(l) => (l, "\n"),
            None => (raw, ""),
        };
        if fences.shows(line) {
            blank_into(line, &mut out);
        } else if spans {
            out.push_str(&mask_code_spans(line));
        } else {
            out.push_str(line);
        }
        out.push_str(nl);
    }
    out
}

/// Push one space for every byte of `line` onto `out`: a line blanked, its length kept.
pub fn blank_into(line: &str, out: &mut String) {
    for _ in 0..line.len() {
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mention_in_backticks_is_masked_and_prose_is_not() {
        let masked = mask_code("The tag `[verified]` is not [verified] here.");
        assert!(!masked.contains("`[verified]`"));
        assert!(
            masked.contains("is not [verified] here"),
            "the used token survives: {masked}"
        );
    }

    #[test]
    fn offsets_and_line_counts_survive() {
        let text = "a `x` b\nplain\n```\nfenced\n```\ntail\n";
        let masked = mask_code(text);
        assert_eq!(masked.len(), text.len(), "byte offsets must not move");
        assert_eq!(masked.lines().count(), text.lines().count());
        assert_eq!(masked.lines().nth(1).unwrap(), "plain");
        assert_eq!(masked.lines().nth(3).unwrap().trim(), "");
        assert_eq!(masked.lines().nth(5).unwrap(), "tail");
    }

    /// Multi-byte characters inside a span cost more than one space if replaced naively,
    /// and every offset after them would shift.
    #[test]
    fn multibyte_content_keeps_its_width() {
        let text = "`— é 世`";
        assert_eq!(mask_code(text).len(), text.len());
    }

    #[test]
    fn a_fence_of_one_marker_does_not_close_on_another() {
        let text = "~~~\n[open]\n```\nstill inside [open]\n~~~\n[open]\n";
        let masked = mask_code(text);
        assert_eq!(
            masked.matches("[open]").count(),
            1,
            "only the last is prose"
        );
    }

    /// The reported defect: the inner fence ended the block, and what it showed was counted.
    #[test]
    fn a_fence_does_not_close_on_a_shorter_one() {
        for (long, short) in [("````", "```"), ("~~~~~", "~~~~")] {
            let text = format!("{long}md\n{short}\n[open]\n{short}\n[open]\n{long}\nSaid.\n");
            let masked = mask_fenced(&text);
            assert!(!masked.contains("[open]"), "{masked}");
            assert!(masked.contains("Said."), "{masked}");
            assert_eq!(masked, mask_code(&text));
        }
    }

    #[test]
    fn a_fence_closes_on_a_longer_one() {
        let masked = mask_code("```\n[open]\n`````  \n[open]\n");
        assert_eq!(masked.matches("[open]").count(), 1);
    }

    /// `\r` is not something after it: a CRLF file's fences close like any other's.
    #[test]
    fn a_fence_does_not_close_on_one_with_something_after_it() {
        let masked = mask_code("```\n```rust\n[open]\n```\n[open]\n");
        assert_eq!(masked.matches("[open]").count(), 1);
        let crlf = mask_code("```\r\n[open]\r\n```\r\n[open]\r\n");
        assert_eq!(crlf.matches("[open]").count(), 1);
    }

    /// With a closing fence that must stand alone, a line like this one would open a block
    /// that nothing closes, and hide the rest of the document.
    #[test]
    fn a_code_span_of_three_backticks_opens_nothing() {
        let masked = mask_code("```x``` is a span.\n[open]\n~~~ a `b`\n[open]\n");
        assert_eq!(masked.matches("[open]").count(), 1);
    }

    #[test]
    fn a_fence_inside_a_list_item_opens_and_closes() {
        let masked = mask_code("- An item:\n\n  ````\n  ```\n  [open]\n  ````\n- [open]\n");
        assert_eq!(masked.matches("[open]").count(), 1);
    }

    /// Each text, and the lines of it that are shown, counted from 1. The docs site's Markdown
    /// parser gave the same answer for each, but for the last three. Those are the two departures
    /// [`Fences`] makes for YAML and for a quote.
    #[test]
    fn a_fence_after_a_list_marker_opens_and_closes() {
        let table: &[(&str, &str, &[usize])] = &[
            ("a bullet", "- ```md\n  a\n  ```\nb", &[1, 2, 3]),
            (
                "the other bullets",
                "+ ~~~\n  a\n  ~~~\n* ```\n  a\n  ```\nb",
                &[1, 2, 3, 4, 5, 6],
            ),
            ("a number", "1. ```md\n   a\n   ```\nb", &[1, 2, 3]),
            (
                "a long number",
                "123456789) ```\n           a\n           ```\nb",
                &[1, 2, 3],
            ),
            ("ten digits are no marker", "1234567890. ```\nb", &[]),
            ("a marker needs a space", "-```\nb", &[]),
            ("nested", "- a\n  - ```\n    a\n    ```\n  b", &[2, 3, 4]),
            (
                "nested on one line",
                "- 1. ```\n     a\n     ```\n  b",
                &[1, 2, 3],
            ),
            (
                "four spaces after the marker",
                "-    ```\n     a\n     ```\nb",
                &[1, 2, 3],
            ),
            (
                "five are indented code",
                "-     ```\n      a\n      ```\n\n  b\n\nc",
                &[],
            ),
            (
                "and a fence after that code",
                "-     ```\n      a\n\n  ```\n  a\n  ```\n  b",
                &[4, 5, 6],
            ),
            (
                "a tab after the marker",
                "-\t```\n\ta\n\t```\nb",
                &[1, 2, 3],
            ),
            (
                "a closing fence three deeper",
                "- ```\n  a\n     ```\n  b",
                &[1, 2, 3],
            ),
            (
                "a fence four deeper is shown",
                "- ```\n  a\n      ```\n  a\n  ```\n  b",
                &[1, 2, 3, 4, 5],
            ),
            (
                "a longer fence",
                "- ````\n  ```\n  a\n  ```\n  ````\n  b",
                &[1, 2, 3, 4, 5],
            ),
            (
                "a marker shown is no item",
                "```\n- ```\na\n```\nb",
                &[1, 2, 3, 4],
            ),
            (
                "the block ends with its item",
                "- ```\n  a\n\n  a\nb\n- c",
                &[1, 2, 3, 4],
            ),
            ("and at the next item", "- ```\n  a\n- b", &[1, 2]),
            (
                "so does one on its own line",
                "- a\n\n  ```\n  a\n\nb",
                &[3, 4, 5],
            ),
            (
                "an empty item, then a fence",
                "-\n  ```\n  a\n  ```\n  b",
                &[2, 3, 4],
            ),
            ("a code span", "- ```x``` b\n  b", &[]),
            ("CRLF", "- ```\r\n  a\r\n  ```\r\nb\r", &[1, 2, 3]),
            (
                "in a scalar",
                "d: |\n    - ```\n      a\n      ```\n    b\ne: f",
                &[2, 3, 4],
            ),
            (
                "the key after a scalar",
                "d: |\n    - ```\n      a\ne: f",
                &[2, 3],
            ),
            ("a quote", "> ```\n> b\n> ```\nb", &[]),
        ];
        for (name, text, shown) in table {
            let mut fences = Fences::default();
            let read: Vec<usize> = (1..)
                .zip(text.split('\n'))
                .filter_map(|(n, line)| fences.shows(line).then_some(n))
                .collect();
            assert_eq!(&read, shown, "{name}");
        }
    }

    /// The reported defect: the example was read as said, and what follows it as shown.
    #[test]
    fn what_follows_a_fence_after_a_marker_is_said() {
        let text = "- ```md\n  Shown. [open]\n  ```\n\nSaid after. [open]\n";
        let masked = mask_fenced(text);
        assert!(!masked.contains("Shown."), "{masked}");
        assert!(masked.contains("Said after. [open]"), "{masked}");
        assert_eq!(masked.len(), text.len(), "byte offsets must not move");
    }

    /// Indented fences are the common case in a corpus node: the block lives inside a YAML
    /// block scalar and every line carries the scalar's indentation.
    #[test]
    fn an_indented_fence_still_opens() {
        let yaml = "description: |\n  Example:\n  ```\n  [open]\n  ```\n  Really [open].\n";
        let masked = mask_code(yaml);
        assert_eq!(masked.matches("[open]").count(), 1);
        assert!(masked.contains("Really [open]."));
    }

    #[test]
    fn text_without_a_trailing_newline_is_not_given_one() {
        assert_eq!(mask_code("plain").len(), 5);
        assert!(!mask_code("plain").ends_with('\n'));
    }

    #[test]
    fn an_unclosed_span_masks_nothing_at_all() {
        let masked = mask_code("a `[open] and\n[open] again\n");
        assert_eq!(
            masked.matches("[open]").count(),
            2,
            "a backtick that pairs with nothing delimits nothing — and above all it must \
             not swallow the rest of the line, let alone the document"
        );
    }

    /// The reported defect: the line carrying a wrapping span's **closing** backtick had its
    /// mask inverted, so the span's end and the prose after it were blanked instead of its
    /// contents. `¶17` was reported and `¶18`, four words later in the same sentence, was
    /// not.
    #[test]
    fn a_closing_backtick_does_not_invert_the_mask() {
        let text = "income and property wealth. [verified — ¶17] The formula was `ADM × base\n\
                    cost × cost-of-doing-business − 0.023 × valuation`. [verified — ¶18]\n";
        let masked = mask_code(text);
        assert!(
            masked.contains("[verified — ¶18]"),
            "the tag after the closing backtick must survive: {masked}"
        );
        assert!(
            masked.contains("[verified — ¶17]"),
            "and so must the one before the opening backtick: {masked}"
        );
        assert_eq!(masked.len(), text.len(), "byte offsets must not move");
    }

    /// The other half of the same defect, and the half this fix answers by *not* masking.
    ///
    /// A span crossing three lines left its middle line with the toggle false from its first
    /// character, so nothing on it was masked while the lines around it were half-masked.
    /// The paired rule makes that consistent rather than accidental: no line of a wrapping
    /// span holds a pair, so every line of it is left whole. The cost is that a token quoted
    /// inside such a span reads as prose — see [`mask_code_spans`] for why that direction was
    /// chosen over carrying state across lines, which measured identically and has no bound.
    #[test]
    fn every_line_of_a_wrapping_span_is_left_whole() {
        let text = "before `a rate of\n[open] per year\nand rising` after\n";
        let masked = mask_code(text);
        assert_eq!(
            masked, text,
            "no line here holds a pair, so none is touched"
        );
    }
}
