//! What a reader would read in a response, so two of them can be compared by it (#2838).
//!
//! Many publishers write a timestamp, a nonce or a build hash into every response. Its digest
//! then changes on each fetch and its content does not, and `yidam due` would hold
//! every node citing it. A re-fetch compares this reading of the old bytes and the new, and the
//! new record says when they agree.
//!
//! - **HTML and XML** are read as their visible text: scripts, styles, comments and tags removed,
//!   whitespace collapsed. A tag separates words. Entities are compared as they are written.
//! - **JSON** is read only where the scheme names paths to ignore, as its own text without them.
//! - A scheme's `ignore` paths are removed from XML and JSON before either is compared.
//!
//! # Which way it fails
//!
//! No reading means no verdict, and the changed digest supersedes as it did before this module.
//! So everything here is refused rather than guessed at: bytes that are not UTF-8, markup that
//! does not close, a media type not listed, a document with no text. A wrong *same* would hide a
//! source that changed; a wrong *different* asks for one re-read.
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

/// Whether a scheme's `ignore` paths can address anything in this media type.
pub(crate) fn takes_paths(media_type: &str) -> bool {
    matches!(Kind::of(media_type), Some(Kind::Xml | Kind::Json))
}

/// The reading of `bytes`, or `None` where none can be taken.
pub(crate) fn of(kind: Kind, bytes: &[u8], ignore: &[String]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let ignore: Vec<Vec<&str>> = ignore.iter().map(|p| p.split('/').collect()).collect();
    let mut out = Text::default();
    match kind {
        Kind::Html => html(text, &mut out)?,
        Kind::Xml => xml(text, &ignore, &mut out)?,
        Kind::Json if ignore.is_empty() => return None,
        Kind::Json => json(text, &ignore, &mut out)?,
    }
    (!out.0.is_empty()).then_some(out.0)
}

/// Text with every run of whitespace collapsed to one space, and none at either end.
#[derive(Default)]
struct Text(String, bool);

impl Text {
    fn push(&mut self, s: &str) {
        for c in s.chars() {
            if c.is_whitespace() {
                self.1 = true;
            } else {
                if std::mem::take(&mut self.1) && !self.0.is_empty() {
                    self.0.push(' ');
                }
                self.0.push(c);
            }
        }
    }

    fn gap(&mut self) {
        self.1 = true;
    }
}

/// Whether `at` is one of the paths. A `*` in a path is any one name.
fn ignored<S: AsRef<str>>(ignore: &[Vec<&str>], at: &[S]) -> bool {
    ignore.iter().any(|p| {
        p.len() == at.len()
            && p.iter()
                .zip(at)
                .all(|(want, name)| *want == "*" || *want == name.as_ref())
    })
}

/// How far into `s`, which starts after a tag's name, the tag's `>` is. `loose` is HTML's rule,
/// where a quote delimits only after an `=`; XML has no other use for one.
fn tag_end(s: &str, loose: bool) -> Option<usize> {
    let mut quote = None;
    let mut before = ' ';
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '>' => return Some(i),
            None if matches!(c, '"' | '\'') && (!loose || before == '=') => quote = Some(c),
            None => {}
        }
        if !c.is_whitespace() {
            before = c;
        }
    }
    None
}

