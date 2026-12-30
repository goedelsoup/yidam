//! A running `serve --http` says so in a file its own user can read, and `serve --list` reads
//! the files (RFC-0104).
//!
//! One JSON file per server, in a per-user directory outside every checkout: [`directory`].
//! [`Pending::announce`] writes it once the corpus has loaded, and dropping what that returns
//! removes it. A server that is killed removes nothing, so [`list`] never takes a file's word
//! that its server is up. It asks `/healthz` at the announced address, and the answer's
//! [`INSTANCE_HEADER`] has to carry the file's `instance`. A pid proves nothing here: it can be
//! reused by another process, and a port by another server.
//!
//! **No token is written, and nothing a token can be derived from.** [`Announcement::auth`] is
//! one of three words. The digest, the path of `--token-file`, the OAuth file, argv and the
//! environment have no field to go in, and `serve_announce.rs` reads every byte this writes.
//!
//! Nothing here is part of the MCP contract. The contract's `transport` section says response
//! headers are not declared, and the header is the only thing a client of `/mcp` could see.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::env::{self, Env};
use crate::stderr::log_line;

use super::transport::{ENDPOINT, HEALTHZ};

/// The version of the file. A reader lists a file with a newer one as [`State::Unread`] and
/// reads nothing else from it.
pub(crate) const FORMAT: u32 = 1;

/// The response header `/healthz` carries on a server that announces: its `instance`.
pub(crate) const INSTANCE_HEADER: &str = "yidam-instance";

/// How long [`list`] waits for one server's `/healthz` once it is connected. The address is on
/// this machine, where a live server answers in well under a millisecond.
const PROBE: Duration = Duration::from_secs(2);

/// How long [`probe`] waits for a connection to be made or refused.
///
/// Longer than [`PROBE`] on Windows, which does not report a refusal when it hears one. It
/// tries a closed port again every half second, and says "refused" only after about two
/// seconds. A limit of two seconds raced that, so a server that was gone was mostly
/// [`State::Unanswered`] and its file was never removed. Elsewhere a refusal is immediate.
const CONNECT: Duration = Duration::from_secs(if cfg!(windows) { 10 } else { 2 });

/// What one server says about itself. Only facts that hold for its whole run: the commit, the
/// node count and the tools served can change at a reload, and the handshake has those.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Announcement {
    pub format: u32,
    /// 128 random bits as hex, made for this run and derived from nothing.
    pub instance: String,
    pub pid: u32,
    /// When the endpoint began to answer, UTC, as `2026-12-28T14:03:11Z`.
    pub started: String,
    /// A URL a program on this machine can connect to.
    pub endpoint: String,
    /// What `--bind` asked for, which `endpoint` does not name when it was `0.0.0.0` or `::`.
    pub bind: String,
    pub port: u16,
    /// `none`, `token` or `oauth`, and that is all that is said about authentication.
    pub auth: String,
    pub version: String,
    pub contract: String,
    /// One entry today. A list, so that a server holding several roots (RFC-0092 §3) needs no
    /// new format.
    pub corpora: Vec<Corpus>,
}

/// One corpus a server serves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Corpus {
    /// The checkout, or `None` under `--bundle`, where the root is scratch.
    pub root: Option<String>,
    /// The handshake's `corpus.domain`.
    pub domain: String,
    /// What `--bundle` was given, or `None` for a checkout.
    pub bundle: Option<String>,
}

/// Whether a server announces: the flag, else `YIDAM_SERVE_ANNOUNCE`, else `[serve] announce`,
/// else whether its bind is loopback (RFC-0104 §4).
///
/// On for loopback because that is the server a person starts by hand and nobody configured.
/// Off for any other bind because that server is a deployment: no viewer runs beside it, and
/// its home directory may not be writable.
pub(crate) fn decided(
    flag: Option<bool>,
    env: Option<bool>,
    config: Option<bool>,
    loopback: bool,
) -> bool {
    flag.or(env).or(config).unwrap_or(loopback)
}

