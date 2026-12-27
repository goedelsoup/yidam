//! What a response says, so two of them can be compared by it (#2838).
//!
//! Many publishers write a timestamp, a nonce or a build hash into every response. Its digest
//! then changes on each fetch and its content does not, and `yidam due` would hold every node
//! citing it. A re-fetch compares this reading of the old bytes and the new, and the new record
//! says when they agree.
//!
//! - **XML** is read as its element names, attributes and text. An attribute's place in its tag
//!   does not matter. A namespace declaration is an attribute like any other. Comments,
//!   processing instructions and whitespace are left out, and `<a/>` is `<a></a>`.
//! - **HTML**, XHTML included, is read as its text, its `alt` and `value` attributes, where its
//!   tables, rows, cells and form controls stand, and any script typed as JSON. Other scripts,
//!   styles, comments, tags and attributes are left out. Whitespace is collapsed, except inside
//!   `<pre>`, where every tag counts by its name.
//! - **JSON** is read only where the scheme names paths to ignore, as its own text without them.
//! - A scheme's `ignore` paths are removed from XML and JSON before either is compared.
//!
//! Entities are compared as they are written.
//!
//! # Which way it fails
//!
//! No reading means no verdict, and the changed digest supersedes as it did before this module.
//! So everything here is refused rather than guessed at: bytes that are not UTF-8 or say they
//! are not, markup that does not close, a media type not listed, a document with nothing left to
//! compare. A wrong *same* would hide a source that changed; a wrong *different* asks for one
//! re-read.
//!
//! In a reading `<` starts a marker and is never text, so no text can pass for markup.
//!
//! Written by hand, and in every build. `quick-xml` is behind `source-transforms`, and a verdict
//! committed to an entry may not depend on which build fetched it.

/// The most one response may hold to be read: both are held in memory at once.
pub(crate) const MAX_READ: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Html,
    Xml,
    Json,
}

impl Kind {
    /// The kind a media type names. An SVG is a picture whose text says little of it, so it is
    /// not read, though its type ends in `+xml`.
    pub(crate) fn of(media_type: &str) -> Option<Self> {
        let essence = media_type.split(';').next().unwrap_or_default().trim();
        match essence.to_ascii_lowercase().as_str() {
            "text/html" => Some(Self::Html),
            "application/xml" | "text/xml" => Some(Self::Xml),
            "application/json" | "text/json" => Some(Self::Json),
            e if e.starts_with("image/") => None,
            e if e.ends_with("+xml") => Some(Self::Xml),
            e if e.ends_with("+json") => Some(Self::Json),
            _ => None,
        }
    }
}

/// The `charset` a `Content-Type` or a `<meta>` declares.
pub(crate) fn charset(content_type: &str) -> Option<&str> {
    content_type.split(';').skip(1).find_map(|p| {
        let (name, value) = p.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches(['"', '\'']).trim())
    })
}

/// Whether bytes in this encoding can be read as UTF-8.
pub(crate) fn is_utf8(charset: &str) -> bool {
    ["utf-8", "utf8", "us-ascii", "ascii"]
        .iter()
        .any(|c| charset.trim().eq_ignore_ascii_case(c))
}

/// Whether a scheme's `ignore` paths can address anything in this media type.
pub(crate) fn takes_paths(media_type: &str) -> bool {
    matches!(Kind::of(media_type), Some(Kind::Xml | Kind::Json))
}

/// The reading of `bytes`, or `None` where none can be taken.
pub(crate) fn of(kind: Kind, bytes: &[u8], ignore: &[String]) -> Option<String> {
    // The 7-bit encodings, such as ISO-2022-JP, are valid UTF-8 in which a `<` may be half of a
    // character. Each shifts by one of these, and UTF-16 has a NUL, which no text here holds.
    if bytes.iter().any(|b| matches!(b, 0 | 0x0e | 0x0f | 0x1b)) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let ignore: Vec<Vec<&str>> = ignore.iter().map(|p| p.split('/').collect()).collect();
    let mut out = Reading::default();
    match kind {
        Kind::Html => html(text, &mut out)?,
        Kind::Xml => xml(text, &ignore, &mut out)?,
        Kind::Json if ignore.is_empty() => return None,
        Kind::Json => json(text, &ignore, &mut out)?,
    }
    out.says.then_some(out.text)
}

/// A reading as it is built, with every run of whitespace collapsed to one space.
#[derive(Default)]
struct Reading {
    text: String,
    /// Whether whitespace came since the last character written.
    gap: bool,
    /// How many `<pre>` are open. Whitespace is kept in one, since it places the text.
    pre: usize,
    /// Whether there is a value to compare. Names and markers alone are not one.
    says: bool,
}

impl Reading {
    fn push(&mut self, s: &str) {
        if self.pre > 0 {
            return self.exact(s);
        }
        for c in s.chars() {
            if c.is_whitespace() {
                self.gap = true;
            } else {
                self.flush();
                self.text.push(c);
                self.says = true;
            }
        }
    }

    /// Text as it is written, its whitespace included.
    fn exact(&mut self, s: &str) {
        self.flush();
        self.text.push_str(s);
        self.says |= !s.trim().is_empty();
    }

    /// Something that is not itself text: a tag, or where one stood.
    fn mark(&mut self, s: &str) {
        self.gap();
        self.flush();
        self.text.push_str(s);
        self.gap();
    }

    /// Where a tag stood. Inside `<pre>` whitespace is text, so there a tag is marked instead.
    fn gap(&mut self) {
        self.gap |= self.pre == 0;
    }