fn name_len(s: &str) -> usize {
    s.find(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
        .unwrap_or(s.len())
}

fn html(text: &str, out: &mut Text) -> Option<()> {
    // The same length byte for byte, so an index into one is an index into the other.
    let lower = text.to_ascii_lowercase();
    let mut at = 0;
    while let Some(open) = text[at..].find('<').map(|i| at + i) {
        out.push(&text[at..open]);
        let rest = &lower[open + 1..];
        let closing = rest.starts_with('/');
        let named = &rest[usize::from(closing)..];
        if let Some(body) = rest.strip_prefix("!--") {
            let past = |end: &str| body.find(end).map(|i| i + end.len());
            let len = if body.starts_with('>') {
                1
            } else if body.starts_with("->") {
                2
            } else {
                past("-->").into_iter().chain(past("--!>")).min()?
            };
            at = open + 4 + len;
        } else if rest.starts_with("![cdata[") {
            // Text inside an `<svg>`, a comment anywhere else.
            return None;
        } else if rest.starts_with(['!', '?']) {
            at = open + 2 + rest.find('>')?;
        } else if named.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.gap();
            let len = name_len(named);
            let (name, attrs) = named.split_at(len);
            let end = tag_end(attrs, true)?;
            at = open + 1 + usize::from(closing) + len + end + 1;
            let hidden = matches!(name, "script" | "style");
            if !closing && (hidden || matches!(name, "title" | "textarea")) {
                // Closed at once in an `<svg>`, and open until its end tag anywhere else.
                if attrs[..end].ends_with('/') {
                    return None;
                }
                let close = end_tag(&lower[at..], name)?;
                if !hidden {
                    out.push(&text[at..at + close]);
                }
                at += close;
            }
        } else {
            out.push("<");
            at = open + 1;
        }
    }
    out.push(&text[at..]);
    Some(())
}

/// Where in `s` the end tag `</name` starts. Nothing before it is markup.
fn end_tag(s: &str, name: &str) -> Option<usize> {
    let want = format!("</{name}");
    s.match_indices(&want).map(|(i, _)| i).find(|i| {
        s[i + want.len()..].starts_with(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
    })
}

fn xml(text: &str, ignore: &[Vec<&str>], out: &mut Text) -> Option<()> {
    let mut open: Vec<&str> = Vec::new();
    // How many elements were open at the one being passed over.
    let mut dropped: Option<usize> = None;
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
            rest = body.split_once("?>")?.1;
        } else if let Some(body) = after.strip_prefix('!') {
            let end = tag_end(body, false)?;
            // An internal subset defines entities, which are text written elsewhere.
            if body[..end].contains('[') {
                return None;
            }
            rest = &body[end + 1..];
        } else if let Some(body) = after.strip_prefix('/') {
            let (name, tail) = body.split_once('>')?;
            if open.pop() != Some(name.trim_end()) {
                return None;
            }
            if dropped == Some(open.len()) {
                dropped = None;
            }
            out.gap();
            rest = tail;
        } else {
            let len = name_len(after);
            let (name, attrs) = after.split_at(len);
            let end = tag_end(attrs, false)?;
            if name.is_empty() {
                return None;
            }
            out.gap();
            open.push(name);
            if attrs[..end].ends_with('/') {
                open.pop();
            } else if dropped.is_none() && (ignored(ignore, &open) || hidden(&open)) {
                dropped = Some(open.len() - 1);
            }
            rest = &attrs[end + 1..];
        }
    }
    out.push(rest);
    open.is_empty().then_some(())
}

/// Whether the innermost element is a script or a style of an XHTML page. In any other XML
/// those are names like any other, and hold text.
fn hidden(open: &[&str]) -> bool {
    let local = |n: &str| n.rsplit(':').next().unwrap_or(n).to_ascii_lowercase();
    open.first().is_some_and(|root| local(root) == "html")
        && open
            .last()
            .is_some_and(|n| matches!(local(n).as_str(), "script" | "style"))
}

