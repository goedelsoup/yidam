//! `serve --http --oauth <file>`: an OAuth 2.1 **resource server**, and never an authorization
//! server (#427).
//!
//! # The decision this implements (2026-09-18)
//!
//! The deployer's identity provider, or an MCP-aware gateway, issues every token. This module
//! verifies them. **yidam never issues a token and never holds a credential**: there is no
//! `/authorize`, no `/token`, no `/register` and no signing key here, and writing them was
//! declined rather than deferred. What a resource server owes is three things, and each is
//! here:
//!
//! 1. **RFC 9728 Protected Resource Metadata**, so a client that got a `401` can find the
//!    authorization server — [`Settings::metadata`].
//! 2. **A `401` that points at it**: `WWW-Authenticate: Bearer resource_metadata="…"` —
//!    [`Settings::challenge`].
//! 3. **Audience validation.** The MCP authorization spec: servers *"MUST validate that access
//!    tokens were issued specifically for them"* and *"MUST NOT accept or transit any other
//!    tokens"*. So `aud` is exact-matched against [`Settings::resource`], and a static token is
//!    refused at startup beside this ([`super::http::Auth`]).
//!
//! # Why a subject and not merely a token
//!
//! A shared secret answers *who may connect*. RFC-0029 §2.2 asks a different question — *what
//! identity reaches `propose`* — and only a verified `sub` mapped onto a committer in
//! `[serve.oauth.authors]` answers it. That is why `static_headers` was declined on the record:
//! it looks like authentication and yields no subject.
//!
//! # Hand-rolled on `ring`, on the lander's precedent
//!
//! `cmd/cluster/github_app.rs` signs an RS256 JWT with `ring` directly. Verifying is the same
//! size: split a compact JWS, check the header's `alg` against an allowlist, verify, read five
//! claims. A JWT crate would add packages to the audited set to do what fits on this page, and
//! the allowlist is the part such crates have historically got wrong (`alg: none`, HS256 with a
//! public key as the secret).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::stderr::log_line;

/// Where RFC 9728 puts the document, relative to the resource's origin.
pub(crate) const METADATA_PATH: &str = "/.well-known/oauth-protected-resource";

/// The shortest interval between two key-set fetches that an unknown `kid` may cause. A
/// caller can send any `kid` it likes, so without this every request could be made to cost
/// an outbound fetch.
const REFETCH_INTERVAL: Duration = Duration::from_secs(60);

/// The longest a key set is used before the server asks for it again (#3016), so the longest a key
/// the issuer withdrew stays accepted while the issuer answers. It is the age of a set whose
/// `Cache-Control` states none, and the ceiling for one that states a longer one.
///
/// An hour is what GitHub Actions and Buildkite publish. Of the other key sets read on 2026-12-28,
/// some state between 5 hours and 7 days, which is a long time to accept a withdrawn key.
const MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// The vendor's budget for a discovery or token endpoint is ten seconds; a key-set fetch that
/// takes longer is an outage, and the request that caused it should hear 401, not hang.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// A signature algorithm this server will verify. Asymmetric only: an `HS*` token is signed
/// with a secret the server would have to hold, and this server holds none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub(crate) enum Alg {
    RS256,
    ES256,
}

impl Alg {
    fn from_header(alg: &str) -> Option<Self> {
        match alg {
            "RS256" => Some(Self::RS256),
            "ES256" => Some(Self::ES256),
            _ => None,
        }
    }
}

/// The `--oauth <file>`: the deployment's half, which a corpus cannot carry.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    /// The canonical URI of this MCP server, exactly as clients reach it — the value tokens
    /// must carry in `aud`, and RFC 9728's `resource`. Configured, never derived from `--bind`
    /// or a `Host` header: behind a proxy neither is what the client was told.
    pub(crate) resource: String,
    /// The issuer URLs RFC 9728 advertises. Configured, never discovered.
    pub(crate) authorization_servers: Vec<String>,
    /// The `iss` a token must carry. One of `authorization_servers`.
    pub(crate) issuer: String,
    /// Where the issuer publishes its signing keys.
    pub(crate) jwks_uri: String,
    /// Which signature algorithms are accepted.
    #[serde(default = "default_algorithms")]
    pub(crate) algorithms: Vec<Alg>,
    /// Advertised in the metadata document, and not enforced: which scope licenses which tool
    /// is a question nobody has asked yet.
    #[serde(default)]
    pub(crate) scopes_supported: Vec<String>,
    /// Clock skew allowed on `exp` and `nbf`, in seconds.
    #[serde(default = "default_leeway")]
    pub(crate) leeway_secs: u64,
}

fn default_algorithms() -> Vec<Alg> {
    vec![Alg::RS256, Alg::ES256]
}

fn default_leeway() -> u64 {
    60
}

/// Whether a URL's host is a loopback address, the one place plain `http` is allowed — a key
/// set fetched over plain HTTP from anywhere else is a key set anyone on the path can replace.
fn loopback_http(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // The host is what follows an `@`, and no address here needs a username.
    if authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.rsplit_once(':').map_or(authority, |(h, _)| h),
    };
    host.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

fn secure(url: &str) -> bool {
    url.starts_with("https://") || loopback_http(url)
}

/// `scheme://authority` of a URL, which is where RFC 9728's well-known path hangs.
fn origin(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    (!scheme.is_empty() && end > 0).then(|| &url[..scheme.len() + 3 + end])
}

