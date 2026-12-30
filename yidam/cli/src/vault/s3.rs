//! The S3 backend — three verbs and the drafts area, signed, over the `reqwest` already in the
//! default build.
//!
//! # It blocks on the runtime, and does not own one
//!
//! [`super::Store`] is synchronous, for the reason `store.rs` gives: an async trait would put
//! `tokio` in the signature of every caller and therefore in the ungated half of this module,
//! spending what the split bought for operations that are one command invocation rather than
//! a loop. So each verb is a future run to completion through [`crate::runtime::block_on`].
//! Nothing above this file knows there is a runtime, and — since #930 — neither does this
//! file: it once owned one in a field, and an owned runtime's `block_on` panics on a thread
//! that is already inside another, which the HTTP server's is.
//!
//! # Streaming, in one direction and not the other
//!
//! A PUT streams from disk, because a vector index runs to hundreds of megabytes and
//! buffering one to upload it would make the memory cost of storing an artifact proportional
//! to its size. That is possible only because `x-amz-content-sha256` is known before the body
//! is read — which a content-addressed store always knows, since naming the artifact *is*
//! computing its digest.
//!
//! A GET streams to a temporary file beside the destination and renames, so a reader never
//! finds a partial artifact under a name that asserts its contents.
//!
//! # No multipart
//!
//! A single PUT caps at 5 GiB, which is S3's limit and not a choice made here. Over that the
//! upload is refused with a message that says so rather than failing at the server with an
//! `EntityTooLarge` nobody can act on. Multipart is a second signing surface and a state
//! machine; RFC-0023 defers it and names the limit rather than discovering it.
//!
//! # Every verb gives up on silence, and none on size
//!
//! An artifact can be gigabytes, so no request here has a total that a working transfer could
//! reach. What ends one is [`IDLE`] without progress (#2696). A download's is reqwest's own
//! read timeout. An upload needs its own, in [`upload`], because reqwest's starts with the
//! request and only an answer resets it: it would end every `PUT` that took longer to send.
//!
//! # Every verb retries a transport failure
//!
//! S3 resets long-lived connections as a matter of course, and a corpus large enough to be
//! worth a vault is large enough that this happens during a push rather than between them.
//! All three verbs are idempotent — a HEAD, a GET into a temporary file, a PUT of bytes named
//! by their own digest — so an attempt that failed on the wire can simply be made again.
//! [`super::retry`] holds the schedule and the reason it is per request.
//!
//! # A store holds its clients, and a retry gets a new one
//!
//! Until #2716 each attempt built a client, so every request opened a connection and read the
//! operating system's root store. On macOS that reading took about 0.1 s, so it was nearly all of
//! what a push of many small artifacts cost.
//! A store now builds a client when a request first needs one, and later requests reuse its
//! connection. There are two, because an upload and a download need different limits: see
//! [`Way`]. A push that sends therefore uses two connections, one for each `HEAD` and one for
//! each `PUT`.
//!
//! An attempt that fails in a way worth repeating drops its client, and the pool with it
//! ([`S3Store::attempts`]). So a retry always opens a connection, as it did when nothing was
//! held (#830). A reset connection leaves the pool by itself, but whatever ended it may have
//! ended the others there. The same goes for a busy answer: a new connection may reach another
//! of the store's servers, and the pause before the retry costs more than the handshake.
//!
//! Each attempt also signs again, because a web identity's lease may have ended.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::io::{AsyncRead, ReadBuf};

use super::cas::ContentHash;
use super::config::VaultConfig;
use super::creds::Provider;
use super::drafts::{self, Area, Drafts, Found};
use super::retry::{self, Attempt, Failed, Fault};
use super::sigv4::{self, Signable, EMPTY_PAYLOAD_SHA256};
use super::store::Store;
use super::web_identity::element;
use crate::outbound::Limit;

/// The largest body a single `PUT` may carry. S3's limit, not ours.
pub const MAX_SINGLE_PUT: u64 = 5 * 1024 * 1024 * 1024;

/// How long the store may go without sending a byte or taking one. S3 answers in well under a
/// second; thirty allows for a slow S3-compatible server finishing a large object. Under
/// `serve` a request is made up to [`retry::ATTEMPTS`] times, so a store that never answers
/// costs a drafting `propose` about two minutes.
const IDLE: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The most one upload may take, however steadily it moves. A backstop behind [`IDLE`], which
/// is what ends a stalled one: [`MAX_SINGLE_PUT`] fits in it at half a megabit a second.
const UPLOAD_CEILING: Duration = Duration::from_secs(24 * 60 * 60);

/// Where an `s3://` url points.
#[derive(Debug, PartialEq, Eq)]
pub struct S3Location {
    pub bucket: String,
    /// May be empty, for a store rooted at the bucket.
    pub prefix: String,
}

/// Parse `s3://bucket[/prefix…]`.
pub fn parse_s3_url(url: &str) -> Result<S3Location> {
    let rest = url
        .strip_prefix("s3://")
        .context("not an s3:// url")?
        .trim_matches('/');
    let (bucket, prefix) = match rest.split_once('/') {
        Some((b, p)) => (b, p),
        None => (rest, ""),
    };
    if bucket.is_empty() {
        bail!("vault url {url:?} names no bucket — expected `s3://bucket/prefix`");
    }
    Ok(S3Location {
        bucket: bucket.to_string(),
        prefix: prefix.trim_matches('/').to_string(),
    })
}

/// Which way the bytes go, which decides what ends a request that has stalled.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// A `HEAD`, a `GET` or a listing. Ended by reqwest's read timeout, [`Limit::Idle`].
    Down,
    /// A `PUT`. Ended by [`S3Store::upload`]'s own check, with [`UPLOAD_CEILING`] behind it.
    Up,
}

/// The clients a store holds, each absent until a request needs it and after one has failed.
#[derive(Default)]
struct Clients {
    down: Mutex<Option<reqwest::Client>>,
    up: Mutex<Option<reqwest::Client>>,
}