/// A JSON document as it is written, without the ignored members. Its numbers stay as written
/// too: read as floats, two long ones that differ may be equal.
fn json(text: &str, ignore: &[Vec<&str>], out: &mut Text) -> Option<()> {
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
    mut out: Option<&mut Text>,
) -> Option<&'a str> {
    fn put(out: &mut Option<&mut Text>, s: &str) {
        if let Some(t) = out {
            t.gap();
            t.push(s);
        }
    }
    if at.len() > MAX_DEPTH {
        return None;
    }
    let Some(open) = s.chars().next().filter(|c| matches!(c, '{' | '[')) else {
        let len = scalar_len(s)?;
        put(&mut out, &s[..len]);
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

    #[test]
    fn html_is_read_as_its_visible_text() {
        let page = "<!DOCTYPE html><html><head><title>A < B</title>\n\
            <script nonce=\"abc\">if (a</b/) x('</p>')</script><STYLE>p > a {}</STYLE></head>\n\
            <body><!-- built 12:01 --><p title=\"x > y\">One\n  two</p><p>three <a href=/x>4 < 5</a>\
            </body></html>";
        let want = "A < B One two three 4 < 5";
        assert_eq!(read(Kind::Html, page, &[]).as_deref(), Some(want));
        // An ignore path says nothing about HTML, whose tags need not nest.
        assert_eq!(
            read(Kind::Html, page, &["html/body/p"]).as_deref(),
            Some(want)
        );
        // A quote that delimits nothing, and the comments HTML closes early.
        let odd = "<p don't>a</p><!-->b<!--->c<!-- x --!>d<!-- --><?php x ?>e";
        assert_eq!(read(Kind::Html, odd, &[]).as_deref(), Some("a bcde"));
    }

    /// Each of these could be read, and would leave out something a reader sees.
    #[test]
    fn html_that_cannot_be_read_surely_is_not_read() {
        for page in [
            "",
            "<script>app()</script><div id=root></div>",
            "a<script>b",
            "a<script src=x />b<script></script>",
            "a<!-- b",
            "a<p title=\"b>c",
            "<svg><text><![CDATA[a > b]]></text></svg>",
            "<title>a",
        ] {
            assert_eq!(read(Kind::Html, page, &[]), None, "{page}");
        }
        assert_eq!(of(Kind::Html, b"<p>caf\xe9</p>", &[]), None);
    }

    const FEED: &str = "<?xml version=\"1.0\"?><rss xmlns:a=\"x\"><channel><title>News</title>\
        <lastBuildDate>Mon, 01</lastBuildDate><item><title>A &amp; B</title>\
        <a:updated>12:01</a:updated></item><item><title><![CDATA[C & <i>]]></title>\
        <a:updated>12:02</a:updated></item><link href='y'/></channel></rss>\n";

    #[test]
    fn xml_is_read_as_its_text_without_the_ignored_paths() {
        assert_eq!(
            read(Kind::Xml, FEED, &[]).as_deref(),
            Some("News Mon, 01 A &amp; B 12:01 C &amp; &lt;i> 12:02")
        );
        let ignore = ["rss/channel/lastBuildDate", "rss/*/item/a:updated"];
        let left = "News A &amp; B C &amp; &lt;i>";
        assert_eq!(read(Kind::Xml, FEED, &ignore).as_deref(), Some(left));
        // An element ignored whole, its descendants with it.
        let item = read(Kind::Xml, FEED, &["rss/channel/item"]);
        assert_eq!(item.as_deref(), Some("News Mon, 01"));
        // A path matching nothing removes nothing: a prefix, another case, no prefix.
        for miss in [
            "rss/channel/lastbuilddate",
            "channel/title",
            "rss/*/item/updated",
        ] {
            assert_eq!(read(Kind::Xml, FEED, &[miss]), read(Kind::Xml, FEED, &[]));
        }
    }

    #[test]
    fn a_script_is_hidden_in_xhtml_and_text_in_other_xml() {
        let page = "<html><script>n1</script><style>s</style><p>a</p></html>";
        assert_eq!(read(Kind::Xml, page, &[]).as_deref(), Some("a"));
        let beer = "<beer><style>IPA</style></beer>";
        assert_eq!(read(Kind::Xml, beer, &[]).as_deref(), Some("IPA"));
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
            "<!DOCTYPE a [<!ENTITY v \"1\">]><a>&v;</a>",
            "<rates><r usd=\"1.08\"/></rates>",
        ] {
            assert_eq!(read(Kind::Xml, doc, &[]), None, "{doc}");
        }
        let plain = "<!DOCTYPE a SYSTEM \"a>b\"><a>x</a>";
        assert_eq!(read(Kind::Xml, plain, &[]).as_deref(), Some("x"));
    }

    #[test]
    fn json_is_read_only_with_paths_to_ignore_and_as_it_is_written() {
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