    fn flush(&mut self) {
        if std::mem::take(&mut self.gap) && !self.text.is_empty() {
            self.text.push(' ');
        }
    }
}

/// Whether `at` is one of the paths. A `*` in a path is any one name.
fn ignored<S: AsRef<str>>(ignore: &[Vec<&str>], at: &[S]) -> bool {
    ignore.iter().any(|p| is_path(p, at))
}

fn is_path<S: AsRef<str>>(path: &[&str], at: &[S]) -> bool {
    path.len() == at.len()
        && path
            .iter()
            .zip(at)
            .all(|(want, name)| *want == "*" || *want == name.as_ref())
}

/// Whether the attribute `name` of the element `at` is one of the paths: `@name`, or `@*` for any.
/// A bare `*` is an element, so it reaches no attribute.
fn ignored_attr(ignore: &[Vec<&str>], at: &[&str], name: &str) -> bool {
    ignore.iter().any(|p| {
        p.split_last().is_some_and(|(last, parent)| {
            last.strip_prefix('@')
                .is_some_and(|want| want == "*" || want == name)
                && is_path(parent, at)
        })
    })
}

/// A tag's attributes in order of name, whether it closes itself, and how far past its name it
/// ends.
struct Tag<'a> {
    attrs: Vec<(String, &'a str)>,
    closed: bool,
    end: usize,
}

impl<'a> Tag<'a> {
    fn get(&self, name: &str) -> Option<&'a str> {
        self.attrs
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| *v)
    }

    /// An HTML tag, from the end of its name, by the rules a browser tokenizes with. A quote
    /// delimits only at the start of a value, and the first of two attributes counts.
    fn html(s: &'a str) -> Option<Self> {
        let b = s.as_bytes();
        let ws = |i: &mut usize| {
            while b.get(*i).is_some_and(u8::is_ascii_whitespace) {
                *i += 1;
            }
        };
        let mut attrs: Vec<(String, &str)> = Vec::new();
        let mut i = 0;
        loop {
            ws(&mut i);
            match b.get(i)? {
                b'>' => break,
                b'/' if b.get(i + 1) == Some(&b'>') => break,
                b'/' => {
                    i += 1;
                    continue;
                }
                _ => {}
            }
            let start = i;
            // The first character is the name's whatever it is, `=` included.
            i += 1;
            while !(b.get(i)?.is_ascii_whitespace() || matches!(b[i], b'/' | b'>' | b'=')) {
                i += 1;
            }
            let name = s[start..i].to_ascii_lowercase();
            ws(&mut i);
            let mut value = "";
            if b.get(i)? == &b'=' {
                i += 1;
                ws(&mut i);
                let quote = *b.get(i)?;
                if matches!(quote, b'"' | b'\'') {
                    let len = s[i + 1..].find(quote as char)?;
                    value = &s[i + 1..i + 1 + len];
                    i += len + 2;
                } else {
                    let from = i;
                    while !(b.get(i)?.is_ascii_whitespace() || b[i] == b'>') {
                        i += 1;
                    }
                    value = &s[from..i];
                }
            }
            attrs.push((name, value));
        }
        // The sort is stable, so the first of two is the one kept.
        attrs.sort_by(|(a, _), (b, _)| a.cmp(b));
        attrs.dedup_by(|(b, _), (a, _)| a == b);
        let closed = b[i] == b'/';
        let end = i + 1 + usize::from(closed);
        Some(Self { attrs, closed, end })
    }

    /// An XML tag, from the end of its name. `None` where it is not well formed.
    fn xml(s: &'a str) -> Option<Self> {
        let mut attrs: Vec<(String, &str)> = Vec::new();
        let mut rest = s;
        loop {
            rest = rest.trim_start();
            for (end, closed) in [(">", false), ("/>", true)] {
                if let Some(after) = rest.strip_prefix(end) {
                    let end = s.len() - after.len();
                    attrs.sort();
                    let twice = attrs.windows(2).any(|w| w[0].0 == w[1].0);
                    return (!twice).then_some(Self { attrs, closed, end });
                }
            }
            let (name, after) = rest.split_once('=')?;
            let name = name.trim_end();
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (value, after) = after[1..].split_once(quote)?;
            if !is_xml_name(name) || value.contains('<') {
                return None;
            }
            attrs.push((name.to_string(), value));
            rest = after;
        }
    }
}

fn is_xml_name(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(|c: char| {
            c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '=' | '/')
        })
}

/// Text from HTML, where a `<` that opens no tag is a character like any other.
fn html_text(s: &str) -> std::borrow::Cow<'_, str> {
    if s.contains('<') {
        s.replace('<', "&lt;").into()
    } else {
        s.into()
    }
}

/// Whether an HTML tag's place is marked in a reading. An empty cell holds its place, or a figure
/// could move to the next column unseen, and so does any element that takes a `value` and has
/// none. A table's own tags say which one a cell is in. Inside `<pre>` a tag is all that says a
/// line ended, or where.
fn placed(name: &str, out: &Reading) -> bool {
    out.pre > 0
        || matches!(
            name,
            "table"
                | "tr"
                | "td"
                | "th"
                | "button"
                | "data"
                | "input"
                | "li"
                | "meter"
                | "option"
                | "progress"
        )
}