impl Clients {
    fn of(&self, way: Way) -> MutexGuard<'_, Option<reqwest::Client>> {
        let held = match way {
            Way::Down => &self.down,
            Way::Up => &self.up,
        };
        // What the lock guards is a whole client or none, so a panic elsewhere spoils nothing.
        held.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub struct S3Store {
    location: S3Location,
    region: String,
    /// Scheme and authority, e.g. `https://s3.example.net`. Derived from `endpoint`, or from
    /// the region when the store is AWS itself.
    endpoint: String,
    path_style: bool,
    /// Asked per request, because a web identity's lease ends during a long push.
    creds: Provider,
    clients: Clients,
    /// [`IDLE`], injected so a test need not wait it out.
    idle: Duration,
    /// A clock, injected so the signing path is exercisable at a fixed time.
    now: fn() -> u64,
}

impl S3Store {
    pub fn new(vault: &str, cfg: &VaultConfig, env: &crate::env::Env) -> Result<Self> {
        let location = parse_s3_url(&cfg.url)?;
        let super::config::S3Place {
            region,
            endpoint,
            path_style,
        } = cfg.s3_place();
        let creds = super::creds::resolve(vault, env)?;
        Ok(Self {
            location,
            region,
            endpoint,
            path_style,
            creds,
            clients: Clients::default(),
            idle: IDLE,
            now: unix_now,
        })
    }

    /// The object key for an artifact, without a leading slash.
    fn key(&self, hash: &ContentHash) -> String {
        hash.key(&self.location.prefix)
    }

    /// The URL and the `Host` header for one key.
    ///
    /// Returned together because the signature covers `host` verbatim: a request sent to one
    /// authority and signed for another is rejected with no explanation of which half is
    /// wrong.
    fn target(&self, key: &str) -> Result<(String, String, String)> {
        let (scheme, authority) = super::config::split_endpoint(&self.endpoint)?;
        if self.path_style {
            let path = format!("/{}/{key}", self.location.bucket);
            Ok((
                format!("{scheme}://{authority}{path}"),
                authority.to_string(),
                path,
            ))
        } else {
            let host = format!("{}.{authority}", self.location.bucket);
            let path = format!("/{key}");
            Ok((format!("{scheme}://{host}{path}"), host, path))
        }
    }

    /// Everything a request needs, signed. Also what `--dry-run` renders.
    pub fn sign(
        &self,
        method: &str,
        hash: &ContentHash,
        payload_sha256: &str,
    ) -> Result<SignedRequest> {
        self.sign_key(method, &self.key(hash), "", payload_sha256)
    }

    /// [`Self::sign`] for any key, and for a canonical query where the request has one.
    fn sign_key(
        &self,
        method: &str,
        key: &str,
        query: &str,
        payload_sha256: &str,
    ) -> Result<SignedRequest> {
        let (mut url, host, path) = self.target(key)?;
        if !query.is_empty() {
            url = format!("{url}?{query}");
        }
        let creds = self.creds.credentials()?;
        let timestamp = crate::dates::amz_datetime((self.now)());
        let signable = Signable {
            method,
            host: &host,
            path: &path,
            query,
            payload_sha256,
            timestamp: &timestamp,
            region: &self.region,
            service: sigv4::S3_SERVICE,
        };
        Ok(SignedRequest {
            canonical_request: signable.canonical_request(&creds),
            headers: signable.headers_to_send(&creds),
            method: method.to_string(),
            url,
        })
    }

    /// The client for `way`: the one held, or a new one that is held from here.
    fn client(&self, way: Way) -> Result<reqwest::Client> {
        let mut held = self.clients.of(way);
        if let Some(client) = held.as_ref() {
            return Ok(client.clone());
        }
        let client = crate::outbound::client(crate::outbound::Options {
            user_agent: Some(concat!("yidam-vault/", env!("CARGO_PKG_VERSION"))),
            connect_timeout: CONNECT_TIMEOUT,
            limit: match way {
                Way::Down => Limit::Idle(self.idle),
                Way::Up => Limit::Total(UPLOAD_CEILING),
            },
            // A signature covers the host and the path, so a request sent on to another address
            // is one the store cannot accept.
            redirect: Some(reqwest::redirect::Policy::none()),
        })
        .context("building the HTTP client")?;
        *held = Some(client.clone());
        Ok(client)
    }

    /// Make one request, up to [`retry::ATTEMPTS`] times, each retry on a new connection.
    ///
    /// Every request of this store goes through here, so no verb can retry on the client that
    /// failed. The module header says why that matters.
    fn attempts<T>(
        &self,
        way: Way,
        mut attempt: impl FnMut(&reqwest::Client) -> Attempt<T>,
    ) -> Result<T> {
        retry::Policy::default().run(|| {
            let client = self.client(way)?;
            let tried = attempt(&client);
            if matches!(&tried, Err(f) if f.fault == Fault::Transient) {
                *self.clients.of(way) = None;
            }
            tried
        })
    }

    /// Send `size` bytes of `body` as one `PUT`, and check the answer.
    ///
    /// Fails once [`Self::idle`] passes with nothing taken and no answer. That is asked at each
    /// `idle` rather than timed from the last byte, so a stall is found within twice it.
    async fn upload(
        &self,
        client: &reqwest::Client,
        req: &SignedRequest,
        size: u64,
        body: impl AsyncRead + Send + Unpin + 'static,
    ) -> Attempt<()> {
        let taken = Arc::new(AtomicU64::new(0));
        let body = Counted {
            inner: body,
            taken: Arc::clone(&taken),
        };
        let mut r =
            client
                .put(&req.url)
                .header("content-length", size)
                .body(reqwest::Body::wrap_stream(
                    tokio_util::io::ReaderStream::new(body),
                ));
        for (k, v) in &req.headers {
            r = r.header(k, v);
        }
        let what = format!("PUT {}", req.url);
        let sending = async { check(send(r, &what).await?, &what).await };
        tokio::pin!(sending);
        let mut before = 0;
        loop {
            tokio::select! {
                answer = &mut sending => return answer.map(|_| ()),
                () = tokio::time::sleep(self.idle) => {
                    let now = taken.load(Ordering::Relaxed);
                    if now == before {
                        return Err(Failed::transient(anyhow::anyhow!(
                            "{what}: timed out after {now} of {size} bytes, with nothing taken \
                             and no answer for {:?}",
                            self.idle
                        )));
                    }
                    before = now;
                }
            }
        }
    }
}

/// A body that counts what the connection has taken of it.
struct Counted<R> {
    inner: R,
    taken: Arc<AtomicU64>,
}

impl<R: AsyncRead + Unpin> AsyncRead for Counted<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        let read = buf.filled().len() - before;
        self.taken.fetch_add(read as u64, Ordering::Relaxed);
        polled
    }
}