impl Settings {
    /// Read and check the file. Every refusal names the field, before the server binds.
    ///
    /// The file is the deployment's and has no pin of its own. `pin` is the served corpus's, whose
    /// release is the one the deployment should run (#2749).
    pub(crate) fn load(path: &Path, pin: &crate::newer::PinAt) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read `--oauth {}`", path.display()))?;
        let settings: Self = toml::from_str(&raw)
            .with_context(|| format!("`--oauth {}` is not a valid OAuth file", path.display()))
            .map_err(|e| crate::newer::explain(e, pin))?;
        crate::tiers::warn_keys(crate::tiers::Kind::Oauth, &raw);
        settings
            .check()
            .with_context(|| format!("`--oauth {}`", path.display()))?;
        Ok(settings)
    }

    pub(crate) fn check(&self) -> Result<()> {
        if origin(&self.resource).is_none() || !secure(&self.resource) {
            bail!(
                "`resource = \"{}\"` must be the absolute https URI clients reach this server \
                 at (http only for a loopback address)",
                self.resource
            );
        }
        if self.authorization_servers.is_empty() {
            bail!(
                "`authorization_servers` is empty. Name the issuer whose tokens this server \
                 accepts; yidam is never one."
            );
        }
        if !self.authorization_servers.contains(&self.issuer) {
            bail!(
                "`issuer = \"{}\"` is not one of `authorization_servers`, so a client that \
                 followed the metadata would get tokens this server refuses",
                self.issuer
            );
        }
        if !secure(&self.jwks_uri) {
            bail!(
                "`jwks_uri = \"{}\"` must be https (http only for a loopback address): keys \
                 fetched in the clear can be replaced by anyone on the path",
                self.jwks_uri
            );
        }
        if self.algorithms.is_empty() {
            bail!("`algorithms` is empty, so no token could ever verify");
        }
        Ok(())
    }

    /// The RFC 9728 document, built once.
    pub(crate) fn metadata(&self) -> Value {
        let mut doc = json!({
            "resource": self.resource,
            "authorization_servers": self.authorization_servers,
            "bearer_methods_supported": ["header"],
            "resource_signing_alg_values_supported": self
                .algorithms
                .iter()
                .map(|a| format!("{a:?}"))
                .collect::<Vec<_>>(),
            "resource_name": "yidam",
        });
        if !self.scopes_supported.is_empty() {
            doc["scopes_supported"] = json!(self.scopes_supported);
        }
        doc
    }

    /// The `WWW-Authenticate` value a `401` carries: RFC 9728 §5.1's `resource_metadata`, at
    /// the resource's origin. `invalid` adds RFC 6750's `error="invalid_token"`, which tells a
    /// client that sent a token to get a new one rather than start discovery again.
    pub(crate) fn challenge(&self, invalid: bool) -> String {
        let at = origin(&self.resource).unwrap_or(&self.resource);
        let error = if invalid {
            ", error=\"invalid_token\""
        } else {
            ""
        };
        format!("Bearer resource_metadata=\"{at}{METADATA_PATH}\"{error}")
    }
}

/// A key from the issuer's set, decoded once at fetch time.
#[derive(Clone)]
enum Key {
    Rsa {
        n: Vec<u8>,
        e: Vec<u8>,
    },
    /// P-256, as SEC1 uncompressed: `0x04 || x || y`, which is what `ring` verifies against.
    Ec(Vec<u8>),
}

impl Key {
    fn alg_matches(&self, alg: Alg) -> bool {
        matches!(
            (self, alg),
            (Self::Rsa { .. }, Alg::RS256) | (Self::Ec(_), Alg::ES256)
        )
    }

    fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        use ring::signature::{
            RsaPublicKeyComponents, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED,
            RSA_PKCS1_2048_8192_SHA256,
        };
        match self {
            Self::Rsa { n, e } => RsaPublicKeyComponents { n, e }
                .verify(&RSA_PKCS1_2048_8192_SHA256, message, signature)
                .is_ok(),
            Self::Ec(point) => UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point)
                .verify(message, signature)
                .is_ok(),
        }
    }
}

/// The usable keys in a JWKS document, by `kid`. A key with no `kid`, an encryption key, or a
/// key type this server does not verify is skipped rather than refused: a provider's set
/// often carries all three, and the tokens this server sees name the one they were signed with.
fn parse_jwks(doc: &Value) -> HashMap<String, Key> {
    let b64 = |v: &Value| v.as_str().and_then(|s| URL_SAFE_NO_PAD.decode(s).ok());
    doc["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|k| k["use"].as_str().is_none_or(|u| u == "sig"))
        .filter_map(|k| {
            let kid = k["kid"].as_str()?.to_string();
            let key = match (k["kty"].as_str()?, k["crv"].as_str()) {
                ("RSA", _) => Key::Rsa {
                    n: b64(&k["n"])?,
                    e: b64(&k["e"])?,
                },
                ("EC", Some("P-256")) => {
                    let (x, y) = (b64(&k["x"])?, b64(&k["y"])?);
                    if x.len() != 32 || y.len() != 32 {
                        return None;
                    }
                    Key::Ec([&[4u8][..], &x, &y].concat())
                }
                _ => return None,
            };
            Some((kid, key))
        })
        .collect()
}

/// Why a token was refused. Said on the server's stderr, never to the caller: a caller learns
/// only that its token is invalid, which is all RFC 6750 asks a server to say.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rejected(pub(crate) String);

fn reject<T>(why: impl Into<String>) -> Result<T, Rejected> {
    Err(Rejected(why.into()))
}

/// The most of a token's own words that a refusal repeats, in bytes. A header can be hundreds of
/// kilobytes, and nobody has vouched for it yet.
const REPEATED: usize = 128;

/// What a token says, quoted for the operator, and cut at [`REPEATED`].
fn quoted(said: &str) -> String {
    let start = crate::stderr::start_of(said, REPEATED);
    if start.len() == said.len() {
        return format!("{said:?}");
    }
    format!("{start:?}… ({} bytes in all)", said.len())
}

/// A token's header, decoded, and enough of it to decide which key to ask.
fn header(token: &str) -> Option<Value> {
    let head = token.split('.').next()?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(head).ok()?).ok()
}

/// Refuse a header with a `crit` in it, whatever the `crit` holds (#3017).
///
/// `crit` lists the extensions a recipient has to understand before it accepts the token (RFC 7515
/// section 4.1.11). This server understands none, so a name in the list is always one it does not.
/// The RFC lets no token carry an empty list, or anything but a list of names.
fn no_crit(header: &Value) -> Result<(), Rejected> {
    let Some(crit) = header.get("crit") else {
        return Ok(());
    };
    let names: Option<Vec<&str>> = crit
        .as_array()
        .and_then(|list| list.iter().map(Value::as_str).collect());
    match names.as_deref() {
        None => reject("`crit` is not a list of header names"),
        Some([]) => reject("`crit` is an empty list, which RFC 7515 forbids"),
        Some([name, ..]) => reject(format!(
            "`crit` names {}, and this server understands no extension",
            quoted(name)
        )),
    }
}

