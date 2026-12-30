//! `yidam serve --mcp --http` — the same contract over a transport a URL can reach.
//!
//! Everything a platform in #420 reaches is reached by a URL, and none of them can spawn a
//! subprocess on someone else's machine. `--mcp` alone is stdio, so the corpus was reachable
//! only by someone who could already run a binary inside the checkout.
//!
//! # What this is not
//!
//! Not a second contract. [`super::handle`] is the seam RFC-0005 left for exactly this — it
//! takes a method and params and returns a result, and knows nothing about framing. `run_loop`
//! frames it as newline-delimited JSON on stdio; this frames it as HTTP. The payloads are
//! identical by construction, which is what makes the parity cases in
//! `yidam/sdks/parity/mcp/` answer for both transports without being run twice.
//!
//! # Why hyper directly and not a framework
//!
//! `hyper` 1.x and `hyper-util` are already in the default dependency tree — `reqwest` pulls
//! them for its client — so turning on their server features costs one crate to compile
//! (`httpdate`, already pinned in `Cargo.lock`) and no new entry in the audited set. `axum`
//! measured at five. Neither is expensive; hyper is what is already here, and what is written
//! on top of it is a match on method and path, not an HTTP implementation.
//!
//! # The policy is pure, and that is deliberate
//!
//! Everything that decides whether a request is served — [`vet`], [`authorized`], [`classify`] — takes plain
//! values and returns an [`Outcome`]. None of it needs a socket, so all of it is tested in this
//! file's own unit tests rather than behind an integration harness that binds a port.
//!
//! # Two probes, and nothing from the corpus in either (#1238)
//!
//! A kubelet asks two questions a person never does: is the process up, and may traffic be
//! sent to it. [`HEALTHZ`] answers the first and [`READYZ`] the second, so the socket is bound
//! *before* the corpus loads — a probe asked during a slow load gets "loading" rather than a
//! refused connection, which a kubelet cannot tell from a dead process. Until the load
//! finishes, [`ENDPOINT`] answers 503 as well.
//!
//! They are not MCP. They carry no JSON-RPC, are absent from `tools.json`, and are answered
//! before [`vet`], so neither `--allow-origin` nor a token applies to them: a kubelet sends no
//! `Origin` and holds no token, and what the two answer says nothing about the corpus — not
//! its domain, its size or its commit — so there is nothing for either check to protect.

use std::cell::{Cell, OnceCell};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::rc::Rc;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Bytes;
use hyper::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE, WWW_AUTHENTICATE};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::accept::Accepting;
use super::oauth::{self, Verifier};
use super::transport::{Refusal, Route, Success, ENDPOINT, HEALTHZ, READYZ};
use super::{Caller, ServerState};
use crate::env::{Env, SERVE_TOKEN};
use crate::stderr::{log_always, log_line};

/// How much of a refused request's body is read before closing, so the close is a FIN and not
/// an RST. 64 KiB — larger than any legitimate JSON-RPC call this server takes, and small
/// enough that reading it costs an unwelcome caller more than it costs the server.
const DRAIN_LIMIT: usize = 64 * 1024;

/// The most a request body may hold: 1 MiB. Small because parsed JSON can take seventy times
/// its bytes, and because parsing holds the thread that accepts every connection. No tool takes
/// an argument near it.
const MAX_BODY: usize = 1024 * 1024;

/// How long a caller may take to send a body, a welcome one or a refused one.
const BODY_TIMEOUT: Duration = Duration::from_secs(30);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a connection may sit without a request's headers, between requests included.
const HEAD_TIMEOUT: Duration = Duration::from_secs(75);

/// The most connections held at once. One past it is closed unanswered.
const MAX_CONNECTIONS: usize = 128;

/// How long the calls in progress are given once the server is told to stop (#2780).
///
/// 130 s, chosen against the longest a call waits on a remote that never answers: 61 s for a
/// first `retrieve` over `[index.remote]` and 122 s for a `propose` that leaves a draft in S3,
/// each of which then ends by itself with an answer. So a call that is cut off here is one
/// still moving bytes, which nothing else bounds. What runs the server has to wait longer than
/// this and [`FLUSH`] together before it kills the process: the serve component's
/// `terminationGracePeriodSeconds` is 150, and a test holds the two apart.
pub(crate) const DRAIN: Duration = Duration::from_secs(130);

/// How long the last answers are given to be written once no call is in progress.
pub(crate) const FLUSH: Duration = Duration::from_secs(2);

/// What a refusal says after its code, and what to do about it.
fn words(refusal: Refusal) -> String {
    match refusal {
        Refusal::OriginNotAllowed => "this request carried an Origin this server was not \
             started with. Pass `--allow-origin <url>` for each browser origin that may reach it."
            .to_string(),
        // Names where the token comes from and never what it is: the caller who lacks it
        // learns which header to send, and the operator learns which setting to look up.
        Refusal::Unauthorized => format!(
            "this server requires `Authorization: Bearer <token>`, carrying the token its \
             operator set in {TOKEN_VAR} or `--token-file`."
        ),
        Refusal::MalformedProtocolVersion => {
            "MCP-Protocol-Version must be a dated version such as 2025-06-18.".to_string()
        }
        Refusal::NoSseStream => format!(
            "this server sends no messages a client did not ask for, so it opens no event \
             stream. POST {ENDPOINT} instead."
        ),
        Refusal::NoSessionToDelete => {
            "this server assigns no Mcp-Session-Id, so there is no session to end.".to_string()
        }
        Refusal::MethodNotAllowed => {
            format!("{ENDPOINT} answers POST, carrying one JSON-RPC message as its body.")
        }
        Refusal::UnknownEndpoint => format!("the MCP endpoint is {ENDPOINT}."),
        Refusal::BodyTooLarge => format!("a request body may hold {MAX_BODY} bytes"),
        Refusal::BodyTimeout => format!(
            "the body did not arrive within {} s",
            BODY_TIMEOUT.as_secs()
        ),
        Refusal::BodyUnreadable => "the body broke off or could not be parsed".to_string(),
        Refusal::Loading => {
            format!("the corpus is not loaded yet; {READYZ} answers 200 once it is\n")
        }
        Refusal::Unready => "the corpus loaded and a read of it failed\n".to_string(),
        Refusal::Stopping => format!(
            "this server was told to stop and takes no new call; a call in progress is given \
             up to {} s\n",
            DRAIN.as_secs()
        ),
    }
}

/// The refusal as a response: its status, and its code before the words.
fn refuse(refusal: Refusal, why: &str) -> Response<Full<Bytes>> {
    let body = format!("{}: {why}", refusal.token());
    build(refusal.status(), TEXT, Bytes::from(body))
}

/// Whether a well-formed JSON-RPC message expects an answer.
///
/// Two variants and not three: a *refusal* is [`vet`]'s answer and is decided before a body is
/// read at all, so folding it in here would make one type model two different moments.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Outcome {
    /// A JSON-RPC request: dispatch it and answer with one JSON object.
    Answer,
    /// A JSON-RPC notification or response: 202, no body. The spec requires exactly this.
    Accepted,
}

/// Whether an `Origin` may reach this server.
///
/// **The absence of a header is not an origin.** `curl`, the OpenAI Responses API and every
/// other server-to-server client sends none, and refusing those would make the transport
/// unusable without a flag while defending against nothing: the attack the spec's MUST is
/// about is DNS rebinding, where a *browser* on some other site is made to talk to a server
/// bound to localhost — and a browser always sends `Origin`.
///
/// So: no header passes, and a header must be named. That is the whole rule.
pub(crate) fn origin_allowed(origin: Option<&str>, allowed: &[String]) -> bool {
    match origin {
        None => true,
        Some(o) => allowed.iter().any(|a| a == o),
    }
}

/// Whether a `MCP-Protocol-Version` header is well-formed.
///
/// Shape only, and the reason is worth stating because a stricter check reads as the safer
/// one. This server's payloads do not vary by protocol version — they are frozen in
/// `yidam/sdks/parity/mcp/tools.json`, and `initialize` echoes whatever version it was asked
/// for rather than negotiating one. So there is no well-formed version it *cannot* serve, and
/// a hardcoded list of the three that exist today would refuse the fourth on the day it ships,
/// asserting an incompatibility that does not exist.
///
/// What is left to reject is a header that is not a version at all, which is the other half of
/// the spec's "invalid or unsupported".
pub(crate) fn protocol_version_well_formed(v: &str) -> bool {
    let mut parts = v.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    y.len() == 4
        && m.len() == 2
        && d.len() == 2
        && [y, m, d]
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
}

/// The environment variable a bearer token is read from (#939).
pub(crate) const TOKEN_VAR: &str = crate::env::SERVE_TOKEN.name;

/// A token's SHA-256. What the server keeps instead of the token itself.
pub(crate) type TokenDigest = [u8; 32];

fn digest(token: &str) -> TokenDigest {
    Sha256::digest(token.as_bytes()).into()
}

/// The bearer token this server requires, or `None` when it requires none (#939).
///
/// From [`TOKEN_VAR`] or from `--token-file`, and never from a literal flag: argv is in `ps`
/// and in shell history, and an environment variable and a file are both places an operator
/// already keeps a secret. `env` is a parameter so this is testable without mutating the
/// process environment.
///
/// **Both at once is refused**, not resolved by precedence. Either one alone is a complete
/// answer, so a second one is a setting somebody forgot, and whichever lost would be the one
/// its author believed was in force.
///
/// **An empty token is refused**, not read as "off". `YIDAM_SERVE_TOKEN=` is what an unset
/// secret in a template expands to, and a server that started open from it would be the
/// failure this exists to prevent, delivered silently.
///
/// Surrounding whitespace is trimmed, which is the trailing newline `echo > file` writes. A
/// token that cannot travel in a header — a space or a control byte inside it — is refused,
/// because no client could ever send it and every request would be a 401.
pub(crate) fn token_source(
    env: &Env,
    token_file: Option<&std::path::Path>,
) -> Result<Option<TokenDigest>> {
    // Read raw: this is the one variable whose empty value is refused rather than unset.
    let from_env = match env.raw(&SERVE_TOKEN) {
        None => None,
        Some(v) => Some(
            v.to_str()
                .with_context(|| format!("{TOKEN_VAR} is not valid UTF-8"))?
                .to_string(),
        ),
    };
    let (raw, origin) = match (from_env, token_file) {
        (None, None) => return Ok(None),
        (Some(_), Some(path)) => anyhow::bail!(
            "{TOKEN_VAR} is set and `--token-file {}` was passed. Use one: either alone names \
             the token, and with both, one of them is a setting someone believes is in force.",
            path.display()
        ),
        (Some(v), None) => (v, TOKEN_VAR.to_string()),
        (None, Some(path)) => (
            std::fs::read_to_string(path)
                .with_context(|| format!("cannot read `--token-file {}`", path.display()))?,
            format!("`--token-file {}`", path.display()),
        ),
    };
    let token = raw.trim();
    if token.is_empty() {
        anyhow::bail!(
            "{origin} is empty. An empty token is not \"no token\": unset it to serve without \
             authentication, or set it to a secret such as `openssl rand -hex 32` prints."
        );
    }
    if !token.bytes().all(|b| b.is_ascii_graphic()) {
        anyhow::bail!(
            "{origin} holds a space or a non-printing character, which no client can send in \
             an `Authorization` header. Use printable ASCII, such as `openssl rand -hex 32` \
             prints."
        );
    }
    Ok(Some(digest(token)))
}

