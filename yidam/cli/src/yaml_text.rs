//! YAML read and written a line at a time, so that an edit leaves every other byte of the file
//! as it was: where a key's value sits on a line, and how text is spelled so that it reads back
//! as the same text.
//!
//! `rename`, `migrate` and `catalog` each edit files in place, and each once carried its own
//! copy of these with its own rules (#2703): `migrate` did not find a value under a
//! quoted key that `rename` found, and two writers quoted one value two ways. The rules here are
//! the ones a YAML parser agrees with, and every in-place editor reads and writes by them.

/// Where `key` is written in key position on this line: the byte range of its text, inside its
/// quotes where it has them, and the byte just past its colon.
///
/// Key position is indentation, then any `- ` list markers, then the key. That is what YAML
/// reads as a key that opens the line's entry: `"class": x` and `class : x` are the key `class`,
/// `- - class: x` is the first key of a mapping in a nested list, and `-class: x` is the key
/// `-class`, which this does not find. A `resource:` is not a `source:`.
///
/// Not a YAML parse: a key inside a flow collection is not found, and the quotes are matched as
/// written, so a key spelled with an escape is not its reading.
pub(crate) fn key_on(line: &str, key: &str) -> Option<(usize, usize, usize)> {
    let mut body = line.trim_start();
    while let Some(rest) = body
        .strip_prefix('-')
        .filter(|rest| rest.starts_with([' ', '\t']))
    {
        body = rest.trim_start();
    }
    let (quote, rest) = match body.chars().next()? {
        q @ ('"' | '\'') => (1, body[1..].strip_prefix(key)?.strip_prefix(q)?),
        _ => (0, body.strip_prefix(key)?),
    };
    let rest = rest.trim_start().strip_prefix(':')?;
    let start = line.len() - body.len() + quote;
    Some((start, start + key.len(), line.len() - rest.len()))
}

/// The value of `key:` on this line **as written**, quotes and all, with its byte range, or none
/// where the key is not in key position ([`key_on`]) or has nothing after it.
///
/// Deliberately not a YAML parse: this is used to rewrite one scalar in place, leaving
/// every other byte of the file — comments, block scalars, key order — exactly as written.
/// A trailing ` #` comment is not part of the value.
///
/// [`scalar_on`] is this same reading with the quotes stripped off, which is what a rename
/// wants and the exact opposite of what a requote wants: the value *inside* the quotes of
/// `"24"` is `24` already, so rewriting that span would write the same bytes back.
pub(crate) fn raw_scalar_on(line: &str, key: &str) -> Option<(usize, usize, String)> {
    let (_, _, after) = key_on(line, key)?;
    let mut value = line[after..].trim_start();
    let start = line.len() - value.len();
    if let Some(hash) = value.find(" #") {
        value = &value[..hash];
    }
    let value = value.trim_end();
    if value.is_empty() {
        return None;
    }
    Some((start, start + value.len(), value.to_string()))
}

/// The value of `key:` on this line, inside its quotes where it has them, with its byte range.
pub(crate) fn scalar_on(line: &str, key: &str) -> Option<(usize, usize, String)> {
    let (start, end, value) = raw_scalar_on(line, key)?;
    match unquoted(&value) {
        Some(inner) => Some((start + 1, end - 1, inner.to_string())),
        None => Some((start, end, value)),
    }
}

/// The inside of a quoted scalar, or `None` when it carries no quotes.
///
/// The length test is not redundant: a lone `"` both starts and ends with one.
pub(crate) fn unquoted(value: &str) -> Option<&str> {
    let quote = value.chars().next()?;
    if !matches!(quote, '"' | '\'') || value.len() < 2 || !value.ends_with(quote) {
        return None;
    }
    Some(&value[1..value.len() - 1])
}