/// A request with its signature already computed.
pub struct SignedRequest {
    /// The exact string that was signed. `vault push --dry-run` prints this, because it is
    /// the only artifact of a signing bug a person can actually inspect.
    pub canonical_request: String,
    pub headers: Vec<(String, String)>,
    pub method: String,
    pub url: String,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Turn a non-success response into an error that says what the server actually said.
///
/// S3 reports failures as an XML body, and a bare status code sends a reader hunting. The
/// body is included verbatim and truncated, because it is the only place a `SignatureDoesNotMatch`
/// says which header it disagreed about.
///
/// A redirect is a failure too, as none is followed. S3 answers one for a bucket in a region
/// other than the endpoint's, with a `Location` or without, and names the region in a header.
async fn check(resp: reqwest::Response, what: &str) -> Attempt<reqwest::Response> {
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status();
    let fault = status_fault(status.as_u16());
    if status.is_redirection() {
        let region = bucket_region(resp.headers());
        if let Some(said) = crate::outbound::unfollowed(&resp) {
            return Err(Failed::of(
                fault,
                anyhow::anyhow!("{what} failed: {said}{region}"),
            ));
        }
        if !region.is_empty() {
            return Err(Failed::of(
                fault,
                anyhow::anyhow!("{what} failed: HTTP {status}{region}"),
            ));
        }
    }
    let body = resp.text().await.unwrap_or_default();
    let body = body.trim();
    let shown: String = body.chars().take(600).collect();
    Err(Failed::of(
        fault,
        anyhow::anyhow!(
            "{what} failed: HTTP {status}{}",
            if shown.is_empty() {
                String::new()
            } else {
                format!("\n  {shown}")
            }
        ),
    ))
}

/// The region S3 says a bucket is in, for the end of an error's first line, or nothing where it
/// did not say. On that line because `vault get` shows no other.
fn bucket_region(headers: &reqwest::header::HeaderMap) -> String {
    headers
        .get("x-amz-bucket-region")
        .and_then(|r| r.to_str().ok())
        .filter(|r| r.len() <= 32 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .map(|r| {
            format!(
                "; the store says the bucket is in region `{r}`, so set the vault's `region` to it, \
                 and `endpoint` to match where one is set"
            )
        })
        .unwrap_or_default()
}

/// Which HTTP statuses are the store being busy rather than the request being wrong.
///
/// 429 and 503 are S3's `SlowDown`, 500 its `InternalError`, and 408 a request it stopped
/// waiting for; 502 and 504 are whatever sits in front of it. A 403 or a 404 is an answer,
/// and asking again produces the same one.
fn status_fault(status: u16) -> Fault {
    match status {
        408 | 429 | 500 | 502 | 503 | 504 => Fault::Transient,
        _ => Fault::Permanent,
    }
}

/// Which `reqwest` failures are the connection and which are the answer.
///
/// Taken as the three predicates rather than the error itself because a `reqwest::Error`
/// cannot be constructed outside its crate: as booleans the decision is testable here, and
/// the reading of it at the call site is one line.
///
/// The default is transient, which is the opposite of [`Failed`]'s. It is the right way round
/// for this question: `send` fails when a request does not complete, and a request that does
/// not complete is overwhelmingly the wire. The three exceptions are the cases where it is
/// not — a client that would not build, a status the caller asked to be an error, a body that
/// would not decode — and none of those is repairable by sending it again.
fn send_fault(is_builder: bool, is_status: bool, is_decode: bool) -> Fault {
    match is_builder || is_status || is_decode {
        true => Fault::Permanent,
        false => Fault::Transient,
    }
}

/// Send a signed request, classifying a failure to complete it.
async fn send(r: reqwest::RequestBuilder, what: &str) -> Attempt<reqwest::Response> {
    r.send().await.map_err(|e| {
        let fault = send_fault(e.is_builder(), e.is_status(), e.is_decode());
        Failed::of(fault, anyhow::Error::new(e).context(what.to_string()))
    })
}

impl Store for S3Store {
    fn describe(&self) -> String {
        let prefix = if self.location.prefix.is_empty() {
            String::new()
        } else {
            format!("/{}", self.location.prefix)
        };
        format!("s3://{}{prefix}", self.location.bucket)
    }

    fn has(&self, hash: &ContentHash) -> Result<bool> {
        self.attempts(Way::Down, |client| {
            let req = self.sign("HEAD", hash, EMPTY_PAYLOAD_SHA256)?;
            crate::runtime::block_on(async {
                let mut r = client.head(&req.url);
                for (k, v) in &req.headers {
                    r = r.header(k, v);
                }
                let what = format!("HEAD {}", req.url);
                let resp = send(r, &what).await?;
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(false);
                }
                check(resp, &what).await?;
                Ok(true)
            })
        })
    }

    fn get(&self, hash: &ContentHash, dest: &Path) -> Result<()> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let tmp = temp_beside(dest, hash);
        // The partial file is cleaned up per attempt rather than per call, so the invariant
        // the module header states — a reader never finds a partial artifact — holds between
        // two attempts as well as after the last one.
        self.attempts(Way::Down, |client| {
            let req = self.sign("GET", hash, EMPTY_PAYLOAD_SHA256)?;
            let attempt =
                crate::runtime::block_on(async {
                    let mut r = client.get(&req.url);
                    for (k, v) in &req.headers {
                        r = r.header(k, v);
                    }
                    let what = format!("GET {}", req.url);
                    let resp = send(r, &what).await?;
                    let mut resp = check(resp, &what).await?;
                    // Streamed rather than `bytes()`: the whole point of a vault is that it holds
                    // things too big to want in memory.
                    let mut file = std::fs::File::create(&tmp)
                        .with_context(|| format!("creating {}", tmp.display()))?;
                    // A body that stops arriving is the same fault as a request that never left.
                    while let Some(chunk) = resp.chunk().await.map_err(|e| {
                        Failed::transient(anyhow::Error::new(e).context(what.clone()))
                    })? {
                        use std::io::Write;
                        file.write_all(&chunk)
                            .with_context(|| format!("writing {}", tmp.display()))?;
                    }
                    file.sync_all().ok();
                    Ok(())
                });
            if attempt.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            attempt
        })?;
        std::fs::rename(&tmp, dest)
            .with_context(|| format!("moving {} into place at {}", tmp.display(), dest.display()))
    }

