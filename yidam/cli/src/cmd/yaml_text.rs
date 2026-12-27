//! Text written into a YAML file by hand, so that it reads back as the same text.

/// Whether YAML has no way to hold `c` in a scalar but an escape: what it does not count as
/// printable, and the line breaks YAML 1.1 folds.
pub(super) fn needs_escape(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
        )
}

/// `text` as a double-quoted YAML scalar that reads back as `text` (#2848, #2870).
///
/// Not the YAML library's own writer, which leaves a plain word bare: a caller that asks for
/// quotes gets them, and text that needs no escape keeps its bytes. The escapes are the ones
/// JSON and YAML share.
pub(super) fn quoted(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if needs_escape(c) => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