/// The `kid` a token names, if its header can be read at all.
pub(crate) fn kid(token: &str) -> Option<String> {
    header(token)?["kid"].as_str().map(str::to_string)
}

/// The issuer's keys, how old they are, and when they were last asked for. One per server, behind
/// an `Rc`.
pub(crate) struct Verifier {
    settings: Settings,
    keys: RefCell<HashMap<String, Key>>,
    /// When the keys held were fetched. A fetch that failed leaves it.
    since: Cell<Instant>,
    /// How old the keys held may get, from [`max_age`].
    max_age: Cell<Duration>,
    /// When a fetch last started, whether or not it brought keys.
    fetched: Cell<Instant>,
    client: reqwest::Client,
}

impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verifier")
            .field("issuer", &self.settings.issuer)
            .field("keys", &self.keys.borrow().len())
            .finish()
    }
}

/// The client that fetches the key set.
///
/// It follows a redirect only on the scheme, host and port of `jwks_uri`, which is the address
/// [`Settings::check`] read. [`fetch`] reports any other.
fn client() -> Result<reqwest::Client> {
    crate::outbound::client(crate::outbound::Options {
        user_agent: Some(concat!("yidam-serve/", env!("CARGO_PKG_VERSION"))),
        connect_timeout: FETCH_TIMEOUT,
        limit: crate::outbound::Limit::Total(FETCH_TIMEOUT),
        redirect: Some(crate::outbound::same_origin()),
    })
    .context("building HTTP client")
}

/// How long the issuer lets its key set be used, from the `Cache-Control` it came with.
///
/// Never over [`MAX_AGE`], which is also the answer where nothing is stated. Never under
/// [`REFETCH_INTERVAL`]: `no-store` and `max-age=0` are common on a key set, and taken at their
/// word every request would cost a fetch. A cache's `Age` is not subtracted.
fn max_age(headers: &reqwest::header::HeaderMap) -> Duration {
    let mut stated = None;
    for directive in headers
        .get_all(reqwest::header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
    {
        let (name, value) = directive.split_once('=').unwrap_or((directive, ""));
        match name.trim().to_ascii_lowercase().as_str() {
            "no-store" | "no-cache" => return REFETCH_INTERVAL,
            "max-age" => stated = stated.or(value.trim().trim_matches('"').parse().ok()),
            _ => {}
        }
    }
    stated.map_or(MAX_AGE, |secs| {
        Duration::from_secs(secs).clamp(REFETCH_INTERVAL, MAX_AGE)
    })
}

/// The keys at `uri`, and how old they may get.
async fn fetch(client: &reqwest::Client, uri: &str) -> Result<(HashMap<String, Key>, Duration)> {
    let resp = client
        .get(uri)
        .send()
        .await
        .with_context(|| format!("fetching the key set at {uri}"))?;
    if let Some(said) = crate::outbound::unfollowed(&resp) {
        bail!("fetching the key set at {uri}: {said}");
    }
    let resp = resp
        .error_for_status()
        .with_context(|| format!("fetching the key set at {uri}"))?;
    let age = max_age(resp.headers());
    let doc: Value = resp
        .json()
        .await
        .with_context(|| format!("the key set at {uri} is not JSON"))?;
    Ok((parse_jwks(&doc), age))
}

/// Refuse a key set that no token could verify against: the rule for the first set and for each
/// one after it (#3015).
fn usable(settings: &Settings, keys: &HashMap<String, Key>) -> Result<()> {
    if !keys
        .values()
        .any(|k| settings.algorithms.iter().any(|a| k.alg_matches(*a)))
    {
        bail!(
            "the key set at {} holds no signing key for {:?}, so no token could verify",
            settings.jwks_uri,
            settings.algorithms
        );
    }
    Ok(())
}

impl Verifier {
    /// Fetch the key set and refuse to start without one: a server that started with no keys
    /// would answer every caller 401, and look exactly like a server whose callers are wrong.
    pub(crate) fn start(settings: Settings) -> Result<Self> {
        let client = client()?;
        let (keys, age) = crate::runtime::block_on(fetch(&client, &settings.jwks_uri))?;
        Self::with_keys(settings, keys, age, client)
    }

    fn with_keys(
        settings: Settings,
        keys: HashMap<String, Key>,
        max_age: Duration,
        client: reqwest::Client,
    ) -> Result<Self> {
        usable(&settings, &keys)?;
        let now = Instant::now();
        Ok(Self {
            settings,
            keys: RefCell::new(keys),
            since: Cell::new(now),
            max_age: Cell::new(max_age),
            fetched: Cell::new(now),
            client,
        })
    }

    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn key_count(&self) -> usize {
        self.keys.borrow().len()
    }

    /// Whether the keys held are older than the issuer, or [`MAX_AGE`], lets them get.
    fn stale(&self) -> bool {
        self.since.get().elapsed() >= self.max_age.get()
    }

    /// Whether this token is a reason to fetch the key set again, and the last fetch is old enough
    /// that asking again is allowed.
    ///
    /// There are two reasons. The token names a key not in hand: an issuer rotates by publishing
    /// the new key before signing with it, so an unknown `kid` is how rotation looks from here. Or
    /// the set is [`stale`](Self::stale): a key taken out of the issuer's set is still in hand, so
    /// no token that names it would ever be the first reason (#3016).
    pub(crate) fn wants_refresh(&self, token: &str) -> bool {
        kid(token).is_some_and(|kid| self.stale() || !self.keys.borrow().contains_key(&kid))
            && self.fetched.get().elapsed() >= REFETCH_INTERVAL
    }

    /// Fetch the key set again. One that cannot be fetched, or that [`usable`] refuses, changes
    /// nothing, and stderr says why.
    pub(crate) async fn refresh(&self) {
        if let Err(e) = self.replace_keys().await {
            log_line!("oauth: {e:#}; {}", self.keeping());
        }
    }

    /// What stderr says of the keys held after a fetch that brought none. A stale set is used all
    /// the same: refusing every caller while the issuer is down would make its outage this
    /// server's.
    fn keeping(&self) -> String {
        if !self.stale() {
            return "keeping the keys already held".to_string();
        }
        format!(
            "serving on a stale key set, fetched {} seconds ago and due again after {}. A key the \
             issuer has withdrawn since is still accepted",
            self.since.get().elapsed().as_secs(),
            self.max_age.get().as_secs()
        )
    }

    /// The time is stamped before the fetch, so concurrent requests with a reason to fetch cause
    /// one fetch and not one each. The others are answered from the keys held meanwhile.
    async fn replace_keys(&self) -> Result<()> {
        self.fetched.set(Instant::now());
        let (keys, age) = fetch(&self.client, &self.settings.jwks_uri).await?;
        usable(&self.settings, &keys)?;
        *self.keys.borrow_mut() = keys;
        self.since.set(Instant::now());
        self.max_age.set(age);
        Ok(())
    }

    /// Verify a bearer token and return its subject.
    pub(crate) fn verify(&self, token: &str, now: u64) -> Result<String, Rejected> {
        verify(&self.settings, &self.keys.borrow(), token, now)
    }
}

/// The current time in seconds, which every claim is compared against.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The whole check, as a function of its inputs.
fn verify(
    settings: &Settings,
    keys: &HashMap<String, Key>,
    token: &str,
    now: u64,
) -> Result<String, Rejected> {
    let mut parts = token.split('.');
    let (Some(head), Some(body), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return reject("not a compact JWS");
    };
    let Some(header) = self::header(token) else {
        return reject("the header is not base64url JSON");
    };
    // The allowlist before anything else. `alg` is chosen by whoever made the token, so it is
    // checked against what the deployer configured and then against the key's own type —
    // never used to pick how to verify.
    let alg_name = header["alg"].as_str().unwrap_or("");
    let Some(alg) = Alg::from_header(alg_name).filter(|a| settings.algorithms.contains(a)) else {
        return reject(format!("`alg` {} is not accepted", quoted(alg_name)));
    };
    no_crit(&header)?;
    let Some(kid) = header["kid"].as_str() else {
        return reject("the header names no `kid`");
    };
    let Some(key) = keys.get(kid) else {
        return reject(format!(
            "`kid` {} is not in the issuer's key set",
            quoted(kid)
        ));
    };
    if !key.alg_matches(alg) {
        return reject(format!("`kid` {} is not a {alg:?} key", quoted(kid)));
    }
    let Ok(signature) = URL_SAFE_NO_PAD.decode(sig) else {
        return reject("the signature is not base64url");
    };
    if !key.verify(format!("{head}.{body}").as_bytes(), &signature) {
        return reject("the signature does not verify");
    }

    // Only now are the claims read: nothing an unverified token says is believed.
    let Some(claims) = URL_SAFE_NO_PAD
        .decode(body)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return reject("the claims are not base64url JSON");
    };
    if claims["iss"].as_str() != Some(settings.issuer.as_str()) {
        return reject(format!("`iss` is not {}", settings.issuer));
    }
    // Exact match, never a prefix or a normalisation. A token issued for
    // `https://a.example/mcp` is not one for `https://a.example/mcp/` — the spec's audience
    // rule exists so a token for one server cannot be replayed at another.
    let aud_ok = match &claims["aud"] {
        Value::String(a) => *a == settings.resource,
        Value::Array(list) => list.iter().any(|a| a.as_str() == Some(&settings.resource)),
        _ => false,
    };
    if !aud_ok {
        return reject(format!("`aud` does not name {}", settings.resource));
    }
    let leeway = settings.leeway_secs;
    let Some(exp) = claims["exp"].as_u64() else {
        return reject("no `exp`: a token that never expires is not accepted");
    };
    if now >= exp.saturating_add(leeway) {
        return reject("expired");
    }
    if let Some(nbf) = claims.get("nbf").and_then(Value::as_u64) {
        if now.saturating_add(leeway) < nbf {
            return reject("not yet valid (`nbf`)");
        }
    }
    match claims["sub"].as_str() {
        Some(sub) if !sub.is_empty() => Ok(sub.to_string()),
        _ => reject("no `sub`: a token that names no one cannot be mapped to anyone"),
    }
}

