//! Bytes from an address — the one part of a fetch that needs a network.
//!
//! # How small this is, on purpose
//!
//! Everything interesting about following a catalog address happens in
//! [`super::location`], which is ungated: deciding what would be fetched, refusing a path
//! that leaves the repository, refusing a template nothing bound. What is left here is a
//! function from a resolved URL to a file on disk.
//!
//! That split is #460's stated mitigation for the failure mode it calls the *feature-gate
//! blind spot* — "anything gated takes gated facts as arguments". The gated half takes a
//! `String` and a `Path` and returns bytes, which is about as little judgement as a function
//! can carry, so the code a pull request does not compile is also the code a pull request has
//! least reason to.
//!
//! # Why it is a feature at all, and why that feature is in `default`
//!
//! `vault-s3` settled both halves of this and the reasoning transfers unchanged. It is a
//! feature because `--no-default-features --features reports` must keep meaning something and
//! a reports-only binary has no business making outbound requests. It is in the **default
//! set** because anything outside `default` ships code no pull request has built — which is
//! precisely how a `forbid(unsafe_code)` change went green through review and red on a job
//! nobody was watching.
//!
//! `reqwest` and `tokio` are already in the default build through `tonpa` and `vault-s3`, so
//! the marginal cost of this feature on the released binary is zero crates.
//!
//! # What every request does (RFC-0048 §5)
//!
//! Three corpora wrote connectors, and each wrote these again. They live here once, for a
//! plain `url` location and for every pack:
//!
//! - **contact**: the User-Agent is `yidam-catalog/<ver>`, with `(+$YIDAM_CONTACT)` when the
//!   variable is set. A pack that says `contact = "required"` is refused at planning time
//!   without it. It is never a browser string, and a pack cannot set it.
//! - **auth**: each credential is read from the variable the pack names and sent where the pack
//!   says. A query credential is added to the URL as it is sent and to no URL this reports, so
//!   neither the report nor the `refresh:` commit can carry it. Redirects with a credential
//!   stay on the scheme, host and port it was sent to. So do redirects from
//!   an address with a user name or password in it. Only the redirect rule treats that as one.
//! - **spacing**: `min_interval` per host, across one run.
//! - **atomic write**: the body streams into `<dest>.partial`, and is renamed into place only
//!   once it has all arrived.
//! - **compression**: the request sends `Accept-Encoding: gzip`, since eCFR answers 406 to one
//!   without it (#1603). A `Content-Encoding: gzip` body is decoded here, not by reqwest, so the
//!   held bytes and their digest are the content once decoded. A body that is itself a gzip
//!   file — `application/gzip`, or a `.gz`/`.tgz` path — is held as served, and decoding stops
//!   once the body outgrows [`MAX_INFLATION`] times the bytes sent.
//! - **non-200**: returned as a [`Refused`], which the caller records on the entry. It is not
//!   retried. A 403 from a publisher is its answer, and the host takes no step around it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::env::{Env, CONTACT, FETCH_MAX_BYTES};
use crate::sources::endpoint::host_of;
use crate::sources::manifest::Place;

/// The Wayback Machine's availability API: a read, which finds the capture nearest a time.
pub const AVAILABILITY: &str = "https://archive.org/wayback/available";

/// What a transport learned about the bytes beyond the bytes themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fetched {
    /// The server's `Content-Type`, with any `; charset=…` parameter dropped.
    ///
    /// Recorded so a reader knows what an artifact is without fetching it, which is the
    /// reason `CatalogArtifact::media_type` exists. `None` where the server said nothing —
    /// guessing from the URL's extension would put a claim in a committed record that no
    /// server ever made.
    pub media_type: Option<String>,
    /// The `charset` that parameter named. Not recorded: it says how to read these bytes, and a
    /// re-fetch's comparison (#2838) does that once.
    pub charset: Option<String>,
    /// What the answer's `Link` header says comes after it (#2837).
    pub next: Next,
}

/// The next page an answer's `Link` header names.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Next {
    /// It names none.
    #[default]
    None,
    /// Its address: absolute, on the origin that answered, and holding no credential.
    Page(String),
    /// It names one that is not followed, and why.
    Unfollowed(String),
}

/// A publisher's answer that was not a 2xx. Data for the entry, not an error for the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: u16,
    pub reason: String,
}

/// One credential, read from the environment.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    /// The variable it was read from. Reported; the value never is.
    pub var: String,
    pub value: String,
    pub place: Place,
}

/// Printed with its value withheld, so a `{:?}` in an error or a test failure cannot leak it.
impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("var", &self.var)
            .field("value", &"<withheld>")
            .field("place", &self.place)
            .finish()
    }
}

/// How one request is to be made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub contact: Option<String>,
    pub credentials: Vec<Credential>,
    pub min_interval: Option<Duration>,
}

/// `YIDAM_CONTACT`, if set, or why it cannot go in a header.
pub fn contact(env: &Env) -> Result<Option<String>, String> {
    let Some(v) = env.string(&CONTACT).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    if v.chars().any(char::is_control) || !v.is_ascii() {
        return Err(format!(
            "{} holds a character a User-Agent header cannot carry; set it to an email \
             address or a URL",
            CONTACT.name
        ));
    }
    Ok(Some(v))
}

/// The User-Agent every request sends.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
pub fn user_agent(contact: Option<&str>) -> String {
    let base = concat!("yidam-catalog/", env!("CARGO_PKG_VERSION"));
    match contact {
        Some(c) => format!("{base} (+{c})"),
        None => base.to_string(),
    }
}

