//! A BibTeX reader, written by hand for `source import` (#1675).
//!
//! It reads what a reference manager exports, and no more:
//!
//! - entries, `@type{key, field = value, …}`, delimited by braces or parentheses
//! - values in braces, in quotes, as bare numbers, or as `@string` macros, joined by `#`
//! - `@string` definitions, and the twelve month macros BibTeX predefines
//! - `@comment` and `@preamble`, skipped; text between entries, ignored as BibTeX ignores it
//!
//! Field values are kept as written, braces and all, because an author list is split on
//! `and` only outside braces: `{Barnes and Noble}` is one author. [`plain`] turns a value into
//! the text a person reads, resolving common LaTeX accents and dropping brace protection.
//!
//! # A malformed file is an error, not a shorter import
//!
//! An entry that is never closed, a value whose braces do not balance, or a macro nobody
//! defined fails the whole read with the line it is on. Reading on past one would guess where
//! the broken entry ends, and a guess there turns a field of one record into a record of its
//! own, or drops the records after it without a word.

use std::collections::HashMap;

/// One entry, with its type and field names lowercased, and its field values as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: String,
    pub key: String,
    /// The line the entry's `@` is on, counted from 1.
    pub line: usize,
    pub fields: Vec<(String, String)>,
}

impl Entry {
    /// The value of `name`, as written. The last one wins, as it does in BibTeX.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Why a file could not be read, and the line it went wrong on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Every entry in `text`, in file order.
pub fn parse(text: &str) -> Result<Vec<Entry>, Error> {
    let mut p = Parser {
        c: text.chars().collect(),
        i: 0,
        line: 1,
        macros: MONTHS
            .iter()
            .map(|m| (m[..3].to_ascii_lowercase(), (*m).to_string()))
            .collect(),
    };
    let mut out = Vec::new();
    while p.skip_to_at() {
        let at = p.line;
        p.i += 1;
        p.blank();
        let kind = p.word().to_ascii_lowercase();
        if kind.is_empty() {
            // An `@` that opens nothing, such as one in an address between entries.
            continue;
        }
        p.blank();
        let close = match p.peek() {
            Some('{') => '}',
            Some('(') => ')',
            _ => {
                return Err(Error {
                    line: p.line,
                    message: format!("`@{kind}` is not followed by `{{` or `(`"),
                })
            }
        };
        p.i += 1;
        match kind.as_str() {
            "comment" | "preamble" => p.skip_body(close, at, &kind)?,
            "string" => {
                p.blank();
                let name = p.name(at, &kind)?.to_ascii_lowercase();
                p.expect('=', at, &kind)?;
                let value = p.value(at, &kind)?;
                p.blank();
                p.expect(close, at, &kind)?;
                p.macros.insert(name, value);
            }
            _ => out.push(p.entry(kind, at, close)?),
        }
    }
    Ok(out)
}

struct Parser {
    c: Vec<char>,
    i: usize,
    line: usize,
    macros: HashMap<String, String>,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    /// Advance to the next `@` that opens an entry; false at the end of the file. An `@` inside
    /// a word, as in an address in the text between entries, opens nothing.
    fn skip_to_at(&mut self) -> bool {
        while let Some(ch) = self.peek() {
            let in_word = self
                .i
                .checked_sub(1)
                .and_then(|p| self.c.get(p))
                .is_some_and(|b| b.is_alphanumeric());
            if ch == '@' && !in_word {
                return true;
            }
            self.bump();
        }
        false
    }

