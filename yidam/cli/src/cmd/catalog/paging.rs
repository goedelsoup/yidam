//! Reading a paged service to its end, and refusing one page of it as the whole (#1341).
//!
//! A paged service answers a single `GET` with its first page and HTTP 200. ArcGIS REST stops at
//! the layer's `maxRecordCount` and says `exceededTransferLimit: true`; Socrata stops at its
//! default `$limit` and says nothing. Recorded as it arrives, the page's digest would stand for
//! the dataset.
//!
//! A service that pages by cursor says so in a `Link: <…>; rel="next"` header, or in a cursor
//! its body holds (#2837).
//!
//! A scheme that declares `paginate` is read page by page, and the pages make one document. A
//! response that says it was cut short, from an address nothing declares paging for, is refused.
//!
//! Pure, like [`super::location`]: it takes the bytes each page answered and says what to ask
//! next. The requests are [`super::fetch`]'s.

use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use super::transport::{encode_component, Next};

use crate::sources::endpoint::{array_path, segments};
use crate::sources::manifest::{Paginate, Paging};

/// The key ArcGIS REST sets on a page its record cap cut short.
pub(crate) const TRUNCATED: &str = "exceededTransferLimit";

/// The most pages one address is read in. A service that never says it is done would otherwise
/// be asked forever.
pub(crate) const MAX_PAGES: usize = 10_000;

/// Whether the reader asks another page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    More,
    Done,
}

/// The pages of one address, as they arrive.
pub(crate) struct Pager<'a> {
    p: &'a Paginate,
    form: Paging<'a>,
    base: &'a str,
    /// The address each page named as the next: the base until one does. Unused by offset.
    next: String,
    /// Every address asked by link or cursor, to tell a cursor that repeats.
    asked: HashSet<String>,
    /// Records received so far, which is the next page's offset.
    received: u64,
    pages: usize,
    /// The first page's bytes, kept while it is the only page.
    first: Vec<u8>,
    /// The first page's document, with every page's records at `items`.
    doc: Option<Value>,
    /// A hash of the last page's records, to tell a service that ignored the offset.
    last: Option<u64>,
}

impl<'a> Pager<'a> {
    /// `Err` where `p` is no one form, which planning a fetch has already refused.
    pub(crate) fn new(p: &'a Paginate, base: &'a str) -> Result<Self, String> {
        Ok(Self {
            p,
            form: p.form()?,
            base,
            next: base.to_string(),
            asked: HashSet::from([base.to_string()]),
            received: 0,
            pages: 0,
            first: Vec::new(),
            doc: None,
            last: None,
        })
    }

    /// How many pages have arrived.
    pub(crate) fn pages(&self) -> usize {
        self.pages
    }

    /// The address of the next page: the base with its offset, and its size when one is
    /// declared, or the address the last page named.
    pub(crate) fn url(&self) -> String {
        let Paging::Offset(offset) = self.form else {
            return self.next.clone();
        };
        let mut url = set_param(self.base, offset, &self.received.to_string());
        if let (Some(limit), Some(size)) = (&self.p.limit, self.p.size) {
            url = set_param(&url, limit, &size.to_string());
        }
        url
    }