/// Percent-encode everything outside RFC 3986's unreserved set.
pub fn encode_component(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if crate::sources::manifest::is_unreserved(b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// The URL as sent: `url` with each query credential appended.
///
/// Separate from the URL a caller reports, which never carries one.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
pub fn with_query_credentials(url: &str, credentials: &[Credential]) -> String {
    let mut out = url.to_string();
    for c in credentials {
        if let Place::Query { param } = &c.place {
            let (base, fragment) = match out.split_once('#') {
                Some((b, f)) => (b.to_string(), Some(f.to_string())),
                None => (out.clone(), None),
            };
            let sep = if base.contains('?') { '&' } else { '?' };
            out = format!("{base}{sep}{param}={}", encode_component(&c.value));
            if let Some(f) = fragment {
                out = format!("{out}#{f}");
            }
        }
    }
    out
}

/// The page an answer's `Link` targets name, if this request may be repeated to it (#2837).
///
/// The publisher's answer chooses this address, so it is held to the scheme, host and port that
/// answered. It is never `http` where `https` was asked, whatever a redirect did between, and a
/// request carrying a credential is held to the origin first asked as well.
///
/// A service may echo a query credential in the link. That parameter is dropped, since
/// [`with_query_credentials`] adds it as the request is sent. An address still holding a
/// credential anywhere else is refused, since a report may print it.
#[cfg(feature = "catalog-fetch")]
fn next_page(
    targets: &[String],
    asked: &str,
    answered: &reqwest::Url,
    credentials: &[Credential],
) -> Next {
    let refuse = |why: &str| Next::Unfollowed(why.to_string());
    let Ok(asked) = reqwest::Url::parse(asked) else {
        return refuse("follows an address that cannot be read");
    };
    let mut page: Option<reqwest::Url> = None;
    for target in targets {
        let Ok(mut url) = answered.join(target) else {
            return refuse("is an address that cannot be read");
        };
        url.set_fragment(None);
        // The origin alone is named: the rest of the address may echo a credential.
        let to = url.origin().ascii_serialization();
        if url.origin() != answered.origin() {
            return Next::Unfollowed(format!(
                "is on `{to}`, and `{}` answered; a next page is followed only on the scheme, \
                 host and port that answered",
                answered.origin().ascii_serialization()
            ));
        }
        if asked.scheme() == "https" && url.scheme() != "https" {
            return Next::Unfollowed(format!("is on `{to}`, and `https` was asked"));
        }
        if !credentials.is_empty() && url.origin() != asked.origin() {
            return Next::Unfollowed(format!(
                "is on `{to}`, and the credential was sent to `{}`",
                asked.origin().ascii_serialization()
            ));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return refuse("carries a user name or a password");
        }
        drop_query_credentials(&mut url, credentials);
        if credentials.iter().any(|c| holds(&url, &c.value)) {
            return refuse("repeats the credential this request carried");
        }
        if page.as_ref().is_some_and(|p| *p != url) {
            return refuse("is not one address: the header names several");
        }
        page = Some(url);
    }
    page.map_or(Next::None, |u| Next::Page(u.into()))
}

/// Remove each parameter a query credential is sent in, leaving the others as they are written.
#[cfg(feature = "catalog-fetch")]
fn drop_query_credentials(url: &mut reqwest::Url, credentials: &[Credential]) {
    let sent = |name: &str| {
        credentials
            .iter()
            .any(|c| matches!(&c.place, Place::Query { param } if param == name))
    };
    let Some(query) = url.query() else { return };
    let raw = query.split('&').filter(|p| !p.is_empty());
    let pairs: Vec<(&str, bool)> = raw
        .zip(url.query_pairs())
        .map(|(raw, (name, _))| (raw, sent(&name)))
        .collect();
    if pairs.iter().any(|(_, sent)| *sent) {
        let kept: Vec<&str> = pairs.iter().filter(|p| !p.1).map(|p| p.0).collect();
        let kept = kept.join("&");
        url.set_query((!kept.is_empty()).then_some(&kept));
    }
}

/// Whether `url` holds `secret`, as it is or percent-encoded.
#[cfg(feature = "catalog-fetch")]
fn holds(url: &reqwest::Url, secret: &str) -> bool {
    url.as_str().contains(secret)
        || url.as_str().contains(&encode_component(secret))
        || url
            .query_pairs()
            .any(|(n, v)| n.contains(secret) || v.contains(secret))
}

/// When each host was last asked, across one run.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
#[derive(Debug, Default)]
pub struct Spacing {
    last: HashMap<String, Instant>,
}

#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
impl Spacing {
    /// How long to wait before asking `host` again, given this request's interval.
    pub fn wait(&self, host: &str, interval: Option<Duration>, now: Instant) -> Duration {
        match (interval, self.last.get(host)) {
            (Some(iv), Some(at)) => iv.saturating_sub(now.saturating_duration_since(*at)),
            _ => Duration::ZERO,
        }
    }

    pub fn mark(&mut self, host: &str, now: Instant) {
        self.last.insert(host.to_string(), now);
    }
}

/// The availability API's request for the capture nearest `at`, a `YYYYMMDD` date, or nearest
/// now without one.
///
/// `at` is the date the entry's bytes were retrieved (#1366). The capture nearest it is the one
/// most likely to hold those same bytes; the one nearest now may be of a page that changed since.
pub fn availability_url(api: &str, url: &str, at: Option<&str>) -> String {
    match at {
        Some(at) => format!("{api}?url={}&timestamp={at}", encode_component(url)),
        None => format!("{api}?url={}", encode_component(url)),
    }
}

/// The timestamp of the nearest capture the availability API reports, if it captured a 200.
///
/// A capture of a refusal is not a copy of the source. RFC-0048 §5 names a publisher whose
/// captures from 2024 on are its block page, and pinning one would record the block as the
/// source.
pub fn closest_capture(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let c = v.get("archived_snapshots")?.get("closest")?;
    if c.get("available").and_then(|a| a.as_bool()) != Some(true)
        || c.get("status").and_then(|s| s.as_str()) != Some("200")
    {
        return None;
    }
    let ts = c.get("timestamp")?.as_str()?;
    (ts.len() == 14 && ts.bytes().all(|b| b.is_ascii_digit())).then(|| ts.to_string())
}

/// How many times its sent size a decoded body may grow to before decoding stops.
///
/// Text compresses ten- to fifty-fold; a run of zeros compresses about a thousand-fold. A
/// publisher's body past this is a decompression bomb, and stopping it bounds what one fetch
/// can write to the cache. [`INFLATION_FLOOR`] keeps a small body from tripping it.
pub const MAX_INFLATION: u64 = 200;

/// The decoded size every body may reach whatever its ratio: 64 MiB.
pub const INFLATION_FLOOR: u64 = 64 << 20;

/// The most one answer may hold, as sent and as decoded, unless [`FETCH_MAX_BYTES`] says: 1 GiB.
pub const MAX_BODY: u64 = 1 << 30;

/// The most an answer read into memory may hold: a search's results, not a source.
const MAX_READ: u64 = 64 << 20;

/// How long a publisher may go silent, before its answer or during it. Long, because a service
/// that assembles a dataset per request says nothing while it does.
#[cfg(feature = "catalog-fetch")]
const IDLE: Duration = Duration::from_secs(300);

#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
fn too_large(max: u64) -> std::io::Error {
    std::io::Error::other(format!(
        "it is larger than {max} bytes, the most this fetch holds; {} raises the limit for a \
         source that is",
        FETCH_MAX_BYTES.name
    ))
}

/// Whether a body served with `content_encoding` is decoded before it is held.
///
/// Only a lone `gzip` (or `x-gzip`) coding, the one the request names: any other coding is held
/// as served, as it was before #1603. A body that is itself a gzip file is held as served too,
/// since a server that labels a `.gz` download `Content-Encoding: gzip` describes the file, not
/// a coding applied to it, and decoding it would hold bytes that match neither its name nor the
/// digest its publisher posts.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
pub fn decodes(content_encoding: Option<&str>, media_type: Option<&str>, url: &str) -> bool {
    let gzip = |v: &str| {
        let v = v.trim();
        v.eq_ignore_ascii_case("gzip") || v.eq_ignore_ascii_case("x-gzip")
    };
    if !content_encoding.is_some_and(gzip) {
        return false;
    }
    let artifact = media_type.is_some_and(|m| {
        m.eq_ignore_ascii_case("application/gzip") || m.eq_ignore_ascii_case("application/x-gzip")
    });
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    !(artifact || path.ends_with(".gz") || path.ends_with(".tgz"))
}

/// A writer that stops once it has written `limit` bytes, so a decoder writing through it
/// cannot fill the disk.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
struct Capped<W> {
    inner: W,
    written: u64,
    limit: u64,
    /// [`MAX_BODY`], or what the environment set, which holds whatever the ratio allows.
    max: u64,
}

impl<W: std::io::Write> std::io::Write for Capped<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let after = self.written + buf.len() as u64;
        if after > self.max {
            return Err(too_large(self.max));
        }
        if after > self.limit {
            return Err(std::io::Error::other(format!(
                "the body decodes past {} bytes, the most {MAX_INFLATION} times what was sent \
                 allows; decoding stopped and nothing is held",
                self.limit
            )));
        }
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Where a body's chunks go: to the file as served, or through a gzip decoder.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
enum Sink {
    Served {
        file: std::fs::File,
        sent: u64,
        max: u64,
    },
    Decoded {
        decoder: Box<flate2::write::MultiGzDecoder<Capped<std::fs::File>>>,
        sent: u64,
        floor: u64,
        max: u64,
    },
}

#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
impl Sink {
    fn new(f: std::fs::File, decode: bool, max: u64) -> Self {
        Self::with_floor(f, decode, INFLATION_FLOOR, max)
    }

    /// [`Self::new`] with another floor, so a test can trip the cap without 64 MiB of zeros.
    fn with_floor(f: std::fs::File, decode: bool, floor: u64, max: u64) -> Self {
        if !decode {
            return Self::Served {
                file: f,
                sent: 0,
                max,
            };
        }
        let capped = Capped {
            inner: f,
            written: 0,
            limit: floor,
            max,
        };
        Self::Decoded {
            decoder: Box::new(flate2::write::MultiGzDecoder::new(capped)),
            sent: 0,
            floor,
            max,
        }
    }

    fn write(&mut self, chunk: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        match self {
            Self::Served { file, sent, max } => {
                *sent += chunk.len() as u64;
                if *sent > *max {
                    return Err(too_large(*max));
                }
                file.write_all(chunk)
            }
            Self::Decoded {
                decoder,
                sent,
                floor,
                max,
            } => {
                *sent += chunk.len() as u64;
                if *sent > *max {
                    return Err(too_large(*max));
                }
                let limit = sent.saturating_mul(MAX_INFLATION).max(*floor);
                decoder.get_mut().limit = limit;
                decoder.get_mut().max = *max;
                decoder.write_all(chunk)
            }
        }
    }

    /// Flush what the decoder still holds, through the cap, and then the file.
    fn finish(self) -> std::io::Result<()> {
        use std::io::Write;
        match self {
            Self::Served { mut file, .. } => file.flush(),
            Self::Decoded { decoder, .. } => (*decoder).finish()?.inner.flush(),
        }
    }
}

/// `<dest>.partial`: where a body streams before it is renamed into place.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
fn partial(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".partial");
    dest.with_file_name(name)
}

/// The requests of one run, which share their spacing.
#[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
#[derive(Debug)]
pub struct Session {
    spacing: Spacing,
    /// The most one answer may hold.
    max: u64,
}

impl Session {
    /// A session whose answers hold at most `max` bytes each.
    pub fn within(max: u64) -> Self {
        Self {
            spacing: Spacing::default(),
            max,
        }
    }

    /// A session holding answers to what [`FETCH_MAX_BYTES`] says, or to [`MAX_BODY`].
    pub fn from_env(env: &Env) -> Result<Self> {
        Ok(Self::within(
            env.bytes(&FETCH_MAX_BYTES)?.unwrap_or(MAX_BODY),
        ))
    }

    /// The most a paged read may hold across its pages, which are parsed in memory.
    pub fn max_paged(&self) -> u64 {
        self.max / 4
    }

    /// Do `ask` with answers held to what is read into memory.
    fn small<T>(&mut self, ask: impl FnOnce(&mut Self) -> T) -> T {
        let max = self.max;
        self.max = max.min(MAX_READ);
        let answer = ask(self);
        self.max = max;
        answer
    }

    #[cfg_attr(not(feature = "catalog-fetch"), allow(dead_code))]
    /// Wait out `url`'s host interval, then mark the host as asked.
    fn space(&mut self, url: &str, policy: &Policy) {
        let Some(host) = host_of(url) else { return };
        let wait = self
            .spacing
            .wait(&host, policy.min_interval, Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        self.spacing.mark(&host, Instant::now());
    }

    /// `GET` a URL into `dest`, or the publisher's refusal.
    ///
    /// Writes `dest` only on success, so a caller finding a file there can rely on it being
    /// complete — the same contract `vault::Store::get` states, for the same reason.
    #[cfg(feature = "catalog-fetch")]
    pub fn get(
        &mut self,
        url: &str,
        policy: &Policy,
        dest: &Path,
    ) -> Result<std::result::Result<Fetched, Refused>> {
        use anyhow::Context;

        self.space(url, policy);
        let sent = with_query_credentials(url, &policy.credentials);
        let credentialed = !policy.credentials.is_empty() || crate::outbound::has_userinfo(url);
        let client = client(credentialed)?;
        let max = self.max;
        crate::runtime::block_on(async {
            let mut req = client
                .get(&sent)
                .header(
                    reqwest::header::USER_AGENT,
                    user_agent(policy.contact.as_deref()),
                )
                .header(reqwest::header::ACCEPT_ENCODING, "gzip");
            for c in &policy.credentials {
                if let Place::Header { name, prefix } = &c.place {
                    req = req.header(name.as_str(), format!("{prefix}{}", c.value));
                }
            }
            // `without_url`: the URL sent may carry a query credential, and reqwest's message
            // would print it. The context names the URL as reported, which carries none.
            let mut resp = req
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(e.without_url()))
                .with_context(|| format!("GET {url}"))?;
            let status = resp.status();
            if !status.is_success() {
                let reason = if credentialed && status.is_redirection() {
                    "redirected to another scheme, host or port, and this request carries a credential"
                        .into()
                } else {
                    status.canonical_reason().unwrap_or("").to_string()
                };
                return Ok(Err(Refused {
                    status: status.as_u16(),
                    reason,
                }));
            }
            if resp.content_length().is_some_and(|n| n > max) {
                return Err(too_large(max)).with_context(|| format!("GET {url}"));
            }
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok());
            let charset = content_type
                .and_then(crate::sources::reading::charset)
                .map(str::to_string);
            let media_type = content_type
                .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
                .filter(|v| !v.is_empty());
            let decode = decodes(
                resp.headers()
                    .get(reqwest::header::CONTENT_ENCODING)
                    .and_then(|v| v.to_str().ok()),
                media_type.as_deref(),
                url,
            );

            let targets: Vec<String> = resp
                .headers()
                .get_all(reqwest::header::LINK)
                .iter()
                .flat_map(|v| super::paging::next_links(&String::from_utf8_lossy(v.as_bytes())))
                .collect();
            let next = next_page(&targets, url, resp.url(), &policy.credentials);

            // Streamed into `<dest>.partial`, then renamed. The reasoning is
            // `vault::Cache::put_file`'s: `rename` is atomic only within a filesystem, and a
            // half-written file under a name a digest asserts is the one failure content
            // addressing exists to make impossible. Streamed, because a 56 MB source held in
            // memory to be written once is the cost one corpus recorded paying.
            let dir = dest.parent().unwrap_or(Path::new("."));
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            let tmp = partial(dest);
            let written: Result<()> = async {
                let f = std::fs::File::create(&tmp)
                    .with_context(|| format!("creating {}", tmp.display()))?;
                let mut sink = Sink::new(f, decode, max);
                while let Some(chunk) = resp
                    .chunk()
                    .await
                    .map_err(|e| anyhow::anyhow!(e.without_url()))
                    .with_context(|| format!("reading the response body from {url}"))?
                {
                    sink.write(&chunk).with_context(|| {
                        if decode {
                            format!(
                                "decoding the gzip response body from {url} into {}",
                                tmp.display()
                            )
                        } else {
                            format!("writing {}", tmp.display())
                        }
                    })?;
                }
                sink.finish()
                    .with_context(|| format!("decoding the response body from {url}"))?;
                Ok(())
            }
            .await;
            if let Err(e) = written {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            std::fs::rename(&tmp, dest).with_context(|| {
                format!("moving {} into place at {}", tmp.display(), dest.display())
            })?;
            Ok(Ok(Fetched {
                media_type,
                charset,
                next,
            }))
        })
    }

    /// The refusal a build without the feature gives.
    ///
    /// It names the feature and the command that installs it, because a message saying only
    /// "not supported" sends a reader to the issue tracker for something a flag fixes.
    /// `cmd/export.rs` words its three the same way.
    #[cfg(not(feature = "catalog-fetch"))]
    pub fn get(
        &mut self,
        url: &str,
        _policy: &Policy,
        _dest: &Path,
    ) -> Result<std::result::Result<Fetched, Refused>> {
        anyhow::bail!(
            "this build cannot fetch {url} — `catalog-fetch` is not compiled in.\n  \
             It is in the default feature set, so this is a `--no-default-features` build: \
             reinstall with `cargo install yidam --features catalog-fetch`.\n  \
             `kind: file` locations need no network and work in every build."
        )
    }

    /// `GET` a URL and return its body, for a reader that files nothing: `source search`, and
    /// the answer `source add` hands a pack's `describe` (#1316).
    ///
    /// Through [`Self::get`], so it is spaced, credentialed and redirect-guarded as a fetch is.
    /// The body passes through a scratch file in the system temporary directory and is removed
    /// once read.
    pub fn read(
        &mut self,
        url: &str,
        policy: &Policy,
    ) -> Result<std::result::Result<Vec<u8>, Refused>> {
        use anyhow::Context;
        let scratch =
            std::env::temp_dir().join(format!("yidam-source-read.{}", std::process::id()));
        let answer = self.small(|s| s.get(url, policy, &scratch))?;
        Ok(match answer {
            Ok(_) => {
                let body = std::fs::read(&scratch)
                    .with_context(|| format!("reading {}", scratch.display()))?;
                let _ = std::fs::remove_file(&scratch);
                Ok(body)
            }
            Err(r) => Err(r),
        })
    }

    /// The Wayback capture of `url` nearest `at` (`YYYYMMDD`), or nearest now without one,
    /// through the availability API at `api`.
    ///
    /// A read. It never asks the archive to capture anything: that is a write to a service the
    /// corpus does not own, and stays a person's act.
    pub fn closest_capture(
        &mut self,
        api: &str,
        url: &str,
        at: Option<&str>,
        policy: &Policy,
        scratch: &Path,
    ) -> Result<std::result::Result<Option<String>, Refused>> {
        use anyhow::Context;
        let asked = availability_url(api, url, at);
        let answer = self.small(|s| s.get(&asked, policy, scratch))?;
        let found = match answer {
            Ok(_) => {
                let body = std::fs::read_to_string(scratch)
                    .with_context(|| format!("reading {}", scratch.display()))?;
                let _ = std::fs::remove_file(scratch);
                Ok(closest_capture(&body))
            }
            Err(r) => Err(r),
        };
        Ok(found)
    }
}

/// A client whose redirects stay on one origin when the request carries a credential.
///
/// A followed redirect sends the headers a pack names again, so it is followed only where
/// [`crate::outbound::same_origin`] allows. Stopping returns the 3xx, which the caller records as
/// a refusal.
#[cfg(feature = "catalog-fetch")]
fn client(credentialed: bool) -> Result<reqwest::Client> {
    use anyhow::Context;
    let mut options = crate::outbound::Options {
        user_agent: None,
        // The silence allowed is what bounded the connect before it had a field of its own.
        connect_timeout: IDLE,
        limit: crate::outbound::Limit::Idle(IDLE),
        redirect: None,
    };
    if credentialed {
        options.redirect = Some(crate::outbound::same_origin());
    }
    crate::outbound::client(options).context("building HTTP client")
}

/// Copy a file the repository already holds into `dest`.
///
/// Ungated, and the whole of what a `kind: file` location needs. It is separate from a plain
/// `fs::copy` at the call site so that both arms of a fetch — the local one and the network
/// one — land bytes the same way and report a missing source in the same words.
pub fn read_local(src: &Path, dest: &Path) -> Result<Fetched> {
    use anyhow::Context;
    if !src.is_file() {
        anyhow::bail!(
            "{} does not exist — the entry declares it as a `kind: file` location, and \
             nothing has put it there",
            src.display()
        );
    }
    let dir = dest.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    std::fs::copy(src, dest)
        .with_context(|| format!("copying {} to {}", src.display(), dest.display()))?;
    Ok(Fetched::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_file_is_copied_and_claims_no_media_type() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("registry.csv");
        std::fs::write(&src, b"a,b\n1,2\n").unwrap();
        let dest = tmp.path().join("out/staged");

        assert_eq!(read_local(&src, &dest).unwrap(), Fetched::default());
        assert_eq!(std::fs::read(&dest).unwrap(), b"a,b\n1,2\n");
    }

    /// A declared location that is not there is an ordinary state — a corpus can catalogue a
    /// source before obtaining it — so it must report the path rather than panic.
    #[test]
    fn a_missing_local_file_names_the_path_it_looked_for() {
        let tmp = tempfile::tempdir().unwrap();
        let err = read_local(&tmp.path().join("absent.csv"), &tmp.path().join("out")).unwrap_err();
        assert!(err.to_string().contains("absent.csv"), "{err}");
        assert!(err.to_string().contains("does not exist"), "{err}");
    }

    /// The refusal a `--no-default-features` build gives has to name the flag that fixes it.
    #[cfg(not(feature = "catalog-fetch"))]
    #[test]
    fn a_build_without_the_feature_names_it() {
        let err = Session::within(MAX_BODY)
            .get("https://x/y", &Policy::default(), Path::new("/tmp/x"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("catalog-fetch"), "{err}");
        assert!(err.contains("kind: file"), "{err}");
    }

    fn env(pairs: &[(&str, &str)]) -> Env {
        Env::of(pairs)
    }

    #[test]
    fn the_user_agent_names_the_contact_when_there_is_one() {
        let ua = user_agent(Some("ops@example.org"));
        assert!(ua.starts_with("yidam-catalog/"), "{ua}");
        assert!(ua.ends_with(" (+ops@example.org)"), "{ua}");
        assert!(!user_agent(None).contains('('));
    }

    #[test]
    fn a_contact_is_read_trimmed_and_refused_if_a_header_cannot_carry_it() {
        assert_eq!(
            contact(&env(&[(CONTACT.name, " ops@example.org ")])),
            Ok(Some("ops@example.org".into()))
        );
        assert_eq!(contact(&env(&[(CONTACT.name, "  ")])), Ok(None));
        assert_eq!(contact(&env(&[])), Ok(None));
        assert!(contact(&env(&[(CONTACT.name, "a\r\nX-Injected: 1")])).is_err());
    }

    /// What `target` in a `Link` header leads to, where `asked` was asked and `answered` replied.
    #[cfg(feature = "catalog-fetch")]
    fn after(targets: &[&str], asked: &str, answered: &str, credentials: &[Credential]) -> Next {
        let targets: Vec<String> = targets.iter().map(|t| t.to_string()).collect();
        let answered = reqwest::Url::parse(answered).unwrap();
        next_page(&targets, asked, &answered, credentials)
    }

    #[cfg(feature = "catalog-fetch")]
    #[test]
    fn a_next_page_is_followed_only_on_the_origin_that_answered() {
        let asked = "https://a.example/r?n=2";
        for (target, to) in [
            ("https://a.example/r?p=2", "https://a.example/r?p=2"),
            ("https://A.example:443/r?p=2#x", "https://a.example/r?p=2"),
            ("/s?p=2", "https://a.example/s?p=2"),
            ("?p=2", "https://a.example/r?p=2"),
        ] {
            let got = after(&[target], asked, asked, &[]);
            assert_eq!(got, Next::Page(to.into()), "{target}");
        }
        for target in [
            "https://b.example/r?p=2",
            "//b.example/r?p=2",
            "http://a.example/r?p=2",
            "https://a.example:8443/r?p=2",
            r"https://b.example\@a.example/r",
            "https://a.example@b.example/r",
            "https://u:p@a.example/r",
            "https://sub.a.example/r",
            "file:///etc/passwd",
            "http://[",
        ] {
            let got = after(&[target], asked, asked, &[]);
            assert!(matches!(got, Next::Unfollowed(_)), "{target}: {got:?}");
        }
        assert_eq!(after(&[], asked, asked, &[]), Next::None);
        let twice = after(&["?p=2", "/r?p=2"], asked, asked, &[]);
        assert_eq!(twice, Next::Page("https://a.example/r?p=2".into()));
        let got = after(&["?p=2", "?p=3"], asked, asked, &[]);
        assert!(matches!(got, Next::Unfollowed(_)), "{got:?}");
    }

    /// The host that answered may be one a redirect led to. It is followed there, unless it is
    /// `http` and `https` was asked, or a credential was sent elsewhere.
    #[cfg(feature = "catalog-fetch")]
    #[test]
    fn a_next_page_after_a_redirect_is_held_to_what_was_asked_too() {
        let moved = after(&["?p=2"], "https://a.example/r", "https://b.example/r", &[]);
        assert_eq!(moved, Next::Page("https://b.example/r?p=2".into()));
        let down = after(&["?p=2"], "https://a.example/r", "http://a.example/r", &[]);
        assert!(matches!(down, Next::Unfollowed(_)), "{down:?}");
        let key = [query_key("s3cret")];
        let port = "https://a.example:8443/r";
        let got = after(&["?p=2"], "https://a.example/r", port, &key);
        assert!(matches!(got, Next::Unfollowed(_)), "{got:?}");
    }

    /// A service that builds its link from the request echoes the key it was sent.
    #[cfg(feature = "catalog-fetch")]
    #[test]
    fn a_credential_echoed_in_a_next_page_is_dropped_or_the_page_refused() {
        let key = [query_key("s3 cret")];
        let Place::Query { param } = &key[0].place else {
            panic!("a query credential");
        };
        let asked = "https://a.example/r";
        let echoed = format!("?q=a%20b&{param}=s3%20cret&p=2");
        let answered = format!("{asked}?{param}=s3%20cret");
        assert_eq!(
            after(&[&echoed], asked, &answered, &key),
            Next::Page("https://a.example/r?q=a%20b&p=2".into())
        );
        for other in ["?token=s3%20cret&p=2", "?token=s3+cret", "/s3%20cret/r"] {
            let got = after(&[other], asked, &answered, &key);
            let Next::Unfollowed(why) = got else {
                panic!("{other}: {got:?}");
            };
            assert!(!why.contains("cret"), "{why}");
        }
    }

    fn query_key(v: &str) -> Credential {
        Credential {
            var: "BLS_KEY".into(),
            value: v.into(),
            place: Place::Query {
                param: "registrationkey".into(),
            },
        }
    }

    #[test]
    fn a_query_credential_is_appended_encoded_and_before_any_fragment() {
        assert_eq!(
            with_query_credentials("https://x/a", &[query_key("k&1")]),
            "https://x/a?registrationkey=k%261"
        );
        assert_eq!(
            with_query_credentials("https://x/a?s=1#top", &[query_key("k")]),
            "https://x/a?s=1&registrationkey=k#top"
        );
    }

    /// A `{:?}` of a policy lands in test failures and error chains.
    #[test]
    fn a_credential_debug_prints_withhold_the_value() {
        let shown = format!("{:?}", query_key("s3cret"));
        assert!(!shown.contains("s3cret"), "{shown}");
        assert!(shown.contains("BLS_KEY"), "{shown}");
    }

    #[test]
    fn spacing_waits_out_the_interval_per_host() {
        let mut s = Spacing::default();
        let t0 = Instant::now();
        let iv = Some(Duration::from_millis(100));
        assert_eq!(s.wait("a", iv, t0), Duration::ZERO, "a host never asked");
        s.mark("a", t0);
        assert_eq!(
            s.wait("a", iv, t0 + Duration::from_millis(30)),
            Duration::from_millis(70)
        );
        assert_eq!(
            s.wait("a", iv, t0 + Duration::from_millis(150)),
            Duration::ZERO
        );
        assert_eq!(s.wait("b", iv, t0), Duration::ZERO, "another host");
        assert_eq!(
            s.wait("a", None, t0),
            Duration::ZERO,
            "no interval declared"
        );
    }

    #[test]
    fn the_closest_capture_is_taken_only_when_it_captured_a_200() {
        let body = |status: &str| {
            format!(
                r#"{{"archived_snapshots":{{"closest":{{"status":"{status}","available":true,
                "url":"http://web.archive.org/web/20240102030405/https://x/","timestamp":"20240102030405"}}}}}}"#
            )
        };
        assert_eq!(
            closest_capture(&body("200")).as_deref(),
            Some("20240102030405")
        );
        assert_eq!(
            closest_capture(&body("403")),
            None,
            "a capture of the refusal"
        );
        assert_eq!(closest_capture(r#"{"archived_snapshots":{}}"#), None);
        assert_eq!(closest_capture("not json"), None);
        assert_eq!(
            availability_url(AVAILABILITY, "https://x/a?b=1", None),
            "https://archive.org/wayback/available?url=https%3A%2F%2Fx%2Fa%3Fb%3D1"
        );
    }

    /// The date the bytes were retrieved goes as `timestamp`, after the encoded `url`, so a
    /// `&` inside the address cannot be read as the start of it (#1366).
    #[test]
    fn the_lookup_asks_for_the_capture_nearest_the_retrieved_date() {
        assert_eq!(
            availability_url(AVAILABILITY, "https://x/a?timestamp=1", Some("20240105")),
            "https://archive.org/wayback/available?url=https%3A%2F%2Fx%2Fa%3Ftimestamp%3D1\
             &timestamp=20240105"
        );
    }

    fn gzip(body: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(body).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn only_a_lone_gzip_coding_on_a_body_that_is_not_a_gzip_file_is_decoded() {
        let csv = Some("text/csv");
        assert!(decodes(Some("gzip"), csv, "https://x/a.csv"));
        assert!(decodes(Some(" X-GZIP "), None, "https://x/a"));
        assert!(!decodes(None, csv, "https://x/a.csv"), "no coding");
        assert!(
            !decodes(Some("br"), csv, "https://x/a.csv"),
            "not the coding asked for"
        );
        assert!(
            !decodes(Some("gzip, gzip"), csv, "https://x/a.csv"),
            "stacked"
        );
        assert!(
            !decodes(Some("gzip"), Some("application/gzip"), "https://x/a"),
            "a gzip file by its media type"
        );
        assert!(
            !decodes(Some("gzip"), Some("application/x-gzip"), "https://x/a"),
            "a gzip file by its older media type"
        );
        assert!(
            !decodes(Some("gzip"), None, "https://x/dump.CSV.GZ?v=2#top"),
            "a gzip file by its path, the query and fragment aside"
        );
        assert!(!decodes(Some("gzip"), None, "https://x/pack.tgz"));
        assert!(
            decodes(Some("gzip"), None, "https://x/a?name=b.gz"),
            "a query naming .gz is not the path"
        );
    }

    #[test]
    fn a_sink_holds_a_served_body_as_sent_and_a_decoded_one_as_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let gz = gzip(b"id,n\n1,2\n");

        let served = dir.path().join("served");
        let mut sink = Sink::new(std::fs::File::create(&served).unwrap(), false, MAX_BODY);
        sink.write(&gz).unwrap();
        sink.finish().unwrap();
        assert_eq!(std::fs::read(&served).unwrap(), gz);

        let decoded = dir.path().join("decoded");
        let mut sink = Sink::new(std::fs::File::create(&decoded).unwrap(), true, MAX_BODY);
        for chunk in gz.chunks(3) {
            sink.write(chunk).unwrap();
        }
        sink.finish().unwrap();
        assert_eq!(std::fs::read(&decoded).unwrap(), b"id,n\n1,2\n");
    }

    /// A body whose decoded size outgrows [`MAX_INFLATION`] times what was sent stops: a
    /// mebibyte of zeros gzips to about a kilobyte, a thousand-fold.
    #[test]
    fn a_body_that_inflates_past_the_cap_stops_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let bomb = gzip(&vec![0u8; 1 << 20]);
        assert!(
            (bomb.len() as u64) * MAX_INFLATION < 1 << 20,
            "the fixture inflates past the cap: {} bytes",
            bomb.len()
        );
        let dest = dir.path().join("bomb");
        let file = std::fs::File::create(&dest).unwrap();
        let mut sink = Sink::with_floor(file, true, 1024, MAX_BODY);
        let stopped = bomb
            .chunks(256)
            .try_for_each(|c| sink.write(c))
            .and_then(|()| sink.finish())
            .unwrap_err();
        assert!(
            stopped.to_string().contains("decoding stopped"),
            "{stopped}"
        );
        assert!(std::fs::metadata(&dest).unwrap().len() <= bomb.len() as u64 * MAX_INFLATION);
    }

    /// The request as a publisher sees it, against a listener on loopback.
    #[cfg(feature = "catalog-fetch")]
    mod http {
        use super::*;
        use std::io::{Read, Write};

        /// Answer each of `answers` in turn, and return what each request said.
        fn serve<A: Into<Vec<u8>> + Send + 'static>(
            answers: Vec<A>,
        ) -> (u16, std::thread::JoinHandle<Vec<String>>) {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            (port, answer(listener, answers))
        }

        /// [`serve`], on a listener whose port an answer had to name.
        fn answer<A: Into<Vec<u8>> + Send + 'static>(
            listener: std::net::TcpListener,
            answers: Vec<A>,
        ) -> std::thread::JoinHandle<Vec<String>> {
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                for answer in answers {
                    let (mut sock, _) = listener.accept().unwrap();
                    let mut got = Vec::new();
                    let mut buf = [0u8; 4096];
                    while !String::from_utf8_lossy(&got).contains("\r\n\r\n") {
                        let n = sock.read(&mut buf).unwrap();
                        if n == 0 {
                            break;
                        }
                        got.extend_from_slice(&buf[..n]);
                    }
                    sock.write_all(&answer.into()).unwrap();
                    seen.push(String::from_utf8_lossy(&got).to_string());
                }
                seen
            })
        }

        fn ok(body: &str) -> String {
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/csv; charset=utf-8\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
        }

        #[test]
        fn a_request_carries_the_contact_and_the_credentials_and_lands_atomically() {
            let (port, server) = serve(vec![ok("a,b\n1,2\n")]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let policy = Policy {
                contact: Some("ops@example.org".into()),
                credentials: vec![
                    Credential {
                        var: "CL_TOKEN".into(),
                        value: "tok".into(),
                        place: Place::Header {
                            name: "Authorization".into(),
                            prefix: "Token ".into(),
                        },
                    },
                    query_key("k1"),
                ],
                min_interval: None,
            };
            let got = Session::within(MAX_BODY)
                .get(&format!("http://127.0.0.1:{port}/data.csv"), &policy, &dest)
                .unwrap();
            assert_eq!(
                got,
                Ok(Fetched {
                    media_type: Some("text/csv".into()),
                    charset: Some("utf-8".into()),
                    ..Fetched::default()
                })
            );
            assert_eq!(std::fs::read(&dest).unwrap(), b"a,b\n1,2\n");
            assert!(!partial(&dest).exists(), "the .partial is renamed away");

            let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
            assert!(
                seen.starts_with("get /data.csv?registrationkey=k1 "),
                "{seen}"
            );
            assert!(seen.contains("authorization: token tok"), "{seen}");
            assert!(
                seen.contains("(+ops@example.org)"),
                "the contact is in the user-agent: {seen}"
            );
        }

        fn found(location: &str) -> String {
            format!(
                "HTTP/1.1 302 Found\r\nlocation: {location}\r\ncontent-length: 0\r\n\
                 connection: close\r\n\r\n"
            )
        }

        fn header_key() -> Policy {
            Policy {
                credentials: vec![Credential {
                    var: "K".into(),
                    value: "k1".into(),
                    place: Place::Header {
                        name: "X-Api-Key".into(),
                        prefix: String::new(),
                    },
                }],
                ..Policy::default()
            }
        }

        /// Relative or absolute, with the host in another case, a redirect on the origin asked is
        /// followed, and the pack's header goes with it.
        #[test]
        fn a_credentialed_request_follows_a_redirect_on_the_origin_asked() {
            for absolute in [false, true] {
                let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let port = listener.local_addr().unwrap().port();
                let to = match absolute {
                    true => format!("http://LOCALHOST:{port}/moved"),
                    false => "/moved".to_string(),
                };
                let server = answer(listener, vec![found(&to), ok("a\n")]);
                let dir = tempfile::tempdir().unwrap();
                let dest = dir.path().join("staged");
                let got = Session::within(MAX_BODY)
                    .get(&format!("http://localhost:{port}/x"), &header_key(), &dest)
                    .unwrap();
                assert!(got.is_ok(), "{to}: {got:?}");
                assert_eq!(std::fs::read(&dest).unwrap(), b"a\n");
                let seen = server.join().unwrap();
                assert!(seen[1].starts_with("GET /moved "), "{}", seen[1]);
                for request in seen {
                    let request = request.to_ascii_lowercase();
                    assert!(request.contains("\r\nx-api-key: k1\r\n"), "{request}");
                }
            }
        }

        /// The same host on another port, or under another scheme on the same port, is not
        /// followed: the 302 is the answer, as it is for another host.
        #[test]
        fn a_credentialed_request_does_not_follow_a_redirect_to_another_port_or_scheme() {
            let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            other.set_nonblocking(true).unwrap();
            let elsewhere = other.local_addr().unwrap().port();
            for scheme in ["http", "https"] {
                let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let port = listener.local_addr().unwrap().port();
                let to = if scheme == "http" { elsewhere } else { port };
                let to = format!("{scheme}://127.0.0.1:{to}/x");
                let server = answer(listener, vec![found(&to)]);
                let dir = tempfile::tempdir().unwrap();
                let dest = dir.path().join("staged");
                let got = Session::within(MAX_BODY)
                    .get(&format!("http://127.0.0.1:{port}/x"), &header_key(), &dest)
                    .unwrap();
                let refused = got.unwrap_err();
                assert_eq!(refused.status, 302, "{to}");
                assert!(
                    refused.reason.contains("another scheme, host or port"),
                    "{}",
                    refused.reason
                );
                assert!(!dest.exists(), "{to}");
                server.join().unwrap();
            }
            assert_eq!(
                other.accept().map(|_| ()).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock,
                "the other port was asked"
            );
        }

        /// A request with no credential follows a redirect to another port, and names no
        /// earlier address there.
        #[test]
        fn a_request_with_no_credential_follows_a_redirect_to_another_port() {
            let (to, second) = serve(vec![ok("a\n")]);
            let (port, first) = serve(vec![found(&format!("http://127.0.0.1:{to}/x"))]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let got = Session::within(MAX_BODY)
                .get(
                    &format!("http://127.0.0.1:{port}/x?key=value"),
                    &Policy::default(),
                    &dest,
                )
                .unwrap();
            assert!(got.is_ok(), "{got:?}");
            assert!(first.join().unwrap()[0].contains("key=value"));
            let seen = second.join().unwrap().remove(0).to_ascii_lowercase();
            assert!(!seen.contains("referer"), "{seen}");
            assert!(!seen.contains("key=value"), "{seen}");
        }

        /// A user name in the address holds its redirects as a pack's credential does. The other
        /// listener would redirect once more to itself, and is not asked at all.
        #[test]
        fn an_address_with_a_user_name_follows_redirects_only_on_its_origin() {
            use crate::outbound::listening::{listen, ok, redirect};
            let get = |origin: &str, dest: &Path| {
                let at = origin.replace("http://", "http://user:pass@");
                Session::within(MAX_BODY)
                    .get(&format!("{at}/x?key=value"), &Policy::default(), dest)
                    .unwrap()
            };
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let other = listen(|request| match request.starts_with("GET /one ") {
                true => redirect(302, "/two"),
                false => ok("a\n"),
            });
            let to = format!("{}/one", other.origin);
            let server = listen(move |_| redirect(302, &to));
            let scheme = listen(move |request| {
                let host = request.lines().find_map(|l| l.strip_prefix("host: "));
                redirect(302, &format!("https://{}/x", host.unwrap()))
            });
            for from in [&server, &scheme] {
                let refused = get(&from.origin, &dest).unwrap_err();
                assert_eq!(refused.status, 302);
                assert!(refused.reason.contains("another scheme, host or port"));
                for part in ["user", "pass", "value", "/one"] {
                    assert!(!refused.reason.contains(part), "{}", refused.reason);
                }
                assert_eq!(from.seen().len(), 1);
            }
            assert_eq!(other.seen(), Vec::<String>::new());
            assert!(!dest.exists());

            let same = listen(|request| match request.starts_with("GET /moved ") {
                true => ok("a\n"),
                false => redirect(302, "/moved"),
            });
            let got = get(&same.origin, &dest);
            assert!(got.is_ok(), "{got:?}");
            assert_eq!(std::fs::read(&dest).unwrap(), b"a\n");
            for request in same.seen() {
                assert!(request.contains("authorization: Basic "), "{request}");
            }
        }

        /// A redirect to another host is returned and not followed, so neither form of
        /// credential reaches it.
        #[test]
        fn a_credentialed_request_does_not_follow_a_redirect_to_another_host() {
            for place in [
                Place::Header {
                    name: "X-Api-Key".into(),
                    prefix: String::new(),
                },
                Place::Query {
                    param: "key".into(),
                },
            ] {
                let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                other.set_nonblocking(true).unwrap();
                let to = other.local_addr().unwrap().port();
                let (port, server) = serve(vec![found(&format!("http://localhost:{to}/x"))]);
                let dir = tempfile::tempdir().unwrap();
                let policy = Policy {
                    credentials: vec![Credential {
                        var: "K".into(),
                        value: "s3cret".into(),
                        place,
                    }],
                    ..Policy::default()
                };
                let got = Session::within(MAX_BODY)
                    .get(
                        &format!("http://127.0.0.1:{port}/x"),
                        &policy,
                        &dir.path().join("staged"),
                    )
                    .unwrap();
                assert_eq!(got.unwrap_err().status, 302);
                assert!(server.join().unwrap()[0].contains("s3cret"));
                let asked = other.accept().map(|_| ());
                assert_eq!(
                    asked.unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock,
                    "the other host was asked"
                );
            }
        }

        /// A 403 is the publisher's answer. It comes back as data, nothing is written, and it
        /// is asked once: the listener answers one request and would hang a retry.
        #[test]
        fn a_refusal_is_returned_once_and_writes_nothing() {
            let (port, server) = serve(vec![
                "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    .to_string(),
            ]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let got = Session::within(MAX_BODY)
                .get(
                    &format!("http://127.0.0.1:{port}/x"),
                    &Policy::default(),
                    &dest,
                )
                .unwrap();
            assert_eq!(
                got,
                Err(Refused {
                    status: 403,
                    reason: "Forbidden".into()
                })
            );
            assert!(!dest.exists() && !partial(&dest).exists());
            assert_eq!(server.join().unwrap().len(), 1);
        }

        /// A `200` whose body is `gz`, served under `content-type` with `content-encoding: gzip`.
        fn gzipped(content_type: &str, gz: &[u8]) -> Vec<u8> {
            let mut answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-encoding: gzip\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n",
                gz.len()
            )
            .into_bytes();
            answer.extend_from_slice(gz);
            answer
        }

        /// The request permits gzip, and a gzip-coded CSV lands as the CSV (#1603).
        #[test]
        fn a_request_permits_gzip_and_a_coded_body_lands_decoded() {
            let gz = super::gzip(b"a,b\n1,2\n");
            let (port, server) = serve(vec![gzipped("text/csv", &gz)]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let got = Session::within(MAX_BODY)
                .get(
                    &format!("http://127.0.0.1:{port}/data.csv"),
                    &Policy::default(),
                    &dest,
                )
                .unwrap();
            assert!(got.is_ok(), "{got:?}");
            assert_eq!(std::fs::read(&dest).unwrap(), b"a,b\n1,2\n");
            let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
            assert!(seen.contains("\r\naccept-encoding: gzip\r\n"), "{seen}");
        }

        /// A `.gz` download labelled `content-encoding: gzip` is the file, and lands as served.
        #[test]
        fn a_gzip_file_lands_as_served() {
            let gz = super::gzip(b"a,b\n1,2\n");
            let (port, server) = serve(vec![gzipped("application/gzip", &gz)]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let got = Session::within(MAX_BODY)
                .get(
                    &format!("http://127.0.0.1:{port}/dump.csv.gz"),
                    &Policy::default(),
                    &dest,
                )
                .unwrap();
            assert_eq!(
                got,
                Ok(Fetched {
                    media_type: Some("application/gzip".into()),
                    ..Fetched::default()
                })
            );
            assert_eq!(std::fs::read(&dest).unwrap(), gz);
            server.join().unwrap();
        }

        /// A coded body that is not gzip at all is an error, and leaves nothing behind.
        #[test]
        fn a_body_that_is_not_the_gzip_it_claims_writes_nothing() {
            let (port, server) = serve(vec![gzipped("text/csv", b"plainly not gzip")]);
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("staged");
            let err = Session::within(MAX_BODY)
                .get(
                    &format!("http://127.0.0.1:{port}/data.csv"),
                    &Policy::default(),
                    &dest,
                )
                .unwrap_err();
            assert!(format!("{err:#}").contains("127.0.0.1"), "{err:#}");
            assert!(!dest.exists() && !partial(&dest).exists());
            server.join().unwrap();
        }

        #[test]
        fn the_availability_api_is_read_and_its_closest_capture_returned() {
            let (port, server) = serve(vec![ok(
                r#"{"archived_snapshots":{"closest":{"status":"200","available":true,"timestamp":"20240102030405"}}}"#,
            )]);
            let dir = tempfile::tempdir().unwrap();
            let got = Session::within(MAX_BODY)
                .closest_capture(
                    &format!("http://127.0.0.1:{port}/wayback/available"),
                    "https://x/a",
                    Some("20240105"),
                    &Policy::default(),
                    &dir.path().join("probe"),
                )
                .unwrap();
            assert_eq!(got, Ok(Some("20240102030405".into())));
            let seen = server.join().unwrap().remove(0);
            assert!(
                seen.starts_with(
                    "GET /wayback/available?url=https%3A%2F%2Fx%2Fa&timestamp=20240105 "
                ),
                "{seen}"
            );
            assert!(!dir.path().join("probe").exists());
        }
    }
}