    fn blank(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    fn word(&mut self) -> String {
        let mut out = String::new();
        while let Some(ch) = self.peek().filter(|c| c.is_ascii_alphanumeric()) {
            out.push(ch);
            self.i += 1;
        }
        out
    }

    fn unclosed(&self, at: usize, kind: &str) -> Error {
        Error {
            line: at,
            message: format!(
                "the `@{kind}` opened on line {at} is not closed before the end of the file"
            ),
        }
    }

    fn expect(&mut self, want: char, at: usize, kind: &str) -> Result<(), Error> {
        self.blank();
        match self.peek() {
            Some(ch) if ch == want => {
                self.bump();
                Ok(())
            }
            None => Err(self.unclosed(at, kind)),
            Some(ch) => Err(Error {
                line: self.line,
                message: format!(
                    "expected `{want}` and found `{ch}`, inside the `@{kind}` opened on line {at}"
                ),
            }),
        }
    }

    /// A field or macro name: anything up to `=`, `,`, a delimiter or whitespace.
    fn name(&mut self, at: usize, kind: &str) -> Result<String, Error> {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() || "=,{}()\"#@".contains(ch) {
                break;
            }
            out.push(ch);
            self.bump();
        }
        if out.is_empty() {
            return Err(match self.peek() {
                None => self.unclosed(at, kind),
                Some('@') => Error {
                    line: self.line,
                    message: format!(
                        "an `@` where a field name belongs: the `@{kind}` opened on line {at} \
                         is not closed before it"
                    ),
                },
                Some(ch) => Error {
                    line: self.line,
                    message: format!(
                        "expected a field name and found `{ch}`, inside the `@{kind}` opened \
                         on line {at}"
                    ),
                },
            });
        }
        Ok(out)
    }

    /// Skip a `@comment` or `@preamble` body, braces balanced.
    fn skip_body(&mut self, close: char, at: usize, kind: &str) -> Result<(), Error> {
        let mut depth = 0usize;
        loop {
            match self.bump() {
                None => return Err(self.unclosed(at, kind)),
                Some('{') => depth += 1,
                Some('}') if depth > 0 => depth -= 1,
                Some(ch) if ch == close && depth == 0 => return Ok(()),
                Some(_) => {}
            }
        }
    }

    fn entry(&mut self, kind: String, at: usize, close: char) -> Result<Entry, Error> {
        self.blank();
        let mut key = String::new();
        while let Some(ch) = self.peek() {
            if ch == ',' || ch == close || ch.is_whitespace() {
                break;
            }
            if ch == '@' || ch == '=' {
                return Err(Error {
                    line: self.line,
                    message: format!(
                        "the `@{kind}` opened on line {at} has no key before its first field"
                    ),
                });
            }
            key.push(ch);
            self.bump();
        }
        let mut fields = Vec::new();
        loop {
            self.blank();
            match self.peek() {
                None => return Err(self.unclosed(at, &kind)),
                Some(ch) if ch == close => {
                    self.bump();
                    break;
                }
                Some(',') => {
                    self.bump();
                    continue;
                }
                Some(_) => {}
            }
            let name = self.name(at, &kind)?.to_ascii_lowercase();
            self.expect('=', at, &kind)?;
            let value = self.value(at, &kind)?;
            fields.push((name, value));
            self.blank();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(ch) if ch == close => {}
                None => return Err(self.unclosed(at, &kind)),
                Some(ch) => {
                    return Err(Error {
                        line: self.line,
                        message: format!(
                            "expected `,` or the entry's close after the `{}` field, and found \
                             `{ch}`, inside the `@{kind}` opened on line {at}",
                            fields.last().map_or("", |(n, _)| n.as_str())
                        ),
                    })
                }
            }
        }
        Ok(Entry {
            kind,
            key,
            line: at,
            fields,
        })
    }

    /// A value: pieces joined by `#`, each braced, quoted, a number or a macro.
    fn value(&mut self, at: usize, kind: &str) -> Result<String, Error> {
        let mut out = String::new();
        loop {
            self.blank();
            let start = self.line;
            match self.peek() {
                None => return Err(self.unclosed(at, kind)),
                Some('{') => {
                    self.bump();
                    out.push_str(&self.delimited(None, start)?);
                }
                Some('"') => {
                    self.bump();
                    out.push_str(&self.delimited(Some('"'), start)?);
                }
                Some(ch) if ch.is_ascii_digit() => {
                    while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                        out.push(d);
                        self.bump();
                    }
                }
                Some(_) => {
                    let name = self.name(at, kind)?;
                    match self.macros.get(&name.to_ascii_lowercase()) {
                        Some(v) => out.push_str(v),
                        None => {
                            return Err(Error {
                                line: start,
                                message: format!(
                                    "`{name}` is not quoted, braced, a number, or a `@string` \
                                     defined above it"
                                ),
                            })
                        }
                    }
                }
            }
            self.blank();
            if self.peek() == Some('#') {
                self.bump();
            } else {
                return Ok(out);
            }
        }
    }

    /// The text up to the close of a value opened on line `start`: the matching `}` when
    /// `quote` is `None`, else the next `"` outside braces. Inner braces are kept.
    fn delimited(&mut self, quote: Option<char>, start: usize) -> Result<String, Error> {
        let mut out = String::new();
        let mut depth = 0usize;
        loop {
            let Some(ch) = self.bump() else {
                return Err(Error {
                    line: start,
                    message: format!(
                        "the value opened on line {start} is not closed: its {} before the \
                         end of the file",
                        if quote.is_some() {
                            "quote is not matched"
                        } else {
                            "braces do not balance"
                        }
                    ),
                });
            };
            match ch {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    if quote.is_none() {
                        return Ok(out);
                    }
                    return Err(Error {
                        line: self.line,
                        message: format!("a `}}` with no `{{` in the value opened on line {start}"),
                    });
                }
                '}' => depth -= 1,
                '"' if quote.is_some() && depth == 0 => return Ok(out),
                _ => {}
            }
            out.push(ch);
        }
    }
}

