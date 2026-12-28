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

/// Whether `text` written bare reads back as `text`, in a block and inside a flow collection, by
/// this parser and by the YAML 1.1 rules the writer quotes for: `yes`, `Off`.
pub(super) fn reads_bare(text: &str) -> bool {
    use yidam_core::yaml::{from_str, to_string, Value};
    let is = |v: Option<&Value>| v.and_then(Value::as_str) == Some(text);
    let alone = |v: Value| {
        v.as_sequence()
            .is_some_and(|s| s.len() == 1 && is(s.first()))
    };
    text.trim() == text
        && !text.contains(needs_escape)
        && from_str::<Value>(&format!("[{text}]")).is_ok_and(alone)
        && from_str::<Value>(&format!("k: {text}")).is_ok_and(|v| is(v.get("k")))
        && to_string(text).is_ok_and(|w| !w.starts_with(['"', '\'']))
}

/// `text` on one line of a report or a comment: a line break or a control character is shown as
/// its escape, and a `\` is left as it is.
pub(super) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match needs_escape(c) {
            true => out.extend(c.escape_default()),
            false => out.push(c),
        }
    }
    out
}

/// Text that a writer of YAML scalars gets wrong if it skips a case, for each one's test.
#[cfg(test)]
pub(super) const AWKWARD: &[&str] = &[
    "",
    " ",
    " lead",
    "trail ",
    "a\nb",
    "a\n",
    "\n",
    "a\rb",
    "a\r\nb",
    "a\tb",
    "\ta",
    "a\t#b",
    "a\u{0}b",
    "a\u{7}b",
    "a\u{1b}[31m",
    "a\u{7f}b",
    "a\u{85}b",
    "a\u{2028}b",
    "a\u{2029}b",
    "\u{feff}a",
    "a\u{ffff}b",
    "q\"t",
    "it's",
    "'a'",
    "\"a\"",
    "back\\slash",
    "c:\\new, \"x\"",
    "a: b",
    "a:",
    ":",
    "a #b",
    "#1",
    "a, b",
    "[x]",
    "{x}",
    "a]",
    "a}",
    "-",
    "- a",
    "--- a",
    "?",
    "? a",
    "|",
    "| a",
    ">",
    "> a",
    "!t",
    "!t a",
    "%a",
    "@a",
    "`a`",
    "&a",
    "*a",
    "~",
    "null",
    "Null",
    "NULL",
    "true",
    "True",
    "TRUE",
    "false",
    "yes",
    "Yes",
    "no",
    "on",
    "Off",
    "y",
    "1",
    "1.0",
    "-1",
    "+1",
    "0x1f",
    "0o17",
    "1_000",
    "1e3",
    ".5",
    ".inf",
    "-.INF",
    ".nan",
    "2020-01-01",
    "12:30:00",
    "<<",
    "=",
];