/// Whether a request's `Authorization` header carries the configured token.
///
/// With no token configured, everything passes and the header is not read: a server started
/// without one behaves exactly as it did before #939.
///
/// The scheme is matched without regard to case, as RFC 7235 asks. The comparison is between
/// SHA-256 digests, which are always 32 bytes, so its time says nothing about the token's
/// length; and every byte is compared, so it says nothing about where they first differ.
pub(crate) fn authorized(authorization: Option<&str>, required: Option<&TokenDigest>) -> bool {
    let Some(required) = required else {
        return true;
    };
    let Some((scheme, token)) = authorization.and_then(|h| h.trim().split_once(' ')) else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let offered = digest(token.trim());
    offered
        .iter()
        .zip(required.iter())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// The bearer token in an `Authorization` header, if the scheme is `Bearer` (in any case, as
/// RFC 7235 asks).
fn bearer(authorization: Option<&str>) -> Option<&str> {
    let (scheme, token) = authorization?.trim().split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|t| !t.is_empty())
}

/// How a caller proves who it is. One of three, and never two at once: the MCP authorization
/// spec says a resource server *"MUST NOT accept … any other tokens"* than the ones issued for
/// it, so `--oauth` beside a static token is refused at startup rather than ordered.
#[derive(Debug, Default)]
pub(crate) enum Auth {
    /// Nothing required (#939's default).
    #[default]
    None,
    /// One shared secret (#939): who may connect, and nobody in particular.
    Static(TokenDigest),
    /// An access token from the deployer's issuer, for this resource (#427).
    Provider(Box<OAuthGate>),
}

/// The verifier and everything a response needs from it, built once so no request path
/// formats a header or serialises a document.
#[derive(Debug)]
pub(crate) struct OAuthGate {
    pub(crate) verifier: Verifier,
    metadata: Bytes,
    challenge: HeaderValue,
    challenge_invalid: HeaderValue,
    unauthorized: String,
}

impl OAuthGate {
    pub(crate) fn new(verifier: Verifier) -> Result<Self> {
        let settings = verifier.settings();
        let header = |invalid| {
            HeaderValue::from_str(&settings.challenge(invalid))
                .context("`resource` cannot be carried in a WWW-Authenticate header")
        };
        Ok(Self {
            metadata: Bytes::from(settings.metadata().to_string()),
            challenge: header(false)?,
            challenge_invalid: header(true)?,
            unauthorized: format!(
                "this server requires `Authorization: Bearer <token>`, carrying an access \
                 token for {} from {}. The metadata at {} says where to get one.",
                settings.resource,
                settings.issuer,
                oauth::METADATA_PATH,
            ),
            verifier,
        })
    }
}

impl Auth {
    /// Who this request is from, or `None` if it proved nothing the server asked for.
    ///
    /// A rejected access token's reason goes to stderr and never to the caller: RFC 6750 asks
    /// only that the caller learn the token was invalid, and the reason would tell someone
    /// forging one which check to work on next.
    pub(crate) fn authorize(&self, authorization: Option<&str>) -> Option<Caller> {
        match self {
            Self::None => Some(Caller::Anonymous),
            Self::Static(required) => {
                authorized(authorization, Some(required)).then_some(Caller::Token)
            }
            Self::Provider(gate) => {
                let token = bearer(authorization)?;
                match gate.verifier.verify(token, oauth::now()) {
                    Ok(sub) => Some(Caller::Subject(sub)),
                    Err(oauth::Rejected(why)) => {
                        log_line!("oauth: refused a bearer token: {why}");
                        None
                    }
                }
            }
        }
    }

    /// The `WWW-Authenticate` a 401 carries. Under OAuth it names the metadata document (RFC
    /// 9728 §5.1), and says `invalid_token` when one was offered. Otherwise the bare scheme:
    /// pointing a client at a document this server does not serve would start a discovery it
    /// cannot finish.
    fn challenge(&self, offered: bool) -> HeaderValue {
        match self {
            Self::Provider(gate) if offered => gate.challenge_invalid.clone(),
            Self::Provider(gate) => gate.challenge.clone(),
            _ => HeaderValue::from_static("Bearer realm=\"yidam\""),
        }
    }

    /// What the 401 says after its code. Under OAuth it names the issuer rather than a setting the caller
    /// cannot see.
    fn unauthorized(&self) -> String {
        match self {
            Self::Provider(gate) => gate.unauthorized.clone(),
            _ => words(Refusal::Unauthorized),
        }
    }

    /// The verifier, when there is one.
    pub(crate) fn oauth(&self) -> Option<&Verifier> {
        match self {
            Self::Provider(gate) => Some(&gate.verifier),
            _ => None,
        }
    }
}

/// What this server admits, set once at startup: the browser origins it names and how a
/// caller authenticates. One value rather than separate arguments, so a further check does not
/// grow [`vet`]'s signature again.
#[derive(Debug, Default)]
pub(crate) struct Policy {
    pub(crate) origins: Vec<String>,
    pub(crate) auth: Auth,
}

impl Policy {
    /// The path a request names, where this server has one there.
    fn route(&self, path: &str) -> Option<Route> {
        Route::at(path, matches!(self.auth, Auth::Provider(_)))
    }
}

/// The address `--bind` names, or a refusal saying which to write instead (#1259).
///
/// An IP address and nothing else, and the two halves of that are separate reasons.
///
/// **IPv6 is parsed, not formatted.** Gluing `{bind}:{port}` into one string and parsing a
/// `SocketAddr` from it cannot work for a bare IPv6 address, which needs brackets to carry a
/// port — so `::1` and `::` both failed. The port is joined with [`SocketAddr::new`] instead,
/// and a bracketed `[::1]` is accepted too, since that is how a URL spells it.
///
/// **A name is refused, not resolved.** [`super::is_loopback`] decides what a bind may serve:
/// `act` only on loopback, and the warning off it. It can only judge what it is shown, and a
/// name resolves to whatever the resolver says at start-up — `localhost` included, which is an
/// `/etc/hosts` line and not a guarantee. Refusing names keeps the address the gate judged and
/// the address the socket bound the same address.
pub(crate) fn bind_address(bind: &str) -> Result<IpAddr> {
    let bare = bind
        .strip_prefix('[')
        .and_then(|b| b.strip_suffix(']'))
        .unwrap_or(bind);
    bare.parse::<IpAddr>().map_err(|_| {
        anyhow::anyhow!(
            "`--bind {bind}` is not an IP address. `--bind` takes an address, not a name, so \
             the loopback rule judges the address that is bound: 127.0.0.1 or ::1 for this \
             machine, 0.0.0.0 or :: for every interface."
        )
    })
}

/// Which question a probe asks.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Probe {
    /// [`HEALTHZ`].
    Live,
    /// [`READYZ`].
    Ready,
}

/// What a request is, decided before its body is read.
#[derive(Debug, PartialEq, Eq, Clone)]
pub(crate) enum Admission {
    /// A probe, answered without any other check — see the module header.
    Probe(Probe),
    /// RFC 9728's metadata document, under `--oauth` only. Before every check, as the probes
    /// are: it is how a client that has no token finds out where to get one, and a browser
    /// client fetches it from whatever origin it runs on.
    Metadata,
    /// Refused, for the reason given.
    Refused(Refusal),
    /// A JSON-RPC message for [`ENDPOINT`], from this caller.
    Mcp(Caller),
}

/// Admit one request: a probe first, and then everything [`vet`] decides.
///
/// A probe is a GET or a HEAD and nothing else, so a POST to [`READYZ`] is a request for an
/// endpoint that does not exist and meets every check that request would.
pub(crate) fn admit(
    method: &Method,
    path: &str,
    origin: Option<&str>,
    authorization: Option<&str>,
    protocol_version: Option<&str>,
    policy: &Policy,
) -> Admission {
    match policy.route(path).filter(|route| route.accepts(method)) {
        Some(Route::Live) => return Admission::Probe(Probe::Live),
        Some(Route::Ready) => return Admission::Probe(Probe::Ready),
        Some(Route::Metadata) => return Admission::Metadata,
        Some(Route::Mcp) | None => {}
    }
    match vet(
        method,
        path,
        origin,
        authorization,
        protocol_version,
        policy,
    ) {
        Err(refusal) => Admission::Refused(refusal),
        Ok(caller) => Admission::Mcp(caller),
    }
}

/// The answer to a probe: a body naming no corpus content, or why it is not ready.
///
/// `state` is `None` until the load finishes. Ready means more than loaded: the summary
/// resource is computed from the loaded corpus, and only its success reaches the caller —
/// never the summary itself.
pub(crate) fn probe_answer(
    probe: Probe,
    state: Option<&ServerState>,
) -> Result<&'static str, Refusal> {
    match (probe, state) {
        (Probe::Live, _) => Ok("live\n"),
        (Probe::Ready, None) => Err(Refusal::Loading),
        (Probe::Ready, Some(state)) => {
            readiness(super::resources::read(state, "yidam://graph/summary").is_ok())
        }
    }
}

/// Whether a loaded corpus is ready: whether the read of it `answered`.
fn readiness(answered: bool) -> Result<&'static str, Refusal> {
    if answered {
        Ok("ready\n")
    } else {
        Err(Refusal::Unready)
    }
}

/// The transport's decision about one request, before the body is parsed: who sent it, or why
/// it is refused.
pub(crate) fn vet(
    method: &Method,
    path: &str,
    origin: Option<&str>,
    authorization: Option<&str>,
    protocol_version: Option<&str>,
    policy: &Policy,
) -> Result<Caller, Refusal> {
    // Origin first: it is the check that must not be reachable around, so it runs before the
    // request is classified at all — including on the paths that are refused anyway.
    if !origin_allowed(origin, &policy.origins) {
        return Err(Refusal::OriginNotAllowed);
    }
    // Then the token, before anything that would tell a caller about the endpoint. A caller
    // without it gets the same 401 on every path and method, so it cannot learn which path
    // exists by comparing a 404 against a 405.
    let Some(caller) = policy.auth.authorize(authorization) else {
        return Err(Refusal::Unauthorized);
    };
    if let Some(v) = protocol_version {
        if !protocol_version_well_formed(v) {
            return Err(Refusal::MalformedProtocolVersion);
        }
    }
    if policy.route(path) != Some(Route::Mcp) {
        return Err(Refusal::UnknownEndpoint);
    }
    match *method {
        _ if Route::Mcp.accepts(method) => Ok(caller),
        Method::GET => Err(Refusal::NoSseStream),
        Method::DELETE => Err(Refusal::NoSessionToDelete),
        _ => Err(Refusal::MethodNotAllowed),
    }
}

/// Whether a JSON-RPC message expects an answer.
///
/// The same rule `run_loop` applies on stdio, and deliberately the same code shape: a message
/// with a non-null `id` is a request, and everything else is a notification or a response that
/// this server has nothing to say back to.
pub(crate) fn classify(msg: &Value) -> Outcome {
    match msg.get("id").filter(|v| !v.is_null()) {
        Some(_) => Outcome::Answer,
        None => Outcome::Accepted,
    }
}

/// Dispatch one JSON-RPC request body and render the JSON-RPC response.
///
/// Identical in every respect to the stdio loop's arm, because it calls what [`super::handle`]
/// calls. Beside the response, the snapshot a write left: see [`Served`].
fn answer(state: &ServerState, caller: &Caller, msg: &Value) -> (Value, Option<ServerState>) {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let method = msg["method"].as_str().unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let (answer, reloaded) = super::answered_as(state, caller, method, &params);
    let response = match answer {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": e.code, "message": e.message}
        }),
    };
    (response, reloaded)
}

