use anyhow::{bail, Context, Result};
use std::path::Path;
use std::time::Duration;

use super::config::LockedPackage;
use super::fetch_limits::FetchLimits;
use crate::env::{Env, FETCH_IDLE_SECS, FETCH_TOTAL_SECS};

// ── fetch ─────────────────────────────────────────────────────────────────────

/// Fetch `url` under the two limits in [`super::fetch_limits`].
///
/// reqwest's `read_timeout` is the idle limit: one timer started when the request is made, so
/// it covers connecting and waiting for the response head, then it is re-armed for every read
/// of the body (reqwest `async_impl/client.rs` `PendingRequest::poll`, `async_impl/body.rs`
/// `ReadTimeoutBody`). The whole-fetch limit is a `tokio::time::timeout` around the lot rather
/// than reqwest's own `timeout`, so the two failures are told apart by which one fired and not
/// by the clock.
pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>> {
    fetch_bytes_as(url, None).await
}

/// [`fetch_bytes`], sending `auth` when there is one.
async fn fetch_bytes_as(url: &str, auth: Option<Auth<'_>>) -> Result<Vec<u8>> {
    let limits = FetchLimits::from_env(&Env::process())?;
    match tokio::time::timeout(limits.total, fetch_idle_bounded(url, limits.idle, auth)).await {
        Ok(fetched) => fetched,
        Err(_) => bail!(
            "GET {url} timed out: the fetch took more than {} s in all (the whole-fetch limit); \
             set {} to allow longer",
            limits.total.as_secs(),
            FETCH_TOTAL_SECS.name
        ),
    }
}

/// A dependency's token (#3089). Its `Debug` and `Display` say nothing of the value, so no
/// error or log line can carry it.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// The value, for the one header or child variable that sends it.
    pub(super) fn secret(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(…)")
    }
}

/// The variable that holds the dependency `name`'s own token: [`crate::env::TONPA_TOKEN_PREFIX`]
/// and the name in ASCII capitals, every other character an underscore. `org/up-stream` reads
/// `YIDAM_TONPA_TOKEN_ORG_UP_STREAM`.
pub fn token_variable(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_uppercase(),
            false => '_',
        })
        .collect();
    format!("{}{name}", crate::env::TONPA_TOKEN_PREFIX)
}

/// The token to send for the dependency `name`: its own variable, else `YIDAM_TONPA_TOKEN`.
/// An empty value is unset, as for every variable.
pub fn token_for(env: &Env, name: &str) -> Option<Token> {
    let own = env
        .raw_named(&token_variable(name))
        .and_then(|v| v.to_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    own.or_else(|| env.string(&crate::env::TONPA_TOKEN).ok().flatten())
        .map(Token)
}

/// What an authenticated request sends beside its address.
#[derive(Clone, Copy)]
struct Auth<'a> {
    token: &'a Token,
    /// The `Accept` header, where the answer depends on it.
    accept: Option<&'a str>,
}

async fn fetch_idle_bounded(url: &str, idle: Duration, auth: Option<Auth<'_>>) -> Result<Vec<u8>> {
    let idle_error = || {
        anyhow::anyhow!(
            "GET {url} timed out: no bytes for {} s (the idle limit); set {} to wait longer",
            idle.as_secs(),
            FETCH_IDLE_SECS.name
        )
    };
    // A user name or password in the address is a credential, so it holds redirects to one origin.
    let held = crate::outbound::has_userinfo(url);
    let redirect = match held {
        true => crate::outbound::same_origin(),
        false => reqwest::redirect::Policy::default(),
    };
    let client = client(idle, redirect)?;
    // A token is sent to the host asked and no other: reqwest drops `Authorization` from a
    // redirect that leaves the host or the port, which is how a release asset is served.
    let mut request = client.get(url);
    if let Some(auth) = auth {
        request = request.bearer_auth(auth.token.secret());
        if let Some(accept) = auth.accept {
            request = request.header(reqwest::header::ACCEPT, accept);
        }
    }
    let mut resp = match request.send().await {
        Ok(r) => r,
        Err(e) if e.is_timeout() => return Err(idle_error()),
        Err(e) => return Err(anyhow::Error::new(e).context(format!("GET {url}"))),
    };
    if let Some(said) = crate::outbound::unfollowed(&resp).filter(|_| held) {
        bail!(
            "{said}\n  {} was asked with a user name in the address, so a redirect is followed \
             only on the same scheme, host and port",
            resp.url().origin().ascii_serialization()
        );
    }
    if !resp.status().is_success() {
        let status = resp.status();
        // A private address answers 404 to a request it will not authorise, so both are said.
        let unauthorised = matches!(status.as_u16(), 401 | 403 | 404);
        match (auth.is_some(), unauthorised) {
            (false, true) => bail!(
                "HTTP {status} fetching {url}\n  if it is private, set {} to a token that can \
                 read it",
                crate::env::TONPA_TOKEN.name
            ),
            (true, true) => bail!(
                "HTTP {status} fetching {url}\n  a token was sent; it may not be allowed to \
                 read this"
            ),
            _ => bail!("HTTP {status} fetching {url}"),
        }
    }
    // Packed bytes are never more than what they unpack to, so the one limit serves both.
    let max = crate::archive::MAX_UNPACKED;
    let too_large = || anyhow::anyhow!("GET {url} answered with more than {max} bytes");
    if resp.content_length().is_some_and(|n| n > max) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) if (bytes.len() + chunk.len()) as u64 > max => return Err(too_large()),
            Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
            Ok(None) => return Ok(bytes),
            Err(e) if e.is_timeout() => return Err(idle_error()),
            Err(e) => {
                return Err(
                    anyhow::Error::new(e).context(format!("reading response body from {url}"))
                )
            }
        }
    }
}