/// `token`'s subject under a key set holding one key, for [`crate::fuzz::bearer_token`]. The
/// key is the P-256 generator, a published constant, so it stands for no one's secret.
#[cfg(any(test, fuzzing))]
pub(crate) fn fuzz_verify(token: &str) -> Option<String> {
    let settings: Settings = serde_json::from_value(json!({
        "resource": "https://corpus.example/mcp",
        "authorization_servers": ["https://idp.example"],
        "issuer": "https://idp.example",
        "jwks_uri": "https://idp.example/keys",
    }))
    .ok()?;
    let keys = parse_jwks(&json!({"keys": [{
        "kty": "EC", "crv": "P-256", "use": "sig", "kid": "k1",
        "x": "axfR8uEsQkf4vOblY6RA8ncDfYEt6zOg9KE5RdiYwpY",
        "y": "T-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU",
    }]}));
    assert_eq!(keys.len(), 1, "the fuzzing key did not decode");
    let _ = kid(token);
    verify(&settings, &keys, token, 1_800_000_000).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::outbound::listening::{listen, ok, redirect};
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};

    pub(crate) const RESOURCE: &str = "https://corpus.example/mcp";
    pub(crate) const ISSUER: &str = "https://idp.example";

    pub(crate) fn settings() -> Settings {
        Settings {
            resource: RESOURCE.into(),
            authorization_servers: vec![ISSUER.into()],
            issuer: ISSUER.into(),
            jwks_uri: "https://idp.example/keys".into(),
            algorithms: default_algorithms(),
            scopes_supported: vec![],
            leeway_secs: 60,
        }
    }

    /// An ES256 key a test signs with: ring generates P-256 keys, and RSA keys it does not,
    /// so the RSA path is tested with the lander's fixture below.
    pub(crate) struct Signer {
        key: EcdsaKeyPair,
        pub(crate) kid: String,
    }

    impl Signer {
        pub(crate) fn new(kid: &str) -> Self {
            let rng = SystemRandom::new();
            let pkcs8 =
                EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
            let key =
                EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
                    .unwrap();
            Self {
                key,
                kid: kid.into(),
            }
        }

        pub(crate) fn jwk(&self) -> Value {
            let point = self.key.public_key().as_ref();
            json!({
                "kty": "EC", "crv": "P-256", "use": "sig", "kid": self.kid,
                "x": URL_SAFE_NO_PAD.encode(&point[1..33]),
                "y": URL_SAFE_NO_PAD.encode(&point[33..65]),
            })
        }

        pub(crate) fn sign_with(&self, header: &Value, claims: &Value) -> String {
            let input = format!(
                "{}.{}",
                URL_SAFE_NO_PAD.encode(header.to_string()),
                URL_SAFE_NO_PAD.encode(claims.to_string())
            );
            let sig = self
                .key
                .sign(&SystemRandom::new(), input.as_bytes())
                .unwrap();
            format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig.as_ref()))
        }

        pub(crate) fn sign(&self, claims: &Value) -> String {
            self.sign_with(
                &json!({"alg": "ES256", "typ": "JWT", "kid": self.kid}),
                claims,
            )
        }
    }

    pub(crate) const NOW: u64 = 1_800_000_000;

    pub(crate) fn good_claims() -> Value {
        json!({"iss": ISSUER, "aud": RESOURCE, "sub": "00u1", "exp": NOW + 300, "iat": NOW})
    }

    pub(crate) fn verifier(signer: &Signer) -> Verifier {
        let keys = parse_jwks(&json!({"keys": [signer.jwk()]}));
        Verifier::with_keys(settings(), keys, MAX_AGE, client().unwrap()).unwrap()
    }

    /// A verifier that panics when it is asked about a token, because its keys are borrowed for
    /// good. That is how a test has a request panic with nothing in the server put there for it.
    pub(crate) fn verifier_that_panics() -> Verifier {
        let v = verifier(&Signer::new("k1"));
        std::mem::forget(v.keys.borrow_mut());
        v
    }

    fn with(claims: &[(&str, Value)]) -> Value {
        let mut c = good_claims();
        for (k, v) in claims {
            if v.is_null() {
                c.as_object_mut().unwrap().remove(*k);
            } else {
                c[*k] = v.clone();
            }
        }
        c
    }

    #[test]
    fn a_token_from_the_issuer_for_this_resource_yields_its_subject() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        assert_eq!(v.verify(&s.sign(&good_claims()), NOW), Ok("00u1".into()));
        // `aud` as an array names this resource among others.
        let list = with(&[("aud", json!(["https://other.example", RESOURCE]))]);
        assert_eq!(v.verify(&s.sign(&list), NOW), Ok("00u1".into()));
    }

    /// The operator is told what a token names, and not all 400 KB of it.
    #[test]
    fn a_refusal_repeats_only_the_start_of_what_a_token_says() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        let why = |alg: &str, kid: &str| {
            let token = s.sign_with(&json!({"alg": alg, "kid": kid}), &good_claims());
            v.verify(&token, NOW).unwrap_err().0
        };
        assert_eq!(
            why("ES256", "k2"),
            "`kid` \"k2\" is not in the issuer's key set"
        );
        let long = "k".repeat(400_000);
        let start = format!("\"{}\"… (400000 bytes in all)", "k".repeat(REPEATED));
        assert_eq!(
            why("ES256", &long),
            format!("`kid` {start} is not in the issuer's key set")
        );
        assert_eq!(why(&long, "k1"), format!("`alg` {start} is not accepted"));
        // A key of the issuer's own, with a long name and the other algorithm.
        let v = verifier(&Signer::new(&long));
        let token = s.sign_with(&json!({"alg": "RS256", "kid": long}), &good_claims());
        assert_eq!(
            v.verify(&token, NOW).unwrap_err().0,
            format!("`kid` {start} is not a RS256 key")
        );
    }

    /// Every claim the spec makes the server responsible for, each refused on its own.
    #[test]
    fn each_claim_that_is_wrong_is_refused() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        let cases = [
            ("aud", json!("https://other.example/mcp")),
            ("aud", json!("https://corpus.example/mcp/")),
            ("aud", json!("https://corpus.example")),
            ("aud", json!(["https://other.example"])),
            ("aud", Value::Null),
            ("iss", json!("https://evil.example")),
            ("iss", Value::Null),
            ("exp", json!(NOW - 61)),
            ("exp", Value::Null),
            ("nbf", json!(NOW + 61)),
            ("sub", json!("")),
            ("sub", Value::Null),
        ];
        for (claim, value) in cases {
            let token = s.sign(&with(&[(claim, value.clone())]));
            assert!(v.verify(&token, NOW).is_err(), "{claim} = {value}");
        }
        // Within the leeway, both edges pass.
        let edge = with(&[("exp", json!(NOW - 59)), ("nbf", json!(NOW + 59))]);
        assert!(v.verify(&s.sign(&edge), NOW).is_ok());
    }

    #[test]
    fn a_tampered_or_foreign_token_is_refused() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        let token = s.sign(&good_claims());
        let mut parts: Vec<String> = token.split('.').map(str::to_string).collect();
        parts[1] = URL_SAFE_NO_PAD.encode(with(&[("sub", json!("00u2"))]).to_string());
        assert!(v.verify(&parts.join("."), NOW).is_err(), "tampered claims");

        // Signed by a key with the same kid that is not the issuer's.
        let impostor = Signer::new("k1");
        assert!(v.verify(&impostor.sign(&good_claims()), NOW).is_err());

        // A kid the issuer never published.
        let stranger = Signer::new("k9");
        let err = v.verify(&stranger.sign(&good_claims()), NOW).unwrap_err();
        assert!(err.0.contains("k9"), "{err:?}");

        for junk in ["", "a.b", "a.b.c.d", "not a token"] {
            assert!(v.verify(junk, NOW).is_err(), "{junk:?}");
        }
    }

    /// `alg` is the attacker's choice, so it is matched against the allowlist and against the
    /// key — `none` and `HS256` never verify, whatever the signature says.
    #[test]
    fn the_algorithm_is_never_the_tokens_to_choose() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        for alg in ["none", "HS256", "RS256", "ES384", ""] {
            let token = s.sign_with(&json!({"alg": alg, "kid": "k1"}), &good_claims());
            assert!(v.verify(&token, NOW).is_err(), "{alg}");
        }
        let unsigned = format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none","kid":"k1"}"#),
            URL_SAFE_NO_PAD.encode(good_claims().to_string())
        );
        assert!(v.verify(&unsigned, NOW).is_err());
        let no_kid = s.sign_with(&json!({"alg": "ES256"}), &good_claims());
        assert!(v.verify(&no_kid, NOW).is_err());

        // A deployer who allows RS256 only refuses ES256, however well signed.
        let mut rs_only = settings();
        rs_only.algorithms = vec![Alg::RS256];
        let keys = parse_jwks(&json!({"keys": [s.jwk()]}));
        assert!(verify(&rs_only, &keys, &s.sign(&good_claims()), NOW).is_err());
    }

    /// RFC 7515 section 4.1.11 (#3017): a recipient refuses a `crit` that names an extension it does
    /// not understand, and this server understands none. The RFC forbids an empty list and anything
    /// but a list of names, so a token with one of those is refused too.
    #[test]
    fn a_token_with_a_crit_header_is_refused() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        let with_crit = |crit: Value| {
            let header = json!({"alg": "ES256", "kid": "k1", "b64": false, "crit": crit});
            v.verify(&s.sign_with(&header, &good_claims()), NOW)
        };
        for (crit, why) in [
            (json!(["b64"]), "`crit` names \"b64\""),
            (
                json!(["https://ext.example/x", "b64"]),
                "https://ext.example/x",
            ),
            (json!(["exp"]), "`crit` names \"exp\""),
            (json!([]), "`crit` is an empty list"),
            (json!("b64"), "`crit` is not a list"),
            (json!({"b64": true}), "`crit` is not a list"),
            (json!([1]), "`crit` is not a list"),
            (json!(["b64", null]), "`crit` is not a list"),
            (Value::Null, "`crit` is not a list"),
        ] {
            let said = with_crit(crit.clone()).map_err(|e| e.0);
            assert!(
                said.as_ref().is_err_and(|e| e.contains(why)),
                "{crit}: {said:?}"
            );
        }
        // The operator is told the start of a long name, as for `alg` and `kid`.
        let long = with_crit(json!(["x".repeat(400_000)])).unwrap_err().0;
        assert!(long.contains("400000 bytes in all") && long.len() < 300);

        // The same header without `crit` verifies: an extension nobody marked critical is ignored.
        let header = json!({"alg": "ES256", "kid": "k1", "b64": false});
        let token = s.sign_with(&header, &good_claims());
        assert_eq!(v.verify(&token, NOW), Ok("00u1".into()));
    }

    /// The RSA path, against the lander's fixture key: RS256 is what most providers sign with.
    #[test]
    fn an_rs256_token_verifies_against_its_modulus_and_exponent() {
        use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
        let pem = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/github-app/private-key.pem"),
        )
        .unwrap();
        let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let key = RsaKeyPair::from_der(&der).unwrap();
        let (n, e) = rsa_public(key.public().as_ref());
        let jwks = json!({"keys": [
            {"kty": "RSA", "kid": "r1", "n": URL_SAFE_NO_PAD.encode(&n), "e": URL_SAFE_NO_PAD.encode(&e)},
            // Skipped, not refused: no kid, an encryption key, a curve this does not verify.
            {"kty": "RSA", "n": "AQAB", "e": "AQAB"},
            {"kty": "RSA", "kid": "enc", "use": "enc", "n": "AQAB", "e": "AQAB"},
            {"kty": "EC", "kid": "p384", "crv": "P-384", "x": "AA", "y": "AA"},
        ]});
        let keys = parse_jwks(&jwks);
        assert_eq!(keys.len(), 1);
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","kid":"r1"}"#),
            URL_SAFE_NO_PAD.encode(good_claims().to_string())
        );
        let mut sig = vec![0; key.public().modulus_len()];
        key.sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            input.as_bytes(),
            &mut sig,
        )
        .unwrap();
        let token = format!("{input}.{}", URL_SAFE_NO_PAD.encode(&sig));
        assert_eq!(verify(&settings(), &keys, &token, NOW), Ok("00u1".into()));
        // The same signature claimed as ES256 is refused by the key's type.
        let swapped = format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"ES256","kid":"r1"}"#),
            token.split('.').nth(1).unwrap(),
            token.split('.').nth(2).unwrap()
        );
        assert!(verify(&settings(), &keys, &swapped, NOW).is_err());
    }

    /// `RSAPublicKey ::= SEQUENCE { modulus INTEGER, publicExponent INTEGER }`, which is what
    /// `ring` hands back as a key pair's public half. Enough DER to read two integers.
    fn rsa_public(der: &[u8]) -> (Vec<u8>, Vec<u8>) {
        fn tlv(d: &[u8]) -> (&[u8], &[u8]) {
            let (len, at) = if d[1] < 0x80 {
                (d[1] as usize, 2)
            } else {
                let n = (d[1] & 0x7f) as usize;
                (
                    d[2..2 + n].iter().fold(0, |a, b| a << 8 | *b as usize),
                    2 + n,
                )
            };
            (&d[at..at + len], &d[at + len..])
        }
        let (seq, _) = tlv(der);
        let (n, rest) = tlv(seq);
        let (e, _) = tlv(rest);
        let strip = |v: &[u8]| v.iter().skip_while(|b| **b == 0).copied().collect();
        (strip(n), strip(e))
    }

    #[test]
    fn an_unknown_kid_asks_again_at_most_once_a_minute() {
        let s = Signer::new("k1");
        let v = verifier(&s);
        let stranger = Signer::new("k2").sign(&good_claims());
        // Just fetched: a stranger's kid does not cost a fetch.
        assert!(!v.wants_refresh(&stranger));
        v.fetched.set(Instant::now() - REFETCH_INTERVAL);
        assert!(v.wants_refresh(&stranger));
        // A kid already held never does.
        assert!(!v.wants_refresh(&s.sign(&good_claims())));
    }

    /// `signer`'s key set, as an answer to any request.
    fn key_set(signer: &Signer) -> String {
        ok(&json!({"keys": [signer.jwk()]}).to_string())
    }

    /// [`settings`], with the key set at `/keys` on `origin`.
    fn keys_at(origin: &str) -> Settings {
        Settings {
            jwks_uri: format!("{origin}/keys"),
            ..settings()
        }
    }

    #[test]
    fn a_key_set_is_fetched_from_the_address_configured() {
        let s = Signer::new("k1");
        let answer = key_set(&s);
        let issuer = listen(move |_| answer.clone());
        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        assert_eq!(v.verify(&s.sign(&good_claims()), NOW), Ok("00u1".into()));
        assert_eq!(issuer.seen().len(), 1);
    }

    #[test]
    fn a_redirect_on_the_origin_of_the_key_set_is_followed() {
        let s = Signer::new("k1");
        let answer = key_set(&s);
        let issuer = listen(move |request| {
            if request.starts_with("GET /keys ") {
                redirect(302, "/v2/keys")
            } else {
                answer.clone()
            }
        });
        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        assert_eq!(v.verify(&s.sign(&good_claims()), NOW), Ok("00u1".into()));
        assert_eq!(issuer.seen().len(), 2);
    }

    #[test]
    fn a_key_set_redirected_to_another_origin_refuses_to_start() {
        for status in [301, 302, 303, 307, 308] {
            let answer = key_set(&Signer::new("k1"));
            let other = listen(move |_| answer.clone());
            let to = format!("{}/elsewhere?a=b", other.origin);
            let issuer = listen(move |_| redirect(status, &to));
            let started = Verifier::start(keys_at(&issuer.origin));
            assert!(other.seen().is_empty(), "{status}: {:?}", other.seen());
            let err = format!("{:#}", started.unwrap_err());
            assert!(err.contains(&format!("{}/keys", issuer.origin)), "{err}");
            assert!(
                err.contains(&format!("a redirect to {}, which", other.origin)),
                "{err}"
            );
            assert!(!err.contains("elsewhere") && !err.contains("a=b"), "{err}");
        }
    }

    /// A refresh that is redirected elsewhere changes nothing: the keys held still verify, and
    /// the other origin's do not.
    #[test]
    fn a_refresh_redirected_to_another_origin_keeps_the_keys_held() {
        let (held, others) = (Signer::new("k1"), Signer::new("k2"));
        let answer = key_set(&others);
        let other = listen(move |_| answer.clone());
        let to = format!("{}/keys", other.origin);
        let first = Cell::new(Some(key_set(&held)));
        let issuer = listen(move |_| first.take().unwrap_or_else(|| redirect(302, &to)));

        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        crate::runtime::block_on_local(v.refresh());
        assert_eq!(issuer.seen().len(), 2);
        assert!(v.verify(&others.sign(&good_claims()), NOW).is_err());
        assert_eq!(v.verify(&held.sign(&good_claims()), NOW), Ok("00u1".into()));
        assert!(other.seen().is_empty(), "{:?}", other.seen());
    }

    /// A refreshed set is held to the rule the first one was (#3015). One with no key for
    /// `algorithms` changes nothing, whatever else is in it.
    #[test]
    fn a_refreshed_key_set_with_no_key_for_the_algorithms_keeps_the_keys_held() {
        let held = Signer::new("k1");
        let rsa = json!({"kty": "RSA", "kid": "r1", "use": "sig", "n": "AQAB", "e": "AQAB"});
        assert_eq!(parse_jwks(&json!({"keys": [rsa]})).len(), 1);
        for unusable in [json!([rsa]), json!([])] {
            let first = Cell::new(Some(key_set(&held)));
            let next = ok(&json!({ "keys": unusable }).to_string());
            let issuer = listen(move |_| first.take().unwrap_or_else(|| next.clone()));
            let es_only = Settings {
                algorithms: vec![Alg::ES256],
                ..keys_at(&issuer.origin)
            };
            let v = Verifier::start(es_only).unwrap();
            let token = held.sign(&good_claims());
            assert_eq!(v.verify(&token, NOW), Ok("00u1".into()));
            // What `refresh` writes to stderr, before it says the keys are kept.
            let said = crate::runtime::block_on_local(v.replace_keys()).unwrap_err();
            let expected = format!("{}/keys holds no signing key for [ES256]", issuer.origin);
            assert!(said.to_string().contains(&expected), "{said}");
            crate::runtime::block_on_local(v.refresh());
            assert_eq!(issuer.seen().len(), 3);
            assert_eq!(v.verify(&token, NOW), Ok("00u1".into()), "{unusable}");
        }
    }

    /// [`key_set`], with a `Cache-Control` of `cache`.
    fn key_set_cached(signer: &Signer, cache: &str) -> String {
        let head = format!("HTTP/1.1 200 OK\r\ncache-control: {cache}\r\n");
        key_set(signer).replacen("HTTP/1.1 200 OK\r\n", &head, 1)
    }

    /// Make the key set held, and the last fetch, as old as the shortest age a set may have. No
    /// more than that: an `Instant` before the machine started is a panic on some platforms.
    fn grow_old(v: &Verifier) {
        let then = Instant::now() - REFETCH_INTERVAL;
        v.fetched.set(then);
        v.since.set(then);
    }

    /// A key the issuer withdrew is refused once the set is past its age, though every token names
    /// a key the server holds (#3016).
    #[test]
    fn a_withdrawn_key_is_refused_once_the_set_is_past_its_age() {
        let (old, new) = (Signer::new("k1"), Signer::new("k2"));
        let first = Cell::new(Some(key_set_cached(&old, "max-age=60")));
        let next = key_set_cached(&new, "max-age=60");
        let issuer = listen(move |_| first.take().unwrap_or_else(|| next.clone()));
        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        let token = old.sign(&good_claims());
        assert!(!v.wants_refresh(&token), "just fetched");

        grow_old(&v);
        assert!(v.wants_refresh(&token), "past its age");
        // What names no key verifies against none, so it causes no fetch.
        assert!(!v.wants_refresh("not a token"));
        crate::runtime::block_on_local(v.refresh());
        assert!(v.verify(&token, NOW).is_err());
        assert_eq!(v.verify(&new.sign(&good_claims()), NOW), Ok("00u1".into()));
        assert!(!v.wants_refresh(&token), "just fetched again");
    }

    /// A fetch that fails at the age limit drops nothing, stderr says the set is stale, and the
    /// next try waits its minute (#3016).
    #[test]
    fn a_stale_set_the_issuer_does_not_renew_is_still_used_and_stderr_says_so() {
        let held = Signer::new("k1");
        let first = Cell::new(Some(key_set_cached(&held, "max-age=60")));
        let down = "HTTP/1.1 503 Down\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
        let issuer = listen(move |_| first.take().unwrap_or_else(|| down.to_string()));
        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        assert_eq!(v.keeping(), "keeping the keys already held");

        let token = held.sign(&good_claims());
        for asked in [2, 3] {
            grow_old(&v);
            assert!(v.wants_refresh(&token));
            crate::runtime::block_on_local(v.refresh());
            assert_eq!(issuer.seen().len(), asked);
            assert_eq!(v.verify(&token, NOW), Ok("00u1".into()));
            let said = v.keeping();
            assert!(said.starts_with("serving on a stale key set"), "{said}");
            assert!(said.contains("due again after 60."), "{said}");
            assert!(!v.wants_refresh(&token), "asked within the minute");
        }
    }

    /// The issuer's `Cache-Control` says how old its set may get, between a minute and an hour.
    #[test]
    fn a_key_set_may_get_as_old_as_its_cache_control_says_within_limits() {
        let age = |values: &[&str]| {
            let mut headers = reqwest::header::HeaderMap::new();
            for v in values {
                headers.append(reqwest::header::CACHE_CONTROL, v.parse().unwrap());
            }
            max_age(&headers).as_secs()
        };
        let hour = MAX_AGE.as_secs();
        for (values, expected) in [
            (&[][..], hour),
            (&["public"], hour),
            (&["max-age=600"], 600),
            (&["public, Max-Age = \"600\", must-revalidate"], 600),
            (&["public", "max-age=600"], 600),
            (&["max-age=86400, private"], hour),
            (&["s-maxage=600"], hour),
            (&["max-age=99999999999999999999999"], hour),
            (&["max-age=soon"], hour),
            (&["public, max-age=15, stale-if-error=86400"], 60),
            (&["max-age=0"], 60),
            (&["no-store"], 60),
            (&["max-age=3600, no-cache"], 60),
        ] {
            assert_eq!(age(values), expected, "{values:?}");
        }
        // And it is read from the answer the keys came in.
        let answer = key_set_cached(&Signer::new("k1"), "max-age=600");
        let issuer = listen(move |_| answer.clone());
        let v = Verifier::start(keys_at(&issuer.origin)).unwrap();
        assert_eq!(v.max_age.get().as_secs(), 600);
    }

    #[test]
    fn a_key_set_with_no_usable_key_refuses_to_start() {
        let err = Verifier::with_keys(settings(), HashMap::new(), MAX_AGE, client().unwrap())
            .unwrap_err()
            .to_string();
        assert!(err.contains("no signing key"), "{err}");
    }

    #[test]
    fn the_metadata_and_the_challenge_name_the_resource_and_its_issuer() {
        let s = settings();
        let doc = s.metadata();
        assert_eq!(doc["resource"], RESOURCE);
        assert_eq!(doc["authorization_servers"], json!([ISSUER]));
        assert_eq!(doc["bearer_methods_supported"], json!(["header"]));
        assert!(doc.get("scopes_supported").is_none());
        assert_eq!(
            s.challenge(false),
            "Bearer resource_metadata=\"https://corpus.example/.well-known/oauth-protected-resource\""
        );
        assert!(s.challenge(true).ends_with(", error=\"invalid_token\""));
    }

    #[test]
    fn the_settings_are_checked_before_the_server_binds() {
        assert!(settings().check().is_ok());
        let mut loopback = settings();
        loopback.resource = "http://127.0.0.1:8787/mcp".into();
        loopback.jwks_uri = "http://[::1]:9000/keys".into();
        assert!(loopback.check().is_ok());

        type Edit = fn(&mut Settings);
        let bad: [(&str, Edit); 8] = [
            ("resource", |s| s.resource = "corpus.example/mcp".into()),
            ("resource", |s| {
                s.resource = "http://corpus.example/mcp".into()
            }),
            ("authorization_servers", |s| s.authorization_servers.clear()),
            ("issuer", |s| s.issuer = "https://elsewhere.example".into()),
            ("jwks_uri", |s| {
                s.jwks_uri = "http://idp.example/keys".into()
            }),
            ("jwks_uri", |s| {
                s.jwks_uri = "http://127.0.0.1:80@idp.example/keys".into()
            }),
            ("jwks_uri", |s| {
                s.jwks_uri = "http://[::1]@idp.example/keys".into()
            }),
            ("algorithms", |s| s.algorithms.clear()),
        ];
        for (field, edit) in bad {
            let mut s = settings();
            edit(&mut s);
            let err = s.check().unwrap_err().to_string();
            assert!(err.contains(field), "{field}: {err}");
        }
    }

    #[test]
    fn the_file_refuses_a_field_it_does_not_know_and_an_algorithm_it_does_not_verify() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oauth.toml");
        let base = format!(
            "resource = \"{RESOURCE}\"\nauthorization_servers = [\"{ISSUER}\"]\n\
             issuer = \"{ISSUER}\"\njwks_uri = \"https://idp.example/keys\"\n"
        );
        std::fs::write(&path, &base).unwrap();
        let s = Settings::load(&path, &crate::newer::PinAt::Nowhere).unwrap();
        assert_eq!(s.algorithms, default_algorithms());
        for extra in [
            "client_secret = \"x\"",
            "algorithms = [\"HS256\"]",
            "algorithms = [\"none\"]",
        ] {
            std::fs::write(&path, format!("{base}{extra}\n")).unwrap();
            assert!(
                Settings::load(&path, &crate::newer::PinAt::Nowhere).is_err(),
                "{extra}"
            );
        }
        assert!(Settings::load(
            &dir.path().join("missing.toml"),
            &crate::newer::PinAt::Nowhere
        )
        .is_err());
    }
}

/// This file's keys, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::*;
    use crate::file_keys::File;
    use crate::tiers::Kind as Key;

    const FULL: &str = r#"
resource = "https://corpus.example/mcp"
authorization_servers = ["https://idp.example"]
issuer = "https://idp.example"
jwks_uri = "https://idp.example/keys"
algorithms = ["RS256"]
scopes_supported = ["read"]
leeway_secs = 60
"#;

    pub(crate) fn file() -> File {
        File::toml::<Settings>(Key::Oauth, "the file `yidam serve --oauth` names", FULL).reader(
            "Settings::load",
            |text| {
                let tmp = tempfile::tempdir().unwrap();
                let path = tmp.path().join("oauth.toml");
                std::fs::write(&path, text).unwrap();
                drop(Settings::load(&path, &crate::newer::PinAt::Nowhere).expect("it parses"));
            },
        )
    }
}