// ── plain text ───────────────────────────────────────────────────────────────────────────

/// `raw` as a person reads it: accents composed, brace protection and math dollars dropped,
/// `--` and `---` as dashes, `~` as a space, and whitespace collapsed.
///
/// A command it does not know, such as `\emph`, is dropped and its argument kept. An accent it
/// does not know on a letter leaves the bare letter.
pub fn plain(raw: &str) -> String {
    let c: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '{' | '}' | '$' => i += 1,
            '~' => {
                out.push(' ');
                i += 1;
            }
            '-' if c.get(i + 1) == Some(&'-') => {
                if c.get(i + 2) == Some(&'-') {
                    out.push('\u{2014}');
                    i += 3;
                } else {
                    out.push('\u{2013}');
                    i += 2;
                }
            }
            '\\' => i = command(&c, i + 1, &mut out),
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Read the command after a `\` at `i`, push what it stands for, and return where it ends.
fn command(c: &[char], i: usize, out: &mut String) -> usize {
    let Some(&first) = c.get(i) else {
        return i;
    };
    if "'`^\"~=.".contains(first) {
        let (base, next) = accent_arg(c, i + 1);
        if let Some(b) = base {
            out.push(compose(first, b));
        }
        return next;
    }
    if !first.is_ascii_alphabetic() {
        // `\&`, `\%`, `\{`…: the character itself. `\\` is a line break.
        out.push(if first == '\\' { ' ' } else { first });
        return i + 1;
    }
    let mut j = i;
    while c.get(j).is_some_and(char::is_ascii_alphabetic) {
        j += 1;
    }
    let name: String = c[i..j].iter().collect();
    if matches!(name.as_str(), "c" | "v" | "u" | "H" | "r" | "k" | "d" | "b") {
        let (base, next) = accent_arg(c, j);
        if let Some(b) = base {
            out.push(compose(first, b));
        }
        return next;
    }
    // A control word swallows the blanks after it, as TeX's does: `Stra\ss e`.
    let mut next = j;
    while c.get(next).is_some_and(|ch| *ch == ' ') {
        next += 1;
    }
    let named = match name.as_str() {
        "ss" => "\u{df}",
        "o" => "\u{f8}",
        "O" => "\u{d8}",
        "ae" => "\u{e6}",
        "AE" => "\u{c6}",
        "oe" => "\u{153}",
        "OE" => "\u{152}",
        "aa" => "\u{e5}",
        "AA" => "\u{c5}",
        "l" => "\u{142}",
        "L" => "\u{141}",
        "i" => "\u{131}",
        "j" => "\u{237}",
        "textendash" => "\u{2013}",
        "textemdash" => "\u{2014}",
        "textquoteright" => "\u{2019}",
        // `\emph`, `\textit`… : dropped, and the braces around their argument with them.
        _ => {
            next = j;
            ""
        }
    };
    out.push_str(named);
    next
}