/// The corpus every call answers from, and the turn a write takes (#2715).
///
/// # A call holds a snapshot, and no lock
///
/// A call takes the snapshot in place when it starts and answers from it to its end. Nothing
/// is held meanwhile, so a call waiting on a remote that never answers delays no other: not a
/// `get_node`, and not a second `retrieve`, beyond the embedder the two share
/// ([`crate::retrieval`]).
///
/// # A write replaces the snapshot, whole
///
/// `propose` and `doubt` write a branch and then read the corpus again. That read builds a
/// second state beside the first ([`ServerState::reloaded`]), and [`Self::replace`] puts it in
/// place before the write is answered. So:
///
/// - a read in progress finishes on the corpus it started from, which is the one before the
///   write;
/// - a read that arrives while a write runs answers from that same corpus, and does not wait;
/// - a read that arrives after the write was answered answers from the corpus after it.
///
/// No read answers from part of each. The cost is two snapshots in memory from the reload
/// until the last read of the old one ends, where one lock held a single state.
///
/// # Writes take turns
///
/// One at a time, in the order they asked, and a queued one holds no thread. Two at once
/// would each plan against the same commit and the later reload could put the earlier
/// corpus back. A `propose` that leaves a draft takes the same turn, which is what keeps a
/// person to one draft per commit. So a write waiting on a vault that never answers holds
/// every other write for as long, and no read.
///
/// # Why not a read-write lock
///
/// It needs the same `Sync` state and gives less. A write waiting for it holds back every
/// read that arrives after, so one stalled `retrieve` and one `propose` behind it would stop
/// the server again; and a write would hold it for the whole of its own work.
pub(crate) struct Served {
    /// Held only to copy the pointer out or to put another in: never across a call.
    current: RwLock<Arc<ServerState>>,
    writing: Arc<tokio::sync::Mutex<()>>,
}

impl Served {
    fn new(state: ServerState) -> Self {
        // Many calls read one state at once, which the compiler is asked about here and not
        // at the first use: under `vector-read` the embedder was a `RefCell`.
        const fn shared<T: Send + Sync>() {}
        const _: () = shared::<ServerState>();
        Self {
            current: RwLock::new(Arc::new(state)),
            writing: Arc::default(),
        }
    }

    /// The corpus as it is now, kept whole for as long as the caller holds it.
    fn snapshot(&self) -> Arc<ServerState> {
        let current = self.current.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&current)
    }

    /// Put `next` in place for every call that starts after this returns.
    fn replace(&self, next: ServerState) {
        let next = Arc::new(next);
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = next;
    }
}

/// One response constructor, and no fallible step in it.
///
/// `Response::builder()` returns a `Result` because a header name or value can be invalid, so
/// every use of it here would end in an `expect` over a literal. Setting the parts directly with
/// `HeaderValue::from_static` moves that check to compile time and leaves no panic path in a
/// network-facing loop.
fn build(status: StatusCode, content_type: &'static str, body: Bytes) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

/// An answer. Its status is a [`Success`], and [`refuse`] takes a [`Refusal`], so a status the
/// contract does not declare has no way out of this file.
fn respond(status: Success, content_type: &'static str, body: Bytes) -> Response<Full<Bytes>> {
    build(status.status(), content_type, body)
}

const TEXT: &str = "text/plain; charset=utf-8";

fn json_response(value: &Value) -> Response<Full<Bytes>> {
    let body = Bytes::from(value.to_string());
    respond(Success::Ok, "application/json", body)
}

/// Read and discard a refused request's body, before answering it.
///
/// A server that responds to a `Connection: close` request without consuming the body
/// closes a socket with unread data in its receive queue, and Linux answers that with an RST
/// rather than a FIN — so a client that has the whole response still sees "connection reset
/// by peer" on its last read. This is why nginx has `lingering_close`. The refusal is already
/// decided; draining only makes the goodbye graceful.
///
/// Measured, and stated precisely because it is NOT what fixed the Linux test failure this
/// was first written for: bisected in a container, this change alone took that failure from
/// three to two. It removes real resets; it was not the cause.
///
/// Bounded, because this runs before any check that the caller is welcome: hyper's `Limited`
/// stops reading past the cap, and a body larger than that is an oversized request being
/// refused, which has no claim on politeness. A caller that sends nothing gets
/// [`DRAIN_TIMEOUT`].
async fn drain<B: hyper::body::Body>(body: B, limit: Duration)
where
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let body = Limited::new(body, DRAIN_LIMIT).collect();
    let _ = tokio::time::timeout(limit.min(DRAIN_TIMEOUT), body).await;
}

/// Read a welcome request's body, within [`MAX_BODY`] and `limit`, or the refusal.
async fn read_body<B>(body: B, limit: Duration) -> Result<Bytes, (Refusal, String)>
where
    B: hyper::body::Body,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match tokio::time::timeout(limit, Limited::new(body, MAX_BODY).collect()).await {
        Ok(Ok(body)) => Ok(body.to_bytes()),
        Ok(Err(e)) if e.is::<LengthLimitError>() => {
            Err((Refusal::BodyTooLarge, words(Refusal::BodyTooLarge)))
        }
        Ok(Err(e)) => {
            let why = words(Refusal::BodyUnreadable);
            Err((Refusal::BodyUnreadable, format!("{why}: {e}")))
        }
        Err(_) => Err((Refusal::BodyTimeout, words(Refusal::BodyTimeout))),
    }
}

/// [`answer`], on a blocking thread, beside every other call in progress.
///
/// A tool can reach the network, embed a query or run git, and any of them takes seconds. On
/// the accept thread that stopped every connection and [`HEALTHZ`] for as long (#2696), and
/// behind one lock it stopped every other call (#2715). What bounds a call is what it does;
/// each outbound client states its limits.
///
/// A call that may write waits its turn first: see [`Served`]. That wait is async, so a
/// queued write holds no thread, and one whose caller has gone is dropped. A call that has
/// started runs to its end whoever is listening.
async fn dispatch(served: &Arc<Served>, caller: Caller, msg: Value) -> Value {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let turn = match super::writes(&msg) {
        true => Some(Arc::clone(&served.writing).lock_owned().await),
        false => None,
    };
    let served = Arc::clone(served);
    let call = move || {
        // Held to the end of the call, past the reload: the next write plans against it.
        let _turn = turn;
        let state = served.snapshot();
        let (response, reloaded) = answer(&state, &caller, &msg);
        // Before the answer is sent, so the caller's next read is of what it wrote.
        if let Some(reloaded) = reloaded {
            served.replace(reloaded);
        }
        response
    };
    tokio::task::spawn_blocking(call).await.unwrap_or_else(|_| {
        // The panic itself is on stderr, which is the operator's and not the caller's.
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32603, "message": "internal error: the call panicked"}
        })
    })
}

/// What the accept thread knows about stopping (#2780): whether the server was told to, and
/// how many calls it has yet to answer.
#[derive(Default)]
pub(crate) struct Stop {
    told: Cell<bool>,
    calls: Cell<usize>,
    /// Told when the last call in progress is answered.
    idle: tokio::sync::Notify,
}

impl Stop {
    /// Count a call as in progress until what this returns is dropped.
    fn call(self: &Rc<Self>) -> InProgress {
        self.calls.set(self.calls.get() + 1);
        InProgress(Rc::clone(self))
    }
}

/// One call in progress. Dropped when its answer is handed to the connection, or when its
/// caller has gone and nobody is left to answer.
struct InProgress(Rc<Stop>);

impl Drop for InProgress {
    fn drop(&mut self) {
        let left = self.0.calls.get().saturating_sub(1);
        self.0.calls.set(left);
        if left == 0 {
            self.0.idle.notify_one();
        }
    }
}

/// What the wait for the calls in progress came to.
#[derive(Debug, PartialEq, Eq)]
enum Drained {
    /// Every call was answered.
    Answered,
    /// The time ran out, or the server was told a second time, with this many unanswered.
    CutOff(usize),
}

/// Wait for every call in progress to be answered, for `calls` at most, and then for the
/// connections to write the answers and close, for `answers` at most.
///
/// The second wait is short and is not for calls: a connection that never sent a request is
/// still open, and is not waited for.
async fn drained(stop: &Stop, connections: &Rc<()>, calls: Duration, answers: Duration) -> Drained {
    let answered = async {
        while stop.calls.get() > 0 {
            stop.idle.notified().await;
        }
    };
    if tokio::time::timeout(calls, answered).await.is_err() {
        return Drained::CutOff(stop.calls.get());
    }
    let closed = async {
        while Rc::strong_count(connections) > 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let _ = tokio::time::timeout(answers, closed).await;
    Drained::Answered
}

/// The signals that ask the server to stop: `SIGTERM` and `SIGINT`, or Ctrl-C where there are
/// no signals.
///
/// Listening is also what lets `SIGTERM` reach a server that is process 1 in its container.
/// The kernel gives process 1 only the signals it has a handler for, so a server that handled
/// none ran on until it was killed.
struct Signals {
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    interrupt: Option<tokio::signal::unix::Signal>,
}

impl Signals {
    /// Called inside the runtime, which is what delivers them. A signal that cannot be
    /// listened for keeps its default action, and the server says so.
    #[cfg(unix)]
    fn listen() -> Self {
        use tokio::signal::unix::{signal, SignalKind};
        let listen = |kind, name: &str| match signal(kind) {
            Ok(signal) => Some(signal),
            Err(e) => {
                log_line!("yidam: cannot listen for {name} ({e}), so it ends this server at once");
                None
            }
        };
        Self {
            terminate: listen(SignalKind::terminate(), "SIGTERM"),
            interrupt: listen(SignalKind::interrupt(), "SIGINT"),
        }
    }

    #[cfg(not(unix))]
    fn listen() -> Self {
        Self {}
    }

    /// The name of the next one to arrive.
    #[cfg(unix)]
    async fn next(&mut self) -> &'static str {
        async fn arrived(signal: &mut Option<tokio::signal::unix::Signal>) {
            let Some(signal) = signal else {
                return std::future::pending().await;
            };
            if signal.recv().await.is_none() {
                std::future::pending::<()>().await;
            }
        }
        tokio::select! {
            () = arrived(&mut self.terminate) => "SIGTERM",
            () = arrived(&mut self.interrupt) => "SIGINT",
        }
    }

    #[cfg(not(unix))]
    async fn next(&mut self) -> &'static str {
        match tokio::signal::ctrl_c().await {
            Ok(()) => "Ctrl-C",
            Err(_) => std::future::pending().await,
        }
    }
}