/// What an opening HTML tag adds to a reading, or `None` where it says the page is not UTF-8.
fn html_open(name: &str, tag: &Tag, skip: impl Fn(&str) -> bool, out: &mut Reading) -> Option<()> {
    if name == "meta" {
        let typed = tag
            .get("http-equiv")
            .is_some_and(|h| h.trim().eq_ignore_ascii_case("content-type"));
        let said = tag
            .get("charset")
            .or_else(|| tag.get("content").filter(|_| typed).and_then(charset));
        if said.is_some_and(|c| !is_utf8(c)) {
            return None;
        }
    }
    out.gap();
    if placed(name, out) {
        out.mark(&format!("<{name}>"));
    }
    for attr in ["alt", "value"] {
        if let Some(v) = tag.get(attr).filter(|_| !skip(attr)) {
            out.mark(&format!("<{attr}={}>", quoted(v)));
            out.says |= !v.trim().is_empty();
        }
    }
    Some(())
}

/// What an HTML end tag adds to a reading.
fn html_close(name: &str, out: &mut Reading) {
    if name == "pre" {
        out.pre = out.pre.saturating_sub(1);
    }
    out.gap();
    // Text after a table is not in its last cell. A cell's own end tag may be left out, so it
    // says nothing.
    if out.pre > 0 || name == "table" {
        out.mark(&format!("</{name}>"));
    }
}

/// An attribute's value in double quotes, whichever it was written in, its whitespace collapsed.
fn quoted(value: &str) -> String {
    let words: Vec<&str> = value.split_whitespace().collect();
    let value = words.join(" ").replace('<', "&lt;").replace('"', "&quot;");
    format!("\"{value}\"")
}

/// Whether a script holds data rather than code.
fn holds_json(tag: &Tag) -> bool {
    tag.get("type").and_then(Kind::of) == Some(Kind::Json)
}

/// Whether a declaration, from after its `<!`, is `DOCTYPE html`. `s` is in lower case.
fn declares_html(s: &str) -> bool {
    s.strip_prefix("doctype")
        .and_then(|s| s.trim_start().strip_prefix("html"))
        .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_whitespace() || c == '>'))
}

/// A page is one that says it is HTML: by its DOCTYPE, or by a first tag of `<html>`. Any other
/// markup served as HTML may be XML, whose names and attributes this reading would leave out.
fn html(text: &str, out: &mut Reading) -> Option<()> {
    // The same length byte for byte, so an index into one is an index into the other.
    let lower = text.to_ascii_lowercase();
    let mut at = 0;
    let mut page = false;
    while let Some(open) = text[at..].find('<').map(|i| at + i) {
        out.push(&text[at..open]);
        let rest = &lower[open + 1..];
        let closing = rest.starts_with('/');
        let named = &rest[usize::from(closing)..];
        if let Some(body) = rest.strip_prefix("!--") {
            let len = if body.starts_with('>') {
                1
            } else if body.starts_with("->") {
                2
            } else {
                // The first `-->` or `--!>`, found in one pass. A page may hold many comments.
                body.match_indices('>')
                    .map(|(i, _)| i)
                    .find(|i| body[..*i].ends_with("--") || body[..*i].ends_with("--!"))?
                    + 1
            };
            at = open + 4 + len;
        } else if rest.starts_with("![cdata[") {
            // Text inside an `<svg>`, a comment anywhere else.
            return None;
        } else if rest.starts_with(['!', '?']) {
            page |= rest.strip_prefix('!').is_some_and(declares_html);
            at = open + 2 + rest.find('>')?;
        } else if named.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let ends = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>');
            let len = named.find(ends)?;
            let name = &named[..len];
            page |= name == "html";
            if !page {
                return None;
            }
            let past = open + 1 + usize::from(closing) + len;
            let tag = Tag::html(&text[past..])?;
            at = past + tag.end;
            if closing {
                html_close(name, out);
                continue;
            }
            html_open(name, &tag, |_| false, out)?;
            match name {
                "pre" => out.pre += 1,
                // Everything after it is text, end tags included.
                "plaintext" => return None,
                // Each of these holds text up to its own end tag, whatever is in between.
                "script" | "style" | "iframe" | "noembed" | "noframes" | "title" | "textarea"
                | "xmp" => {
                    // Closed at once in an `<svg>`, and open until its end tag anywhere else.
                    if tag.closed {
                        return None;
                    }
                    let close = end_tag(&lower[at..], name)?;
                    let held = &text[at..at + close];
                    if name == "script" && holds_json(&tag) {
                        out.mark("<script>");
                        // As it is written: here `&lt;` and `<` are two things.
                        out.exact(held.trim());
                    } else if matches!(name, "title" | "textarea" | "xmp") {
                        out.push(&html_text(held));
                    }
                    at += close;
                }
                _ => {}
            }
        } else {
            out.push("&lt;");
            at = open + 1;
        }
    }
    out.push(&text[at..]);
    page.then_some(())
}