    /// Take the page the last [`Self::url`] answered, with what its `Link` header named, and say
    /// whether another follows.
    pub(crate) fn take(&mut self, bytes: Vec<u8>, link: &Next) -> Result<Step, String> {
        let n = self.pages + 1;
        let mut page: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("page {n} is not JSON, and only JSON is paged: {e}"))?;
        let at = array_path(&self.p.items).ok_or_else(|| {
            format!(
                "`items = \"{}\"` does not end in `*`; `yidam source check` reports the pack",
                self.p.items
            )
        })?;
        let records = match at_mut(&mut page, &at) {
            Some(Value::Array(a)) => std::mem::take(a),
            _ => {
                let at = self.p.items.trim_end_matches('*').trim_end_matches('/');
                // ArcGIS answers a query it refuses with HTTP 200 and `{"error": {...}}`.
                return Err(
                    match page.pointer("/error/message").and_then(Value::as_str) {
                        Some(said) => {
                            format!("page {n} holds no array at `{at}`; the service said: {said}")
                        }
                        None => format!("page {n} holds no array at `{at}`"),
                    },
                );
            }
        };
        let count = records.len();
        let done = match self.form {
            Paging::Offset(_) => self.last_by_offset(&mut page, n, count)?,
            Paging::Link => self.follow(n, linked(link, n)?)?,
            Paging::Cursor { param, path } => {
                let cursor = cursor_at(&mut page, path, n)?;
                // Two accounts of one page that disagree: the path is most likely wrong, and
                // believing it would record one page as the whole.
                if cursor.is_none() && *link != Next::None {
                    return Err(format!(
                        "page {n} holds no cursor at `{path}`, and its `Link` header names a next \
                         page"
                    ));
                }
                let next = cursor.map(|c| set_param(self.base, param, &encode_component(&c)));
                self.follow(n, next)?
            }
        };
        // The last page's own word that records were left out: the service pages some way this
        // scheme does not declare, or sent no `Link` header.
        let cut = page.get(TRUNCATED).cloned();
        if done && cut == Some(Value::Bool(true)) {
            return Err(format!(
                "page {n} says `{TRUNCATED}: true` and nothing in it names a next page as \
                 `paginate` declares, so it is one page of a longer answer"
            ));
        }
        // A service that does not page ignores the parameter and answers every request with its
        // first page, still saying there is more.
        let hash = (count > 0).then(|| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for r in &records {
                r.to_string().hash(&mut h);
            }
            h.finish()
        });
        if hash.is_some() && hash == self.last {
            let sent = match self.form {
                Paging::Offset(p) | Paging::Cursor { param: p, .. } => format!("`{p}`"),
                Paging::Link => "the address its `Link` header named".to_string(),
            };
            return Err(format!(
                "page {n} holds the same records as page {}, so the service ignored {sent} and \
                 does not page; it would be asked the same page until {MAX_PAGES}",
                n - 1
            ));
        }
        self.last = hash;

        match &mut self.doc {
            None => {
                let mut doc = page;
                if let Some(Value::Array(a)) = at_mut(&mut doc, &at) {
                    *a = records;
                }
                self.doc = Some(doc);
                self.first = bytes;
            }
            Some(doc) => {
                if let Some(Value::Array(a)) = at_mut(doc, &at) {
                    a.extend(records);
                }
                // The flag or cursor that ends the paging says what the last page said, which is
                // that nothing was left out.
                let ends = match self.form {
                    Paging::Cursor { path, .. } => Some(path),
                    _ => self.p.until.as_deref(),
                };
                if let Some(ends) = ends {
                    let path = segments(ends.trim_start_matches('!'));
                    let last = at_mut(&mut page, &path).map(std::mem::take);
                    set_at(doc, &path, last);
                }
                if doc.get(TRUNCATED).is_some() {
                    set_at(doc, &[TRUNCATED], cut);
                }
                self.first = Vec::new();
            }
        }
        self.pages = n;
        self.received += count as u64;
        if !done && n >= MAX_PAGES {
            return Err(format!(
                "{MAX_PAGES} pages arrived and the last did not say it was the last"
            ));
        }
        Ok(if done { Step::Done } else { Step::More })
    }

    /// Whether page `n` is the last of an offset-paged answer.
    fn last_by_offset(&self, page: &mut Value, n: usize, count: usize) -> Result<bool, String> {
        let done = match &self.p.until {
            Some(until) => {
                let (negated, path) = match until.strip_prefix('!') {
                    Some(p) => (true, p),
                    None => (false, until.as_str()),
                };
                let set = matches!(at_mut(page, &segments(path)), Some(Value::Bool(true)));
                set != negated
            }
            None => (count as u64) < u64::from(self.p.size.unwrap_or(u32::MAX)),
        };
        if !done && count == 0 {
            return Err(format!(
                "page {n} holds no records and does not say it is the last, so the next page \
                 would ask the same offset again"
            ));
        }
        Ok(done)
    }

    /// Ask `next` after page `n`, or say that page was the last. A page may hold no records and
    /// still name a next one, since a service that filters after it pages does that.
    fn follow(&mut self, n: usize, next: Option<String>) -> Result<bool, String> {
        let Some(next) = next else { return Ok(true) };
        if !self.asked.insert(next.clone()) {
            return Err(format!(
                "page {n} names as its next a page this fetch already asked for, so the paging \
                 does not end"
            ));
        }
        self.next = next;
        Ok(false)
    }

    /// What is recorded: the page as it arrived when there was one, and otherwise the first
    /// page's document holding every page's records.
    pub(crate) fn into_bytes(self) -> Result<Vec<u8>, String> {
        match self.doc {
            Some(_) if self.pages == 1 => Ok(self.first),
            Some(doc) => serde_json::to_vec(&doc).map_err(|e| e.to_string()),
            None => Err("no page arrived".into()),
        }
    }
}