/// Where announcements are kept for the user this process runs as.
///
/// `YIDAM_ANNOUNCE_DIR` first. Then, on Windows, `%LOCALAPPDATA%\yidam\serve`. On macOS,
/// `~/Library/Application Support/yidam/serve`. Anywhere else `$XDG_RUNTIME_DIR/yidam/serve`,
/// which is per user and emptied at logout, then `$XDG_STATE_HOME/yidam/serve`, then
/// `~/.local/state/yidam/serve`.
pub(crate) fn directory(env: &Env) -> Result<PathBuf> {
    if let Some(explicit) = env.path(&env::ANNOUNCE_DIR) {
        return Ok(explicit);
    }
    let home = || {
        env.path(&env::HOME).context(
            "cannot locate a directory for server announcements: HOME is not set. Set \
             YIDAM_ANNOUNCE_DIR to say where they go.",
        )
    };
    let base = if cfg!(windows) {
        match env.path(&env::LOCALAPPDATA) {
            Some(local) => local,
            None => home()?.join("AppData").join("Local"),
        }
    } else if cfg!(target_os = "macos") {
        home()?.join("Library").join("Application Support")
    } else if let Some(runtime) = env.path(&env::XDG_RUNTIME_DIR) {
        runtime
    } else if let Some(state) = env.path(&env::XDG_STATE_HOME) {
        state
    } else {
        home()?.join(".local").join("state")
    };
    Ok(base.join("yidam").join("serve"))
}

/// Refuse a directory another user owns or can enter, since a file in it could be theirs.
///
/// Windows has no mode bits. There the profile directory's access list is what keeps other
/// users out, and this checks nothing.
#[cfg(unix)]
fn private(dir: &Path) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(dir).with_context(|| format!("reading {}", dir.display()))?;
    let mode = meta.mode() & 0o777;
    if mode & 0o077 != 0 {
        bail!(
            "{} has mode {mode:o}, so another user can reach it. Announcements are kept only \
             in a directory with mode 700.",
            dir.display()
        );
    }
    if let Some(me) = own_uid() {
        if meta.uid() != me {
            bail!(
                "{} belongs to another user (uid {}), so its files are not this user's to trust.",
                dir.display(),
                meta.uid()
            );
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn private(_dir: &Path) -> Result<()> {
    Ok(())
}

/// The user this process runs as, read off a file it has just made: `std` has no `getuid`, and
/// the crate has no dependency that does. `None` where the temporary directory cannot be
/// written, and the mode check then stands alone.
#[cfg(unix)]
fn own_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    static UID: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *UID.get_or_init(|| {
        let path = std::env::temp_dir().join(format!(
            "yidam-uid-{}-{}",
            std::process::id(),
            instance().ok()?
        ));
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        let uid = made.metadata().ok().map(|m| m.uid());
        let _ = std::fs::remove_file(&path);
        uid
    })
}

/// Whether `path` is this user's file. Always true where there are no owners to compare.
fn own_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::symlink_metadata(path), own_uid()) {
            (Ok(meta), Some(me)) => meta.is_file() && meta.uid() == me,
            (Ok(meta), None) => meta.is_file(),
            (Err(_), _) => false,
        }
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Make `dir`, private to this user, or check that it already is.
fn prepare(dir: &Path) -> Result<()> {
    if !dir.is_dir() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
                .with_context(|| format!("setting the mode of {}", dir.display()))?;
        }
    }
    private(dir)
}

/// 128 random bits, as 32 hex digits.
fn instance() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| anyhow::anyhow!("the system gave no random bytes: {e}"))?;
    Ok(hex::encode(bytes))
}

/// A Unix time as `2026-12-28T14:03:11Z`.
fn rfc3339(unix_seconds: u64) -> String {
    let (y, m, d) = crate::dates::civil_from_days((unix_seconds / 86400) as i64);
    let secs = unix_seconds % 86400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// The address a program on this machine reaches a listener on `bound` at: the loopback
/// address of the same family where the bind was every address, else the bind itself.
pub(crate) fn reachable(bound: SocketAddr) -> SocketAddr {
    let ip = match bound.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(v6) if v6.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => other,
    };
    SocketAddr::new(ip, bound.port())
}

/// A server that will announce: what is known before the socket is bound.
#[derive(Debug)]
pub(crate) struct Pending {
    dir: PathBuf,
    instance: String,
    bind: String,
    auth: &'static str,
    /// The checkout, or `None` under `--bundle`.
    root: Option<PathBuf>,
    bundle: Option<String>,
}

impl Pending {
    /// `auth` is `none`, `token` or `oauth`. `root` is `None` under `--bundle`.
    pub(crate) fn new(
        env: &Env,
        bind: &str,
        auth: &'static str,
        root: Option<&Path>,
        bundle: Option<&str>,
    ) -> Result<Self> {
        Ok(Self {
            dir: directory(env)?,
            instance: instance()?,
            bind: bind.to_string(),
            auth,
            root: root.map(Path::to_path_buf),
            bundle: bundle.map(str::to_string),
        })
    }