fn client(idle: Duration, redirect: reqwest::redirect::Policy) -> Result<reqwest::Client> {
    crate::outbound::client(crate::outbound::Options {
        user_agent: Some("yidam-tonpa/0.1"),
        // One setting for both, `YIDAM_FETCH_IDLE_SECS`: a slow network is slow to connect too.
        connect_timeout: idle,
        limit: crate::outbound::Limit::Idle(idle),
        redirect: Some(redirect),
    })
    .context("building HTTP client")
}

// ── latest release ────────────────────────────────────────────────────────────

/// The tag of `github`'s latest release, read from where `base` redirects its
/// `releases/latest/download/bundle.yiz` (#2327).
///
/// GitHub answers that address with a 302 to `releases/download/<tag>/bundle.yiz`, so the tag
/// costs one request with no API call and no token. The redirect is not followed: the address
/// it names is the one worth locking, and the bytes are fetched from there. It names the latest
/// release whether or not that release carries a `bundle.yiz`; the fetch that follows says so.
///
/// With a `token` the repository may be private, and that address answers 404 to everyone. The
/// tag is then read from the API's latest release.
pub async fn latest_tag(base: &str, github: &str, token: Option<&Token>) -> Result<String> {
    if let Some(token) = token {
        let url = format!("{}/repos/{github}/releases/latest", api_base(base));
        let release = release_at(&url, token).await?;
        return release
            .get("tag_name")
            .and_then(serde_json::Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .with_context(|| format!("{url} named no tag"));
    }
    let url = super::config::github_latest_url(base, github);
    let limits = FetchLimits::from_env(&Env::process())?;
    let ask = async {
        let resp = match client(limits.idle, reqwest::redirect::Policy::none())?
            .get(&url)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) if e.is_timeout() => bail!(
                "GET {url} timed out: no answer for {} s (the idle limit); set {} to wait longer",
                limits.idle.as_secs(),
                FETCH_IDLE_SECS.name
            ),
            Err(e) => return Err(anyhow::Error::new(e).context(format!("GET {url}"))),
        };
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            bail!(
                "{github} has no published release ({url} answered 404)\n  if it is private, \
                 set {} to a token that can read it",
                crate::env::TONPA_TOKEN.name
            );
        }
        if !status.is_redirection() {
            bail!(
                "HTTP {status} from {url}\n  expected a redirect to the latest release's \
                 tagged address; pin one with `{github}@<tag>`"
            );
        }
        let Some(location) = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|l| l.to_str().ok())
        else {
            bail!("{url} redirected without a readable Location");
        };
        tag_from_location(&url, location, github)
    };
    match tokio::time::timeout(limits.total, ask).await {
        Ok(tag) => tag,
        Err(_) => bail!(
            "GET {url} timed out: more than {} s in all (the whole-fetch limit); set {} to \
             allow longer",
            limits.total.as_secs(),
            FETCH_TOTAL_SECS.name
        ),
    }
}

// ── a private release, through the API (#3089) ────────────────────────────────

/// The API beside `base`, the host an `org/repo` dependency resolves against: GitHub's own for
/// GitHub, and `/api/v3` on the same host for an Enterprise Server.
fn api_base(base: &str) -> String {
    match base {
        "https://github.com" => "https://api.github.com".to_string(),
        other => format!("{other}/api/v3"),
    }
}

/// `(org/repo, tag)` where `url` is a release's `bundle.yiz` on `base`, as
/// [`super::config::github_asset_url`] writes one and the lock records it.
fn release_of<'a>(base: &str, url: &'a str) -> Option<(&'a str, &'a str)> {
    let rest = url.strip_prefix(base)?.strip_prefix('/')?;
    let (repo, rest) = rest.split_once("/releases/download/")?;
    let tag = rest.strip_suffix("/bundle.yiz")?;
    (!repo.is_empty() && !tag.is_empty()).then_some((repo, tag))
}

/// One release, as the API describes it at `url`.
async fn release_at(url: &str, token: &Token) -> Result<serde_json::Value> {
    let auth = Auth {
        token,
        accept: Some("application/vnd.github+json"),
    };
    let bytes = fetch_bytes_as(url, Some(auth)).await?;
    serde_json::from_slice(&bytes).with_context(|| format!("{url} did not answer with JSON"))
}

/// The bytes at `url` for a dependency that has a `token`.
///
/// A release's `bundle.yiz` on the GitHub host is not asked for at its own address: for a
/// private repository that address answers 404 whatever is sent. The release is looked up
/// through the API, and the asset it names is downloaded from there. Any other address is
/// asked directly, with the token as a bearer.
///
/// `base` is the host an `org/repo` dependency resolves against, from
/// [`super::config::github_base`].
async fn fetch_private(url: &str, token: &Token, base: &str) -> Result<Vec<u8>> {
    let Some((repo, tag)) = release_of(base, url) else {
        let auth = Auth {
            token,
            accept: None,
        };
        return fetch_bytes_as(url, Some(auth)).await;
    };
    let api = api_base(base);
    let at = format!("{api}/repos/{repo}/releases/tags/{tag}");
    let release = release_at(&at, token).await?;
    let asset = release
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .find(|a| a.get("name").and_then(serde_json::Value::as_str) == Some("bundle.yiz"))
        .and_then(|a| a.get("url"))
        .and_then(serde_json::Value::as_str)
        .with_context(|| format!("{repo}'s release {tag} has no bundle.yiz ({at})"))?;
    // The token goes to the API that was asked, not to wherever its answer points.
    if !asset.starts_with(&format!("{api}/")) {
        bail!("{at} names an asset outside {api}: {asset}");
    }
    let auth = Auth {
        token,
        accept: Some("application/octet-stream"),
    };
    fetch_bytes_as(asset, Some(auth)).await
}