/// The letter an accent sits on, and where its argument ends: `e`, `{e}`, `{\i}`, ` e`.
fn accent_arg(c: &[char], mut i: usize) -> (Option<char>, usize) {
    while c.get(i) == Some(&' ') {
        i += 1;
    }
    let braced = c.get(i) == Some(&'{');
    if braced {
        i += 1;
    }
    let base = match (c.get(i), c.get(i + 1)) {
        (Some('\\'), Some(&d @ ('i' | 'j'))) => {
            i += 2;
            Some(d)
        }
        (Some(&ch), _) if ch != '}' => {
            i += 1;
            Some(ch)
        }
        _ => None,
    };
    if braced && c.get(i) == Some(&'}') {
        i += 1;
    }
    (base, i)
}

/// `base` under `accent`, precomposed; the bare letter where the pair is not in the table.
fn compose(accent: char, base: char) -> char {
    let (from, to) = match accent {
        '\'' => ("aAeEiIoOuUyYcCnNsSzZ", "áÁéÉíÍóÓúÚýÝćĆńŃśŚźŹ"),
        '`' => ("aAeEiIoOuU", "àÀèÈìÌòÒùÙ"),
        '^' => ("aAeEiIoOuU", "âÂêÊîÎôÔûÛ"),
        '"' => ("aAeEiIoOuUy", "äÄëËïÏöÖüÜÿ"),
        '~' => ("aAnNoO", "ãÃñÑõÕ"),
        '=' => ("aAeEiIoOuU", "āĀēĒīĪōŌūŪ"),
        '.' => ("zZIe", "żŻİė"),
        'c' => ("cCsS", "çÇşŞ"),
        'v' => ("cCsSzZrReEnN", "čČšŠžŽřŘěĚňŇ"),
        'u' => ("gGaA", "ğĞăĂ"),
        'H' => ("oOuU", "őŐűŰ"),
        'r' => ("aAuU", "åÅůŮ"),
        'k' => ("aAeE", "ąĄęĘ"),
        _ => ("", ""),
    };
    from.chars()
        .position(|f| f == base)
        .and_then(|n| to.chars().nth(n))
        .unwrap_or(base)
}

// ── names ────────────────────────────────────────────────────────────────────────────────

/// The family name of each author in an `author` or `editor` value, in order.
///
/// Split on `and` outside braces, then read `Family, Given`, `Family, Jr, Given`, or
/// `Given von Family`. A braced name, `{World Health Organization}`, is one family name.
pub fn family_names(raw: &str) -> Vec<String> {
    split_top(raw, " and ")
        .into_iter()
        .filter_map(|name| {
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let parts = split_top(name, ",");
            let family = if parts.len() > 1 {
                parts[0].trim().to_string()
            } else {
                let words = split_top_whitespace(name);
                // `von` words start lowercase and belong to the family name: `van der Berg`.
                let first_von = words
                    .iter()
                    .take(words.len().saturating_sub(1))
                    .position(|w| w.starts_with(|c: char| c.is_lowercase()));
                match first_von {
                    Some(n) => words[n..].join(" "),
                    None => words.last().cloned().unwrap_or_default(),
                }
            };
            let family = plain(&family);
            (!family.is_empty()).then_some(family)
        })
        .collect()
}

/// `s` split on `sep` where it is outside braces. `sep` matches case-insensitively, and
/// whitespace in it matches any run of whitespace.
fn split_top(s: &str, sep: &str) -> Vec<String> {
    let flat: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let flat = flat
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let joined = flat.join(" ");
    let c: Vec<char> = joined.chars().collect();
    let sep: Vec<char> = sep.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0
            && c.len() >= i + sep.len()
            && c[i..i + sep.len()]
                .iter()
                .zip(&sep)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            out.push(std::mem::take(&mut cur));
            i += sep.len();
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    out.push(cur);
    out
}