/// Where in `s` the end tag `</name` starts. Nothing before it is markup.
fn end_tag(s: &str, name: &str) -> Option<usize> {
    let want = format!("</{name}");
    s.match_indices(&want).map(|(i, _)| i).find(|i| {
        s[i + want.len()..].starts_with(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
    })
}

fn xml(text: &str, ignore: &[Vec<&str>], out: &mut Reading) -> Option<()> {
    let mut open: Vec<&str> = Vec::new();
    // How many elements were open at the one being passed over.
    let mut dropped: Option<usize> = None;
    // Set by the root element: a page is read as HTML is, whatever syntax it is in.
    let mut page = false;
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        if dropped.is_none() {
            out.push(before);
        }
        if let Some(body) = after.strip_prefix("!--") {
            rest = body.split_once("-->")?.1;
        } else if let Some(body) = after.strip_prefix("![CDATA[") {
            let (data, tail) = body.split_once("]]>")?;
            if dropped.is_none() {
                // As the same text is written outside a section.
                out.push(&data.replace('&', "&amp;").replace('<', "&lt;"));
            }
            rest = tail;
        } else if let Some(body) = after.strip_prefix('?') {
            let (said, tail) = body.split_once("?>")?;
            if let Some(said) = said
                .strip_prefix("xml")
                .filter(|s| s.starts_with(char::is_whitespace))
            {
                let said = format!("{said}>");
                if Tag::xml(&said)?
                    .get("encoding")
                    .is_some_and(|c| !is_utf8(c))
                {
                    return None;
                }
            }
            rest = tail;
        } else if let Some(body) = after.strip_prefix('!') {
            // An internal subset defines entities, which are text written elsewhere.
            let (said, tail) = doctype(body)?;
            if said.contains('[') {
                return None;
            }
            rest = tail;
        } else if let Some(body) = after.strip_prefix('/') {
            let (name, tail) = body.split_once('>')?;
            let name = name.trim_end();
            if open.pop() != Some(name) {
                return None;
            }
            if dropped == Some(open.len()) {
                dropped = None;
            } else if dropped.is_none() {
                close(name, page, out);
            }
            rest = tail;
        } else {
            let len = after
                .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
                .unwrap_or(after.len());
            let (name, attrs) = after.split_at(len);
            let tag = Tag::xml(attrs)?;
            if !is_xml_name(name) {
                return None;
            }
            if open.is_empty() {
                page = is_xhtml(name, &tag);
            }
            open.push(name);
            if dropped.is_none() {
                let skip = |attr: &str| ignored_attr(ignore, &open, attr);
                if ignored(ignore, &open) {
                    dropped = Some(open.len() - 1);
                    // It stood between its neighbours, inside `<pre>` too.
                    out.gap = true;
                } else if page {
                    let name = local(name);
                    html_open(&name, &tag, skip, out)?;
                    match name.as_str() {
                        "script" if holds_json(&tag) => out.mark("<script>"),
                        "script" | "style" => dropped = Some(open.len() - 1),
                        "pre" => out.pre += 1,
                        _ => {}
                    }
                } else {
                    let mut mark = format!("<{name}");
                    for (n, v) in tag.attrs.iter().filter(|(n, _)| !skip(n)) {
                        for part in [" ", n, "=", &quoted(v)] {
                            mark.push_str(part);
                        }
                        let declares = n == "xmlns" || n.starts_with("xmlns:");
                        out.says |= !declares && !v.trim().is_empty();
                    }
                    out.mark(&(mark + ">"));
                }
            }
            if tag.closed {
                open.pop();
                if dropped == Some(open.len()) {
                    dropped = None;
                } else if dropped.is_none() {
                    close(name, page, out);
                }
            }
            rest = &attrs[tag.end..];
        }
    }
    out.push(rest);
    open.is_empty().then_some(())
}

/// Whether an XML document's root is a page's: `html`, in the XHTML namespace.
fn is_xhtml(root: &str, tag: &Tag) -> bool {
    let (declared_by, name) = match root.split_once(':') {
        Some((prefix, name)) => (format!("xmlns:{prefix}"), name),
        None => ("xmlns".to_string(), root),
    };
    let namespace = tag.attrs.iter().find(|(n, _)| *n == declared_by);
    name == "html" && namespace.is_some_and(|(_, v)| *v == "http://www.w3.org/1999/xhtml")
}

/// What an end tag adds to a reading of XML.
fn close(name: &str, page: bool, out: &mut Reading) {
    if !page {
        return out.mark(&format!("</{name}>"));
    }
    html_close(&local(name), out);
}

/// A name without its namespace prefix, as HTML writes it.
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

/// A `<!DOCTYPE …>` from after its `<!`, and what follows it. A `>` in quotes does not end it.
fn doctype(s: &str) -> Option<(&str, &str)> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '>' => return Some((&s[..i], &s[i + 1..])),
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None => {}
        }
    }
    None
}

/// A JSON document as it is written, without the ignored members. Its numbers stay as written
/// too: read as floats, two long ones that differ may be equal.
fn json(text: &str, ignore: &[Vec<&str>], out: &mut Reading) -> Option<()> {
    // The walk below reads only a document already known to be well formed.
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    let mut at = Vec::new();
    json_value(text.trim_start(), ignore, &mut at, Some(out))?;
    Some(())
}

/// How deep a JSON document may nest and still be read, since the walk recurses.
const MAX_DEPTH: usize = 128;

/// Write the value `s` starts with to `out`, where there is one, and return what follows it.
fn json_value<'a>(
    s: &'a str,
    ignore: &[Vec<&str>],
    at: &mut Vec<String>,
    mut out: Option<&mut Reading>,
) -> Option<&'a str> {
    fn put(out: &mut Option<&mut Reading>, s: &str) {
        if let Some(t) = out {
            t.gap();
            t.flush();
            t.text.push_str(s);
        }
    }
    if at.len() > MAX_DEPTH {
        return None;
    }
    let Some(open) = s.chars().next().filter(|c| matches!(c, '{' | '[')) else {
        let len = scalar_len(s)?;
        put(&mut out, &s[..len]);
        if let Some(t) = out {
            t.says = true;
        }
        return Some(s[len..].trim_start());
    };
    let close = if open == '{' { '}' } else { ']' };
    put(&mut out, &s[..1]);
    let mut rest = s[1..].trim_start();
    let mut index = 0usize;
    loop {
        if let Some(tail) = rest.strip_prefix(close) {
            put(&mut out, &rest[..1]);
            return Some(tail.trim_start());
        }
        let mut key = None;
        if open == '{' {
            let len = scalar_len(rest)?;
            key = Some(&rest[..len]);
            at.push(serde_json::from_str(&rest[..len]).ok()?);
            rest = rest[len..].trim_start().strip_prefix(':')?.trim_start();
        } else {
            at.push(index.to_string());
        }
        let keep = !ignored(ignore, at);
        if let (true, Some(key)) = (keep, key) {
            put(&mut out, key);
        }
        rest = json_value(rest, ignore, at, out.as_deref_mut().filter(|_| keep))?;
        at.pop();
        index += 1;
        rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
    }
}