/// `e`, a failed fetch of `github`'s latest release `tag`, said as what it is when the release
/// has no `bundle.yiz`: the redirect names the latest release whatever its assets are.
pub fn no_bundle_on(e: anyhow::Error, github: &str, tag: &str) -> anyhow::Error {
    if e.to_string().starts_with("HTTP 404") {
        e.context(format!(
            "{github}'s latest release, {tag}, has no bundle.yiz\n  pin a release that \
             carries one with `{github}@<tag>`"
        ))
    } else {
        e
    }
}

/// The tag in a redirect from `asked` to `<host>/<github>/releases/download/<tag>/bundle.yiz`.
/// `location` may be relative to `asked`.
fn tag_from_location(asked: &str, location: &str, github: &str) -> Result<String> {
    let refused = || {
        anyhow::anyhow!(
            "{asked} redirected to {location}\n  expected \
             /{github}/releases/download/<tag>/bundle.yiz; pin a release with `{github}@<tag>`"
        )
    };
    let target = reqwest::Url::parse(asked)
        .and_then(|a| a.join(location))
        .map_err(|_| refused())?;
    let prefix = format!("/{}/releases/download/", github.trim_matches('/'));
    let tag = target
        .path()
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix("/bundle.yiz"))
        .filter(|t| !t.is_empty())
        .ok_or_else(refused)?;
    let tag = percent_decode(tag).ok_or_else(refused)?;
    if tag == "latest" {
        return Err(refused());
    }
    Ok(tag)
}

/// `%XX` escapes decoded; `None` for a malformed escape or a result that is not UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(crate::paths::escaped_byte(&bytes[i + 1..])?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

// ── hash ──────────────────────────────────────────────────────────────────────

// In `crate::deps`, which is not behind the `tonpa` feature, so `doctor` can ask whether an
// installed bundle matches the lock in a build that cannot fetch one.
pub use crate::deps::sha256_hex;

// ── extract ───────────────────────────────────────────────────────────────────

// In `crate::deps`, beside `verify_installed` that hashes what it writes: `cluster ask` unpacks
// a peer it took from the vault, in a build that may have no `tonpa` feature to fetch with.
pub use crate::deps::extract_bundle;

// ── install ───────────────────────────────────────────────────────────────────

pub async fn install_package(
    name: &str,
    url: &str,
    tonpa_dir: &Path,
    expected_sha256: Option<&str>,
) -> Result<LockedPackage> {
    println!("  fetching {url} …");
    let data = match token_for(&Env::process(), name) {
        Some(token) => {
            let base = super::config::github_base(&Env::process())?;
            fetch_private(url, &token, &base).await?
        }
        None => fetch_bytes(url).await?,
    };
    let sha256 = sha256_hex(&data);

    if let Some(expected) = expected_sha256 {
        if sha256 != expected {
            bail!("hash mismatch for {name}\n  expected: {expected}\n  got:      {sha256}");
        }
    }

    let dest = tonpa_dir.join(name);
    println!("  extracting {name} ({} bytes) …", data.len());
    let (manifest, malformed) = swap_in_bundle(&data, tonpa_dir, name)?;

    // Said, not swallowed. The install still proceeds — the corpus files are on disk and
    // readable, which is what a dependency is for — but the three lock fields below are about
    // to be written as `None`, and `None` is indistinguishable from a bundle built before the
    // fields existed. `doctor`'s `corpora` line reports the same state on a later run.
    if let Some(why) = malformed {
        crate::stderr::log_line!(
            "  warning: {name}'s manifest.yml does not parse ({why}) — pinning it \
             without a commit, genesis or index model"
        );
    }

    if manifest.uncommitted {
        crate::stderr::log_line!(
            "  warning: {name} was built over uncommitted edits, so commit {} does not hold all \
             of what it carries",
            manifest.commit.as_deref().unwrap_or("unknown")
        );
    }

    let public_base = usable(
        name,
        manifest
            .public_base
            .as_deref()
            .map(crate::public_base::citable)
            .transpose(),
    );
    let nodes = corpus_nodes(name, &dest);
    let dims = read_index_dims(&dest);

    println!(
        "  installed {name} — {nodes} nodes, model: {}",
        manifest.vector_index_model.as_deref().unwrap_or("none")
    );

    Ok(LockedPackage {
        name: name.to_string(),
        url: url.to_string(),
        sha256,
        commit: manifest.commit,
        uncommitted: manifest.uncommitted,
        genesis: manifest.genesis,
        model: manifest.vector_index_model,
        dims,
        nodes: Some(nodes),
        rev: None,
        export: None,
        export_sha256: None,
        roles: Default::default(),
        public_base,
    })
}

/// The base to lock for `name`, saying so where it declares one that cannot be used.
pub fn usable(name: &str, declared: Result<Option<String>>) -> Option<String> {
    declared.unwrap_or_else(|why| {
        crate::stderr::log_line!("  warning: {name}: {why:#} — its nodes are not cited");
        None
    })
}