fn split_top_whitespace(s: &str) -> Vec<String> {
    split_top(s.trim(), " ")
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_braced_quoted_numeric_and_macro_values() {
        let e = parse(
            "@String{jrn = \"Journal of Tests\"}\n\
             @Article{okafor2019,\n  title = {A {Study}},\n  journal = jrn,\n  \
             year = 2019,\n  note = \"in \" # jrn # {, v. 2},\n}\n",
        )
        .unwrap();
        assert_eq!(e.len(), 1);
        let e = &e[0];
        assert_eq!(
            (e.kind.as_str(), e.key.as_str(), e.line),
            ("article", "okafor2019", 2)
        );
        assert_eq!(e.field("title"), Some("A {Study}"));
        assert_eq!(e.field("journal"), Some("Journal of Tests"));
        assert_eq!(e.field("year"), Some("2019"));
        assert_eq!(e.field("note"), Some("in Journal of Tests, v. 2"));
    }

    #[test]
    fn parentheses_delimit_an_entry_and_month_macros_are_predefined() {
        let e = parse("@misc(k1, month = may, title = \"T\")").unwrap();
        assert_eq!(e[0].field("month"), Some("May"));
        assert_eq!(e[0].field("title"), Some("T"));
    }

    #[test]
    fn comment_preamble_and_text_between_entries_are_skipped() {
        let e = parse(
            "Exported by a reference manager.\n\
             @comment{ jabref-meta: {nested} }\n\
             @preamble{ \"\\newcommand{\\noop}[1]{}\" }\n\
             someone@example.org wrote this\n\
             @book{b, title = {B}}\n",
        )
        .unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].key.as_str(), e[0].line), ("b", 5));
    }

    #[test]
    fn an_unterminated_entry_names_the_line_it_opened_on() {
        let err =
            parse("@article{a, title = {One}}\n\n@article{b,\n  title = {Two},\n").unwrap_err();
        assert_eq!(err.line, 3, "{err}");
        assert!(err.message.contains("not closed"), "{err}");
    }

    #[test]
    fn an_entry_left_open_before_the_next_is_an_error_not_a_merged_record() {
        let err = parse("@article{a,\n  title = {One},\n@book{b, title = {Two}}\n").unwrap_err();
        assert_eq!(err.line, 3, "{err}");
        assert!(err.message.contains("opened on line 1"), "{err}");
    }

    #[test]
    fn unbalanced_braces_in_a_value_name_the_value_line() {
        let err = parse("@article{a,\n  title = {One {two},\n").unwrap_err();
        assert_eq!(err.line, 2, "{err}");
        assert!(err.message.contains("braces do not balance"), "{err}");
        let err = parse("@article{a,\n  title = \"One,\n").unwrap_err();
        assert!(err.message.contains("quote is not matched"), "{err}");
    }

    #[test]
    fn an_undefined_macro_is_an_error() {
        let err = parse("@article{a,\n  journal = nosuch,\n}").unwrap_err();
        assert_eq!(err.line, 2, "{err}");
        assert!(err.message.contains("`nosuch`"), "{err}");
    }

    #[test]
    fn junk_after_a_value_is_an_error() {
        let err = parse("@article{a, title = {One} {Two}}").unwrap_err();
        assert!(err.message.contains("after the `title` field"), "{err}");
    }

    #[test]
    fn an_at_followed_by_nothing_is_not_an_entry() {
        let err = parse("@article").unwrap_err();
        assert!(err.message.contains("not followed by"), "{err}");
        assert_eq!(parse("@ \n").unwrap(), vec![]);
    }

    #[test]
    fn plain_composes_accents_and_drops_brace_protection() {
        assert_eq!(plain("Caf\\'e {\\\"O}zt\\\"urk"), "Café Öztürk");
        assert_eq!(plain("{\\'{e}}t\\'{\\i}"), "étí");
        assert_eq!(plain("\\v{S}koda \\c{c}a \\H{o} \\r a"), "Škoda ça ő å");
        assert_eq!(plain("Stra\\ss e {\\o}l \\AE"), "Straße øl Æ");
        assert_eq!(plain("The {DNA} of \\emph{Tests}"), "The DNA of Tests");
        assert_eq!(
            plain("pages 1--2 --- $x^2$ \\& more~here"),
            "pages 1–2 — x^2 & more here"
        );
        assert_eq!(plain("  two\n   lines "), "two lines");
    }

    #[test]
    fn family_names_read_each_order_and_keep_braced_names_whole() {
        assert_eq!(
            family_names("Okafor, Ada and Lind, B. and Chen, Jr, Wei"),
            ["Okafor", "Lind", "Chen"]
        );
        assert_eq!(
            family_names("Ada Okafor AND Jan van der Berg"),
            ["Okafor", "van der Berg"]
        );
        assert_eq!(
            family_names("{Barnes and Noble} and M\\\"uller, K."),
            ["Barnes and Noble", "Müller"]
        );
        assert_eq!(family_names(""), Vec::<String>::new());
    }
}