/// The address page `n`'s `Link` header named, or why it is not followed.
fn linked(link: &Next, n: usize) -> Result<Option<String>, String> {
    match link {
        Next::None => Ok(None),
        Next::Page(url) => Ok(Some(url.clone())),
        Next::Unfollowed(why) => Err(format!(
            "the next page that page {n}'s `Link` header names {why}"
        )),
    }
}

/// The cursor page `n` holds at `path`. Nothing there, `null` and an empty string each say the
/// page is the last.
fn cursor_at(page: &mut Value, path: &str, n: usize) -> Result<Option<String>, String> {
    match at_mut(page, &segments(path)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok((!s.is_empty()).then(|| s.clone())),
        Some(Value::Number(i)) => Ok(Some(i.to_string())),
        Some(_) => Err(format!(
            "page {n} holds something other than a string or a number at `{path}`, so it is not \
             a cursor"
        )),
    }
}

/// Whether an answer's declared media type is HTML. Its `Content-Type` alone decides, and an
/// answer that declares none is not HTML.
///
/// Sites send `rel="next"` on an HTML page for navigation, so there it says nothing about the
/// page being cut short.
pub(crate) fn is_html(media_type: Option<&str>) -> bool {
    media_type.is_some_and(|m| {
        m.eq_ignore_ascii_case("text/html") || m.eq_ignore_ascii_case("application/xhtml+xml")
    })
}

/// The targets a `Link` header names as the next page (RFC 8288), as they are written.
///
/// A relation of `next memento` is not one: a web archive sends it on every capture, for the
/// next capture in time (RFC 7089). Neither is a link with an `anchor`, which is about some other
/// document.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
pub(crate) fn next_links(header: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = header;
    while let Some((_, after)) = rest.split_once('<') {
        let Some((target, after)) = after.split_once('>') else {
            break;
        };
        let (params, after) = link_params(after);
        rest = after;
        // Only the first `rel` counts, as RFC 8288 §3.3 has it.
        let rel = params.iter().find(|(name, _)| name == "rel");
        let is = |want: &str| {
            rel.is_some_and(|(_, v)| {
                v.split_ascii_whitespace()
                    .any(|r| r.eq_ignore_ascii_case(want))
            })
        };
        if is("next") && !is("memento") && !params.iter().any(|(name, _)| name == "anchor") {
            out.push(target.trim().to_string());
        }
    }
    out
}

/// The `;name=value` parameters `s` opens with, and what follows the `,` that ends them. A
/// quoted value may hold a `;`, a `,` or a `<`.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
fn link_params(s: &str) -> (Vec<(String, String)>, &str) {
    let mut params = Vec::new();
    let (mut name, mut value) = (String::new(), None::<String>);
    let (mut quoted, mut escaped) = (false, false);
    let mut end = s.len();
    for (i, c) in s.char_indices() {
        if quoted {
            match c {
                _ if escaped => {
                    escaped = false;
                    value.get_or_insert_default().push(c);
                }
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => value.get_or_insert_default().push(c),
            }
            continue;
        }
        match c {
            ',' => {
                end = i;
                break;
            }
            ';' => params.push((std::mem::take(&mut name), value.take())),
            '=' if value.is_none() => value = Some(String::new()),
            '"' if value.is_some() => quoted = true,
            _ => match &mut value {
                Some(v) => v.push(c),
                None => name.push(c),
            },
        }
    }
    params.push((name, value));
    let params = params
        .into_iter()
        .map(|(n, v)| {
            let v = v.unwrap_or_default().trim().to_string();
            (n.trim().to_ascii_lowercase(), v)
        })
        .collect();
    (params, s.get(end + 1..).unwrap_or(""))
}