/// Re-extract a package from its cached `bundle.yiz` without re-fetching.
/// Not wired to a CLI subcommand yet.
#[allow(dead_code)]
pub fn reinstall_from_cache(name: &str, tonpa_dir: &Path) -> Result<()> {
    let bundle_path = tonpa_dir.join(name).join("bundle.yiz");
    if !bundle_path.exists() {
        bail!("no cached bundle for '{name}' — run `yidam tonpa install` to fetch");
    }
    let data = std::fs::read(&bundle_path)?;
    swap_in_bundle(&data, tonpa_dir, name)?;
    println!("  reinstalled {name} from cache");
    Ok(())
}

// ── swap ──────────────────────────────────────────────────────────────────────

/// Where a bundle is unpacked before it replaces an installed copy: `.yidam/tonpa/.swap/`.
///
/// Inside the tonpa directory, so each move below is a rename on one filesystem. Not a
/// dependency, though `<name>.new` and `<name>.old` below it each hold a `manifest.yml`:
/// every reader asks for a name `tonpa.toml` or the lock declares (#1995), and no
/// dependency name has a segment starting with a dot (#2000).
const SWAP_DIR: &str = ".swap";

/// Unpack `data` as `<tonpa_dir>/<name>/`, as [`swap_in`] puts a copy in place.
fn swap_in_bundle(
    data: &[u8],
    tonpa_dir: &Path,
    name: &str,
) -> Result<(crate::deps::BundleManifest, Option<String>)> {
    swap_in(tonpa_dir, name, |fresh| extract_bundle(data, fresh))
}

/// Refuse to install or remove `name` where a link stands in the way of its copy, of its staging
/// or of the lock that is saved after it.
pub(super) fn refuse_links(tonpa_dir: &Path, name: &str) -> Result<()> {
    crate::deps::refuse_linked(tonpa_dir, name)?;
    crate::deps::refuse_linked(tonpa_dir, super::config::LOCK_FILE)?;
    for staged in ["new", "old"] {
        crate::deps::refuse_linked(tonpa_dir, &format!("{SWAP_DIR}/{name}.{staged}"))?;
    }
    Ok(())
}

/// Put what `write` makes at `<tonpa_dir>/<name>/`, replacing the whole installed copy, and only
/// once `write` has returned without an error. A bundle and a pinned path both install by it.
///
/// `extract_bundle` writes as it reads, and over a directory that already held a copy it
/// overwrote the cached `bundle.yiz` with bytes that then failed to read (#1982), and left
/// every file the new bundle no longer carries (#1983). Here `write` is given
/// `.swap/<name>.new`; a failure removes that and leaves the copy as it was. Then the copy
/// is moved to `.swap/<name>.old`, the new one into its place, and the old one removed.
///
/// A run killed in between leaves its directories under `.swap/`, which the next run for the
/// name clears first: a `.new` is dropped, and an `.old` is dropped beside a copy, or moved
/// back into place when the kill fell between the two renames and there is no copy.
///
/// A name with a separator, `org/up`, stages as `.swap/org/up.new` and installs as `org/up/`:
/// the copy's parent is made before the move in, and the staging parents emptied by this run
/// are removed after it, `.swap` itself last.
pub(super) fn swap_in<T>(
    tonpa_dir: &Path,
    name: &str,
    write: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    refuse_links(tonpa_dir, name)?;
    let dest = tonpa_dir.join(name);
    let swap = tonpa_dir.join(SWAP_DIR);
    let fresh = swap.join(format!("{name}.new"));
    let old = swap.join(format!("{name}.old"));
    if let Err(e) = recover_swap(name, &dest, &fresh, &old) {
        prune_swap(&swap, name);
        return Err(e);
    }

    let written = match write(&fresh) {
        Ok(written) => written,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&fresh);
            prune_swap(&swap, name);
            return Err(e);
        }
    };
    if dest.exists() {
        if let Err(e) = std::fs::rename(&dest, &old) {
            let _ = std::fs::remove_dir_all(&fresh);
            prune_swap(&swap, name);
            return Err(e).with_context(|| format!("moving {} aside", dest.display()));
        }
    }
    make_parent(name, &dest);
    if let Err(e) = std::fs::rename(&fresh, &dest) {
        // The old copy goes back. Should that fail too it stays at `.old`, which the next run
        // for this name moves back before anything else.
        if old.exists() {
            let _ = std::fs::rename(&old, &dest);
        }
        let _ = std::fs::remove_dir_all(&fresh);
        prune_swap(&swap, name);
        return Err(e).with_context(|| format!("moving the new {name} into {}", dest.display()));
    }
    // The new copy is in place; an `.old` this cannot remove is cleared by the next run.
    let _ = std::fs::remove_dir_all(&old);
    prune_swap(&swap, name);
    Ok(written)
}

/// Clear what a killed run left under `.swap/` for one name, as [`swap_in_bundle`] says.
fn recover_swap(name: &str, dest: &Path, fresh: &Path, old: &Path) -> Result<()> {
    if fresh.exists() {
        std::fs::remove_dir_all(fresh).with_context(|| format!("clearing {}", fresh.display()))?;
    }
    if old.exists() {
        if dest.exists() {
            std::fs::remove_dir_all(old).with_context(|| format!("clearing {}", old.display()))?;
        } else {
            make_parent(name, dest);
            std::fs::rename(old, dest)
                .with_context(|| format!("restoring {} from {}", dest.display(), old.display()))?;
        }
    }
    Ok(())
}

/// The directories a name's separators put between the tonpa directory and its copy, or
/// `None` when the name is not plain path segments (`..`, a root): such a name is left to
/// fail as the moves make it, and nothing is made or removed for it outside `.swap`.
fn name_parents(name: &str) -> Option<Vec<&Path>> {
    let rel = Path::new(name);
    if !rel
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(
        rel.ancestors()
            .skip(1)
            .filter(|a| !a.as_os_str().is_empty())
            .collect(),
    )
}