/// Serve one HTTP request. The only function here that touches hyper types.
///
/// `state` is empty until the load finishes, and is set once. `body_timeout` is
/// [`BODY_TIMEOUT`], and shorter in a test.
async fn serve_one<B>(
    state: &OnceCell<Arc<Served>>,
    stop: &Rc<Stop>,
    policy: &Policy,
    body_timeout: Duration,
    req: Request<B>,
) -> Response<Full<Bytes>>
where
    B: hyper::body::Body,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let header = |name: &str| {
        req.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let origin = header("origin");
    let authorization = header(AUTHORIZATION.as_str());
    let version = header("mcp-protocol-version");
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    // A token naming a key not in hand is how an issuer's key rotation looks from here, so the key
    // set is fetched again, as it is once too old — at most once a minute, and only for a caller
    // the origin check would let through. The one `.await` in the admission path, and it is
    // here rather than in `vet` so the policy stays a pure function of the request.
    if let (Some(verifier), Some(token)) = (policy.auth.oauth(), bearer(authorization.as_deref())) {
        if origin_allowed(origin.as_deref(), &policy.origins) && verifier.wants_refresh(token) {
            verifier.refresh().await;
        }
    }

    let caller = match admit(
        &method,
        &path,
        origin.as_deref(),
        authorization.as_deref(),
        version.as_deref(),
        policy,
    ) {
        Admission::Probe(probe) => {
            let answer = match (probe, stop.told.get()) {
                // Before anything about the corpus: whatever balances load takes a server
                // that says this out of service. It is still live.
                (Probe::Ready, true) => Err(Refusal::Stopping),
                _ => {
                    let state = state.get().map(|served| served.snapshot());
                    probe_answer(probe, state.as_deref())
                }
            };
            return match answer {
                Ok(body) => respond(Success::Ok, TEXT, Bytes::from(body)),
                Err(refusal) => refuse(refusal, &words(refusal)),
            };
        }
        Admission::Metadata => {
            let body = match &policy.auth {
                Auth::Provider(gate) => gate.metadata.clone(),
                _ => Bytes::new(),
            };
            return respond(Success::Ok, "application/json", body);
        }
        Admission::Refused(refusal) => {
            drain(req.into_body(), body_timeout).await;
            if refusal == Refusal::Unauthorized {
                // A 401 must name its scheme (RFC 7235 §3.1), and under `--oauth` where the
                // metadata is (RFC 9728 §5.1).
                let mut response = refuse(refusal, &policy.auth.unauthorized());
                response.headers_mut().insert(
                    WWW_AUTHENTICATE,
                    policy.auth.challenge(authorization.is_some()),
                );
                return response;
            }
            return refuse(refusal, &words(refusal));
        }
        Admission::Mcp(caller) => caller,
    };
    // After the policy, so a caller the policy refuses learns nothing — not even that the
    // server is stopping, or still loading.
    if stop.told.get() {
        drain(req.into_body(), body_timeout).await;
        return refuse(Refusal::Stopping, &words(Refusal::Stopping));
    }
    // Counted from here, before the body is read: a call whose body is on its way when the
    // server is told to stop is a call in progress.
    let _call = stop.call();
    let Some(state) = state.get() else {
        drain(req.into_body(), body_timeout).await;
        return refuse(Refusal::Loading, &words(Refusal::Loading));
    };

    let body = match read_body(req.into_body(), body_timeout).await {
        Ok(b) => b,
        Err((refusal, why)) => return refuse(refusal, &why),
    };
    let msg: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            // A parse error is a JSON-RPC concern, not an HTTP one: the request arrived
            // intact, so it is answered with the same -32700 the stdio loop sends.
            return json_response(&json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": format!("parse error: {e}")}
            }));
        }
    };

    match classify(&msg) {
        Outcome::Answer => json_response(&dispatch(state, caller, msg).await),
        // 202 with no body, which the spec requires in those words for a notification or a
        // response. The stdio loop's equivalent is writing nothing at all.
        Outcome::Accepted => {
            let mut response = Response::new(Full::new(Bytes::new()));
            *response.status_mut() = Success::Accepted.status();
            response
        }
    }
}