/// How long the string, number or word `s` starts with is.
fn scalar_len(s: &str) -> Option<usize> {
    if !s.starts_with('"') {
        let end = |c: char| c.is_whitespace() || matches!(c, ',' | ']' | '}');
        return Some(s.find(end).unwrap_or(s.len()));
    }
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(i + 1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(kind: Kind, s: &str, ignore: &[&str]) -> Option<String> {
        let ignore: Vec<String> = ignore.iter().map(|s| s.to_string()).collect();
        of(kind, s.as_bytes(), &ignore)
    }

    #[test]
    fn a_media_type_names_a_kind_or_none() {
        for (m, k) in [
            ("text/html", Some(Kind::Html)),
            ("Text/HTML; charset=utf-8", Some(Kind::Html)),
            ("application/xhtml+xml", Some(Kind::Xml)),
            ("application/rss+xml", Some(Kind::Xml)),
            ("text/xml", Some(Kind::Xml)),
            ("application/geo+json", Some(Kind::Json)),
            ("image/svg+xml", None),
            ("application/pdf", None),
            ("text/csv", None),
            ("", None),
        ] {
            assert_eq!(Kind::of(m), k, "{m}");
        }
    }

    /// A page's reading, from what follows its DOCTYPE.
    fn html(s: &str) -> Option<String> {
        read(Kind::Html, &format!("<!DOCTYPE html>{s}"), &[])
    }

    fn xml(s: &str) -> Option<String> {
        read(Kind::Xml, s, &[])
    }

    fn either(kind: Kind, s: &str) -> Option<String> {
        match kind {
            Kind::Html => html(s),
            _ => read(kind, s, &["none"]),
        }
    }

    /// Each pair is read, and is not read the same.
    fn differ(kind: Kind, pairs: &[(&str, &str)]) {
        for (a, b) in pairs {
            let (x, y) = (either(kind, a), either(kind, b));
            assert!(x.is_some() && y.is_some(), "{a}\n{b}\n{x:?} {y:?}");
            assert_ne!(x, y, "{a}\n{b}");
        }
    }

    fn agree(kind: Kind, pairs: &[(&str, &str)]) {
        for (a, b) in pairs {
            let (x, y) = (either(kind, a), either(kind, b));
            assert!(x.is_some(), "{a}");
            assert_eq!(x, y, "{a}\n{b}");
        }
    }

    #[test]
    fn html_is_read_as_its_text() {
        let page = "<!DOCTYPE html><html><head><title>A < B</title>\n\
            <script nonce=\"abc\">if (a</b/) x('</p>')</script><STYLE>p > a {}</STYLE></head>\n\
            <body><!-- built 12:01 --><p title=\"x > y\">One\n  two</p><p>three <a href=/x>4 < 5</a>\
            </body></html>";
        let want = "A &lt; B One two three 4 &lt; 5";
        assert_eq!(html(page).as_deref(), Some(want));
        // An ignore path says nothing about HTML, whose tags need not nest.
        assert_eq!(
            read(Kind::Html, page, &["html/body/p"]).as_deref(),
            Some(want)
        );
        // A quote that delimits nothing, and the comments HTML closes early.
        let odd = "<p don't>a</p><!-->b<!--->c<!-- x --!>d<!-- --><?php x ?>e";
        assert_eq!(html(odd).as_deref(), Some("a bcde"));
    }

    #[test]
    fn html_that_a_reader_would_read_differently_is_read_differently() {
        differ(
            Kind::Html,
            &[
                // A figure that moves to the next column, and to the next row.
                (
                    "<table><tr><th>Jan<th>Feb<tr><td>5</td><td></td></table>",
                    "<table><tr><th>Jan<th>Feb<tr><td></td><td>5</td></table>",
                ),
                (
                    "<table><tr><td>5<tr></table>",
                    "<table><tr><tr><td>5</table>",
                ),
                // The same, where spaces make the columns.
                ("<pre>a  5   -</pre>", "<pre>a  -   5</pre>"),
                ("<pre>5    .</pre>", "<pre>5  .</pre>"),
                // And where only a tag ends the line.
                ("<pre>Rate 1<br>0</pre>", "<pre>Rate 10</pre>"),
                (
                    "<pre><div>1</div><div>25</div></pre>",
                    "<pre><div>12</div><div>5</div></pre>",
                ),
                (
                    "<pre>1<div>2</div>5</pre>",
                    "<pre>1<div>25</div></pre>",
                ),
                // Out of the last cell, and out of a table inside another.
                (
                    "<table><td>Total<td></table>5",
                    "<table><td>Total<td>5</table>",
                ),
                (
                    "<table><td>A<table><td>5</table><td>6</table>",
                    "<table><td>A<table><td>5<td>6</table></table>",
                ),
                (
                    "<table><td>A<table><td>5</table></table>",
                    "<table><td>A<td><table>5</table></table>",
                ),
                // From one control to the next.
                (
                    "<p>T<input name=low value=5><input name=high>",
                    "<p>T<input name=low><input name=high value=5>",
                ),
                (
                    "<p>T<meter value=5></meter><meter></meter>",
                    "<p>T<meter></meter><meter value=5></meter>",
                ),
                // Data a script holds, beside a constant title.
                (
                    "<title>T</title><script id=__NEXT_DATA__ type=\"application/json\">{\"r\":1}</script>",
                    "<title>T</title><script id=__NEXT_DATA__ type=\"application/json\">{\"r\":2}</script>",
                ),
                (
                    "<p>T<script type='application/ld+json; charset=utf-8'>{\"r\":\"<\"}</script>",
                    "<p>T<script type='application/ld+json; charset=utf-8'>{\"r\":\"&lt;\"}</script>",
                ),
                ("<p>T<img alt='Up'>", "<p>T<img alt='Down'>"),
                ("<p>T<input value=1>", "<p>T<input value=2>"),
                ("<p>T<input value=1>", "<p>T<input alt=1>"),
                // The value ends at the space, so its quotes delimit nothing.
                (
                    "<a href=/s?q=\">Rate 1.08</a><p class=\"x\">tail</p>",
                    "<a href=/s?q=\">Rate 1.19</a><p class=\"x\">tail</p>",
                ),
                // A frame's content ends at its end tag, not where a comment in it would.
                (
                    "<iframe><!--</iframe>5<p title='-->'>x",
                    "<iframe><!--</iframe>6<p title='-->'>x",
                ),
                // Text that spells a marker is not one.
                ("<p>T &lt;td> 5", "<p>T <td> 5"),
                ("<p>T < td> 5", "<p>T <td> 5"),
            ],
        );
    }

    #[test]
    fn html_that_changes_only_outside_the_reading_is_read_the_same() {
        differ(Kind::Html, &[("<p>5</p>", "<p>6</p>")]);
        agree(
            Kind::Html,
            &[
                (
                    "<script nonce=a>t('a')</script><p>5</p>",
                    "<script nonce=b>t('b')</script>\n<p>5</p>",
                ),
                (
                    "<p>5<script type=module>1</script>",
                    "<p>5<script type=module>2</script>",
                ),
                ("<p>5<a href=/1>x", "<p>5<a href=/2>x"),
                (
                    "<p>5<time datetime=2026-01-01>x",
                    "<p>5<time datetime=2026-01-02>x",
                ),
                (
                    "<meta name=d content=1><ol start=1><li>x",
                    "<meta name=d content=2><ol start=2><li>x",
                ),
                (
                    "<table><tbody><tr><td class=a>5",
                    "<table>\n<tr>\n<td class=b> 5 ",
                ),
                ("<input value='a  b'>", "<input class=x value=\"a b\">"),
                (
                    "<pre>5 <a href=/1>x</a></pre>",
                    "<pre>5 <a href=/2>x</a></pre>",
                ),
            ],
        );
    }

    /// Each of these could be read, and would leave out something a reader sees.
    #[test]
    fn html_that_cannot_be_read_surely_is_not_read() {
        for page in [
            "",
            "<script>app()</script><div id=root></div>",
            "<table><tr><td></td></tr></table><img alt=''>",
            "a<script>b",
            "a<script src=x />b<script></script>",
            "a<!-- b",
            "a<p title=\"b>c",
            "<svg><text><![CDATA[a > b]]></text></svg>",
            "<title>a",
            "a<plaintext>b</plaintext>",
        ] {
            assert_eq!(html(page), None, "{page}");
        }
        assert_eq!(of(Kind::Html, b"<p>caf\xe9</p>", &[]), None);
    }

    /// XML served as HTML would lose its names and attributes, which are what it says.
    #[test]
    fn only_a_document_that_says_it_is_html_is_read_as_html() {
        let served = |s: &str| read(Kind::Html, s, &[]);
        for doc in [
            "<r><subject>Rates</subject><Cube rate='1.08'/></r>",
            "<?xml version='1.0'?><!-- <html> --><r>T<low>5</low><high/></r>",
            "<!DOCTYPE htmlish><r>5</r>",
            "<!DOCTYPE r><r><html>5</html></r>",
            "</p><html>5",
            "<p>5</p>",
            "5",
        ] {
            assert_eq!(served(doc), None, "{doc}");
        }
        for page in [
            "<!doctype\nHTML><title>T</title>5",
            "<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.01//EN\"><title>T</title>5",
            "<!-- x --><HTML lang=en>T 5",
            "<?xml version='1.0'?><html xmlns='http://www.w3.org/1999/xhtml'>T 5</html>",
        ] {
            assert_eq!(served(page).as_deref(), Some("T 5"), "{page}");
        }
    }

    /// Each of these took minutes when a comment searched the rest of the page, or an attribute
    /// those before it. The reading runs on its own thread, so a slow one fails and does not hang.
    #[test]
    fn a_long_document_is_read_in_time_linear_in_its_length() {
        let attrs: String = (0..300_000).map(|i| format!(" a{i}='1'")).collect();
        let (done, read_in) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let comments = "<!--x-->".repeat(600_000);
            let ends = "<!--x--!>".repeat(600_000);
            for (kind, page) in [
                (Kind::Html, format!("<html>T{comments}")),
                (Kind::Html, format!("<html>T{ends}")),
                (Kind::Html, format!("<html{attrs}>T")),
                (Kind::Xml, format!("<a{attrs}>T</a>")),
            ] {
                let _ = done.send(of(kind, page.as_bytes(), &[]).is_some());
            }
        });
        for page in 0..4 {
            let read = read_in.recv_timeout(std::time::Duration::from_secs(60));
            assert_eq!(read, Ok(true), "document {page}");
        }
    }

    /// Two ISO-2022-JP characters end in the byte of a `<`, and what follows would be a tag.
    #[test]
    fn a_document_that_is_not_utf_8_is_not_read() {
        for page in [
            "<p>Rate \u{1b}$B$<b8\u{1b}(B 1.08>",
            "<p>5</p>\0",
            "<meta charset=iso-2022-jp><p>5",
            "<meta http-equiv=Content-Type content='text/html; charset=Shift_JIS'><p>5",
        ] {
            assert_eq!(html(page), None, "{page:?}");
        }
        assert!(html("<meta charset='UTF-8'><meta name=d content='x; charset=y'><p>5").is_some());
        assert_eq!(xml("<?xml version='1.0' encoding='EUC-JP'?><a>5</a>"), None);
        assert_eq!(
            xml("\u{feff}<?xml version='1.0' encoding=\"utf-8\"?><a>5</a>"),
            xml("<a>5</a>")
        );
        let said = |c: &str| charset(c).map(is_utf8);
        assert_eq!(said("text/html"), None);
        assert_eq!(said("text/html; charset=\"UTF-8\""), Some(true));
        assert_eq!(said("text/html;Charset=US-ASCII"), Some(true));
        assert_eq!(said("text/html; q=1; charset=ISO-2022-JP"), Some(false));
    }

    const FEED: &str = "<?xml version=\"1.0\"?><rss xmlns:a=\"x\"><channel><title>News</title>\
        <lastBuildDate>Mon, 01</lastBuildDate><item><title>A &amp; B</title>\
        <a:updated at='1'>12:01</a:updated></item><item><title><![CDATA[C & <i>]]></title>\
        </item><link href='y'/></channel></rss>\n";

    #[test]
    fn xml_is_read_as_it_is_written_without_the_ignored_paths() {
        let feed = |ignore: &[&str]| read(Kind::Xml, FEED, ignore).unwrap();
        assert_eq!(
            feed(&[]),
            "<rss xmlns:a=\"x\"> <channel> <title> News </title> \
             <lastBuildDate> Mon, 01 </lastBuildDate> <item> <title> A &amp; B </title> \
             <a:updated at=\"1\"> 12:01 </a:updated> </item> <item> <title> C &amp; &lt;i> \
             </title> </item> <link href=\"y\"> </link> </channel> </rss>"
        );
        // An element is ignored whole, its tags and descendants with it.
        assert_eq!(
            feed(&["rss/channel/lastBuildDate", "rss/*/item"]),
            "<rss xmlns:a=\"x\"> <channel> <title> News </title> <link href=\"y\"> </link> \
             </channel> </rss>"
        );
        // An attribute by `@name`, any of them by `@*`, and none by `*`.
        let at = feed(&["rss/channel/item/a:updated/@at", "rss/channel/link/@*"]);
        assert!(
            at.contains("<a:updated> 12:01") && at.contains("<link>"),
            "{at}"
        );
        assert!(feed(&["rss/@xmlns:a"]).starts_with("<rss> "));
        // An ignored element still parts the text on either side of it.
        let parted = |s: &str| read(Kind::Xml, s, &["r/t", "html/pre/t"]).unwrap();
        assert_eq!(parted("<r>1<t>x</t>2</r>"), "<r> 1 2 </r>");
        assert_eq!(parted("<r>1<t>x</t>2</r>"), parted("<r>1<t>y</t>2</r>"));
        let pre = |s: &str| {
            parted(&format!(
                "<html xmlns='http://www.w3.org/1999/xhtml'><pre>{s}</pre></html>"
            ))
        };
        assert_ne!(pre("1<t>x</t>2"), pre("12"));
        // A path matching nothing removes nothing: a prefix, another case, no prefix.
        for miss in [
            "rss/channel/lastbuilddate",
            "channel/title",
            "rss/*/item/updated",
            "rss/channel/link/*",
            "rss/channel/link/href",
            "rss/channel/link/@HREF",
        ] {
            assert_eq!(feed(&[miss]), feed(&[]), "{miss}");
        }
    }

    #[test]
    fn xml_that_says_something_else_is_read_differently() {
        let wrap = |a: &str| format!("<r><subject>Rates</subject>{a}</r>");
        for (a, b) in [
            ("<gain>5</gain>", "<loss>5</loss>"),
            ("<low>5</low><high/>", "<low/><high>5</high>"),
            ("<id>7</id><approved/>", "<id>7</id><withdrawn/>"),
            ("<Cube rate=\"1.08\"/>", "<Cube rate=\"1.19\"/>"),
            ("<Cube rate=\"1\"/>", "<Cube date=\"1\"/>"),
            ("<a><b>5</b></a>", "<a/><b>5</b>"),
            ("<a:b xmlns:a='1'/>", "<a:b xmlns:a='2'/>"),
            // Text that spells a tag is not one.
            ("&lt;a> 5 &lt;/a>", "<a>5</a>"),
            ("<![CDATA[<a>5</a>]]>", "<a>5</a>"),
            ("<a b='1\" c=\"2'/>", "<a b='1' c='2'/>"),
        ] {
            differ(Kind::Xml, &[(&wrap(a), &wrap(b))]);
        }
        agree(
            Kind::Xml,
            &[
                (
                    "<?xml version='1.0'?><!-- 1 --><a c='2' b=\"1\"><d></d>x</a>",
                    "<a b='1'\n c='2' ><d/>\n x<!-- 2 --></a>",
                ),
                ("<a><![CDATA[x & y]]></a>", "<a>x &amp; y</a>"),
            ],
        );
    }

    /// XHTML is a page, whatever syntax it is in.
    #[test]
    fn xhtml_is_read_as_html_is() {
        const NS: &str = "xmlns='http://www.w3.org/1999/xhtml'";
        let page = |s: &str| xml(&format!("<html {NS}><body>{s}</body></html>"));
        assert_eq!(
            page("<script>n1</script><style>s</style><p class='c'>a</p>").as_deref(),
            Some("a")
        );
        for (a, b) in [
            ("<td>5</td><td/>", "<td/><td>5</td>"),
            ("<pre>5  .</pre>", "<pre>5 .</pre>"),
            ("<pre>1<br/>0</pre>", "<pre>10</pre>"),
            ("<table><td/></table>5", "<table><td>5</td></table>"),
            ("<input value='5'/><input/>", "<input/><input value='5'/>"),
            ("T<img alt='1'/>", "T<img alt='2'/>"),
            (
                "T<script type='application/json'>1</script>",
                "T<script type='application/json'>2</script>",
            ),
        ] {
            assert_ne!(page(a), page(b), "{a} {b}");
            assert!(page(a).is_some());
        }
        assert_eq!(page("T<meta charset='EUC-JP'/>"), None);
        let ignoring = |s: &str| read(Kind::Xml, s, &["html/input/@value", "html/i"]);
        assert_eq!(
            ignoring(&format!("<html {NS}>T<input value='1'/><i>1</i></html>")),
            ignoring(&format!("<html {NS}>T<input value='2'/><i>2</i></html>"))
        );
        // A root of that name in no namespace, or another, is XML like any other.
        let cube = |ns: &str, rate: &str| {
            xml(&format!(
                "<h:html xmlns:h='{ns}'>T<Cube rate='{rate}'/></h:html>"
            ))
        };
        assert_ne!(cube("x", "1.08"), cube("x", "1.19"));
        assert_ne!(
            xml("<html>T<Cube rate='1.08'/></html>"),
            xml("<html>T<Cube rate='1.19'/></html>")
        );
        let xhtml = cube("http://www.w3.org/1999/xhtml", "1.08");
        assert_eq!(xhtml.as_deref(), Some("T"));
        let beer = "<beer><style>IPA</style></beer>";
        assert!(xml(beer).unwrap().contains("IPA"));
    }

    #[test]
    fn xml_that_does_not_close_or_defines_entities_is_not_read() {
        for doc in [
            "<a><b>x</a>",
            "<a>x",
            "<a>x</a></a>",
            "<a>x < y</a>",
            "<a>x<![CDATA[y</a>",
            "<a b='>x</a>",
            "<a b=1>x</a>",
            "<a b>x</a>",
            "<a b='1' b='2'>x</a>",
            "<a b='<'>x</a>",
            "<!DOCTYPE a [<!ENTITY v \"1\">]><a>&v;</a>",
            // Nothing to compare but names.
            "<a xmlns='x'><b/><c d=''/></a>",
        ] {
            assert_eq!(xml(doc), None, "{doc}");
        }
        assert!(xml("<!DOCTYPE a SYSTEM \"a>b\"><a>x</a>").is_some());
    }

    /// Paths that leave nothing leave nothing to compare, in either format.
    #[test]
    fn a_document_ignored_whole_is_not_read() {
        for ignore in ["a", "a/b"] {
            assert_eq!(read(Kind::Xml, "<a><b>5</b></a>", &[ignore]), None);
        }
        for ignore in ["data", "*"] {
            assert_eq!(read(Kind::Json, "{\"data\": [5]}", &[ignore]), None);
        }
        assert_eq!(read(Kind::Json, "[{\"a\": 5}]", &["*/a"]), None);
    }

    #[test]
    fn json_is_read_only_with_paths_to_ignore_and_as_it_is_written() {
        // Spaces in a string are the publisher's; those between values are not.
        differ(Kind::Json, &[("{\"a\":\"5  6\"}", "{\"a\":\"5 6\"}")]);
        agree(Kind::Json, &[("{\"a\":[5,6]}", "{ \"a\" : [ 5,\n6 ] }")]);
        let doc = "{\"at\": \"12:01\", \"rows\": [{\"n\": 1.10, \"t\": \"a, \\\"b\\\" ]\"},\
                    {\"n\": 2, \"t\": []}], \"ok\": true}";
        assert_eq!(read(Kind::Json, doc, &[]), None);
        assert_eq!(
            read(Kind::Json, doc, &["at", "rows/*/t"]).as_deref(),
            Some("{ \"rows\" [ { \"n\" 1.10 } { \"n\" 2 } ] \"ok\" true }")
        );
        let first = read(Kind::Json, doc, &["rows/0"]).unwrap();
        assert!(
            !first.contains("1.10") && first.contains("\"n\" 2"),
            "{first}"
        );
        // Equal as floats.
        let long = |n: &str| read(Kind::Json, &format!("{{\"n\":{n}}}"), &["at"]).unwrap();
        assert_ne!(long("12345678901234567891"), long("12345678901234567892"));
        // Not JSON, and JSON nested past what the walk will follow.
        assert_eq!(read(Kind::Json, "{\"at\": 1", &["at"]), None);
        let deep = "[".repeat(100_000) + &"]".repeat(100_000);
        assert_eq!(read(Kind::Json, &deep, &["at"]), None);
        assert_eq!(
            read(Kind::Json, "[1, 2]", &["at"]).as_deref(),
            Some("[ 1 2 ]")
        );
    }
}