    /// What `/healthz` answers in [`INSTANCE_HEADER`], from the moment the socket is bound.
    pub(crate) fn instance(&self) -> &str {
        &self.instance
    }

    /// Write the file for a server now answering on `bound` for the corpus called `domain`.
    ///
    /// Under a temporary name and then renamed, so a reader never sees half of one. Any other
    /// file naming this address is removed first: this server holds the port, so whatever
    /// wrote that file is gone.
    pub(crate) fn announce(self, bound: SocketAddr, domain: &str) -> Result<Announced> {
        prepare(&self.dir)?;
        let at = reachable(bound);
        let announcement = Announcement {
            format: FORMAT,
            instance: self.instance,
            pid: std::process::id(),
            started: rfc3339(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            ),
            endpoint: format!("http://{at}{ENDPOINT}"),
            bind: self.bind,
            port: bound.port(),
            auth: self.auth.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            contract: super::tools::contract()["contract"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            corpora: vec![Corpus {
                root: self.root.map(|root| root.display().to_string()),
                domain: domain.to_string(),
                bundle: self.bundle,
            }],
        };
        for (path, other) in read(&self.dir) {
            if other.is_ok_and(|other| other.endpoint == announcement.endpoint) {
                let _ = std::fs::remove_file(path);
            }
        }
        let path = self.dir.join(format!("{}.json", announcement.instance));
        let partial = path.with_extension("json.partial");
        let text = serde_json::to_string_pretty(&announcement)?;
        write_private(&partial, text.as_bytes())
            .and_then(|()| std::fs::rename(&partial, &path))
            .with_context(|| format!("writing {}", path.display()))
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&partial);
            })?;
        Ok(Announced { path })
    }
}

/// A new file only this user can read, holding `bytes`.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// An announcement on disk. Dropping it withdraws it.
#[derive(Debug)]
pub(crate) struct Announced {
    path: PathBuf,
}

impl Announced {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Announced {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Every announcement file in `dir` that is this user's, in name order, each parsed or not.
fn read(dir: &Path) -> Vec<(PathBuf, Result<Announcement, String>)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json") && own_file(path))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let parsed = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()));
            (path, parsed)
        })
        .collect()
}

/// What a reader found at an announced address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    /// `/healthz` answered and named the file's instance.
    Running,
    /// The connection was refused, or the answer named another instance or none. The server
    /// that wrote the file is gone.
    Stale,
    /// No answer in time, or the address could not be reached. Nothing is known.
    Unanswered,
    /// The file is not one this reader understands: a newer format, or not an announcement.
    Unread,
}

/// One file, and what was found at the address it names.
#[derive(Debug, Serialize)]
pub(crate) struct Entry {
    pub state: State,
    /// Whether this reader removed the file. Only a [`State::Stale`] one is removed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// The file, for an entry that could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub announcement: Option<Announcement>,
}

/// What `serve --list` prints, inside the report envelope every `--format json` shares. Its
/// fields are declared in `report.schema.json` for `serve`.
#[derive(Debug, Serialize)]
pub(crate) struct Listing {
    pub directory: String,
    /// The servers that answered as themselves. A program that wants running servers reads
    /// this list and nothing else.
    pub servers: Vec<Entry>,
    /// Every other file: stale, unanswered or unread.
    pub not_running: Vec<Entry>,
}

/// Ask `/healthz` at `endpoint` which instance is there. `timeout` bounds each read and write
/// of the answer, and [`CONNECT`] bounds the connection.
fn probe(endpoint: &str, instance: &str, timeout: Duration) -> State {
    let Some(authority) = endpoint
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
    else {
        return State::Unanswered;
    };
    let Ok(addr) = authority.parse::<SocketAddr>() else {
        return State::Unanswered;
    };
    let mut stream = match TcpStream::connect_timeout(&addr, CONNECT) {
        Ok(stream) => stream,
        // Nothing listens there. The file is written after the bind and removed before the
        // listener closes, so a refusal means the server that wrote it is gone.
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => return State::Stale,
        Err(_) => return State::Unanswered,
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let request =
        format!("GET {HEALTHZ} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return State::Unanswered;
    }
    // The head is all that is read, and a server that is not yidam may send no end to it.
    let mut head = Vec::new();
    let mut buffer = [0u8; 1024];
    while head.len() < 16 * 1024 && !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => head.extend_from_slice(&buffer[..n]),
            Err(_) if head.is_empty() => return State::Unanswered,
            Err(_) => break,
        }
    }
    let head = String::from_utf8_lossy(&head);
    let named = head.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(INSTANCE_HEADER)
            .then(|| value.trim().to_string())
    });
    // Something answered. Another server, of yidam's or not, holds the port now.
    if named.as_deref() == Some(instance) {
        State::Running
    } else {
        State::Stale
    }
}