    fn explain_put(&self, hash: &ContentHash) -> Option<String> {
        self.sign("PUT", hash, hash.as_str())
            .ok()
            .map(|r| format!("{} {}\n\n{}", r.method, r.url, r.canonical_request))
    }

    fn put(&self, hash: &ContentHash, src: &Path) -> Result<()> {
        let size = std::fs::metadata(src)
            .with_context(|| format!("reading {}", src.display()))?
            .len();
        if size > MAX_SINGLE_PUT {
            bail!(
                "{} is {size} bytes, and a single PUT caps at {MAX_SINGLE_PUT}.\n  \
                 Multipart upload is specified in RFC-0023 and not built. Refused here rather \
                 than at the server, which reports this as `EntityTooLarge` after the upload.",
                src.display()
            );
        }
        self.attempts(Way::Up, |client| {
            // The payload hash is the artifact's own name, which is the property that makes a
            // streamed body signable at all — see the module header. It is also what makes a
            // retry safe: the same digest is the same key holding the same bytes.
            let req = self.sign("PUT", hash, hash.as_str())?;
            crate::runtime::block_on(async {
                let file = tokio::fs::File::open(src)
                    .await
                    .with_context(|| format!("opening {}", src.display()))?;
                self.upload(client, &req, size, file).await
            })
        })
    }

    fn drafts(&self) -> &dyn Drafts {
        self
    }
}

impl S3Store {
    /// The key prefix of one half of the drafts area, ending in `/`.
    fn drafts_prefix(&self, area: Area) -> String {
        let base = match self.location.prefix.as_str() {
            "" => String::new(),
            p => format!("{p}/"),
        };
        format!("{base}{}/{}/", drafts::ROOT, area.dir())
    }

    /// The canonical query of one page of a listing: its keys sorted, every value encoded.
    fn list_query(prefix: &str, after: Option<&str>) -> String {
        let token = after
            .map(|t| format!("continuation-token={}&", sigv4::uri_encode(t)))
            .unwrap_or_default();
        format!("{token}list-type=2&prefix={}", sigv4::uri_encode(prefix))
    }

    /// Send a request that has no body and read the answer's, up to `max` bytes. `None` for a
    /// 404, and `Err` in the inner result where the body passed `max`.
    fn fetch(
        &self,
        key: &str,
        query: &str,
        max: u64,
    ) -> Result<Option<std::result::Result<Vec<u8>, ()>>> {
        self.attempts(Way::Down, |client| {
            let req = self.sign_key("GET", key, query, EMPTY_PAYLOAD_SHA256)?;
            crate::runtime::block_on(async {
                let mut r = client.get(&req.url);
                for (k, v) in &req.headers {
                    r = r.header(k, v);
                }
                let what = format!("GET {}", req.url);
                let resp = send(r, &what).await?;
                if resp.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                let mut resp = check(resp, &what).await?;
                let mut body = Vec::new();
                while let Some(chunk) = resp
                    .chunk()
                    .await
                    .map_err(|e| Failed::transient(anyhow::Error::new(e).context(what.clone())))?
                {
                    if (body.len() + chunk.len()) as u64 > max {
                        return Ok(Some(Err(())));
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(Some(Ok(body)))
            })
        })
    }
}

/// The most a page of a listing may be. A thousand keys, which is a page, is well under it.
const MAX_LISTING: u64 = 16 * 1024 * 1024;

/// One page of `ListObjectsV2`: the names under `prefix`, and the token for the next page.
fn listed(xml: &str, prefix: &str) -> Result<(Vec<String>, Option<String>)> {
    let names = xml
        .split("<Contents>")
        .skip(1)
        .filter_map(|c| element(c, "Key"))
        .filter_map(|k| k.strip_prefix(prefix).map(str::to_string))
        .filter(|n| !n.is_empty() && !n.contains('/'))
        .collect();
    let next = match element(xml, "IsTruncated").as_deref() {
        Some("true") => Some(element(xml, "NextContinuationToken").context(
            "the store cut its listing short and gave no token to continue it, so what is \
             there is not known",
        )?),
        _ => None,
    };
    Ok((names, next))
}

impl S3Store {
    /// Every name directly under `dir` that starts with `start`, asked page by page.
    fn names(&self, dir: &str, start: &str) -> Result<Vec<String>> {
        let prefix = format!("{dir}{start}");
        let mut names = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let query = Self::list_query(&prefix, after.as_deref());
            let body = match self.fetch("", &query, MAX_LISTING)? {
                Some(Ok(body)) => body,
                Some(Err(())) => bail!("{}'s listing is over {MAX_LISTING} bytes", self.describe()),
                None => bail!("{} names a bucket that does not exist", self.describe()),
            };
            let (page, next) = listed(&String::from_utf8_lossy(&body), dir)?;
            names.extend(page);
            match next {
                Some(token) => after = Some(token),
                None => break,
            }
        }
        names.sort();
        Ok(names)
    }
}

impl Drafts for S3Store {
    fn list(&self, area: Area) -> Result<Vec<String>> {
        self.names(&self.drafts_prefix(area), "")
    }