/// Whether YAML has no way to hold `c` in a scalar but an escape: what it does not count as
/// printable, and the line breaks YAML 1.1 folds.
pub(crate) fn needs_escape(c: char) -> bool {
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
pub(crate) fn quoted(text: &str) -> String {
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

/// `text` as a single-quoted YAML scalar, where one can hold it: the text as it is, a `'` doubled.
/// A single-quoted scalar has no escapes, so text that needs one is [`quoted`] instead.
pub(crate) fn single_quoted(text: &str) -> String {
    match text.contains(needs_escape) {
        true => quoted(text),
        false => format!("'{}'", text.replace('\'', "''")),
    }
}

/// `text` as a YAML scalar on one line that reads back as exactly that text, in a block and
/// inside a flow collection: bare where that is certain, and quoted otherwise.
///
/// Conservative on purpose: quoting a value that did not need it is invisible, and failing to
/// quote one that did makes the file unparseable, or makes it say something else. So a character
/// YAML gives a meaning anywhere is quoted wherever it stands — `from: https://x` holds a `:` —
/// and so is a word a number parser takes, `inf`. Past those, [`reads_bare`] asks the parser.
/// Text holding a `"` goes in single quotes, where it is not escaped, when they can hold it.
pub(crate) fn scalar(text: &str) -> String {
    let plain = !text.contains([':', '#', '{', '}', '[', ']', ',', '&', '*', '\'', '"'])
        && text.parse::<f64>().is_err()
        && reads_bare(text);
    if plain {
        text.to_string()
    } else if text.contains('"') {
        single_quoted(text)
    } else {
        quoted(text)
    }
}

/// Whether `text` written bare reads back as `text`, in a block and inside a flow collection, by
/// this parser and by the YAML 1.1 rules the writer quotes for: `yes`, `Off`.
pub(crate) fn reads_bare(text: &str) -> bool {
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
pub(crate) fn one_line(text: &str) -> String {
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
pub(crate) const AWKWARD: &[&str] = &[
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

#[cfg(test)]
mod tests {
    use super::*;
    use yidam_core::yaml::{from_str, Value};

    /// What the parser reads as `class` in the first entry this line opens.
    fn parsed(line: &str) -> Option<String> {
        let read: Value = from_str(line).ok()?;
        let mut at = &read;
        while let Some(items) = at.as_sequence() {
            at = items.first()?;
        }
        at.get("class")?.as_str().map(str::to_string)
    }

    /// #2703: `migrate` read none of the quoted, spaced and nested spellings, and `rename` read
    /// the two that are not the key at all. One reader, and it agrees with the parser on each.
    #[test]
    fn a_key_is_found_wherever_yaml_reads_it_and_nowhere_else() {
        for line in [
            "class: Bridge",
            "\"class\": Bridge",
            "'class': Bridge",
            "class : Bridge",
            "- class: Bridge",
            "-   class: Bridge",
            "  -\tclass: Bridge",
            "- - class: Bridge",
            "  - \"class\" : 'Bridge' # why",
            "-class: Bridge",
            "-- class: Bridge",
            "subclass: Bridge",
            "\"class: Bridge",
            "note: the class: Bridge",
        ] {
            let found = scalar_on(line, "class").map(|(_, _, value)| value);
            assert_eq!(found, parsed(line), "{line}");
        }
    }

    /// The ranges are the key's and the value's own bytes, whatever is written around them.
    #[test]
    fn the_ranges_are_the_key_and_the_value_as_written() {
        let line = "  - \"class\" : 'Bridge' # why";
        let (start, end, after) = key_on(line, "class").unwrap();
        assert_eq!(
            (&line[start..end], &line[after..]),
            ("class", " 'Bridge' # why")
        );
        let (start, end, raw) = raw_scalar_on(line, "class").unwrap();
        assert_eq!((&line[start..end], raw.as_str()), ("'Bridge'", "'Bridge'"));
        let (start, end, inner) = scalar_on(line, "class").unwrap();
        assert_eq!((&line[start..end], inner.as_str()), ("Bridge", "Bridge"));
        assert_eq!(raw_scalar_on("class:", "class"), None);
    }

    /// Each writer's text reads back as what it was given, on one line, as a block value and
    /// inside a flow collection. The two writers this replaced for a record's `detail` and a
    /// manifest's string escaped a quote and nothing else, so a line break ended the scalar.
    #[test]
    fn every_writer_reads_back_as_the_text_it_was_given() {
        let mut wrong = vec![];
        for text in AWKWARD {
            for written in [scalar(text), quoted(text), single_quoted(text)] {
                for yaml in [format!("k: {written}\n"), format!("[{written}]\n")] {
                    let read = from_str::<Value>(&yaml).ok();
                    let held = read.as_ref().and_then(|r| match r.as_sequence() {
                        Some(items) => items.first(),
                        None => r.get("k"),
                    });
                    if held.and_then(Value::as_str) != Some(text) || yaml.lines().count() != 1 {
                        wrong.push(yaml);
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// One value, one spelling, whichever command writes it: bare where no reader could take it
    /// for anything else, and quoted where one writer used to leave it bare.
    #[test]
    fn a_value_is_spelled_one_way() {
        for plain in [
            "text/csv",
            "a b.txt",
            "yidam/0.37.0",
            "raw-1",
            "in operation",
        ] {
            assert_eq!(scalar(plain), plain);
        }
        for (text, written) in [
            ("https://x.test/a", "\"https://x.test/a\""),
            (r"C:\temp", r#""C:\\temp""#),
            ("R&D", "\"R&D\""),
            ("inf", "\"inf\""),
            ("say \"so\"", "'say \"so\"'"),
            ("it's \"so\"", "'it''s \"so\"'"),
            ("one\n\"two\"", r#""one\n\"two\"""#),
        ] {
            assert_eq!(scalar(text), written);
        }
        assert_eq!(single_quoted("it's"), "'it''s'");
        assert_eq!(single_quoted("a\nb"), "\"a\\nb\"");
    }
}