/// Make the directory `org/` that the copy of `org/up` goes into. A failure surfaces as the
/// rename's own.
fn make_parent(name: &str, dest: &Path) {
    if name_parents(name).is_some_and(|p| !p.is_empty()) {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
}

/// Remove the staging parents of `name` that are now empty, deepest first, then `.swap` when
/// nothing else is in it. A directory that still holds something stops the climb.
fn prune_swap(swap: &Path, name: &str) {
    for parent in name_parents(name).unwrap_or_default() {
        if std::fs::remove_dir(swap.join(parent)).is_err() {
            return;
        }
    }
    let _ = std::fs::remove_dir(swap);
}

// ── verify ────────────────────────────────────────────────────────────────────

pub use crate::deps::verify_installed;

// ── private helpers ───────────────────────────────────────────────────────────

/// The nodes the graph reads from the package unpacked at `dest`, for the lock's `nodes`.
///
/// Counted by the model's own reader, so a class file beside the class directories is not a
/// node here either (#1945). Both install routes, fetched and pinned, call this.
pub fn corpus_nodes(name: &str, dest: &Path) -> u64 {
    crate::model::dependency_corpus_nodes(&dest.join("corpus"), name).len() as u64
}

fn read_index_dims(dest: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(dest.join("index").join("meta.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["dim"].as_u64().map(|d| d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATEST: &str = "https://github.com/acme/prop/releases/latest/download/bundle.yiz";

    /// The tag GitHub's redirect names, absolute or relative, escaped or not (#2327).
    #[test]
    fn the_tag_is_read_from_the_redirect_to_a_tagged_release() {
        for (location, tag) in [
            (
                "https://github.com/acme/prop/releases/download/v1.2.0/bundle.yiz",
                "v1.2.0",
            ),
            ("/acme/prop/releases/download/v2/bundle.yiz", "v2"),
            (
                "/acme/prop/releases/download/release%2F2026-12/bundle.yiz",
                "release/2026-12",
            ),
        ] {
            assert_eq!(
                tag_from_location(LATEST, location, "acme/prop").unwrap(),
                tag,
                "{location}"
            );
        }
    }

    /// A redirect anywhere else names no tag, and is refused rather than locked.
    #[test]
    fn a_redirect_to_anything_but_a_tagged_asset_is_refused() {
        for location in [
            "/acme/prop/releases/latest/download/bundle.yiz",
            "/acme/other/releases/download/v1/bundle.yiz",
            "/acme/prop/releases/download//bundle.yiz",
            "/acme/prop/releases/tag/v1",
            "/login?return_to=%2Facme%2Fprop",
            "/acme/prop/releases/download/v%ZZ/bundle.yiz",
            "/acme/prop/releases/download/v%+1/bundle.yiz",
        ] {
            let e = tag_from_location(LATEST, location, "acme/prop").unwrap_err();
            assert!(
                e.to_string().contains("`acme/prop@<tag>`"),
                "{location}: {e}"
            );
        }
    }

    /// What `install_package` locks for a bundle `yidam bundle` wrote: its three nodes, not
    /// its three nodes and two class files (#1945). The bundle's own layout, unpacked.
    #[test]
    fn corpus_nodes_counts_what_the_model_reads_of_an_unpacked_bundle() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dest = crate::paths::tonpa_dir(tmp.path()).join("upstream");
        let corpus = dest.join("corpus");
        for (file, body) in [
            ("gage.ont.yml", "class: gage\n"),
            ("gage/canyon-outlet.yml", "label: Canyon outlet\n"),
            ("gage/mill-creek.yml", "label: Mill creek\n"),
            ("site.ont.yml", "class: site\n"),
            ("site/dam.yml", "label: Dam\n"),
        ] {
            let path = corpus.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        std::fs::write(dest.join("manifest.yml"), "instances: 3\n").unwrap();

        assert_eq!(corpus_nodes("upstream", &dest), 3);
        // The graph's own read of the installed package agrees with the lock.
        crate::deps::test_lock::lock(tmp.path(), &["upstream"]);
        assert_eq!(
            crate::model::dependency_nodes(tmp.path(), "upstream")
                .unwrap()
                .len(),
            3
        );
    }

    // ── swap ──────────────────────────────────────────────────────────────────

    /// A bundle holding `files` under its root, gzipped, as `yidam bundle` lays one out.
    fn swap_bundle(files: &[(&str, &str)]) -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut tar = tar::Builder::new(gz);
        for (path, body) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, path, body.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    /// A bundle whose second entry lies outside it, after a first entry that would overwrite
    /// a file of the installed copy.
    fn swap_escaping_bundle() -> Vec<u8> {
        let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let mut tar = tar::Builder::new(gz);
        let mut first = tar::Header::new_gnu();
        first.set_size(7);
        first.set_mode(0o644);
        tar.append_data(&mut first, "corpus/site/dam.yml", &b"spoiled"[..])
            .unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        // `append_data` refuses `..`, so the name is written into the header by hand.
        header.as_gnu_mut().unwrap().name[..9].copy_from_slice(b"../escape");
        header.set_cksum();
        tar.append(&header, &b"x"[..]).unwrap();
        tar.into_inner().unwrap().finish().unwrap()
    }

    const SWAP_FIRST: &[(&str, &str)] = &[
        ("manifest.yml", "instances: 2\n"),
        ("corpus/gage/mill-creek.yml", "label: Mill creek\n"),
        ("corpus/site/dam.yml", "label: Dam\n"),
    ];

    /// Every file under `dir`, by its path relative to `dir`, with its bytes.
    fn swap_files(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        walkdir::WalkDir::new(dir)
            .into_iter()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                (
                    crate::paths::rel_to(dir, e.path()),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .collect()
    }

    /// A tonpa directory with `upstream` installed from [`SWAP_FIRST`].
    fn swap_installed() -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let tonpa = crate::paths::tonpa_dir(tmp.path());
        swap_in_bundle(&swap_bundle(SWAP_FIRST), &tonpa, "upstream").unwrap();
        assert!(!tonpa.join(SWAP_DIR).exists());
        (tmp, tonpa)
    }

    /// Bytes that do not read whole as a bundle leave the copy byte for byte as it was, the
    /// cached `bundle.yiz` included, and nothing under `.swap/` (#1982).
    #[test]
    fn swap_a_bundle_that_does_not_read_leaves_the_copy() {
        let (_tmp, tonpa) = swap_installed();
        let before = swap_files(&tonpa);
        assert!(before.contains_key("upstream/bundle.yiz"), "{before:?}");

        let whole = swap_bundle(&[
            ("corpus/site/dam.yml", "spoiled\n"),
            ("manifest.yml", "instances: 9\n"),
        ]);
        let truncated = {
            use std::io::Read;
            let mut tar = Vec::new();
            flate2::read::GzDecoder::new(&whole[..])
                .read_to_end(&mut tar)
                .unwrap();
            // The first entry whole (a header and one padded block), then part of a header.
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::Write::write_all(&mut gz, &tar[..1024 + 100]).unwrap();
            gz.finish().unwrap()
        };
        for (what, data) in [
            (
                "not gzip",
                b"<html><body>Down for maintenance</body></html>".to_vec(),
            ),
            ("a truncated tar", truncated),
            ("an entry outside the bundle", swap_escaping_bundle()),
        ] {
            assert!(
                swap_in_bundle(&data, &tonpa, "upstream").is_err(),
                "{what} unpacked"
            );
            assert_eq!(swap_files(&tonpa), before, "{what}");
            assert!(!tonpa.join(SWAP_DIR).exists(), "{what}");
        }
    }

    /// A bundle that lacks a file the copy holds leaves the copy without it (#1983).
    #[test]
    fn swap_replaces_the_whole_copy() {
        let (_tmp, tonpa) = swap_installed();
        let next = [
            ("manifest.yml", "instances: 1\n"),
            ("corpus/gage/mill-creek.yml", "label: Mill creek\n"),
        ];
        let data = swap_bundle(&next);
        swap_in_bundle(&data, &tonpa, "upstream").unwrap();

        let after = swap_files(&tonpa);
        let names: Vec<&str> = after.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "upstream/bundle.yiz",
                "upstream/corpus/gage/mill-creek.yml",
                "upstream/manifest.yml"
            ]
        );
        assert_eq!(after["upstream/bundle.yiz"], data);
        assert_eq!(corpus_nodes("upstream", &tonpa.join("upstream")), 1);
        assert!(!tonpa.join(SWAP_DIR).exists());
    }

    /// A name with a separator installs at `<tonpa>/org/up/` as it did before the swap, is
    /// replaced whole, keeps its copy when a bundle does not read, and leaves no `.swap`.
    #[test]
    fn swap_a_name_with_a_separator_installs_under_its_parent() {
        let tmp = tempfile::TempDir::new().unwrap();
        let tonpa = crate::paths::tonpa_dir(tmp.path());
        swap_in_bundle(&swap_bundle(SWAP_FIRST), &tonpa, "org/up").unwrap();
        assert!(tonpa.join("org/up/corpus/site/dam.yml").is_file());
        assert!(!tonpa.join(SWAP_DIR).exists());

        let before = swap_files(&tonpa);
        assert!(swap_in_bundle(b"not a bundle", &tonpa, "org/up").is_err());
        assert_eq!(swap_files(&tonpa), before);
        assert!(!tonpa.join(SWAP_DIR).exists());

        let data = swap_bundle(&[("manifest.yml", "instances: 1\n")]);
        swap_in_bundle(&data, &tonpa, "org/up").unwrap();
        let names: Vec<String> = swap_files(&tonpa).into_keys().collect();
        assert_eq!(names, ["org/up/bundle.yiz", "org/up/manifest.yml"]);
        assert!(!tonpa.join(SWAP_DIR).exists());
    }

    /// A copy that cannot be moved aside is left as it was, and the unpacked bundle with it
    /// removed. An installed directory named `.swap` is the staging directory itself, which
    /// cannot be renamed into its own child.
    #[test]
    fn swap_a_copy_that_cannot_be_moved_aside_is_left() {
        let tmp = tempfile::TempDir::new().unwrap();
        let tonpa = crate::paths::tonpa_dir(tmp.path());
        let installed = tonpa.join(SWAP_DIR);
        std::fs::create_dir_all(installed.join("corpus/site")).unwrap();
        std::fs::write(installed.join("manifest.yml"), "instances: 1\n").unwrap();
        std::fs::write(installed.join("corpus/site/dam.yml"), "label: Dam\n").unwrap();
        let before = swap_files(&tonpa);

        let err = swap_in_bundle(&swap_bundle(SWAP_FIRST), &tonpa, SWAP_DIR).unwrap_err();
        assert!(format!("{err:#}").contains("aside"), "{err:#}");
        assert_eq!(swap_files(&tonpa), before);
    }

    /// What a killed run left under `.swap/` is cleared by the next one, and is not read as
    /// a dependency meanwhile.
    #[test]
    fn swap_a_killed_runs_leftovers_are_cleared() {
        let (tmp, tonpa) = swap_installed();
        for left in ["upstream.new", "upstream.old"] {
            let dir = tonpa.join(SWAP_DIR).join(left);
            std::fs::create_dir_all(dir.join("corpus/site")).unwrap();
            std::fs::write(dir.join("manifest.yml"), "instances: 1\n").unwrap();
            std::fs::write(dir.join("corpus/site/stale.yml"), "label: Stale\n").unwrap();
        }
        crate::deps::test_lock::lock(tmp.path(), &["upstream"]);
        assert_eq!(
            crate::model::dependency_names(tmp.path()).unwrap(),
            ["upstream"]
        );

        let before = swap_files(&tonpa.join("upstream"));
        assert!(swap_in_bundle(b"not a bundle", &tonpa, "upstream").is_err());
        assert_eq!(swap_files(&tonpa.join("upstream")), before);
        assert!(!tonpa.join(SWAP_DIR).exists());
    }

    /// A run killed between moving the copy aside and moving the new one in leaves no copy and
    /// an `.old`: the next run puts it back before unpacking, so a failure there keeps it.
    #[test]
    fn swap_a_copy_moved_aside_by_a_killed_run_is_put_back() {
        let (_tmp, tonpa) = swap_installed();
        let before = swap_files(&tonpa.join("upstream"));
        std::fs::create_dir_all(tonpa.join(SWAP_DIR)).unwrap();
        std::fs::rename(
            tonpa.join("upstream"),
            tonpa.join(SWAP_DIR).join("upstream.old"),
        )
        .unwrap();

        assert!(swap_in_bundle(b"not a bundle", &tonpa, "upstream").is_err());
        assert_eq!(swap_files(&tonpa.join("upstream")), before);
        assert!(!tonpa.join(SWAP_DIR).exists());
    }

    use crate::outbound::listening::{listen, ok, redirect};

    fn fetch(url: &str) -> Result<Vec<u8>> {
        crate::runtime::block_on(fetch_bytes(url))
    }

    /// The other listener would redirect once more to itself, and is not asked at all.
    #[test]
    fn fetch_with_a_user_name_does_not_follow_a_redirect_to_another_port() {
        let other = listen(|request| match request.starts_with("GET /one ") {
            true => redirect(302, "/two"),
            false => ok("bytes"),
        });
        let to = format!("{}/one", other.origin);
        let server = listen(move |_| redirect(302, &to));
        let at = server.origin.replace("http://", "http://user:pass@");
        let err = format!("{:#}", fetch(&format!("{at}/b.yiz?key=value")).unwrap_err());
        assert_eq!(other.seen(), Vec::<String>::new());
        assert!(err.starts_with("HTTP 302"), "{err}");
        assert!(err.contains(&format!("a redirect to {},", other.origin)));
        assert!(err.contains(&format!("{} was asked", server.origin)));
        for part in ["user:", "pass", "value", "/one", "b.yiz"] {
            assert!(!err.contains(part), "{part}: {err}");
        }
    }

    #[test]
    fn fetch_with_a_user_name_follows_a_redirect_on_the_origin_asked() {
        let server = listen(|request| match request.starts_with("GET /moved ") {
            true => ok("bytes"),
            false => redirect(302, "/moved"),
        });
        let at = server.origin.replace("http://", "http://user:pass@");
        assert_eq!(fetch(&format!("{at}/b.yiz")).unwrap(), b"bytes");
        for request in server.seen() {
            assert!(request.contains("authorization: Basic "), "{request}");
        }
    }

    // ── a token (#3089) ───────────────────────────────────────────────────────

    fn token() -> Token {
        Token("s3cret".to_string())
    }

    /// The `Host` a request named, as an origin: a listener cannot know its own port when its
    /// answer is written.
    fn origin_asked(request: &str) -> String {
        let host = request
            .lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("host:")
                    .map(str::to_string)
            })
            .unwrap();
        format!("http://{}", host.trim())
    }

    #[test]
    fn a_dependencys_own_variable_wins_over_the_shared_one() {
        assert_eq!(
            token_variable("org/up-stream"),
            "YIDAM_TONPA_TOKEN_ORG_UP_STREAM"
        );
        let shared = Env::of(&[("YIDAM_TONPA_TOKEN", " shared ")]);
        assert_eq!(token_for(&shared, "up"), Some(Token("shared".into())));
        let both = Env::of(&[
            ("YIDAM_TONPA_TOKEN", "shared"),
            ("YIDAM_TONPA_TOKEN_UP", "own"),
        ]);
        assert_eq!(token_for(&both, "up"), Some(Token("own".into())));
        assert_eq!(token_for(&both, "other"), Some(Token("shared".into())));
        // Empty is unset, so an empty own variable does not hide the shared one.
        let empty = Env::of(&[
            ("YIDAM_TONPA_TOKEN", "shared"),
            ("YIDAM_TONPA_TOKEN_UP", " "),
        ]);
        assert_eq!(token_for(&empty, "up"), Some(Token("shared".into())));
        assert_eq!(token_for(&Env::of::<&str, &str>(&[]), "up"), None);
        assert_eq!(format!("{:?}", token()), "Token(…)");
    }

    /// A bundle at a plain address is asked with the token as a bearer, and a redirect that
    /// leaves the host asked does not carry it.
    #[test]
    fn a_token_goes_to_the_host_asked_and_not_to_where_it_redirects() {
        let other = listen(|_| ok("bytes"));
        let to = format!("{}/signed", other.origin);
        let server = listen(move |_| redirect(302, &to));
        let url = format!("{}/b.yiz", server.origin);
        let got = crate::runtime::block_on(fetch_private(&url, &token(), "https://github.com"));
        assert_eq!(got.unwrap(), b"bytes");
        assert!(server.seen()[0].contains("authorization: Bearer s3cret"));
        let elsewhere = other.seen();
        assert_eq!(elsewhere.len(), 1);
        assert!(
            !elsewhere[0].to_ascii_lowercase().contains("authorization"),
            "{elsewhere:?}"
        );
    }

    /// A release's bundle on the GitHub host is found through the API and downloaded from the
    /// asset it names. The release's own address, which a private repository answers with
    /// 404, is never asked.
    #[test]
    fn a_private_release_is_fetched_through_the_api() {
        let signed = listen(|_| ok("bundle"));
        let to = format!("{}/signed", signed.origin);
        let host = listen(move |request| {
            let api = format!("{}/api/v3", origin_asked(request));
            if request.starts_with("GET /api/v3/repos/org/up/releases/tags/v1 ") {
                return ok(&format!(
                    r#"{{"tag_name":"v1","assets":[{{"name":"notes.txt","url":"{api}/x"}},{{"name":"bundle.yiz","url":"{api}/repos/org/up/releases/assets/7"}}]}}"#
                ));
            }
            match request.starts_with("GET /api/v3/repos/org/up/releases/assets/7 ") {
                true => redirect(302, &to),
                false => "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_string(),
            }
        });
        let url = super::super::config::github_asset_url(&host.origin, "org/up", "v1");
        let got = crate::runtime::block_on(fetch_private(&url, &token(), &host.origin));
        assert_eq!(got.unwrap(), b"bundle");

        let asked = host.seen();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(
            asked[0].contains("accept: application/vnd.github+json"),
            "{}",
            asked[0]
        );
        assert!(
            asked[1].contains("accept: application/octet-stream"),
            "{}",
            asked[1]
        );
        for request in &asked {
            assert!(
                request.contains("authorization: Bearer s3cret"),
                "{request}"
            );
        }
        let elsewhere = signed.seen();
        assert!(
            !elsewhere[0].to_ascii_lowercase().contains("authorization"),
            "{elsewhere:?}"
        );
    }

    /// The token is for the API that was asked. An answer naming an asset on another host is
    /// refused before anything is sent there.
    #[test]
    fn an_asset_outside_the_api_is_not_asked() {
        let other = listen(|_| ok("bundle"));
        let elsewhere = format!("{}/bundle.yiz", other.origin);
        let host = listen(move |_| {
            ok(&format!(
                r#"{{"assets":[{{"name":"bundle.yiz","url":"{elsewhere}"}}]}}"#
            ))
        });
        let url = super::super::config::github_asset_url(&host.origin, "org/up", "v1");
        let err = crate::runtime::block_on(fetch_private(&url, &token(), &host.origin));
        let err = format!("{:#}", err.unwrap_err());
        assert!(err.contains("names an asset outside"), "{err}");
        assert!(!err.contains("s3cret"), "{err}");
        assert_eq!(other.seen(), Vec::<String>::new());
    }

    #[test]
    fn a_release_with_no_bundle_says_so() {
        let host = listen(|_| ok(r#"{"assets":[]}"#));
        let url = super::super::config::github_asset_url(&host.origin, "org/up", "v1");
        let err = crate::runtime::block_on(fetch_private(&url, &token(), &host.origin));
        let err = format!("{:#}", err.unwrap_err());
        assert!(
            err.contains("org/up's release v1 has no bundle.yiz"),
            "{err}"
        );
    }

    /// With a token the latest tag is read from the API, since the redirecting address of a
    /// private repository answers 404.
    #[test]
    fn the_latest_tag_of_a_private_repository_is_read_from_the_api() {
        let host = listen(|request| {
            match request.starts_with("GET /api/v3/repos/org/up/releases/latest ") {
                true => ok(r#"{"tag_name":"v2.0.0"}"#),
                false => "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_string(),
            }
        });
        let tag = crate::runtime::block_on(latest_tag(&host.origin, "org/up", Some(&token())));
        assert_eq!(tag.unwrap(), "v2.0.0");
        assert!(host.seen()[0].contains("authorization: Bearer s3cret"));
    }

    /// A refusal names the variable when nothing was sent, and says a token was sent when one
    /// was. Neither says the token.
    #[test]
    fn a_refused_fetch_says_whether_a_token_was_sent() {
        let host = listen(|_| "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_string());
        let url = format!("{}/b.yiz", host.origin);
        let bare = format!("{:#}", fetch(&url).unwrap_err());
        assert!(bare.starts_with("HTTP 404"), "{bare}");
        assert!(bare.contains("YIDAM_TONPA_TOKEN"), "{bare}");
        let sent = crate::runtime::block_on(fetch_private(&url, &token(), "https://github.com"));
        let sent = format!("{:#}", sent.unwrap_err());
        assert!(sent.contains("a token was sent"), "{sent}");
        assert!(!sent.contains("s3cret"), "{sent}");
    }

    #[test]
    fn fetch_with_no_user_name_follows_a_redirect_to_another_port_and_sends_no_referer() {
        let other = listen(|_| ok("bytes"));
        let to = format!("{}/one", other.origin);
        let server = listen(move |_| redirect(302, &to));
        let url = format!("{}/b.yiz?key=value", server.origin);
        assert_eq!(fetch(&url).unwrap(), b"bytes");
        let seen = other.seen();
        assert_eq!(seen.len(), 1);
        assert!(
            !seen[0].to_ascii_lowercase().contains("referer"),
            "{seen:?}"
        );
    }
}