    fn read(&self, area: Area, name: &str, max: u64) -> Result<Found> {
        let dir = self.drafts_prefix(area);
        // Asked of the listing, and not of a 404. S3 answers 403 for a missing key where the
        // caller may list only some of the bucket, and a 403 is also a key that has expired.
        if !self.names(&dir, name)?.iter().any(|n| n == name) {
            return Ok(Found::Absent);
        }
        let key = format!("{dir}{name}");
        Ok(match self.fetch(&key, "", max)? {
            None => Found::Absent,
            Some(Ok(bytes)) => Found::Bytes(bytes),
            Some(Err(())) => drafts::too_large(name, max),
        })
    }

    fn write(&self, area: Area, name: &str, bytes: &[u8]) -> Result<()> {
        let key = format!("{}{name}", self.drafts_prefix(area));
        let payload = crate::deps::sha256_hex(bytes);
        self.attempts(Way::Up, |client| {
            let req = self.sign_key("PUT", &key, "", &payload)?;
            let body = std::io::Cursor::new(bytes.to_vec());
            crate::runtime::block_on(self.upload(client, &req, bytes.len() as u64, body))
        })
    }
}

fn temp_beside(dest: &Path, hash: &ContentHash) -> PathBuf {
    let dir = dest.parent().unwrap_or(Path::new("."));
    dir.join(format!(".{}.{}.part", hash.as_str(), std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run `f` on its own thread and fail, rather than hang, when it has not returned in 30 s.
    fn bounded<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(Duration::from_secs(30))
            .expect("a request to a silent store ends")
    }

    /// A store that accepts the connection and never answers ends each verb with a timeout
    /// (#2696). Before, every one of these waited for ever.
    #[test]
    fn a_store_that_never_answers_ends_every_verb() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", silent.local_addr().unwrap());
        type Verb = fn(&S3Store, &Path) -> Result<()>;
        let verbs: [(&str, Verb); 5] = [
            ("has", |s, _| s.has(&hash()).map(|_| ())),
            ("get", |s, d| s.get(&hash(), &d.join("got"))),
            ("put", |s, d| {
                std::fs::write(d.join("x"), b"x")?;
                s.put(&hash(), &d.join("x"))
            }),
            ("list", |s, _| s.list(Area::Incoming).map(|_| ())),
            ("write", |s, _| Drafts::write(s, Area::Incoming, "x", b"x")),
        ];
        let running: Vec<_> = verbs
            .into_iter()
            .map(|(name, verb)| {
                let endpoint = endpoint.clone();
                let run = move || {
                    let mut s = store("s3://bucket", Some(&endpoint), None);
                    s.idle = Duration::from_millis(100);
                    let dir = tempfile::tempdir().unwrap();
                    verb(&s, dir.path()).unwrap_err()
                };
                (name, std::thread::spawn(move || bounded(run)))
            })
            .collect();
        for (name, thread) in running {
            let e = format!("{:#}", thread.join().unwrap());
            assert!(e.contains("timed out"), "{name}: {e}");
        }
    }

    /// Each verb takes a redirect as its answer, asks once, and names the origin it points at.
    /// `has` in particular does not read one as an artifact that is not there.
    #[test]
    fn no_verb_follows_a_redirect() {
        use crate::outbound::listening::{listen, ok, redirect};
        type Verb = fn(&S3Store, &Path) -> Result<()>;
        // An upload's body is a stream, which no client can send twice, so a redirect that asks
        // for a `GET` is the one it could be sent on by.
        let verbs: [(&str, u16, Verb); 6] = [
            ("has", 307, |s, _| s.has(&hash()).map(|_| ())),
            ("get", 307, |s, d| s.get(&hash(), &d.join("got"))),
            ("get", 301, |s, d| s.get(&hash(), &d.join("got"))),
            ("put", 303, |s, d| {
                std::fs::write(d.join("x"), b"x")?;
                s.put(&hash(), &d.join("x"))
            }),
            ("list", 307, |s, _| s.list(Area::Incoming).map(|_| ())),
            ("write", 303, |s, _| {
                Drafts::write(s, Area::Incoming, "x", b"x")
            }),
        ];
        let mut wrong = Vec::new();
        for (name, status, verb) in verbs {
            let other = listen(|_| ok(""));
            let to = other.origin.clone();
            let asked = listen(move |_| {
                redirect(status, &format!("{to}/x?a=b")).replacen(
                    "\r\n",
                    "\r\nx-amz-bucket-region: eu-west-1\r\n",
                    1,
                )
            });
            let mut s = store("s3://bucket", Some(&asked.origin), None);
            s.creds = sigv4::Credentials {
                access_key_id: "AKIDEXAMPLE".into(),
                secret_access_key: "secret".into(),
                session_token: Some("SESSION".into()),
            }
            .into();
            let dir = tempfile::tempdir().unwrap();
            let got = verb(&s, dir.path());
            let said = got.map_or_else(|e| format!("{e:#}"), |()| "no error".into());
            let named = said.contains(&format!("a redirect to {}, which", other.origin))
                && said.contains(&asked.origin)
                && said.contains("in region `eu-west-1`")
                && !said.contains("SESSION");
            if !named || !other.seen().is_empty() || asked.seen().len() != 1 {
                wrong.push(format!(
                    "{name} {status}: {said}\nasked: {:?}\nother: {:?}",
                    asked.seen(),
                    other.seen()
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    }

    /// S3's 301 for a bucket in another region carries no `Location`, and a `HEAD` has no body.
    #[test]
    fn a_redirect_with_no_location_names_the_region() {
        let asked = crate::outbound::listening::listen(|_| {
            "HTTP/1.1 301 Moved Permanently\r\nx-amz-bucket-region: eu-west-1\r\n\
             content-length: 0\r\nconnection: close\r\n\r\n"
                .to_string()
        });
        let s = store("s3://bucket", Some(&asked.origin), None);
        let e = s.has(&hash()).unwrap_err().to_string();
        assert!(e.contains("HTTP 301"), "{e}");
        assert!(e.contains("in region `eu-west-1`"), "{e}");
    }

    /// An upload that keeps moving outlasts the silence allowed, on its first attempt. reqwest's
    /// own read timeout would end it: that clock runs from the start of the request.
    #[test]
    fn an_upload_longer_than_the_silence_allowed_completes() {
        use std::io::{Read, Write};
        const SIZE: usize = 8 * 1024 * 1024;
        let idle = Duration::from_secs(1);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        // Takes a sixteenth of the body at a time, over about two and a half times `idle`.
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut part = vec![0u8; SIZE / 16];
            for _ in 0..16 {
                std::thread::sleep(idle * 5 / 32);
                sock.read_exact(&mut part).unwrap();
            }
            // The head came out of the first part, so its length is still to be read.
            sock.set_read_timeout(Some(Duration::from_millis(200)))
                .unwrap();
            while sock.read(&mut part).is_ok_and(|n| n > 0) {}
            sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
                .unwrap();
            // One connection is all that is answered: a second attempt finds nobody.
        });
        let took = bounded(move || {
            let mut s = store("s3://bucket", Some(&endpoint), None);
            s.idle = idle;
            let started = std::time::Instant::now();
            Drafts::write(&s, Area::Incoming, "x", &vec![0u8; SIZE]).unwrap();
            started.elapsed()
        });
        assert!(
            took > idle * 2,
            "the upload was too quick to show it: {took:?}"
        );
    }

    /// A store that keeps its connections open, as S3 does. It records each request it was sent
    /// as the number of the connection it came on and its method.
    struct Kept {
        endpoint: String,
        seen: Arc<Mutex<Vec<(usize, String)>>>,
    }

    impl Kept {
        fn seen(&self) -> Vec<(usize, String)> {
            self.seen.lock().unwrap().clone()
        }

        fn connections(&self) -> std::collections::BTreeSet<usize> {
            self.seen().into_iter().map(|(on, _)| on).collect()
        }
    }

    /// What [`keep`] does with a request.
    enum Say {
        /// Answer with this status and no body.
        Status(&'static str),
        /// Close with the request unread, which resets the connection.
        Reset,
    }

    /// Listen until the test process ends. `say` is given how many requests came before.
    fn keep(say: impl Fn(usize) -> Say + Send + Sync + 'static) -> Kept {
        use std::io::Write as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let say = Arc::new(say);
        std::thread::spawn(move || {
            for (on, sock) in listener.incoming().enumerate() {
                let mut sock = sock.unwrap();
                let (record, say) = (Arc::clone(&record), Arc::clone(&say));
                std::thread::spawn(move || {
                    let mut first = [0u8; 4];
                    while sock.peek(&mut first).is_ok_and(|n| n > 0) {
                        let method = String::from_utf8_lossy(&first).trim().to_string();
                        let before = {
                            let mut record = record.lock().unwrap();
                            record.push((on, method));
                            record.len() - 1
                        };
                        let Say::Status(status) = say(before) else {
                            return;
                        };
                        crate::outbound::listening::read_request(&mut sock);
                        let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
                        if sock.write_all(answer.as_bytes()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Kept { endpoint, seen }
    }

    /// What `vault push` asks of a store that holds none of its artifacts: a `HEAD` and a `PUT`
    /// each. The requests share a connection for each direction (#2716); before, each had one.
    #[test]
    fn a_push_of_many_small_artifacts_reuses_its_connections() {
        const ARTIFACTS: usize = 50;
        let kept = keep(|before| match before % 2 {
            0 => Say::Status("404 Not Found"),
            _ => Say::Status("200 OK"),
        });
        let endpoint = kept.endpoint.clone();
        bounded(move || {
            let s = store("s3://bucket", Some(&endpoint), None);
            let dir = tempfile::tempdir().unwrap();
            for n in 0..ARTIFACTS {
                let bytes = n.to_string();
                let hash = ContentHash::parse(&crate::deps::sha256_hex(bytes.as_bytes())).unwrap();
                let src = dir.path().join(&bytes);
                std::fs::write(&src, &bytes).unwrap();
                assert!(!s.has(&hash).unwrap());
                s.put(&hash, &src).unwrap();
            }
        });
        assert_eq!(kept.seen().len(), ARTIFACTS * 2);
        // Two, and room for a few more: hyper returns a connection to its pool from another
        // task, so a request sent at once can find the pool empty and open one.
        let opened = kept.connections().len();
        assert!((2..=6).contains(&opened), "{opened} connections");
    }

    /// The second of three requests fails, and is made again on a connection not used before.
    /// The third shares the retry's. A `503` is the harder case: its connection still works and
    /// would be used again if the client were kept.
    #[test]
    fn a_retry_opens_a_new_connection_and_the_next_request_reuses_it() {
        type Verb = fn(&S3Store) -> Result<()>;
        let verbs: [(&str, Verb); 2] = [
            ("HEAD", |s| s.has(&hash()).map(|_| ())),
            ("PUT", |s| Drafts::write(s, Area::Incoming, "x", b"x")),
        ];
        for (method, verb) in verbs {
            for reset in [true, false] {
                let kept = keep(move |before| match (before, reset) {
                    (1, true) => Say::Reset,
                    (1, false) => Say::Status("503 Slow Down"),
                    _ => Say::Status("200 OK"),
                });
                let endpoint = kept.endpoint.clone();
                bounded(move || {
                    let s = store("s3://bucket", Some(&endpoint), None);
                    for _ in 0..3 {
                        verb(&s).unwrap();
                        // Long enough for hyper to have put the connection back in its pool.
                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
                let on = |n: usize| (n, method.to_string());
                assert_eq!(
                    kept.seen(),
                    [on(0), on(0), on(1), on(1)],
                    "{method}, reset: {reset}"
                );
            }
        }
    }

    /// A listing is signed over its query, so the keys are sorted and `/` is encoded.
    #[test]
    fn a_listing_names_its_prefix_in_a_canonical_query() {
        let s = store("s3://bucket/yidam", Some("http://localhost:9000"), None);
        let prefix = s.drafts_prefix(Area::Incoming);
        assert_eq!(prefix, "yidam/drafts/incoming/");
        let q = S3Store::list_query(&prefix, Some("a/b="));
        assert_eq!(
            q,
            "continuation-token=a%2Fb%3D&list-type=2&prefix=yidam%2Fdrafts%2Fincoming%2F"
        );
        let r = s.sign_key("GET", "", &q, EMPTY_PAYLOAD_SHA256).unwrap();
        assert_eq!(r.url, format!("http://localhost:9000/bucket/?{q}"));
        assert!(
            r.canonical_request
                .starts_with(&format!("GET\n/bucket/\n{q}\n")),
            "{}",
            r.canonical_request
        );
        let root = store("s3://bucket", None, None);
        assert_eq!(root.drafts_prefix(Area::Settled), "drafts/settled/");
        // The bucket in the host, where the canonical path is `/` and not nothing.
        let r = root
            .sign_key("GET", "", "q=1", EMPTY_PAYLOAD_SHA256)
            .unwrap();
        assert_eq!(r.url, "https://bucket.s3.us-east-1.amazonaws.com/?q=1");
        assert!(r.canonical_request.starts_with("GET\n/\nq=1\n"));
    }

    /// The drafts area over HTTP, against a bucket that answers as S3 does for a key that may
    /// list `drafts/` and no more: a page holds one key, and a missing object is a 403.
    #[test]
    fn a_draft_is_written_listed_and_read_over_http() {
        use std::collections::BTreeMap;
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut held: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                let (head, body) = loop {
                    let n = sock.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") else {
                        assert_ne!(n, 0, "the client hung up");
                        continue;
                    };
                    let head = String::from_utf8_lossy(&got[..at]).to_string();
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if got.len() >= at + 4 + len {
                        break (head, got[at + 4..].to_vec());
                    }
                };
                assert!(head.to_ascii_lowercase().contains("authorization: aws4"));
                let mut line = head.split_whitespace();
                let (method, target) = (line.next().unwrap(), line.next().unwrap());
                let (status, answer) = match (method, target.split_once('?')) {
                    ("PUT", None) => {
                        held.insert(target.to_string(), body);
                        ("200 OK", Vec::new())
                    }
                    ("GET", Some(("/bucket/", query))) => {
                        let query = query.replace("%2F", "/");
                        let arg = |k: &str| {
                            query
                                .split('&')
                                .find_map(|p| p.strip_prefix(&format!("{k}=")))
                                .map(str::to_string)
                        };
                        let prefix = arg("prefix").unwrap();
                        let after = arg("continuation-token").unwrap_or_default();
                        let keys: Vec<&str> = held
                            .keys()
                            .filter_map(|k| k.strip_prefix("/bucket/"))
                            .filter(|k| k.starts_with(&prefix) && *k > after.as_str())
                            .collect();
                        let page = keys.first().map_or(String::new(), |k| {
                            format!("<Contents><Key>{k}</Key></Contents>")
                        });
                        let more = match keys.len() > 1 {
                            true => format!(
                                "<IsTruncated>true</IsTruncated>\
                                 <NextContinuationToken>{}</NextContinuationToken>",
                                keys[0]
                            ),
                            false => "<IsTruncated>false</IsTruncated>".to_string(),
                        };
                        ("200 OK", format!("<R>{page}{more}</R>").into_bytes())
                    }
                    _ => match held.get(target) {
                        Some(b) => ("200 OK", b.clone()),
                        None => ("403 Forbidden", b"<Error/>".to_vec()),
                    },
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    answer.len()
                );
                sock.write_all(head.as_bytes()).unwrap();
                sock.write_all(&answer).unwrap();
            }
        });

        let s = store("s3://bucket/y", Some(&endpoint), None);
        assert!(s.list(Area::Incoming).unwrap().is_empty());
        s.write(Area::Incoming, "b.json", b"two").unwrap();
        s.write(Area::Incoming, "a.json", b"one").unwrap();
        s.write(Area::Settled, "a.json", b"done").unwrap();
        assert_eq!(s.list(Area::Incoming).unwrap(), ["a.json", "b.json"]);
        let read = |name: &str, max| s.read(Area::Incoming, name, max).unwrap();
        assert_eq!(read("a.json", 3), Found::Bytes(b"one".to_vec()));
        assert!(matches!(read("a.json", 2), Found::Unreadable(_)));
        assert_eq!(read("c.json", 3), Found::Absent, "a 403 is not an answer");
        assert_eq!(read("a.js", 3), Found::Absent, "a prefix is not a name");
    }

    #[test]
    fn a_listing_is_read_by_page_and_a_cut_one_with_no_token_is_an_error() {
        let page = |tail: &str| {
            format!(
                "<ListBucketResult><Prefix>drafts/incoming/</Prefix>\
                 <Contents><Key>drafts/incoming/a.json</Key></Contents>\
                 <Contents><Key>drafts/incoming/deep/b.json</Key></Contents>\
                 <Contents><Key>drafts/incoming/c.json</Key></Contents>{tail}</ListBucketResult>"
            )
        };
        let prefix = "drafts/incoming/";
        let whole = page("<IsTruncated>false</IsTruncated>");
        let names = vec!["a.json".to_string(), "c.json".to_string()];
        assert_eq!(listed(&whole, prefix).unwrap(), (names.clone(), None));
        let cut = page(
            "<IsTruncated>true</IsTruncated><NextContinuationToken>t&amp;1</NextContinuationToken>",
        );
        assert_eq!(listed(&cut, prefix).unwrap(), (names, Some("t&1".into())));
        assert!(listed(&page("<IsTruncated>true</IsTruncated>"), prefix).is_err());
    }

    fn cfg(url: &str, endpoint: Option<&str>, path_style: Option<bool>) -> VaultConfig {
        VaultConfig {
            url: url.to_string(),
            audience: Some("tests".into()),
            holds: None,
            region: Some("us-east-1".into()),
            endpoint: endpoint.map(str::to_string),
            path_style,
        }
    }

    fn store(url: &str, endpoint: Option<&str>, path_style: Option<bool>) -> S3Store {
        let c = cfg(url, endpoint, path_style);
        let location = parse_s3_url(&c.url).unwrap();
        S3Store {
            location,
            region: "us-east-1".into(),
            endpoint: c
                .endpoint
                .clone()
                .unwrap_or_else(|| "https://s3.us-east-1.amazonaws.com".into()),
            path_style: c.path_style.unwrap_or(c.endpoint.is_some()),
            creds: sigv4::Credentials {
                access_key_id: "AKIDEXAMPLE".into(),
                secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
                session_token: None,
            }
            .into(),
            clients: Clients::default(),
            idle: IDLE,
            // A fixed clock, so a signature is a function of its inputs and a golden can pin
            // the canonical request. 2015-08-30T12:36:00Z.
            now: || 1440938160,
        }
    }

    fn hash() -> ContentHash {
        ContentHash::parse("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            .unwrap()
    }

    #[test]
    fn an_s3_url_splits_into_a_bucket_and_a_prefix() {
        assert_eq!(
            parse_s3_url("s3://corpus-artifacts/yidam").unwrap(),
            S3Location {
                bucket: "corpus-artifacts".into(),
                prefix: "yidam".into()
            }
        );
        assert_eq!(
            parse_s3_url("s3://bucket").unwrap(),
            S3Location {
                bucket: "bucket".into(),
                prefix: String::new()
            }
        );
        assert_eq!(
            parse_s3_url("s3://bucket/a/b/").unwrap().prefix,
            "a/b".to_string()
        );
        assert!(parse_s3_url("s3://").is_err());
    }

    /// Path style puts the bucket in the path and signs the endpoint's host; virtual style
    /// puts it in the host and signs *that*. Getting the pair out of step is the classic S3
    /// signing bug and the server reports it only as a bad signature.
    #[test]
    fn addressing_style_moves_the_bucket_between_host_and_path_consistently() {
        let s = store("s3://bucket/pre", Some("https://minio.local:9000"), None);
        let req = s.sign("GET", &hash(), EMPTY_PAYLOAD_SHA256).unwrap();
        assert!(req
            .url
            .starts_with("https://minio.local:9000/bucket/pre/sha256/ba/"));
        assert!(
            req.canonical_request.contains("host:minio.local:9000"),
            "{}",
            req.canonical_request
        );
        assert!(req
            .canonical_request
            .contains("/bucket/pre/sha256/ba/ba7816bf"));

        let s = store("s3://bucket/pre", None, None);
        let req = s.sign("GET", &hash(), EMPTY_PAYLOAD_SHA256).unwrap();
        assert!(req
            .url
            .starts_with("https://bucket.s3.us-east-1.amazonaws.com/pre/sha256/ba/"));
        assert!(
            req.canonical_request
                .contains("host:bucket.s3.us-east-1.amazonaws.com"),
            "{}",
            req.canonical_request
        );
    }

    /// A custom endpoint means MinIO, Ceph or R2 far more often than not, and all three want
    /// path style. AWS itself gets virtual-host. An explicit setting beats both.
    #[test]
    fn path_style_defaults_to_whether_an_endpoint_was_named() {
        assert!(store("s3://b", Some("https://h"), None).path_style);
        assert!(!store("s3://b", None, None).path_style);
        assert!(!store("s3://b", Some("https://h"), Some(false)).path_style);
    }

    /// A PUT signs the artifact's own digest as its payload hash. That is what lets the body
    /// stream from disk, and it is the property the whole design turns on.
    #[test]
    fn a_put_signs_the_artifacts_digest_and_a_get_signs_the_empty_body() {
        let s = store("s3://b/p", Some("https://h"), None);
        let put = s.sign("PUT", &hash(), hash().as_str()).unwrap();
        assert!(put
            .canonical_request
            .contains(&format!("x-amz-content-sha256:{}", hash())));
        assert!(put.canonical_request.starts_with("PUT\n"));

        let get = s.sign("GET", &hash(), EMPTY_PAYLOAD_SHA256).unwrap();
        assert!(get
            .canonical_request
            .contains(&format!("x-amz-content-sha256:{EMPTY_PAYLOAD_SHA256}")));
    }

    /// Every header that was signed is handed to the sender. A signature covering a header
    /// the request omits is rejected with no indication of which one.
    #[test]
    fn the_signed_request_carries_authorization_and_every_signed_header() {
        let s = store("s3://b/p", Some("https://h"), None);
        let req = s.sign("GET", &hash(), EMPTY_PAYLOAD_SHA256).unwrap();
        let names: Vec<&str> = req.headers.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"authorization"));
        assert!(names.contains(&"host"));
        assert!(names.contains(&"x-amz-date"));
        assert!(names.contains(&"x-amz-content-sha256"));
    }

    #[test]
    fn an_endpoint_without_a_scheme_is_refused_rather_than_guessed_at() {
        let mut s = store("s3://b", Some("https://h"), None);
        s.endpoint = "minio.local:9000".into();
        let err = s
            .sign("GET", &hash(), EMPTY_PAYLOAD_SHA256)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(err.contains("no scheme"), "{err}");
    }

    #[test]
    fn describe_names_the_bucket_and_prefix_and_never_a_credential() {
        let s = store("s3://bucket/pre", Some("https://h"), None);
        assert_eq!(s.describe(), "s3://bucket/pre");
        assert!(!s.describe().contains("AKIDEXAMPLE"));
        assert_eq!(store("s3://bucket", None, None).describe(), "s3://bucket");
    }

    #[test]
    fn a_busy_store_is_asked_again_and_a_refusal_is_not() {
        for busy in [408, 429, 500, 502, 503, 504] {
            assert_eq!(status_fault(busy), Fault::Transient, "HTTP {busy}");
        }
        // 403 is the signing failure this store is most likely to hit, and the one where a
        // retry is worst: three identical rejections before the same message.
        for answered in [301, 400, 403, 404, 405, 409, 412, 501] {
            assert_eq!(status_fault(answered), Fault::Permanent, "HTTP {answered}");
        }
    }

    #[test]
    fn a_request_that_did_not_complete_is_the_wire_unless_it_is_not() {
        assert_eq!(send_fault(false, false, false), Fault::Transient);
        assert_eq!(send_fault(true, false, false), Fault::Permanent);
        assert_eq!(send_fault(false, true, false), Fault::Permanent);
        assert_eq!(send_fault(false, false, true), Fault::Permanent);
    }
}