/// Serve MCP over HTTP until the process is told to stop.
///
/// The socket is bound first and the corpus loaded after, by `load` on a blocking thread, so
/// [`HEALTHZ`] answers from the moment the port is held. `announce` runs once the load
/// finishes, before the address line, which is where the banner and the exposure warning
/// belong: both describe the loaded corpus. A load that fails ends the process, with the
/// load's own error. So does a listener that is gone, and no other failure to accept: see
/// [`super::accept`].
///
/// # One thread for connections, and a blocking thread for each call
///
/// Connections interleave on this thread, on a [`tokio::task::LocalSet`]: reading a request,
/// deciding whether it is admitted and answering a probe take no time worth sharing out. The
/// OAuth verifier in `policy` holds its keys in a [`std::cell::RefCell`], and a `LocalSet`
/// needs neither `Send` nor `Sync` of it.
///
/// Answering a call can take seconds, so [`dispatch`] does it on a blocking thread, and as
/// many calls are answered at once as there are connections asking: at most
/// [`MAX_CONNECTIONS`]. They share one [`ServerState`] and none of them holds it: [`Served`].
///
/// # Told to stop
///
/// On `SIGTERM` or `SIGINT` ([`Signals`]) the server stops taking calls and answers the ones
/// in progress (#2780). From that moment [`READYZ`] and a new call to [`ENDPOINT`] are
/// answered [`Refusal::Stopping`], [`HEALTHZ`] still says live, and each connection closes
/// once the request it is answering is answered. The listener stays bound, so the refusal is
/// something a caller is told and not a connection it cannot make.
///
/// The calls in progress are given [`DRAIN`], and their answers [`FLUSH`] to be written. Then
/// this returns `Ok` and the process exits 0, whether or not every call was answered: stopping
/// is what was asked for, and a line on stderr says how many were cut off. A second signal
/// ends the wait at once, so a person at a terminal is not held by a call they do not care
/// about. A call that is cut off may have written its branch or left its draft already.
pub(crate) fn serve(
    ip: IpAddr,
    port: u16,
    policy: Policy,
    load: impl FnOnce() -> Result<ServerState> + Send + 'static,
    announce: impl FnOnce(&ServerState),
    announcing: Option<super::announce::Pending>,
) -> Result<()> {
    let addr = SocketAddr::new(ip, port);
    // What `/healthz` names this server as, for a reader of its announcement (RFC-0104 §3).
    // Only on a server that announces: one that does not answers as it always has.
    let instance: Option<HeaderValue> = announcing
        .as_ref()
        .and_then(|pending| HeaderValue::from_str(pending.instance()).ok());

    // The crate's one runtime (#930), not a private one. The `LocalSet` runs on this thread
    // inside its `block_on`, which is where the `Rc`s below need it to. A `retrieve` over
    // `[index.remote]` reaches the S3 Vectors transport from a blocking thread of the same
    // runtime, whose `block_on` knows where it is and does not panic on it.
    let local = tokio::task::LocalSet::new();
    crate::runtime::block_on_local(local.run_until(async move {
        let state: Rc<OnceCell<Arc<Served>>> = Rc::new(OnceCell::new());
        let policy = Rc::new(policy);

        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("cannot bind {addr}"))?;

        // The address the socket actually got, not the one that was asked for. They differ
        // exactly when `--port 0` was passed, which is how a caller says "any free port" —
        // and a caller who does that has no other way to learn the answer.
        let bound = listener.local_addr().unwrap_or(addr);

        // No `http://` in this line: the address line below is the one that says the MCP
        // endpoint is served, and it is not yet.
        log_line!("yidam: bound {bound}, loading the corpus; {HEALTHZ} answers now");
        // Written, and not only queued, before anyone is served: a supervisor reads the port here.
        crate::stderr::flush();

        let slots = Rc::new(());
        let stop = Rc::new(Stop::default());
        // Tells each connection to answer the request it has and take no other.
        let (closing, _) = tokio::sync::watch::channel(false);
        let mut signals = Signals::listen();
        let connect = |stream: tokio::net::TcpStream| {
            // Counted by the clones the connection tasks hold.
            if Rc::strong_count(&slots) > MAX_CONNECTIONS {
                return;
            }
            let slot = Rc::clone(&slots);
            let state = Rc::clone(&state);
            let stop = Rc::clone(&stop);
            let policy = Rc::clone(&policy);
            let instance = instance.clone();
            let mut closing = closing.subscribe();
            tokio::task::spawn_local(async move {
                let _slot = slot;
                let service = service_fn(move |req| {
                    let state = Rc::clone(&state);
                    let stop = Rc::clone(&stop);
                    let policy = Rc::clone(&policy);
                    let instance = instance.clone();
                    async move {
                        let live = req.uri().path() == HEALTHZ;
                        let mut answer = serve_one(&state, &stop, &policy, BODY_TIMEOUT, req).await;
                        if let (true, Some(instance)) = (live, instance) {
                            answer
                                .headers_mut()
                                .insert(super::announce::INSTANCE_HEADER, instance);
                        }
                        Ok::<_, Infallible>(answer)
                    }
                });
                // A connection made while the server is stopping is answered once, so that
                // its probe or its refusal is read, and closed. One made before is told when
                // the server is: hyper then answers the request it has and takes no other.
                // It closes a connection that has sent nothing, which is why the first kind
                // is not told the same way.
                let stopping = *closing.borrow();
                let connection = hyper::server::conn::http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(HEAD_TIMEOUT)
                    .keep_alive(!stopping)
                    .serve_connection(TokioIo::new(stream), service);
                let mut connection = std::pin::pin!(connection);
                let served = tokio::select! {
                    served = connection.as_mut() => served,
                    _ = closing.wait_for(|closing| *closing), if !stopping => {
                        connection.as_mut().graceful_shutdown();
                        connection.await
                    }
                };
                // A connection that fails is that client's problem, not the server's:
                // report it and keep serving, or one malformed request ends the
                // process.
                if let Err(e) = served {
                    log_line!("connection error: {e}");
                }
            });
        };

        let mut loading = tokio::task::spawn_blocking(load);
        let mut announce = Some(announce);
        let mut announcing = announcing;
        // Held from the moment the endpoint answers until the server is told to stop.
        let mut announced = None;
        let mut accepting = Accepting::default();
        let say = |line: String| log_line!("yidam: {line}");
        let told = loop {
            tokio::select! {
                loaded = &mut loading, if state.get().is_none() => {
                    let loaded = loaded.context("loading the corpus panicked")??;
                    if let Some(announce) = announce.take() {
                        announce(&loaded);
                    }
                    // Set once, here, and never again: the cell is empty only until this line.
                    let domain = loaded.domain.clone();
                    let _ = state.set(Arc::new(Served::new(loaded)));
                    // The endpoint answers from the line above, and not before. Written ahead
                    // of the address line, so whoever waits for that line finds the file.
                    if let Some(pending) = announcing.take() {
                        announced = super::announce::announce_or_say(pending, bound, &domain);
                    }
                    // stderr, not stdout: an HTTP client has no stderr to read, but a person
                    // running the command in a terminal does, and stdout carries no protocol
                    // here to pollute. #424 is the issue for the connect-time facts a remote
                    // client cannot see at all.
                    //
                    // Kept though the queue is full: a supervisor may be waiting for it.
                    log_always(format_args!("yidam MCP over HTTP on http://{bound}{ENDPOINT}"));
                    if policy.origins.is_empty() {
                        log_line!(
                            "  no --allow-origin: a request carrying an Origin header will be \
                             refused, which is every browser and no server-to-server client"
                        );
                    }
                }
                accepted = accepting.next(|| listener.accept(), say) => {
                    let (stream, _peer) = accepted.with_context(|| {
                        format!("the listener on {bound} is gone, so no client can connect")
                    })?;
                    connect(stream);
                }
                signal = signals.next() => break signal,
            }
        };

        stop.told.set(true);
        let _ = closing.send(true);
        // Withdrawn before the drain: from here a new call is refused, and a reader told that
        // this server is running would be told something false.
        drop(announced);
        // Kept though the queue is full: it is how an operator learns why calls are refused.
        log_always(format_args!(
            "yidam: {told}: taking no new call. {} in progress, given up to {} s; a second \
             signal ends it now",
            stop.calls.get(),
            DRAIN.as_secs()
        ));
        crate::stderr::flush();
        let mut waited = std::pin::pin!(drained(&stop, &slots, DRAIN, FLUSH));
        let left = loop {
            tokio::select! {
                left = &mut waited => break left,
                // Still accepted, so a probe is answered and a new call is told why not.
                accepted = accepting.next(|| listener.accept(), say) => {
                    let (stream, _peer) = accepted.with_context(|| {
                        format!("the listener on {bound} is gone, so no client can connect")
                    })?;
                    connect(stream);
                }
                _ = signals.next() => break Drained::CutOff(stop.calls.get()),
            }
        };
        match left {
            Drained::Answered | Drained::CutOff(0) => {
                log_always(format_args!(
                    "yidam: stopped, with every call in progress answered"
                ));
            }
            Drained::CutOff(unanswered) => log_always(format_args!(
                "yidam: stopped, with {unanswered} call(s) in progress cut off unanswered"
            )),
        }
        // The process ends next, and a line still queued would go with it.
        crate::stderr::flush();
        Ok(())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origins(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // ── the body ──────────────────────────────────────────────────────────────

    fn read(body: Full<Bytes>) -> Result<Bytes, (Refusal, String)> {
        crate::runtime::block_on(read_body(body, BODY_TIMEOUT))
    }

    #[test]
    fn a_body_is_read_up_to_its_limit_and_refused_past_it() {
        let at = Full::new(Bytes::from(vec![b' '; MAX_BODY]));
        assert_eq!(read(at).unwrap().len(), MAX_BODY);
        let past = Full::new(Bytes::from(vec![b' '; MAX_BODY + 1]));
        assert_eq!(read(past).unwrap_err().0, Refusal::BodyTooLarge);
    }

    /// A client that sends its headers and then nothing.
    #[test]
    fn a_body_that_never_arrives_is_given_up_on() {
        let waited = read_body(Sent::Silent, Duration::from_millis(20));
        let (refusal, _) = crate::runtime::block_on(waited).unwrap_err();
        assert_eq!(refusal, Refusal::BodyTimeout);
    }

    // ── Origin ────────────────────────────────────────────────────────────────

    /// A server-to-server client sends no Origin, and must not be refused for it.
    ///
    /// The OpenAI Responses API and `curl` are both in this case. Refusing them would make
    /// `--http` unusable without a flag while defending against nothing, because the attack
    /// the check exists for is a browser one and a browser always sends the header.
    #[test]
    fn a_request_with_no_origin_is_not_a_cross_origin_request() {
        assert!(origin_allowed(None, &[]));
        assert!(origin_allowed(None, &origins(&["https://chat.example"])));
    }

    /// An unnamed browser origin is refused by default, which is the whole DNS-rebinding rule.
    #[test]
    fn an_origin_nobody_allowed_is_refused() {
        assert!(!origin_allowed(Some("http://evil.test"), &[]));
        assert!(!origin_allowed(
            Some("http://evil.test"),
            &origins(&["https://chat.example"])
        ));
        assert!(origin_allowed(
            Some("https://chat.example"),
            &origins(&["https://chat.example"])
        ));
    }

    /// The origin check runs before anything else, including on requests refused anyway.
    ///
    /// Otherwise the reason a caller is told depends on which other thing was also wrong, and
    /// a probe could learn the endpoint path by comparing 404 against 403.
    #[test]
    fn origin_is_checked_before_the_path_or_the_method() {
        let allowed = Policy {
            origins: origins(&["https://chat.example"]),
            auth: Auth::Static(digest("s3cret")),
        };
        for (method, path) in [
            (Method::POST, ENDPOINT),
            (Method::GET, ENDPOINT),
            (Method::POST, "/somewhere-else"),
            (Method::PUT, "/somewhere-else"),
        ] {
            assert_eq!(
                vet(
                    &method,
                    path,
                    Some("http://evil.test"),
                    None,
                    None,
                    &allowed
                )
                .err(),
                Some(Refusal::OriginNotAllowed),
                "{method} {path} leaked a different refusal to a disallowed origin, even one \
                 that would also have been unauthorized"
            );
        }
    }

    // ── method and path ───────────────────────────────────────────────────────

    /// GET is answered 405, which the spec names as the alternative to opening a stream.
    #[test]
    fn get_is_refused_because_there_is_no_stream_to_open() {
        assert_eq!(
            vet(&Method::GET, ENDPOINT, None, None, None, &Policy::default()).err(),
            Some(Refusal::NoSseStream)
        );
    }

    /// DELETE ends a session, and this server assigns none.
    #[test]
    fn delete_is_refused_because_there_is_no_session() {
        assert_eq!(
            vet(
                &Method::DELETE,
                ENDPOINT,
                None,
                None,
                None,
                &Policy::default()
            )
            .err(),
            Some(Refusal::NoSessionToDelete)
        );
    }

    #[test]
    fn post_to_the_endpoint_is_the_one_thing_that_proceeds() {
        assert_eq!(
            vet(
                &Method::POST,
                ENDPOINT,
                None,
                None,
                None,
                &Policy::default()
            )
            .err(),
            None
        );
    }

    #[test]
    fn another_path_is_told_which_one_it_wanted() {
        assert_eq!(
            vet(&Method::POST, "/", None, None, None, &Policy::default()).err(),
            Some(Refusal::UnknownEndpoint)
        );
        assert!(words(Refusal::UnknownEndpoint).contains(ENDPOINT));
    }

    // ── protocol version ──────────────────────────────────────────────────────

    /// A version this server has never heard of is still served.
    ///
    /// The payloads are frozen in `tools.json` and do not vary by protocol version, so there
    /// is no well-formed version this server cannot answer. A hardcoded list of the three
    /// that exist today would refuse the fourth on the day it ships.
    #[test]
    fn a_future_protocol_version_is_not_an_unsupported_one() {
        for v in ["2024-11-05", "2025-03-26", "2025-06-18", "2031-01-01"] {
            assert!(protocol_version_well_formed(v), "{v} rejected");
            assert_eq!(
                vet(
                    &Method::POST,
                    ENDPOINT,
                    None,
                    None,
                    Some(v),
                    &Policy::default()
                )
                .err(),
                None
            );
        }
    }

    #[test]
    fn a_header_that_is_not_a_version_is_refused() {
        for v in [
            "",
            "latest",
            "2025",
            "2025-06",
            "2025-6-18",
            "2025-06-18-1",
            "x025-06-18",
        ] {
            assert!(!protocol_version_well_formed(v), "{v} accepted");
            assert_eq!(
                vet(
                    &Method::POST,
                    ENDPOINT,
                    None,
                    None,
                    Some(v),
                    &Policy::default()
                )
                .err(),
                Some(Refusal::MalformedProtocolVersion),
                "{v} was served"
            );
        }
    }

    /// An absent header is not a malformed one — the spec says to assume 2025-03-26.
    #[test]
    fn an_absent_protocol_version_is_not_a_refusal() {
        assert_eq!(
            vet(
                &Method::POST,
                ENDPOINT,
                None,
                None,
                None,
                &Policy::default()
            )
            .err(),
            None
        );
    }

    // ── request classification ────────────────────────────────────────────────

    /// The same rule the stdio loop applies, so the two transports cannot come to disagree
    /// about what deserves an answer.
    #[test]
    fn a_request_is_answered_and_a_notification_is_only_accepted() {
        assert_eq!(
            classify(&json!({"jsonrpc":"2.0","id":1,"method":"ping"})),
            Outcome::Answer
        );
        assert_eq!(
            classify(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})),
            Outcome::Accepted
        );
        assert_eq!(
            classify(&json!({"jsonrpc":"2.0","id":null,"method":"ping"})),
            Outcome::Accepted
        );
    }

    // ── the reason vocabulary ─────────────────────────────────────────────────

    /// Every refusal says what to do next, after its code. `transport` holds the codes.
    #[test]
    fn each_refusal_says_its_repair() {
        for refusal in Refusal::ALL {
            let why = words(*refusal);
            assert!(why.len() > 20, "{refusal:?} states no repair: {why}");
            assert!(!why.starts_with(refusal.token()), "{why}");
        }
    }

    // ── bearer token ──────────────────────────────────────────────────────────

    fn with_token(token: &str) -> Policy {
        Policy {
            origins: vec![],
            auth: Auth::Static(digest(token)),
        }
    }

    /// A missing header, a wrong token and another scheme are refused; the right token is not.
    #[test]
    fn only_the_configured_token_is_authorized() {
        let required = digest("s3cret");
        assert!(authorized(Some("Bearer s3cret"), Some(&required)));
        for header in [
            None,
            Some(""),
            Some("Bearer"),
            Some("Bearer "),
            Some("Bearer s3cre"),
            Some("Bearer s3cret2"),
            Some("Basic s3cret"),
            Some("s3cret"),
        ] {
            assert!(
                !authorized(header, Some(&required)),
                "{header:?} was authorized"
            );
        }
    }

    /// RFC 7235: the scheme is case-insensitive. The token is not.
    #[test]
    fn the_scheme_is_matched_without_case_and_the_token_with_it() {
        let required = digest("s3cret");
        for header in ["bearer s3cret", "BEARER s3cret", "Bearer  s3cret "] {
            assert!(authorized(Some(header), Some(&required)), "{header}");
        }
        assert!(!authorized(Some("Bearer S3CRET"), Some(&required)));
    }

    /// With no token configured the header is never read: a server started without one
    /// behaves exactly as it did before #939.
    #[test]
    fn with_no_token_configured_any_header_passes() {
        for header in [None, Some("Bearer anything"), Some("garbage")] {
            assert!(authorized(header, None), "{header:?}");
            assert_eq!(
                vet(
                    &Method::POST,
                    ENDPOINT,
                    None,
                    header,
                    None,
                    &Policy::default()
                )
                .err(),
                None
            );
        }
    }

    /// Auth runs before the version, path and method checks, so a caller without the token
    /// gets one answer everywhere and learns nothing about the endpoint.
    #[test]
    fn auth_is_checked_before_the_version_the_path_or_the_method() {
        let policy = with_token("s3cret");
        for (method, path, version) in [
            (Method::POST, ENDPOINT, None),
            (Method::GET, ENDPOINT, None),
            (Method::DELETE, ENDPOINT, None),
            (Method::PUT, ENDPOINT, None),
            (Method::POST, "/somewhere-else", None),
            (Method::POST, ENDPOINT, Some("latest")),
        ] {
            assert_eq!(
                vet(&method, path, None, None, version, &policy).err(),
                Some(Refusal::Unauthorized),
                "{method} {path} {version:?} answered something other than 401 without a token"
            );
        }
        assert_eq!(
            vet(
                &Method::POST,
                ENDPOINT,
                None,
                Some("Bearer s3cret"),
                None,
                &policy
            )
            .err(),
            None
        );
        assert_eq!(
            vet(
                &Method::GET,
                ENDPOINT,
                None,
                Some("Bearer s3cret"),
                None,
                &policy
            )
            .err(),
            Some(Refusal::NoSseStream),
            "with the token, the other checks still run"
        );
    }

    /// The 401's message names where the token comes from, and the token itself never appears.
    #[test]
    fn the_401_names_the_setting_and_not_the_secret() {
        let m = words(Refusal::Unauthorized);
        assert!(m.contains(TOKEN_VAR) && m.contains("--token-file"), "{m}");
    }

    // ── OAuth (#427) ──────────────────────────────────────────────────────────

    use super::super::oauth::tests::{self as fixture, Signer};

    fn with_oauth(signer: &Signer) -> Policy {
        Policy {
            origins: origins(&["https://chat.example"]),
            auth: Auth::Provider(Box::new(OAuthGate::new(fixture::verifier(signer)).unwrap())),
        }
    }

    /// A token valid at any time these tests run: `vet` reads the real clock, and the
    /// verifier's own tests are where time is pinned.
    fn current(signer: &Signer, claims: &[(&str, Value)]) -> String {
        let mut c = fixture::good_claims();
        c["exp"] = json!(4_102_444_800u64);
        for (k, v) in claims {
            c[*k] = v.clone();
        }
        format!("Bearer {}", signer.sign(&c))
    }

    /// The subject is what reaches the dispatcher, and it is the token's `sub` and nothing a
    /// header or a body could say instead.
    #[test]
    fn a_verified_token_admits_its_subject() {
        let s = Signer::new("k1");
        let policy = with_oauth(&s);
        let header = current(&s, &[]);
        assert_eq!(
            admit(&Method::POST, ENDPOINT, None, Some(&header), None, &policy),
            Admission::Mcp(Caller::Subject("00u1".into()))
        );
        let other = current(&s, &[("sub", json!("00u2"))]);
        assert_eq!(
            vet(&Method::POST, ENDPOINT, None, Some(&other), None, &policy),
            Ok(Caller::Subject("00u2".into()))
        );
    }

    /// Under `--oauth` nothing else passes: not a missing header, not another resource's
    /// token, and not a shared secret that would have passed under `--token-file`.
    #[test]
    fn under_oauth_only_a_token_for_this_resource_is_authorized() {
        let s = Signer::new("k1");
        let policy = with_oauth(&s);
        let foreign = current(&s, &[("aud", json!("https://other.example/mcp"))]);
        for header in [
            None,
            Some("Bearer s3cret"),
            Some("Basic s3cret"),
            Some(foreign.as_str()),
        ] {
            assert_eq!(
                vet(&Method::POST, ENDPOINT, None, header, None, &policy),
                Err(Refusal::Unauthorized),
                "{header:?}"
            );
        }
        // Origin still runs first, token or no token.
        let header = current(&s, &[]);
        assert_eq!(
            vet(
                &Method::POST,
                ENDPOINT,
                Some("http://evil.test"),
                Some(&header),
                None,
                &policy
            ),
            Err(Refusal::OriginNotAllowed)
        );
    }

    /// The metadata is answered before every check, as the probes are — a client with no
    /// token reads it to learn where to get one — and only where there is metadata to give.
    #[test]
    fn the_metadata_is_served_before_auth_and_only_under_oauth() {
        let s = Signer::new("k1");
        let policy = with_oauth(&s);
        for method in [Method::GET, Method::HEAD] {
            for origin in [None, Some("http://evil.test")] {
                assert_eq!(
                    admit(&method, oauth::METADATA_PATH, origin, None, None, &policy),
                    Admission::Metadata
                );
            }
        }
        assert_eq!(
            admit(
                &Method::POST,
                oauth::METADATA_PATH,
                None,
                None,
                None,
                &policy
            ),
            Admission::Refused(Refusal::Unauthorized)
        );
        // Without `--oauth` the path is one more path that is not the endpoint.
        assert_eq!(
            admit(
                &Method::GET,
                oauth::METADATA_PATH,
                None,
                None,
                None,
                &with_token("s3cret")
            ),
            Admission::Refused(Refusal::Unauthorized)
        );
        assert_eq!(
            admit(
                &Method::GET,
                oauth::METADATA_PATH,
                None,
                None,
                None,
                &Policy::default()
            ),
            Admission::Refused(Refusal::UnknownEndpoint)
        );
    }

    /// Under `--oauth` the 401 names the metadata, and says `invalid_token` only to a caller
    /// that offered one. Otherwise it is the bare scheme, as before #427.
    #[test]
    fn the_401_points_at_the_metadata_only_under_oauth() {
        let s = Signer::new("k1");
        let auth = with_oauth(&s).auth;
        let metadata = format!(
            "Bearer resource_metadata=\"https://corpus.example{}\"",
            oauth::METADATA_PATH
        );
        assert_eq!(auth.challenge(false), metadata.as_str());
        assert_eq!(
            auth.challenge(true),
            format!("{metadata}, error=\"invalid_token\"").as_str()
        );
        let body = auth.unauthorized();
        assert!(
            body.contains(fixture::ISSUER) && !body.contains(TOKEN_VAR),
            "{body}"
        );

        for other in [Auth::None, Auth::Static(digest("s3cret"))] {
            assert_eq!(other.challenge(true), "Bearer realm=\"yidam\"");
            assert_eq!(other.unauthorized(), words(Refusal::Unauthorized));
        }
    }

    /// The caller reaches the dispatcher as the transport identified it, and the answer is
    /// the one any other caller gets: only a server started with `--drafts` reads who it is.
    #[test]
    fn the_caller_reaches_the_dispatcher() {
        let state = super::super::tests::test_state();
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
        let (anonymous, _) = answer(&state, &Caller::Anonymous, &msg);
        let (subject, _) = answer(&state, &Caller::Subject("00u1".into()), &msg);
        assert_eq!(anonymous, subject);
    }

    // ── told to stop (#2780) ──────────────────────────────────────────────────

    const SOON_ENOUGH: Duration = Duration::from_secs(20);

    /// With no call in progress and no connection open, there is nothing to wait for.
    #[test]
    fn a_server_with_nothing_in_progress_stops_at_once() {
        let (stop, connections) = (Rc::new(Stop::default()), Rc::new(()));
        let started = std::time::Instant::now();
        let left =
            crate::runtime::block_on_local(drained(&stop, &connections, SOON_ENOUGH, SOON_ENOUGH));
        assert_eq!(left, Drained::Answered);
        assert!(
            started.elapsed() < SOON_ENOUGH / 2,
            "{:?}",
            started.elapsed()
        );
    }

    /// The wait ends when the last call in progress is answered and its connection has
    /// closed, and not before either.
    #[test]
    fn the_wait_ends_when_the_last_call_is_answered_and_written() {
        let (stop, connections) = (Rc::new(Stop::default()), Rc::new(()));
        let (first, second) = (stop.call(), stop.call());
        let open = Rc::clone(&connections);
        let local = tokio::task::LocalSet::new();
        crate::runtime::block_on_local(local.run_until(async {
            let wait = drained(&stop, &connections, SOON_ENOUGH, SOON_ENOUGH);
            let mut wait = std::pin::pin!(wait);
            let brief = Duration::from_millis(100);

            drop(first);
            let early = tokio::time::timeout(brief, &mut wait).await;
            assert!(early.is_err(), "it did not wait for the second call");
            drop(second);
            let early = tokio::time::timeout(brief, &mut wait).await;
            assert!(
                early.is_err(),
                "it did not wait for the answer to be written"
            );
            drop(open);
            let left = tokio::time::timeout(SOON_ENOUGH / 2, wait).await;
            assert_eq!(left, Ok(Drained::Answered));
        }));
    }

    /// A call that never finishes is given its time and no more, and is counted. A
    /// connection that never closes is given the shorter time, and is not.
    #[test]
    fn a_call_that_never_finishes_is_cut_off_at_the_limit() {
        let (stop, connections) = (Rc::new(Stop::default()), Rc::new(()));
        let limit = Duration::from_millis(150);
        let wait = |stop: Rc<Stop>, connections: Rc<()>| {
            let started = std::time::Instant::now();
            let left = crate::runtime::block_on_local(drained(&stop, &connections, limit, limit));
            (left, started.elapsed())
        };

        let _open = Rc::clone(&connections);
        let (left, took) = wait(Rc::clone(&stop), Rc::clone(&connections));
        assert_eq!(left, Drained::Answered);
        assert!(took >= limit && took < SOON_ENOUGH / 2, "{took:?}");

        let _never = (stop.call(), stop.call());
        let (left, took) = wait(stop, connections);
        assert_eq!(left, Drained::CutOff(2));
        assert!(took >= limit && took < SOON_ENOUGH / 2, "{took:?}");
    }

    /// What kills the server waits longer than the server waits for its calls. The serve
    /// component's grace period is read, and held past [`DRAIN`] and [`FLUSH`] with room
    /// for the process to end.
    #[test]
    fn the_pod_is_given_longer_than_the_calls_are() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../cluster/components/serve/deployment.yml");
        let manifest = std::fs::read_to_string(manifest).unwrap();
        let grace: Vec<u64> = manifest
            .lines()
            .filter_map(|line| line.trim().strip_prefix("terminationGracePeriodSeconds:"))
            .map(|seconds| seconds.trim().parse().unwrap())
            .collect();
        let [grace] = grace[..] else {
            panic!("the serve deployment states one grace period: {grace:?}");
        };
        let ours = (DRAIN + FLUSH).as_secs();
        assert!(
            grace >= ours + 10,
            "{grace} s for the pod, {ours} s for its calls"
        );
        assert!(words(Refusal::Stopping).contains(&format!("{} s", DRAIN.as_secs())));
    }

    /// Once told to stop: the readiness probe says so, liveness does not change, and a new
    /// call is refused before its body is read, without being counted as in progress.
    #[test]
    fn a_server_told_to_stop_says_so_and_takes_no_new_call() {
        let stop = Rc::new(Stop::default());
        let cell = OnceCell::new();
        let _ = cell.set(served());
        let ask = |method: &str, path: &str| {
            let request = Request::builder().method(method).uri(path);
            let request = request.body(Sent::Bytes(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#));
            let policy = Policy::default();
            crate::runtime::block_on_local(async {
                let limit = Duration::from_millis(50);
                let response = serve_one(&cell, &stop, &policy, limit, request.unwrap()).await;
                let status = response.status().as_u16();
                let body = response.into_body().collect().await.unwrap().to_bytes();
                (status, String::from_utf8_lossy(&body).into_owned())
            })
        };

        assert_eq!(ask("GET", READYZ).0, 200);
        assert_eq!(ask("POST", ENDPOINT).0, 200);
        stop.told.set(true);
        for path in [READYZ, ENDPOINT] {
            let method = if path == READYZ { "GET" } else { "POST" };
            let (status, body) = ask(method, path);
            assert_eq!(status, 503, "{path}: {body}");
            assert!(body.starts_with("stopping: "), "{path}: {body}");
        }
        assert_eq!(ask("GET", HEALTHZ), (200, "live\n".to_string()));
        assert_eq!(stop.calls.get(), 0);
    }

    // ── calls at once (#2715) ─────────────────────────────────────────────────

    fn served() -> Arc<Served> {
        Arc::new(Served::new(super::super::tests::test_state()))
    }

    fn call(id: u64, name: &str, arguments: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}})
    }

    /// While one write has the turn, a read is answered and a second write is not. The turn
    /// is held here by the test, which is a write that never ends.
    #[test]
    fn a_read_is_answered_while_a_write_has_the_turn_and_a_second_write_waits() {
        let served = served();
        let id = served.snapshot().nodes[0].id.clone();
        crate::runtime::block_on_local(async {
            let turn = Arc::clone(&served.writing).lock_owned().await;

            let read = dispatch(
                &served,
                Caller::Anonymous,
                call(1, "get_node", json!({"id": id})),
            );
            let read = tokio::time::timeout(Duration::from_secs(20), read)
                .await
                .expect("a read waited for a write");
            assert_ne!(read["result"]["isError"], true, "{read}");

            for name in ["propose", "doubt"] {
                let write = dispatch(&served, Caller::Anonymous, call(2, name, json!({})));
                tokio::pin!(write);
                let early = tokio::time::timeout(Duration::from_millis(200), &mut write).await;
                assert!(early.is_err(), "`{name}` ran beside another write");
            }

            drop(turn);
            let write = dispatch(&served, Caller::Anonymous, call(3, "propose", json!({})));
            let write = tokio::time::timeout(Duration::from_secs(20), write)
                .await
                .expect("a write is answered once the turn is free");
            assert_eq!(write["id"], 3);
        });
    }

    /// Of the tools the contract lists, two take a turn: the two that can write a branch. A
    /// call that is not a `tools/call` takes none, whatever it names.
    #[test]
    fn the_calls_that_take_a_turn_are_the_two_that_can_write() {
        let turn: Vec<String> = super::super::tools::contract_tools()
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| super::super::writes(&call(1, name, json!({}))))
            .collect();
        assert_eq!(turn, ["propose", "doubt"]);
        let listed = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list",
            "params": {"name": "propose"}});
        assert!(!super::super::writes(&listed));
    }

    /// A call answers from the corpus it started with, whole, whatever is put in place
    /// meanwhile, and a call that starts after answers from the new one, whole.
    #[test]
    fn a_call_answers_from_one_corpus_through_a_write() {
        let corpus = |word: &str| {
            let mut state = super::super::tests::test_state();
            state.domain = word.to_string();
            state.commit = word.to_string();
            state
        };
        let served = Arc::new(Served::new(corpus("before")));
        let handshake = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let named = |state: &ServerState| {
            let (answer, _) = answer(state, &Caller::Anonymous, &handshake);
            let corpus = &answer["result"]["capabilities"]["yidam"]["corpus"];
            (corpus["domain"].clone(), corpus["commit"].clone())
        };

        let in_progress = served.snapshot();
        served.replace(corpus("after"));
        assert_eq!(named(&in_progress), (json!("before"), json!("before")));
        assert_eq!(named(&served.snapshot()), (json!("after"), json!("after")));

        // And under load: each of these answers names one corpus, never one's domain at the
        // other's commit.
        let done = std::sync::atomic::AtomicBool::new(false);
        let done = &done;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for turn in 0..200 {
                    served.replace(corpus(["before", "after"][turn % 2]));
                }
                done.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            for _ in 0..4 {
                scope.spawn(|| {
                    while !done.load(std::sync::atomic::Ordering::Relaxed) {
                        let (domain, commit) = named(&served.snapshot());
                        assert_eq!(domain, commit);
                    }
                });
            }
        });
    }

    // ── where the token comes from ────────────────────────────────────────────

    fn env_with(value: Option<&str>) -> Env {
        match value {
            Some(v) => Env::of(&[(TOKEN_VAR, v)]),
            None => Env::default(),
        }
    }

    #[test]
    fn no_source_means_no_token() {
        assert_eq!(token_source(&env_with(None), None).unwrap(), None);
    }

    #[test]
    fn the_variable_is_read_and_trimmed() {
        assert_eq!(
            token_source(&env_with(Some("s3cret\n")), None).unwrap(),
            Some(digest("s3cret"))
        );
    }

    /// `echo s3cret > file` writes a trailing newline, and it is not part of the token.
    #[test]
    fn a_trailing_newline_in_the_file_is_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "s3cret\n").unwrap();
        assert_eq!(
            token_source(&env_with(None), Some(&path)).unwrap(),
            Some(digest("s3cret"))
        );
    }

    /// An empty value is not "auth off": it is refused, in both sources.
    #[test]
    fn an_empty_token_is_refused_rather_than_read_as_off() {
        for value in ["", "   ", "\n"] {
            let err = token_source(&env_with(Some(value)), None).unwrap_err();
            assert!(err.to_string().contains("is empty"), "{value:?}: {err}");
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "\n").unwrap();
        let err = token_source(&env_with(None), Some(&path)).unwrap_err();
        assert!(err.to_string().contains("is empty"), "{err}");
    }

    /// Two sources is a setting someone forgot, and neither silently wins.
    #[test]
    fn both_sources_at_once_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "other").unwrap();
        let err = token_source(&env_with(Some("s3cret")), Some(&path)).unwrap_err();
        assert!(err.to_string().contains("Use one"), "{err}");
    }

    /// A token no client can put in a header would make every request a 401.
    #[test]
    fn a_token_no_header_can_carry_is_refused() {
        for value in ["two words", "tab\there", "caf\u{e9}"] {
            assert!(
                token_source(&env_with(Some(value)), None).is_err(),
                "{value:?} accepted"
            );
        }
    }

    #[test]
    fn a_missing_token_file_is_an_error_not_no_token() {
        let err = token_source(
            &env_with(None),
            Some(std::path::Path::new("/nonexistent/t")),
        )
        .unwrap_err();
        assert!(err.to_string().contains("cannot read"), "{err}");
    }

    // ── the bind address ──────────────────────────────────────────────────────

    /// Every IPv6 spelling binds, which `"{bind}:{port}".parse()` refused (#1259).
    #[test]
    fn an_ipv6_bind_is_an_address_and_takes_a_port() {
        for (bind, want) in [
            ("127.0.0.1", "127.0.0.1:8787"),
            ("0.0.0.0", "0.0.0.0:8787"),
            ("::1", "[::1]:8787"),
            ("::", "[::]:8787"),
            ("[::1]", "[::1]:8787"),
            ("fe80::1", "[fe80::1]:8787"),
        ] {
            let ip = bind_address(bind).unwrap_or_else(|e| panic!("{bind}: {e}"));
            assert_eq!(SocketAddr::new(ip, 8787).to_string(), want, "{bind}");
        }
    }

    /// A name is refused, and the refusal names the addresses to write instead.
    #[test]
    fn a_name_is_refused_and_told_the_address_to_use() {
        for bind in ["localhost", "yidam.example", "", "127.0.0.1:8787", "[::1"] {
            let err = bind_address(bind).unwrap_err().to_string();
            assert!(
                err.contains("127.0.0.1") && err.contains("::1"),
                "{bind}: {err}"
            );
        }
    }

    // ── probes (#1238) ────────────────────────────────────────────────────────

    /// A kubelet sends no Origin and holds no token, and its probes are answered anyway.
    #[test]
    fn a_probe_needs_no_origin_and_no_token() {
        let strict = Policy {
            origins: origins(&["https://chat.example"]),
            auth: Auth::Static(digest("s3cret")),
        };
        for method in [Method::GET, Method::HEAD] {
            for (path, probe) in [(HEALTHZ, Probe::Live), (READYZ, Probe::Ready)] {
                for origin in [None, Some("http://evil.test")] {
                    assert_eq!(
                        admit(&method, path, origin, None, None, &strict),
                        Admission::Probe(probe),
                        "{method} {path} {origin:?}"
                    );
                }
            }
        }
        // The same request to the MCP endpoint is still refused: the exemption is the probes'.
        assert_eq!(
            admit(&Method::POST, ENDPOINT, None, None, None, &strict),
            Admission::Refused(Refusal::Unauthorized)
        );
    }

    /// A probe is a GET or a HEAD; anything else to its path meets every other check.
    #[test]
    fn a_post_to_a_probe_path_is_not_a_probe() {
        assert_eq!(
            admit(&Method::POST, READYZ, None, None, None, &Policy::default()),
            Admission::Refused(Refusal::UnknownEndpoint)
        );
        assert_eq!(
            admit(
                &Method::POST,
                HEALTHZ,
                None,
                None,
                None,
                &with_token("s3cret")
            ),
            Admission::Refused(Refusal::Unauthorized)
        );
    }

    /// Live from the start; ready only once the corpus is loaded and a read of it answers.
    #[test]
    fn ready_is_unready_before_the_load_and_ready_after_it() {
        assert!(probe_answer(Probe::Live, None).is_ok());
        assert_eq!(probe_answer(Probe::Ready, None), Err(Refusal::Loading));

        let state = super::super::tests::test_state();
        assert!(probe_answer(Probe::Live, Some(&state)).is_ok());
        assert_eq!(probe_answer(Probe::Ready, Some(&state)), Ok("ready\n"));
    }

    /// No probe answer carries anything from the corpus: they are the two answers that skip
    /// every check, so they must have nothing to give away.
    #[test]
    fn a_probe_answer_names_nothing_in_the_corpus() {
        let state = super::super::tests::test_state();
        for probe in [Probe::Live, Probe::Ready] {
            for loaded in [None, Some(&state)] {
                let body = probe_answer(probe, loaded).map_or_else(words, str::to_string);
                for leak in [state.domain.as_str(), state.commit.as_str()] {
                    assert!(!body.contains(leak), "{probe:?} answered {body:?}");
                }
            }
        }
    }

    // ── the contract's `transport` section (#2603) ────────────────────────────

    /// A request body, in each condition the server can meet one.
    #[derive(Clone, Copy)]
    enum Sent {
        Bytes(&'static [u8]),
        /// One byte more than the server reads.
        TooLong,
        /// Headers, and then nothing.
        Silent,
        /// A connection that breaks off inside the body.
        Broken,
    }

    impl hyper::body::Body for Sent {
        type Data = Bytes;
        type Error = std::io::Error;
        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, std::io::Error>>> {
            use std::task::Poll::{Pending, Ready};
            let bytes = match *self {
                Self::Silent => return Pending,
                Self::Broken => return Ready(Some(Err(std::io::Error::other("cut off")))),
                Self::Bytes([]) => return Ready(None),
                Self::Bytes(bytes) => Bytes::from_static(bytes),
                Self::TooLong => Bytes::from(vec![b' '; MAX_BODY + 1]),
            };
            *self = Self::Bytes(&[]);
            Ready(Some(Ok(hyper::body::Frame::data(bytes))))
        }
    }

    type Answers = std::collections::BTreeSet<(u64, Option<String>)>;

    /// What the contract says a request can be answered: its status, and its code if refused.
    fn declared(entry: &Value) -> Answers {
        let refusals = &super::super::tools::contract()["transport"]["refusals"];
        let successes = entry["answers"].as_object().into_iter().flatten();
        let successes = successes.map(|(status, _)| (status.parse().unwrap(), None));
        let refused = entry["refusals"].as_array().into_iter().flatten().map(|c| {
            let code = c.as_str().unwrap();
            let status = refusals[code]["status"].as_u64();
            (
                status.expect("a listed code is declared"),
                Some(code.to_string()),
            )
        });
        successes.chain(refused).collect()
    }

    /// One request the sweep sends, in the words the contract's codes are written in.
    struct Asked<'a> {
        method: &'a str,
        path: &'a str,
        origin_allowed: bool,
        authorized: bool,
        version_well_formed: bool,
        loaded: bool,
        stopping: bool,
        body: Sent,
    }

    impl Asked<'_> {
        /// Whether what the contract says `code` is for is true of this request.
        fn fits(&self, code: &str) -> bool {
            match code {
                "origin-not-allowed" => !self.origin_allowed,
                "unauthorized" => !self.authorized,
                "malformed-protocol-version" => !self.version_well_formed,
                "unknown-endpoint" => self.path != ENDPOINT,
                "no-sse-stream" => self.method == "GET",
                "no-session-to-delete" => self.method == "DELETE",
                "method-not-allowed" => true,
                "loading" => !self.loaded,
                "stopping" => self.stopping,
                "body-too-large" => matches!(self.body, Sent::TooLong),
                "body-timeout" => matches!(self.body, Sent::Silent),
                "body-unreadable" => matches!(self.body, Sent::Broken),
                // No corpus here fails the read behind `/readyz`; see the end of the sweep.
                "unready" => false,
                other => panic!("the contract declares `{other}`, and this sweep never asks it"),
            }
        }
    }

    /// Every request this server can tell apart, sent through [`serve_one`]. Each is answered
    /// with the first code its entry lists that fits it, or with a success where none does, and
    /// every answer the contract's `transport` section declares is given to some request.
    ///
    /// Which entry a request belongs to is read from the contract and not from [`Route`], so a
    /// path or a method the code accepts and the contract does not is held to `otherwise`.
    #[test]
    fn each_request_is_answered_as_the_contract_declares() {
        let contract = &super::super::tools::contract()["transport"];
        let signer = Signer::new("k1");
        let verified = current(&signer, &[]);
        // The second is busy with a write that does not end. No request here is one, so
        // each is answered as it is by an idle server.
        let (idle, busy) = (served(), served());
        let _held = Arc::clone(&busy.writing).try_lock_owned().unwrap();
        // Each with whether the server was told to stop: before its load, and after.
        let states = [
            (None, false),
            (Some(Arc::clone(&idle)), false),
            (Some(busy), false),
            (None, true),
            (Some(idle), true),
        ];
        let policies = [
            (Policy::default(), None, None),
            (
                with_token("s3cret"),
                Some("Bearer s3cret".to_string()),
                None,
            ),
            (
                with_oauth(&signer),
                Some(verified),
                Some("https://chat.example"),
            ),
        ];
        // Each with the status it earns where nothing refuses it.
        let bodies = [
            (
                Sent::Bytes(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
                200,
            ),
            (Sent::Bytes(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#), 200),
            (Sent::Bytes(b"not JSON"), 200),
            (
                Sent::Bytes(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
                202,
            ),
            (
                Sent::Bytes(br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#),
                202,
            ),
            (Sent::Bytes(b"{}"), 202),
            (Sent::Bytes(b"42"), 202),
            (Sent::TooLong, 0),
            (Sent::Silent, 0),
            (Sent::Broken, 0),
        ];
        let listed = contract["paths"].as_object().unwrap();
        let paths = listed.keys().map(String::as_str);
        let paths: Vec<&str> = paths.chain(["/", "/somewhere-else"]).collect();

        let mut seen: std::collections::BTreeMap<String, Answers> = Default::default();
        for (policy, credential, allowed) in &policies {
            let oauth = matches!(policy.auth, Auth::Provider(_));
            for path in &paths {
                for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"] {
                    let accepted = listed.get(*path).filter(|entry| {
                        let methods = entry["methods"].as_array().unwrap();
                        methods.contains(&json!(method)) && (oauth || *path != oauth::METADATA_PATH)
                    });
                    let name = accepted.map_or("otherwise", |_| path);
                    let entry = accepted.unwrap_or(&contract["otherwise"]);
                    let reads_a_body = accepted.is_some() && method == "POST";
                    let bodies = if reads_a_body {
                        &bodies[..]
                    } else {
                        &bodies[..1]
                    };
                    for origin in [None, *allowed, Some("http://evil.test")] {
                        for authorization in [None, credential.as_deref(), Some("Bearer wrong")] {
                            for version in [None, Some("2025-06-18"), Some("latest")] {
                                for ((loaded, stopping), (body, earns)) in states
                                    .iter()
                                    .flat_map(|s| bodies.iter().map(move |body| (s, *body)))
                                {
                                    let asked = Asked {
                                        method,
                                        path,
                                        origin_allowed: origin != Some("http://evil.test"),
                                        authorized: credential.is_none()
                                            || authorization == credential.as_deref(),
                                        version_well_formed: version != Some("latest"),
                                        loaded: loaded.is_some(),
                                        stopping: *stopping,
                                        body,
                                    };
                                    let codes = entry["refusals"].as_array().unwrap().iter();
                                    let refused = codes
                                        .map(|code| code.as_str().unwrap())
                                        .find(|code| asked.fits(code));
                                    let expected = match refused {
                                        Some(code) => {
                                            let status = &contract["refusals"][code]["status"];
                                            (status.as_u64().unwrap(), Some(code.to_string()))
                                        }
                                        None => (earns, None),
                                    };

                                    let mut request = Request::builder().method(method).uri(*path);
                                    for (name, value) in [
                                        ("origin", origin),
                                        ("authorization", authorization),
                                        ("mcp-protocol-version", version),
                                    ] {
                                        if let Some(value) = value {
                                            request = request.header(name, value);
                                        }
                                    }
                                    let cell = OnceCell::new();
                                    if let Some(state) = loaded {
                                        let _ = cell.set(Arc::clone(state));
                                    }
                                    let stop = Rc::new(Stop::default());
                                    stop.told.set(*stopping);
                                    let what = format!(
                                        "{method} {path}, origin {origin:?}, {authorization:?}, \
                                         version {version:?}, loaded {}, stopping {stopping}",
                                        loaded.is_some()
                                    );
                                    let (status, text) = crate::runtime::block_on_local(async {
                                        let limit = Duration::from_millis(5);
                                        let request = request.body(body).unwrap();
                                        let answer =
                                            serve_one(&cell, &stop, policy, limit, request);
                                        // A request the contract does not list can reach the
                                        // held corpus, and would wait for it without end.
                                        let response =
                                            tokio::time::timeout(Duration::from_secs(5), answer)
                                                .await
                                                .unwrap_or_else(|_| panic!("admitted: {what}"));
                                        let status = response.status();
                                        let body = response.into_body().collect().await.unwrap();
                                        (status, body.to_bytes())
                                    });
                                    let code = (!status.is_success()).then(|| {
                                        let text = std::str::from_utf8(&text).unwrap();
                                        text.split_once(": ").expect("a code").0.to_string()
                                    });
                                    let answered = (status.as_u16().into(), code);
                                    assert_eq!(answered, expected, "{what}");
                                    seen.entry(name.to_string()).or_default().insert(answered);
                                }
                            }
                        }
                    }
                }
            }
        }
        // No corpus here fails the read behind `/readyz`, so its answer to that is asked for.
        let unready = readiness(false).unwrap_err();
        seen.get_mut(READYZ).unwrap().insert((
            unready.status().as_u16().into(),
            Some(unready.token().to_string()),
        ));

        let mut theirs: std::collections::BTreeMap<String, Answers> = listed
            .iter()
            .map(|(path, entry)| (path.clone(), declared(entry)))
            .collect();
        theirs.insert("otherwise".to_string(), declared(&contract["otherwise"]));
        assert_eq!(seen, theirs);
    }

    /// No request can show a path nobody declared, so the source is read for one: this file
    /// spells no path, and takes each from [`Route`].
    #[test]
    fn this_file_spells_no_path_of_its_own() {
        let source = include_str!("http.rs").replace("\r\n", "\n");
        let served = source.split("\n#[cfg(test)]\nmod tests").next().unwrap();
        assert!(served.len() < source.len(), "the tests were not cut off");
        let spelled: Vec<&str> = served
            .lines()
            .filter(|line| !line.trim_start().starts_with("//") && line.contains("\"/"))
            .collect();
        assert!(spelled.is_empty(), "{spelled:?}");
    }

    // ── a panic while nobody reads stderr (#2797) ─────────────────────────────

    /// The longest any one wait below may be.
    const SOON: Duration = Duration::from_secs(60);

    /// A request that panics does it on the accepting thread, where the standard hook would wait
    /// for whoever reads stderr. In a child, because the hook and the queue are the process's,
    /// and with `--nocapture`, because the harness would otherwise keep what that hook writes.
    #[test]
    fn a_request_that_panics_stops_no_answer_while_stderr_is_full() {
        use std::io::{Read, Write};
        use std::process::{Child, Command, Stdio};
        use std::sync::atomic::{AtomicU64, Ordering};

        struct Killed(Child);
        impl Drop for Killed {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let (mut reader, mut writer) = std::io::pipe().unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--ignored", "--nocapture"])
            .arg("cmd::serve::http::tests::serves_requests_that_panic")
            .env_remove("RUST_BACKTRACE")
            .stdout(Stdio::null())
            .stderr(writer.try_clone().unwrap())
            .spawn()
            .unwrap();
        let _child = Killed(child);

        // A read for each time the test asks, so the pipe fills while it does not.
        let (tell, told) = std::sync::mpsc::sync_channel(0);
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(n @ 1..) = reader.read(&mut bytes) {
                if tell.send(bytes[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let hear = |what: &str| {
            let mut heard = String::new();
            while !heard.contains(what) {
                let more = told.recv_timeout(SOON);
                let more = more.unwrap_or_else(|_| panic!("never said {what:?}: {heard}"));
                heard.push_str(&String::from_utf8_lossy(&more));
            }
            heard
        };
        let heard = hear(", loading the corpus");
        let (_, addr) = heard.split_once("yidam: bound ").unwrap();
        let addr: SocketAddr = addr.split(',').next().unwrap().parse().unwrap();

        // Keep the pipe full: write until a write waits, and go on trying.
        let written = Arc::new(AtomicU64::new(0));
        let count = Arc::clone(&written);
        std::thread::spawn(move || {
            while writer.write_all(b"\n").is_ok() {
                count.fetch_add(1, Ordering::Relaxed);
            }
        });
        let mut before = 0;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = written.load(Ordering::Relaxed);
            if now == before && now > 0 {
                break;
            }
            before = now;
        }

        let ask = |request: String| {
            let mut stream = std::net::TcpStream::connect_timeout(&addr, SOON).unwrap();
            stream.set_read_timeout(Some(SOON)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).map(|_| response)
        };
        for _ in 0..3 {
            // Its connection ends with the panic. How a client sees that is the platform's.
            let ended = ask(format!(
                "POST {ENDPOINT} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer a.b.c\r\n\
                 Content-Length: 0\r\n\r\n"
            ));
            assert!(ended.as_ref().map_or(true, String::is_empty), "{ended:?}");
            let healthy = ask(format!(
                "GET {HEALTHZ} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
            ))
            .expect("/healthz answers while stderr is full");
            assert!(healthy.starts_with("HTTP/1.1 200 "), "{healthy}");
        }
        let heard = hear("mutably borrowed");
        assert!(heard.contains(" panicked at "), "{heard}");
    }

    #[test]
    #[ignore = "`a_request_that_panics_stops_no_answer_while_stderr_is_full` runs it in a child"]
    fn serves_requests_that_panic() {
        let _heard = crate::stderr::never_wait().unwrap();
        let verifier = oauth::tests::verifier_that_panics();
        let policy = Policy {
            origins: vec![],
            auth: Auth::Provider(Box::new(OAuthGate::new(verifier).unwrap())),
        };
        // Loading for as long as the test needs it, and then done, should nobody kill it.
        let load = || {
            std::thread::sleep(SOON * 5);
            anyhow::bail!("nothing to serve")
        };
        let _ = serve(IpAddr::from([127, 0, 0, 1]), 0, policy, load, |_| (), None);
    }

    // ── the seam ──────────────────────────────────────────────────────────────

    /// Both transports answer from the same `handle`, so a tool answers identically over each.
    ///
    /// This is the property RFC-0005 froze payloads rather than framing for. If it ever fails,
    /// the parity cases in `yidam/sdks/parity/mcp/` stop answering for the HTTP surface and
    /// would have to be run twice.
    #[test]
    fn the_http_answer_is_the_stdio_answer() {
        let mut state = super::super::tests::test_state();
        let msg = json!({"jsonrpc":"2.0","id":7,"method":"tools/list","params":{}});
        let (over_http, _) = answer(&state, &Caller::Anonymous, &msg);

        let direct = super::super::handle(&mut state, "tools/list", &json!({})).unwrap();
        assert_eq!(over_http["result"], direct);
        assert_eq!(over_http["id"], 7);
        assert_eq!(over_http["jsonrpc"], "2.0");
    }
}