/// Whether the file at `path` is a JSON object saying it was cut short:
/// `"exceededTransferLimit": true` at its top level.
///
/// Only a file whose first character is `{` is parsed, so a CSV or a PDF costs a peek. The parse
/// reads the file in pieces and keeps nothing but this one key: what the publisher sent may be
/// a gigabyte, and a parsed document takes many times its bytes.
pub(crate) fn truncated(path: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let mut head = [0u8; 512];
    let n = std::fs::File::open(path)?.read(&mut head)?;
    if head[..n].iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Ok(false);
    }
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    match serde_json::from_reader::<_, SaysTruncated>(file) {
        Ok(said) => Ok(said.0),
        Err(e) if e.is_io() => Err(e.into()),
        Err(_) => Ok(false),
    }
}

/// Whether a JSON object holds `"exceededTransferLimit": true`, with every other value skipped.
struct SaysTruncated(bool);

impl<'de> serde::Deserialize<'de> for SaysTruncated {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Top;
        impl<'de> serde::de::Visitor<'de> for Top {
            type Value = SaysTruncated;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut said = false;
                while let Some(key) = map.next_key::<String>()? {
                    if key == TRUNCATED {
                        said = map.next_value::<Flag>()?.0;
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                Ok(SaysTruncated(said))
            }
        }
        d.deserialize_map(Top)
    }
}

/// Whether a value is `true`. Any other is read past and not kept, however large.
struct Flag(bool);

impl<'de> serde::Deserialize<'de> for Flag {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Flag;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_bool<E: Error>(self, b: bool) -> Result<Flag, E> {
                Ok(Flag(b))
            }
            fn visit_i64<E: Error>(self, _: i64) -> Result<Flag, E> {
                Ok(Flag(false))
            }
            fn visit_u64<E: Error>(self, _: u64) -> Result<Flag, E> {
                Ok(Flag(false))
            }
            fn visit_f64<E: Error>(self, _: f64) -> Result<Flag, E> {
                Ok(Flag(false))
            }
            fn visit_str<E: Error>(self, _: &str) -> Result<Flag, E> {
                Ok(Flag(false))
            }
            fn visit_unit<E: Error>(self) -> Result<Flag, E> {
                Ok(Flag(false))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Flag, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Flag(false))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Flag, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Flag(false))
            }
        }
        d.deserialize_any(Any)
    }
}

fn at_mut<'v>(v: &'v mut Value, path: &[&str]) -> Option<&'v mut Value> {
    path.iter().try_fold(v, |v, seg| match v {
        Value::Object(m) => m.get_mut(*seg),
        Value::Array(a) => seg.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
        _ => None,
    })
}

/// Set the value at `path`, or remove it with `None`. A parent that is not there is left so.
fn set_at(v: &mut Value, path: &[&str], to: Option<Value>) {
    let Some((last, parent)) = path.split_last() else {
        return;
    };
    let Some(Value::Object(m)) = at_mut(v, parent) else {
        return;
    };
    match to {
        Some(to) => {
            m.insert((*last).to_string(), to);
        }
        None => {
            m.remove(*last);
        }
    }
}