/// Read every announcement, ask each server whether it is still there, and remove the files
/// of the ones that are proven gone.
pub(crate) fn list(env: &Env) -> Result<Listing> {
    let dir = directory(env)?;
    let mut listing = Listing {
        directory: dir.display().to_string(),
        servers: Vec::new(),
        not_running: Vec::new(),
    };
    if !dir.is_dir() {
        return Ok(listing);
    }
    private(&dir)?;
    for (path, parsed) in read(&dir) {
        let unread = |path: &Path| Entry {
            state: State::Unread,
            removed: false,
            path: Some(path.display().to_string()),
            announcement: None,
        };
        let announcement = match parsed {
            Ok(a) if a.format == FORMAT => a,
            // A newer writer's file, or one that is not an announcement at all.
            _ => {
                listing.not_running.push(unread(&path));
                continue;
            }
        };
        let state = probe(&announcement.endpoint, &announcement.instance, PROBE);
        let removed = state == State::Stale && std::fs::remove_file(&path).is_ok();
        let entry = Entry {
            state,
            removed,
            path: None,
            announcement: Some(announcement),
        };
        match state {
            State::Running => listing.servers.push(entry),
            _ => listing.not_running.push(entry),
        }
    }
    Ok(listing)
}

/// `serve --list` as text: a line a server, then what was not running and what became of it.
pub(crate) fn render(listing: &Listing) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let corpus = |a: &Announcement| {
        a.corpora
            .iter()
            .map(|c| {
                let place = c.root.as_deref().or(c.bundle.as_deref()).unwrap_or("?");
                format!("{} ({place})", c.domain)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    if listing.servers.is_empty() {
        let _ = writeln!(
            out,
            "no running server is announced in {}",
            listing.directory
        );
    }
    for entry in &listing.servers {
        let Some(a) = &entry.announcement else {
            continue;
        };
        let _ = writeln!(
            out,
            "{}  {}  pid {}  auth {}  yidam {} (contract {})  since {}",
            a.endpoint,
            corpus(a),
            a.pid,
            a.auth,
            a.version,
            a.contract,
            a.started
        );
    }
    for entry in &listing.not_running {
        let what = match (&entry.announcement, &entry.path) {
            (Some(a), _) => format!("{}  {}  pid {}", a.endpoint, corpus(a), a.pid),
            (None, Some(path)) => path.clone(),
            (None, None) => continue,
        };
        let verdict = match (entry.state, entry.removed) {
            (State::Stale, true) => "stale: the server is gone, and its file was removed",
            (State::Stale, false) => "stale: the server is gone, and its file could not be removed",
            (State::Unanswered, _) => "unanswered: nothing is known, and its file was left",
            (State::Unread, _) => "unread: not a file this yidam understands, and it was left",
            (State::Running, _) => continue,
        };
        let _ = writeln!(out, "{verdict}: {what}");
    }
    out
}

/// Announce, or say on stderr why not and serve anyway: a directory that cannot be written,
/// as in a container, is no reason to refuse a corpus.
pub(crate) fn announce_or_say(
    pending: Pending,
    bound: SocketAddr,
    domain: &str,
) -> Option<Announced> {
    match pending.announce(bound, domain) {
        Ok(announced) => {
            log_line!(
                "yidam: announced to this user in {}; `--no-announce` turns that off",
                announced.path().display()
            );
            Some(announced)
        }
        Err(e) => {
            log_line!("yidam: not announced: {e:#}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn env_at(dir: &Path) -> Env {
        Env::of(&[("YIDAM_ANNOUNCE_DIR", dir.as_os_str())])
    }

    fn pending(dir: &Path, auth: &'static str) -> Pending {
        Pending::new(
            &env_at(dir),
            "127.0.0.1",
            auth,
            Some(Path::new("/corpora/a")),
            None,
        )
        .unwrap()
    }

    /// A listener that answers every connection as `/healthz` would, naming `instance`.
    fn answering(instance: Option<String>) -> (SocketAddr, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let thread = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut seen = [0u8; 512];
            let _ = stream.read(&mut seen);
            let header = instance
                .map(|i| format!("{INSTANCE_HEADER}: {i}\r\n"))
                .unwrap_or_default();
            let _ = stream.write_all(
                format!("HTTP/1.1 200 OK\r\n{header}content-length: 5\r\n\r\nlive\n").as_bytes(),
            );
        });
        (addr, thread)
    }

    #[test]
    fn the_flag_outranks_the_variable_and_the_key_and_loopback_is_the_default() {
        assert!(decided(None, None, None, true), "loopback announces");
        assert!(!decided(None, None, None, false), "any other bind does not");
        assert!(
            !decided(None, None, Some(false), true),
            "the corpus said no"
        );
        assert!(
            decided(None, None, Some(true), false),
            "the corpus said yes"
        );
        assert!(
            !decided(None, Some(false), Some(true), true),
            "the variable"
        );
        assert!(decided(Some(true), Some(false), Some(false), false));
        assert!(!decided(Some(false), Some(true), Some(true), true));
    }

    #[test]
    fn the_directory_is_per_user_and_outside_any_checkout() {
        let named = Env::of(&[("YIDAM_ANNOUNCE_DIR", "/elsewhere"), ("HOME", "/home/a")]);
        assert_eq!(directory(&named).unwrap(), PathBuf::from("/elsewhere"));

        let home = directory(&Env::of(&[("HOME", "/home/a")])).unwrap();
        assert!(home.starts_with("/home/a"), "{}", home.display());
        assert!(home.ends_with("yidam/serve"), "{}", home.display());

        let nowhere = Env::of::<&str, &str>(&[]);
        if !cfg!(windows) {
            let refusal = directory(&nowhere).unwrap_err().to_string();
            assert!(refusal.contains("YIDAM_ANNOUNCE_DIR"), "{refusal}");
        }
        if cfg!(all(unix, not(target_os = "macos"))) {
            let runtime = Env::of(&[("XDG_RUNTIME_DIR", "/run/user/7"), ("HOME", "/home/a")]);
            assert_eq!(
                directory(&runtime).unwrap(),
                PathBuf::from("/run/user/7/yidam/serve")
            );
        }
    }

    #[test]
    fn an_every_address_bind_is_reached_on_loopback() {
        let any: SocketAddr = "0.0.0.0:8787".parse().unwrap();
        assert_eq!(reachable(any).to_string(), "127.0.0.1:8787");
        let any6: SocketAddr = "[::]:8787".parse().unwrap();
        assert_eq!(reachable(any6).to_string(), "[::1]:8787");
        let one: SocketAddr = "192.0.2.7:8787".parse().unwrap();
        assert_eq!(reachable(one), one);
    }

    #[test]
    fn a_time_is_written_as_rfc_3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_798_466_591), "2026-12-28T14:03:11Z");
    }

    #[test]
    fn a_file_is_written_whole_private_and_removed_when_dropped() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        let bound: SocketAddr = "127.0.0.1:8787".parse().unwrap();
        let announced = pending(&dir, "token")
            .announce(bound, "cloud inventory")
            .unwrap();
        let path = announced.path().to_path_buf();

        let written: Announcement =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written.format, FORMAT);
        assert_eq!(written.endpoint, "http://127.0.0.1:8787/mcp");
        assert_eq!(written.auth, "token");
        assert_eq!(written.pid, std::process::id());
        assert_eq!(written.instance.len(), 32);
        assert_eq!(written.corpora[0].root.as_deref(), Some("/corpora/a"));
        assert_eq!(written.corpora[0].domain, "cloud inventory");
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "no partial file is left: {names:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        }

        drop(announced);
        assert!(!path.exists(), "a withdrawn server leaves no file");
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_others_can_enter_is_refused_by_the_writer_and_the_reader() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        let bound: SocketAddr = "127.0.0.1:8787".parse().unwrap();
        let refusal = pending(&dir, "none").announce(bound, "d").unwrap_err();
        assert!(format!("{refusal:#}").contains("mode 755"), "{refusal:#}");
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());

        let refusal = list(&env_at(&dir)).unwrap_err();
        assert!(format!("{refusal:#}").contains("mode 755"), "{refusal:#}");
    }

    #[test]
    fn a_server_that_answers_as_itself_is_running() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        let waiting = pending(&dir, "none");
        let (addr, thread) = answering(Some(waiting.instance().to_string()));
        let _announced = waiting.announce(addr, "d").unwrap();

        let listing = list(&env_at(&dir)).unwrap();
        thread.join().unwrap();
        assert_eq!(listing.servers.len(), 1, "{listing:?}");
        assert_eq!(listing.servers[0].state, State::Running);
        assert!(listing.not_running.is_empty(), "{listing:?}");
    }

    /// The `SIGKILL` case: the file is there and nothing listens.
    #[test]
    fn a_file_whose_server_is_gone_is_stale_and_removed() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        let gone = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let announced = pending(&dir, "none").announce(gone, "d").unwrap();
        let path = announced.path().to_path_buf();
        // A killed server never runs this drop.
        std::mem::forget(announced);

        let listing = list(&env_at(&dir)).unwrap();
        assert!(listing.servers.is_empty(), "{listing:?}");
        assert_eq!(listing.not_running[0].state, State::Stale);
        assert!(listing.not_running[0].removed);
        assert!(!path.exists());
        let text = render(&listing);
        assert!(text.contains("no running server"), "{text}");
        assert!(text.contains("stale: the server is gone"), "{text}");
    }

    /// A reused port: something answers there, and it is not the server that wrote the file.
    #[test]
    fn a_port_another_server_holds_now_is_stale() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        for other in [Some("0".repeat(32)), None] {
            let (addr, thread) = answering(other);
            std::mem::forget(pending(&dir, "none").announce(addr, "d").unwrap());
            let listing = list(&env_at(&dir)).unwrap();
            thread.join().unwrap();
            assert!(listing.servers.is_empty(), "{listing:?}");
            assert_eq!(listing.not_running[0].state, State::Stale);
        }
    }

    #[test]
    fn a_server_that_does_not_answer_is_unanswered_and_its_file_is_left() {
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = silent.local_addr().unwrap();
        let state = probe(
            &format!("http://{addr}/mcp"),
            "anything",
            Duration::from_millis(200),
        );
        assert_eq!(state, State::Unanswered);
    }

    #[test]
    fn a_file_from_a_newer_writer_is_listed_as_unread_and_left() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        prepare(&dir).unwrap();
        let newer = dir.join("newer.json");
        std::fs::write(&newer, r#"{"format": 2, "anything": true}"#).unwrap();
        std::fs::write(dir.join("notes.txt"), "not an announcement").unwrap();

        let listing = list(&env_at(&dir)).unwrap();
        assert_eq!(listing.not_running.len(), 1, "{listing:?}");
        assert_eq!(listing.not_running[0].state, State::Unread);
        assert!(newer.exists());
    }

    #[test]
    fn a_starting_server_removes_the_file_of_whatever_held_its_port() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("serve");
        let bound: SocketAddr = "127.0.0.1:8787".parse().unwrap();
        let before = pending(&dir, "none").announce(bound, "d").unwrap();
        let old = before.path().to_path_buf();
        std::mem::forget(before);

        let after = pending(&dir, "none").announce(bound, "d").unwrap();
        assert!(
            !old.exists(),
            "the port is held, so its last holder is gone"
        );
        assert!(after.path().exists());
    }

    #[test]
    fn the_listing_s_json_is_the_file_s_keys_and_a_state() {
        let listing = Listing {
            directory: "/d".into(),
            servers: vec![Entry {
                state: State::Running,
                removed: false,
                path: None,
                announcement: Some(Announcement {
                    format: FORMAT,
                    instance: "i".into(),
                    pid: 7,
                    started: rfc3339(0),
                    endpoint: "http://127.0.0.1:1/mcp".into(),
                    bind: "127.0.0.1".into(),
                    port: 1,
                    auth: "none".into(),
                    version: "v".into(),
                    contract: "c".into(),
                    corpora: vec![Corpus {
                        root: None,
                        domain: "d".into(),
                        bundle: Some("b.yiz".into()),
                    }],
                }),
            }],
            not_running: Vec::new(),
        };
        let json = serde_json::to_value(&listing).unwrap();
        let server = &json["servers"][0];
        assert_eq!(server["state"], "running");
        assert_eq!(server["endpoint"], "http://127.0.0.1:1/mcp");
        assert_eq!(server["corpora"][0]["root"], serde_json::Value::Null);
        assert!(server.get("removed").is_none(), "{server}");
        assert!(server.get("path").is_none(), "{server}");
    }
}