/// `url` with `name=value` in its query: the pair's value replaced where the query has one, and
/// the pair appended where it does not.
pub(crate) fn set_param(url: &str, name: &str, value: &str) -> String {
    let (rest, fragment) = match url.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (url, None),
    };
    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };
    let mut pairs: Vec<String> = query
        .map(|q| {
            q.split('&')
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let pair = format!("{name}={value}");
    match pairs.iter_mut().find(|p| p.split('=').next() == Some(name)) {
        Some(p) => *p = pair,
        None => pairs.push(pair),
    }
    let mut out = format!("{path}?{}", pairs.join("&"));
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Pager<'_> {
        /// [`Pager::take`] a page with no `Link` header.
        fn page(&mut self, bytes: Vec<u8>) -> Result<Step, String> {
            self.take(bytes, &Next::None)
        }
    }

    fn over<'a>(p: &'a Paginate, base: &'a str) -> Pager<'a> {
        Pager::new(p, base).unwrap()
    }

    fn by_cursor() -> Paginate {
        Paginate {
            offset: None,
            link: false,
            cursor: None,
            next: None,
            limit: None,
            size: None,
            items: "data/*".into(),
            until: None,
        }
    }

    fn token() -> Paginate {
        Paginate {
            cursor: Some("after".into()),
            next: Some("meta/next".into()),
            ..by_cursor()
        }
    }

    fn header() -> Paginate {
        Paginate {
            link: true,
            ..by_cursor()
        }
    }

    fn at(url: &str) -> Next {
        Next::Page(url.into())
    }

    fn data(ids: &[u32], next: Value) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"data": ids, "meta": {"next": next}})).unwrap()
    }

    /// The first request is the address as declared. The cursor goes in encoded, and the joined
    /// document says what the last page said.
    #[test]
    fn a_cursor_in_the_body_is_sent_in_its_parameter_until_a_page_holds_none() {
        for last in [Value::Null, "".into()] {
            let p = token();
            let mut pager = over(&p, "https://x/r?n=2");
            assert_eq!(pager.url(), "https://x/r?n=2");
            assert_eq!(pager.page(data(&[1, 2], "a+b/=".into())), Ok(Step::More));
            assert_eq!(pager.url(), "https://x/r?n=2&after=a%2Bb%2F%3D");
            // A page may hold no records and still name a next one.
            assert_eq!(pager.page(data(&[], 7.into())), Ok(Step::More));
            assert_eq!(pager.url(), "https://x/r?n=2&after=7");
            assert_eq!(pager.page(data(&[3], last.clone())), Ok(Step::Done));
            assert_eq!(pager.pages(), 3);
            let doc: Value = serde_json::from_slice(&pager.into_bytes().unwrap()).unwrap();
            assert_eq!(
                doc,
                serde_json::json!({"data": [1, 2, 3], "meta": {"next": last}})
            );
        }
        let p = token();
        assert_eq!(
            over(&p, "https://x/r").page(b"{\"data\":[1]}".to_vec()),
            Ok(Step::Done),
            "a page that leaves the key out is the last"
        );
    }

    #[test]
    fn a_link_header_is_followed_until_a_page_sends_none() {
        let p = header();
        let mut pager = over(&p, "https://x/r");
        assert_eq!(pager.url(), "https://x/r");
        let two = at("https://x/r?after=q");
        assert_eq!(pager.take(data(&[1], Value::Null), &two), Ok(Step::More));
        assert_eq!(pager.url(), "https://x/r?after=q");
        assert_eq!(pager.page(data(&[2], Value::Null)), Ok(Step::Done));
        let doc: Value = serde_json::from_slice(&pager.into_bytes().unwrap()).unwrap();
        assert_eq!(doc["data"], serde_json::json!([1, 2]));
    }

    /// Any address asked before is a loop, not only the last one.
    #[test]
    fn a_cursor_that_repeats_is_refused() {
        let p = token();
        let mut one = over(&p, "https://x/r");
        assert_eq!(one.page(data(&[1], "a".into())), Ok(Step::More));
        assert_eq!(one.page(data(&[2], "b".into())), Ok(Step::More));
        let err = one.page(data(&[3], "a".into())).unwrap_err();
        assert!(err.contains("page 3 names as its next a page"), "{err}");

        let p = header();
        let mut two = over(&p, "https://x/r");
        let next = at("https://x/r?p=2");
        assert_eq!(two.take(data(&[1], Value::Null), &next), Ok(Step::More));
        let err = two
            .take(data(&[2], Value::Null), &at("https://x/r"))
            .unwrap_err();
        assert!(err.contains("already asked for"), "{err}");
    }

    /// A service that ignores the cursor and mints a new one each time is told by its records.
    #[test]
    fn a_service_that_ignores_its_own_cursor_is_refused() {
        let p = token();
        let mut one = over(&p, "https://x/r");
        assert_eq!(one.page(data(&[1], "a".into())), Ok(Step::More));
        let err = one.page(data(&[1], "b".into())).unwrap_err();
        assert!(err.contains("ignored `after`"), "{err}");
    }

    #[test]
    fn a_next_page_that_cannot_be_followed_is_refused_and_says_why() {
        let p = header();
        let err = over(&p, "https://x/r")
            .take(
                data(&[1], Value::Null),
                &Next::Unfollowed("is on `https://y`".into()),
            )
            .unwrap_err();
        assert_eq!(
            err,
            "the next page that page 1's `Link` header names is on `https://y`"
        );
        let p = token();
        for (cursor, link, says) in [
            (true.into(), Next::None, "not a cursor"),
            (serde_json::json!({"a": 1}), Next::None, "not a cursor"),
            (Value::Null, at("https://x/r?p=2"), "holds no cursor at"),
        ] {
            let err = over(&p, "https://x/r")
                .take(data(&[1], cursor), &link)
                .unwrap_err();
            assert!(err.contains(says), "{err}");
        }
    }

    /// The bound holds where every page is empty and names a new cursor.
    #[test]
    fn a_cursor_that_never_ends_stops_at_the_bound() {
        let p = token();
        let mut one = over(&p, "https://x/r");
        for i in 1..MAX_PAGES {
            assert_eq!(one.page(data(&[], i.into())), Ok(Step::More));
        }
        let err = one.page(data(&[], MAX_PAGES.into())).unwrap_err();
        assert!(err.contains("pages arrived"), "{err}");
    }

    #[test]
    fn a_link_header_names_its_next_page_and_nothing_else_does() {
        let next = |h: &str| next_links(h);
        assert_eq!(
            next("<https://x/r?a=1,2&p=2>; rel=\"next\", <https://x/r?p=9>; rel=\"last\""),
            ["https://x/r?a=1,2&p=2"]
        );
        for one in [
            "</r?p=2>;rel=next",
            "</r?p=2> ; REL = \"prefetch NEXT\"",
            "</r>; rel=prev; title=\"a, <b>; rel=next\", </r?p=2>; title=\"\\\"\"; rel=\"next\"",
            "</r?p=2>; rel=next; rel=last",
        ] {
            assert_eq!(next(one), ["/r?p=2"], "{one}");
        }
        for none in [
            "",
            "</r>; rel=\"last\"; rel=\"next\"",
            "</r>; title=\"rel=next\"",
            "</r>; rel=\"nextish\"",
            "</r>; rel",
            "</r; rel=next",
            "</r>; rel=next; anchor=\"#toc\"",
            // What web.archive.org sends on a capture (RFC 7089).
            "<http://e.org/>; rel=\"original\", <https://a/web/2/http://e.org/>; \
             rel=\"next memento\"; datetime=\"Fri, 01 Jan 2021 00:00:00 GMT\"",
        ] {
            assert!(next(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn html_is_told_by_its_media_type_alone() {
        for m in ["text/html", "Text/HTML", "application/xhtml+xml"] {
            assert!(is_html(Some(m)), "{m}");
        }
        for m in [
            None,
            Some("application/json"),
            Some("text/csv"),
            Some("application/xml"),
        ] {
            assert!(!is_html(m), "{m:?}");
        }
    }

    fn arcgis() -> Paginate {
        Paginate {
            offset: Some("resultOffset".into()),
            limit: None,
            size: None,
            items: "features/*".into(),
            until: Some("!exceededTransferLimit".into()),
            ..by_cursor()
        }
    }

    fn socrata(size: u32) -> Paginate {
        Paginate {
            offset: Some("$offset".into()),
            limit: Some("$limit".into()),
            size: Some(size),
            items: "*".into(),
            until: None,
            ..by_cursor()
        }
    }

    fn page(features: &[u32], more: bool) -> Vec<u8> {
        let mut v = serde_json::json!({
            "geometryType": "esriGeometryPoint",
            "features": features.iter().map(|i| serde_json::json!({"attributes": {"id": i}})).collect::<Vec<_>>(),
        });
        if more {
            v["exceededTransferLimit"] = Value::Bool(true);
        }
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn a_param_is_replaced_where_the_query_has_it_and_appended_where_it_does_not() {
        assert_eq!(
            set_param("https://x/q?where=1%3D1&f=json", "resultOffset", "0"),
            "https://x/q?where=1%3D1&f=json&resultOffset=0"
        );
        assert_eq!(
            set_param("https://x/r.json?$limit=5000&a=b", "$limit", "1000"),
            "https://x/r.json?$limit=1000&a=b"
        );
        assert_eq!(set_param("https://x/r#t", "o", "2"), "https://x/r?o=2#t");
        assert_eq!(
            set_param("https://x/r?offsets=1", "offset", "2"),
            "https://x/r?offsets=1&offset=2",
            "a parameter whose name begins with another's is not that one"
        );
    }

    /// The acceptance case's shape: two ArcGIS pages make one document holding both pages'
    /// features, and it says nothing was left out.
    #[test]
    fn two_pages_make_one_document_that_is_not_truncated() {
        let p = arcgis();
        let mut pager = over(&p, "https://x/FeatureServer/0/query?where=1%3D1&f=json");
        assert!(pager.url().ends_with("&resultOffset=0"), "{}", pager.url());
        assert_eq!(pager.page(page(&[1, 2], true)), Ok(Step::More));
        assert!(pager.url().ends_with("&resultOffset=2"), "{}", pager.url());
        assert_eq!(pager.page(page(&[3], false)), Ok(Step::Done));
        assert_eq!(pager.pages(), 2);

        let doc: Value = serde_json::from_slice(&pager.into_bytes().unwrap()).unwrap();
        let ids: Vec<u64> = doc["features"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["attributes"]["id"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(doc["geometryType"], "esriGeometryPoint");
        assert!(doc.get(TRUNCATED).is_none(), "{doc}");
    }

    /// One page that is the whole answer is recorded as the publisher sent it, byte for byte.
    #[test]
    fn a_single_page_is_kept_as_it_arrived() {
        let p = arcgis();
        let mut pager = over(&p, "https://x/q");
        let bytes = b"{ \"features\" : [ {\"a\":1} ] }".to_vec();
        assert_eq!(pager.page(bytes.clone()), Ok(Step::Done));
        assert_eq!(pager.into_bytes().unwrap(), bytes);
    }

    /// Socrata's form says nothing about its length, so a short page is the last. The offset
    /// follows what arrived, and each page asks for `size`.
    #[test]
    fn without_until_a_short_page_is_the_last() {
        let p = socrata(2);
        let mut pager = over(&p, "https://data.cdc.gov/resource/abcd-1234.json");
        assert_eq!(
            pager.url(),
            "https://data.cdc.gov/resource/abcd-1234.json?$offset=0&$limit=2"
        );
        assert_eq!(
            pager.page(b"[{\"a\":1},{\"a\":2}]".to_vec()),
            Ok(Step::More)
        );
        assert_eq!(
            pager.url(),
            "https://data.cdc.gov/resource/abcd-1234.json?$offset=2&$limit=2"
        );
        assert_eq!(pager.page(b"[{\"a\":3}]".to_vec()), Ok(Step::Done));
        assert_eq!(
            pager.into_bytes().unwrap(),
            b"[{\"a\":1},{\"a\":2},{\"a\":3}]".to_vec()
        );
    }

    /// A full last page is followed by an empty one, which ends the paging rather than failing.
    #[test]
    fn an_empty_page_after_a_full_one_is_the_end() {
        let p = socrata(1);
        let mut pager = over(&p, "https://x/r.json");
        assert_eq!(pager.page(b"[1]".to_vec()), Ok(Step::More));
        assert_eq!(pager.page(b"[]".to_vec()), Ok(Step::Done));
        assert_eq!(pager.into_bytes().unwrap(), b"[1]".to_vec());
    }

    /// A page that says there is more and brings nothing would be asked again at the same
    /// offset, forever.
    #[test]
    fn a_page_with_nothing_in_it_that_says_there_is_more_is_refused() {
        let p = arcgis();
        let mut pager = over(&p, "https://x/q");
        let err = pager.page(page(&[], true)).unwrap_err();
        assert!(err.contains("same offset"), "{err}");
    }

    #[test]
    fn a_page_that_is_not_the_declared_shape_says_what_it_lacks() {
        let p = arcgis();
        let err = over(&p, "https://x/q")
            .page(b"a,b\n1,2\n".to_vec())
            .unwrap_err();
        assert!(err.contains("not JSON"), "{err}");
        let err = over(&p, "https://x/q")
            .page(b"{\"rows\":[]}".to_vec())
            .unwrap_err();
        assert!(err.contains("no array at `features`"), "{err}");
    }

    /// A service that does not page answers every offset with its first page and keeps saying
    /// there is more; the repeat is refused rather than asked up to `MAX_PAGES` times.
    #[test]
    fn a_page_repeating_the_last_is_refused() {
        let p = arcgis();
        let mut pager = over(&p, "https://x/q");
        assert_eq!(pager.page(page(&[1, 2], true)), Ok(Step::More));
        let err = pager.page(page(&[1, 2], true)).unwrap_err();
        assert!(err.contains("same records as page 1"), "{err}");
        assert!(err.contains("`resultOffset`"), "{err}");
    }

    /// ArcGIS refuses a query with HTTP 200 and an error body; the refusal carries its message.
    #[test]
    fn a_service_error_body_is_reported_by_its_message() {
        let p = arcgis();
        let err = over(&p, "https://x/q")
            .page(br#"{"error":{"code":400,"message":"Invalid or missing input parameters.","details":[]}}"#.to_vec())
            .unwrap_err();
        assert!(
            err.contains(
                "no array at `features`; the service said: Invalid or missing input parameters."
            ),
            "{err}"
        );
    }

    /// The shipped `socrata` pack's two paged schemes, as a fetch asks them: the resolved
    /// address with the pack's own paging parameters.
    #[test]
    fn the_shipped_socrata_pack_pages_its_rows_and_layers() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sources/socrata/pack.toml");
        let m: crate::sources::manifest::Manifest =
            toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let rows = m.scheme["socrata-rows"].paginate.clone().unwrap();
        let mut pager = over(
            &rows,
            "https://data.cdc.gov/resource/bi63-dtpu.json?$order=:id",
        );
        assert_eq!(
            pager.url(),
            "https://data.cdc.gov/resource/bi63-dtpu.json?$order=:id&$offset=0&$limit=50000"
        );
        let full: Vec<u32> = (0..50_000).collect();
        assert_eq!(
            pager.page(serde_json::to_vec(&full).unwrap()),
            Ok(Step::More)
        );
        assert!(pager.url().contains("&$offset=50000&"), "{}", pager.url());
        assert_eq!(pager.page(b"[50000]".to_vec()), Ok(Step::Done));

        let layer = m.scheme["arcgis"].paginate.clone().unwrap();
        let base = "https://h.example.org/arcgis/rest/services/C/MapServer/0/query?where=1%3D1&outFields=*&orderByFields=OBJECTID&f=json";
        let mut pager = over(&layer, base);
        assert_eq!(pager.url(), format!("{base}&resultOffset=0"));
        assert_eq!(pager.page(page(&[1, 2], true)), Ok(Step::More));
        assert_eq!(pager.url(), format!("{base}&resultOffset=2"));
        assert_eq!(pager.page(page(&[3], false)), Ok(Step::Done));
    }

    #[test]
    fn a_response_saying_it_was_cut_short_is_told_apart_from_one_that_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str, body: &[u8]| {
            let p = dir.path().join(name);
            std::fs::write(&p, body).unwrap();
            truncated(&p).unwrap()
        };
        assert!(at("cut", &page(&[1], true)));
        assert!(!at("whole", &page(&[1], false)));
        for other in [
            "1",
            "-1",
            "1.5",
            "null",
            "\"true\"",
            "[true, {}]",
            "{\"a\": true}",
        ] {
            let doc = format!("{{\"exceededTransferLimit\": {other}, \"features\": []}}");
            assert!(!at("other", doc.as_bytes()), "{other}");
        }
        assert!(!at(
            "false",
            b"{\"exceededTransferLimit\": false, \"features\": []}"
        ));
        assert!(
            !at("nested", b"{\"a\": {\"exceededTransferLimit\": true}}"),
            "only the top level is ArcGIS's"
        );
        assert!(!at("csv", b"exceededTransferLimit,true\n"));
    }
}
