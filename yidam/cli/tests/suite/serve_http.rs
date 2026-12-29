//! End-to-end test of `yidam serve --mcp --http`: spawn the real binary against the contract's
//! own fixture corpus, speak HTTP to it, and assert on what comes back.
//!
//! `http.rs`'s unit tests cover the *policy* — which origins pass, which methods are refused,
//! what counts as a protocol version — and none of them binds a socket. That is deliberate and
//! it is also not enough: a policy that is right and a server that never reaches it look
//! identical from inside the crate. Everything here goes over a real TCP connection, through
//! hyper, into the same `handle` the stdio transport uses.
//!
//! The port is `0`. The server reports the address it actually bound, and this parses it out of
//! stderr — which is why that line prints `local_addr()` and not the argument it was given.
#![cfg(feature = "serve-http")]

use crate::common::repo_root;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::common;

const TOKEN_VAR: &str = yidam::env::SERVE_TOKEN.name;

fn contract_dir() -> PathBuf {
    repo_root().join("yidam/sdks/parity/mcp")
}

use common::git::git;

/// The same staging recipe `mcp_serve.rs` uses, against the same shipped corpus.
///
/// Copied rather than shared because the two files ask different questions of it — that one
/// runs the conformance cases, this one runs the transport — and a helper crate for six lines
/// of `cp` would couple them for no benefit.
pub(crate) fn fixture_repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let from = contract_dir().join("corpus");
    assert!(from.is_dir(), "no fixture corpus at {}", from.display());

    let status = Command::new("cp")
        .arg("-R")
        .arg(from.join(".yidam"))
        .arg(root.join(".yidam"))
        .status()
        .unwrap();
    assert!(status.success(), "copying the fixture corpus failed");

    git(root, &["init", "-q"]);
    git(root, &["config", "user.email", "t@example.com"]);
    git(root, &["config", "user.name", "t"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "fixture"]);
    tmp
}

/// A server on a port the OS chose, and the address it chose.
///
/// `stderr` is the reason this struct exists rather than a tuple. The banner is read from the
/// child's stderr to learn the port, and the thread then keeps the pipe open and drained for as
/// long as the server is alive, so what it says later can be asserted on. [`unheard`] is a server
/// whose stderr is closed, and `serve_unread_stderr` has one whose stderr is open and full.
pub(crate) struct Server {
    child: Child,
    pub(crate) addr: String,
    /// Every stderr line before the address, which is everything said before the endpoint
    /// served: the bound line, the corpus banner, and the bind warning when there is one.
    pub(crate) banner: String,
    /// Every stderr line after it, as they arrive.
    said: Arc<Mutex<String>>,
    stderr: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        // Kill first, then join. Killing closes the child's stderr, which is what ends the
        // draining thread's read; joining is what stops nextest reporting the test as `leaky`,
        // which is its name for a handle still open when the test returned.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.stderr.take() {
            let _ = t.join();
        }
    }
}

impl Server {
    /// End the server at once, as `SIGKILL` does: nothing it would do on the way out runs.
    pub(crate) fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }
}

#[cfg(unix)]
impl Server {
    /// Send the server `signal`, as `kill` names it: `TERM`, `INT`.
    pub(crate) fn signal(&self, signal: &str) {
        let sent = Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(self.child.id().to_string())
            .status()
            .expect("`kill` runs");
        assert!(sent.success(), "SIG{signal} was not sent");
    }

    /// The server's exit code once it has ended, waiting `within` at most. `None` where it
    /// is still running then, or was ended by a signal it did not handle.
    ///
    /// Once it has ended, [`Server::said`] holds its last line too: the thread reading its
    /// stderr is joined here, and can otherwise be a moment behind the exit.
    pub(crate) fn exit_code(&mut self, within: std::time::Duration) -> Option<i32> {
        let until = std::time::Instant::now() + within;
        loop {
            if let Some(status) = self.child.try_wait().expect("the server can be waited for") {
                if let Some(reading) = self.stderr.take() {
                    let _ = reading.join();
                }
                return status.code();
            }
            if std::time::Instant::now() > until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// What the server has said on stderr since it announced its address.
    pub(crate) fn said(&self) -> String {
        self.said.lock().unwrap().clone()
    }
}

fn start(repo: &Path, extra: &[&str]) -> Server {
    start_with_token(repo, extra, None)
}

/// [`start`], with `YIDAM_SERVE_TOKEN` set to `token` — or removed, so a token in the
/// environment running the suite cannot turn every other test here into a 401.
fn start_with_token(repo: &Path, extra: &[&str], token: Option<&str>) -> Server {
    start_with_env(repo, extra, token, &[])
}

/// [`start_with_token`], with `env` set on the binary as well.
pub(crate) fn start_with_env(
    repo: &Path,
    extra: &[&str],
    token: Option<&str>,
    env: &[(&str, &Path)],
) -> Server {
    let mut command = crate::common::yidam();
    match token {
        Some(t) => command.env(TOKEN_VAR, t),
        None => command.env_remove(TOKEN_VAR),
    };
    command.envs(env.iter().copied());
    start_command(command, repo, extra)
}

/// [`start`], over a command that ends in the binary: `serve` and its flags are added here.
pub(crate) fn start_command(mut command: Command, repo: &Path, extra: &[&str]) -> Server {
    let mut child = command
        .current_dir(repo)
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");

    // The banner names the bound address. Reading it is also how this waits for the corpus to
    // be loaded — the line comes after the load — and a sleep would be a race whichever number
    // was chosen.
    let stderr = child.stderr.take().expect("stderr is piped");
    let mut reader = BufReader::new(stderr);
    let mut addr = None;
    let mut banner = String::new();
    for _ in 0..40 {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        banner.push_str(&line);
        if let Some(rest) = line.split_once("http://") {
            let host = rest.1.split('/').next().unwrap_or("").trim().to_string();
            if !host.is_empty() {
                addr = Some(host);
                break;
            }
        }
    }
    let addr = addr.unwrap_or_else(|| {
        let _ = child.kill();
        panic!("the server never announced an address")
    });

    // Keep reading, and keep the pipe open. See the note on `Server::stderr`.
    let said = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&said);
    let stderr = std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            sink.lock().unwrap().push_str(&line);
            line.clear();
        }
    });

    Server {
        child,
        addr,
        banner,
        said,
        stderr: Some(stderr),
    }
}

/// One HTTP request, hand-written. No client dependency: the point is to send exactly the bytes
/// a platform would, including the headers whose handling is the thing under test.
pub(crate) fn request(
    addr: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> String {
    let mut stream = TcpStream::connect(addr).expect("the server is listening");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        let _ = write!(req, "{k}: {v}\r\n");
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).unwrap();
    stream.flush().unwrap();

    // A strict read, deliberately. This was relaxed to tolerate ECONNRESET while the Linux
    // failure was undiagnosed; bisecting it in a container showed the relaxation fixed nothing
    // — the resets were the server dying, so the responses were absent rather than merely
    // reset-terminated. A test that accepts a truncated response for no measured benefit is a
    // test that catches less.
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

pub(crate) fn status_of(response: &str) -> u16 {
    response
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or_else(|| panic!("no status line in:\n{response}"))
}

pub(crate) fn body_of(response: &str) -> &str {
    response.split_once("\r\n\r\n").map(|p| p.1).unwrap_or("")
}

fn rpc(addr: &str, body: Value) -> (u16, String) {
    let r = request(
        addr,
        "POST",
        "/mcp",
        &[
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
        ],
        &body.to_string(),
    );
    (status_of(&r), body_of(&r).to_string())
}

/// The handshake arrives over HTTP, carrying the capability block the contract requires.
///
/// This is the assertion that the transport is a transport and not a second server: the block
/// is built by `tools::capabilities` from the corpus on disk, and nothing in `http.rs` knows it
/// exists.
#[test]
fn initialize_answers_over_http_with_the_capability_block() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(v["id"], 1);
    assert_eq!(v["result"]["serverInfo"]["name"], "yidam");
    let caps = &v["result"]["capabilities"]["yidam"];
    assert!(caps["contract"].is_string(), "no contract version: {v}");
    assert_eq!(caps["ontology"], true, "the fixture corpus declares one");
    // The contract's `instructions` (contract 0.42.0) ride the same result, verbatim.
    let contract: Value = serde_json::from_str(
        &std::fs::read_to_string(contract_dir().join("tools.json")).expect("tools.json reads"),
    )
    .expect("tools.json parses");
    assert_eq!(
        v["result"]["instructions"], contract["instructions"],
        "the HTTP handshake does not carry the contract's `instructions`: {v}"
    );
    assert!(contract["instructions"].is_string());
}

/// The banner's content arrives over HTTP, where the banner itself cannot (#424).
///
/// This is the whole issue in one assertion. `serve` finds its corpus by walking up from
/// wherever the process started; a server pointed at the wrong directory does not fail, it
/// answers every tool with nothing, and `docs/mcp-server.md` §5 tells a reader to check the
/// banner's domain and node count first. Over HTTP the server is on another machine and there
/// is no stderr to check — so the fact has to be in the protocol or it is gone.
#[test]
fn the_handshake_names_the_corpus_because_there_is_no_stderr_to_read() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let corpus = &v["result"]["capabilities"]["yidam"]["corpus"];

    assert!(
        corpus["nodes"].as_u64().unwrap_or(0) > 0,
        "the tell for a server that found the wrong directory is `nodes: 0`, and this fixture \
         has nodes: {corpus}"
    );
    assert!(corpus["domain"].is_string(), "{corpus}");
    assert!(corpus["commit"].is_string(), "{corpus}");

    // Present even where the value is null, so a client never has to tell a thin server from
    // an old one.
    for key in [
        "domain",
        "commit",
        "nodes",
        "skills",
        "decisions",
        "indexed_commit",
        "stale",
    ] {
        assert!(
            corpus.get(key).is_some(),
            "`corpus` is missing `{key}` over HTTP: {corpus}"
        );
    }

    // The fixture repository has a git checkout and no index, so this is the determinate
    // `false` rather than the `null` a projected mirror would send.
    assert_eq!(corpus["indexed_commit"], Value::Null, "{corpus}");
    assert_eq!(corpus["stale"], false, "{corpus}");
}

/// The tool list over HTTP is the tool list, and `tools/call` answers from the same corpus.
#[test]
fn the_tools_are_the_frozen_ones_and_they_answer() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);

    let (_, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
    );
    let v: Value = serde_json::from_str(&body).unwrap();
    let names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .expect("a tool array")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for expected in ["retrieve", "get_node", "list_nodes", "open_questions"] {
        assert!(
            names.contains(&expected),
            "{expected} missing from {names:?}"
        );
    }

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
               "params":{"name":"get_node","arguments":{"id":"concept/knowledge-graph"}}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let text = v["result"]["content"][0]["text"].as_str().expect("text");
    let node: Value = serde_json::from_str(text).expect("the node is JSON, not a render");
    assert_eq!(node["id"], "concept/knowledge-graph");
}

/// A notification gets 202 and no body, which the spec requires in those words.
#[test]
fn a_notification_is_accepted_and_not_answered() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);

    let response = request(
        &server.addr,
        "POST",
        "/mcp",
        &[("content-type", "application/json")],
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
    );
    assert_eq!(status_of(&response), 202, "{response}");
    assert!(
        body_of(&response).trim().is_empty(),
        "202 must carry no body: {response}"
    );
}

/// GET is 405 rather than a stream, and says so in the frozen token.
#[test]
fn get_is_405_because_this_server_streams_nothing() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);

    let response = request(
        &server.addr,
        "GET",
        "/mcp",
        &[("accept", "text/event-stream")],
        "",
    );
    assert_eq!(status_of(&response), 405, "{response}");
    assert!(body_of(&response).contains("no-sse-stream"), "{response}");
}

/// A browser origin nobody allowed is refused, over a real connection.
///
/// The unit tests decide the policy; this proves the header reaches it. A `vet` that were
/// never called would pass every one of them.
#[test]
fn an_unnamed_origin_is_refused_and_a_named_one_is_not() {
    let repo = fixture_repo();
    let server = start(repo.path(), &["--allow-origin", "https://chat.example"]);
    let call = json!({"jsonrpc":"2.0","id":1,"method":"ping"}).to_string();

    let refused = request(
        &server.addr,
        "POST",
        "/mcp",
        &[
            ("content-type", "application/json"),
            ("origin", "http://evil.test"),
        ],
        &call,
    );
    assert_eq!(status_of(&refused), 403, "{refused}");
    assert!(
        body_of(&refused).contains("origin-not-allowed"),
        "{refused}"
    );

    let allowed = request(
        &server.addr,
        "POST",
        "/mcp",
        &[
            ("content-type", "application/json"),
            ("origin", "https://chat.example"),
        ],
        &call,
    );
    assert_eq!(status_of(&allowed), 200, "{allowed}");

    // And the case that would make the transport unusable if it were wrong.
    let no_origin = request(
        &server.addr,
        "POST",
        "/mcp",
        &[("content-type", "application/json")],
        &call,
    );
    assert_eq!(
        status_of(&no_origin),
        200,
        "a server-to-server client sends no Origin: {no_origin}"
    );
}

/// Defaulting to loopback is the spec's SHOULD, and it is a default a flag can change.
///
/// Asserted on the announced address rather than by probing an external interface, which no
/// test can do portably.
#[test]
fn the_default_bind_is_loopback() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);
    assert!(
        server.addr.starts_with("127.0.0.1:"),
        "bound {} rather than loopback",
        server.addr
    );
}

/// A bare IPv6 address binds, and answers (#1259).
///
/// `::1` is loopback by `is_loopback`'s own rule and named in `docs/mcp-server.md`, and before
/// #1259 the server could not bind it: `::1:0` is not a socket address. Skipped where the host
/// has no IPv6 loopback, which some CI containers do not.
#[test]
fn an_ipv6_loopback_bind_serves() {
    if std::net::TcpListener::bind("[::1]:0").is_err() {
        ci_report::skipped("this host has no IPv6 loopback");
        return;
    }
    let repo = fixture_repo();
    let server = start(repo.path(), &["--bind", "::1"]);
    assert!(
        server.addr.starts_with("[::1]:"),
        "bound {} rather than [::1]",
        server.addr
    );
    assert!(
        !server.banner.contains("not loopback"),
        "::1 is loopback and warned:\n{}",
        server.banner
    );
    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
    );
    assert_eq!(status, 200, "{body}");
}

/// A name is refused at the command, naming the address to write instead (#1259).
///
/// `output()` is safe here where `the_http_transport_refuses_a_non_corpus_before_it_binds`
/// says it is not, because the refusal precedes the corpus load as well as the bind — but a
/// regression is a server that starts, so it is bounded all the same.
#[test]
fn a_name_is_refused_before_it_binds() {
    let repo = fixture_repo();
    let mut child = crate::common::yidam()
        .env_remove(TOKEN_VAR)
        .current_dir(repo.path())
        .args([
            "serve",
            "--mcp",
            "--http",
            "--bind",
            "localhost",
            "--port",
            "0",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("`--bind localhost` started a server");
            }
            None => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    assert!(!status.success());
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(
        err.contains("not an IP address") && err.contains("127.0.0.1"),
        "{err}"
    );
    assert!(!err.contains("http://"), "announced an address: {err}");
}

/// A bind every interface can reach is said aloud, naming what it publishes (#939).
///
/// The warning is printed before the endpoint serves, so it is in the banner `start` collected
/// on its way to the address. `retrieve` is the tool named because it is the one the issue was
/// raised about: semantic search over the whole corpus, to anyone on the network.
#[test]
fn a_bind_off_loopback_warns_before_it_listens() {
    let repo = fixture_repo();
    let server = start(repo.path(), &["--bind", "0.0.0.0"]);
    assert!(
        server.banner.contains("`--bind 0.0.0.0` is not loopback"),
        "no warning for a bind every interface can reach:\n{}",
        server.banner
    );
    assert!(
        server.banner.contains("retrieve"),
        "the warning does not name what is exposed:\n{}",
        server.banner
    );
}

/// `act = "when-identity"` off loopback serves the read tools and declares `act: false`, and
/// says why — where `act = true` refuses (`mcp_act_tier.rs`). The scaffold writes this form,
/// so a derived repository served on `0.0.0.0` must keep the server it had before #1444 (and
/// must not gain a write tier reachable from another machine).
#[test]
fn a_conditional_act_off_loopback_is_withheld_and_the_server_starts() {
    let repo = fixture_repo();
    std::fs::write(
        repo.path().join(".yidam/config.toml"),
        "[serve]\nact = \"when-identity\"\n",
    )
    .unwrap();
    let server = start(repo.path(), &["--bind", "0.0.0.0"]);
    assert!(
        server.banner.contains("act: WITHHELD") && server.banner.contains("`--bind 0.0.0.0`"),
        "the banner does not say the tier was withheld, or why:\n{}",
        server.banner
    );
    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["result"]["capabilities"]["yidam"]["act"], false, "{v}");
}

/// The converse: the default bind is loopback, and says nothing about exposure.
#[test]
fn the_default_bind_does_not_warn() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);
    assert!(
        !server.banner.contains("not loopback"),
        "a loopback bind warned:\n{}",
        server.banner
    );
}

/// With a token set, a request without it is a 401 that names its scheme, and one with it is
/// served (#939).
#[test]
fn a_token_is_required_on_every_request_and_the_right_one_is_served() {
    let repo = fixture_repo();
    let server = start_with_token(repo.path(), &[], Some("s3cret"));
    assert!(
        server.banner.contains("auth: bearer token required"),
        "{}",
        server.banner
    );
    assert!(
        !server.banner.contains("s3cret"),
        "the banner printed the token:\n{}",
        server.banner
    );

    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}).to_string();
    for headers in [
        vec![],
        vec![("authorization", "Bearer wrong")],
        vec![("authorization", "Basic s3cret")],
    ] {
        let response = request(&server.addr, "POST", "/mcp", &headers, &init);
        assert_eq!(status_of(&response), 401, "{headers:?}:\n{response}");
        assert!(
            response
                .to_ascii_lowercase()
                .contains("www-authenticate: bearer realm=\"yidam\""),
            "a 401 must name its scheme:\n{response}"
        );
        assert!(body_of(&response).starts_with("unauthorized"), "{response}");
    }
    // Every path, not only the endpoint: a caller without the token learns nothing about it.
    let response = request(&server.addr, "GET", "/elsewhere", &[], "");
    assert_eq!(status_of(&response), 401, "{response}");

    let response = request(
        &server.addr,
        "POST",
        "/mcp",
        &[
            ("authorization", "Bearer s3cret"),
            ("content-type", "application/json"),
        ],
        &init,
    );
    assert_eq!(status_of(&response), 200, "{response}");
    let v: Value = serde_json::from_str(body_of(&response)).unwrap();
    assert!(
        v["result"]["capabilities"].is_object(),
        "initialize did not answer: {v}"
    );
}

/// A token is the repair the bind warning names, so with one set off loopback the banner says
/// auth is required and does not say the tools are open. It says the token travels in cleartext
/// (#2697), and does not print it.
#[test]
fn a_token_off_loopback_says_auth_and_that_the_token_is_sent_in_cleartext() {
    let repo = fixture_repo();
    let server = start_with_token(repo.path(), &["--bind", "0.0.0.0"], Some("s3cret"));
    assert!(
        server.banner.contains("auth: bearer token required"),
        "{}",
        server.banner
    );
    assert!(
        !server.banner.contains("authenticates nobody"),
        "{}",
        server.banner
    );
    assert!(
        server.banner.contains("sent in cleartext"),
        "no warning for a token every interface can receive:\n{}",
        server.banner
    );
    assert!(!server.banner.contains("s3cret"), "{}", server.banner);
}

/// An empty token is not "auth off". The server refuses to start rather than serving open.
///
/// Bounded, for the reason `an_act_declaring_server_refuses_a_non_loopback_bind` gives: the
/// failure this catches is a server that starts, which never exits on its own.
#[test]
fn an_empty_token_refuses_to_start() {
    let repo = fixture_repo();
    let mut child = crate::common::yidam()
        .env(TOKEN_VAR, "")
        .current_dir(repo.path())
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the server started with an empty {TOKEN_VAR} and was still serving");
            }
            None => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    assert!(!status.success());
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(err.contains(TOKEN_VAR) && err.contains("empty"), "{err}");
}

/// A path that is not the endpoint is told which one is.
#[test]
fn another_path_names_the_endpoint() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);
    let response = request(&server.addr, "POST", "/", &[], "");
    assert_eq!(status_of(&response), 404, "{response}");
    assert!(body_of(&response).contains("/mcp"), "{response}");
}

/// Over HTTP the refusal has to happen before the socket is bound, because there is no stderr
/// for the client to read (#549, and #424's reason).
///
/// The stdio half of this is pinned in `mcp_serve.rs`. It is asserted again here because the
/// two transports are two entry points, they *were* two places that both forgot the check, and
/// the consequence differs: on stdio the person who misconfigured the client is at a terminal
/// and can see the banner, while an HTTP client gets a handshake and nothing else. A server
/// that bound a port and served a fabricated domain over it is reachable by anyone who can
/// reach the port.
///
/// The assertion is that **nothing is listening**, not merely that the process failed. A
/// process that exits after binding leaves a window. The corpus itself loads after the bind,
/// so the probes answer during it (#1238); whether `root` is a corpus at all is decided before.
#[test]
fn the_http_transport_refuses_a_non_corpus_before_it_binds() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("README.md"), "a repository\n").unwrap();
    git(root, &["init", "-q"]);
    git(root, &["config", "user.email", "t@example.com"]);
    git(root, &["config", "user.name", "t"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "genesis: not a corpus"]);

    // A fixed port, so that "nothing is listening" is a question with an address. `--port 0`
    // would make the refusal untestable: there would be no port to fail to connect to.
    let port = "8797";
    let mut child = crate::common::yidam()
        .current_dir(root)
        .args(["serve", "--mcp", "--http", "--port", port])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");

    // **Not `output()`.** A serving process never exits, so waiting for one turns the very
    // regression this test exists for into a hang — which is not a failing test, it is a job
    // that burns its timeout and reports nothing. Found by mutating the fix out and watching
    // this file hang instead of go red. Poll, then kill and fail on our own terms.
    let exit = {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match child.try_wait().expect("polling the child") {
                Some(status) => break Some(status),
                None if std::time::Instant::now() >= deadline => {
                    let _ = child.kill();
                    break None;
                }
                None => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
    };
    let out = child.wait_with_output().expect("collecting output");

    let Some(status) = exit else {
        panic!(
            "the HTTP transport was still serving after 10s in a directory with no .yidam/ \
             — it bound a port and would have answered a fabricated domain over it. \
             stderr:\n{}",
            String::from_utf8_lossy(&out.stderr)
        )
    };
    assert!(
        !status.success(),
        "the HTTP transport started in a directory with no .yidam/ and exited {:?}",
        status.code()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("not a yidam repository"),
        "the refusal does not say what is wrong:\n{stderr}"
    );
    // The same hint the stdio transport gives (#2230): this is the ordinary refusal, in a
    // project the client was registered for and that is not a corpus.
    assert!(
        stderr.contains("stop starting the yidam server"),
        "the refusal does not say how to stop being refused:\n{stderr}"
    );
    assert!(out.stdout.is_empty(), "the refusal wrote to stdout");
    assert!(
        !stderr.contains("http://"),
        "the server announced an address it should never have bound:\n{stderr}"
    );
    assert!(
        TcpStream::connect(format!("127.0.0.1:{port}")).is_err(),
        "something is listening on {port} after the refusal"
    );
}

// ── probes and bundles (#1238) ────────────────────────────────────────────────

/// A kubelet's request: no Origin, no token, and GET or HEAD.
///
/// The server requires a token here, so this is also the assertion that the probes are exempt
/// from it — and that the endpoint beside them is not.
#[test]
fn the_probes_answer_a_caller_with_no_origin_and_no_token() {
    let repo = fixture_repo();
    let server = start_with_token(repo.path(), &[], Some("s3cret"));

    for (path, body) in [("/healthz", "live"), ("/readyz", "ready")] {
        let response = request(&server.addr, "GET", path, &[], "");
        assert_eq!(status_of(&response), 200, "{path}:\n{response}");
        assert_eq!(body_of(&response).trim(), body, "{path}");

        let response = request(&server.addr, "HEAD", path, &[], "");
        assert_eq!(status_of(&response), 200, "HEAD {path}:\n{response}");

        // A browser's Origin does not change the answer: there is nothing in it to protect.
        let response = request(
            &server.addr,
            "GET",
            path,
            &[("origin", "http://evil.test")],
            "",
        );
        assert_eq!(
            status_of(&response),
            200,
            "{path} with an Origin:\n{response}"
        );
    }

    let response = request(&server.addr, "POST", "/readyz", &[], "");
    assert_eq!(
        status_of(&response),
        401,
        "a POST is not a probe:\n{response}"
    );
    let (status, _) = rpc(
        &server.addr,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}),
    );
    assert_eq!(status, 401, "the endpoint lost its token");
}

/// #2853: a served bundle answers with the commit its manifest names, so the server says at
/// startup where that commit does not hold what it serves, and nothing of the kind otherwise.
#[test]
fn a_bundle_over_uncommitted_edits_is_served_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let node = dir.path().join(".yidam/corpus/site/dam.yml");
    std::fs::create_dir_all(node.parent().unwrap()).unwrap();
    std::fs::write(&node, "class: site\nlabel: Dam\n").unwrap();
    common::git::init(dir.path(), "t@example.com", "t");
    common::git::git(dir.path(), &["add", "-A"]);
    common::git::git(
        dir.path(),
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: dams"],
    );
    let sha = common::git::out(dir.path(), &["rev-parse", "--short", "HEAD"]);
    let elsewhere = tempfile::tempdir().unwrap();
    let said = || {
        let out = crate::common::yidam()
            .current_dir(dir.path())
            .arg("bundle")
            .output()
            .unwrap();
        assert!(out.status.success());
        let bundle = dir.path().join(".yidam/bundle.yiz");
        start(elsewhere.path(), &["--bundle", bundle.to_str().unwrap()])
            .banner
            .clone()
    };
    let clean = said();
    assert!(!clean.contains("uncommitted"), "{clean}");
    std::fs::write(&node, "class: site\nlabel: Moved\n").unwrap();
    let edited = said();
    assert!(
        edited.contains(&format!(
            "built over uncommitted edits, so commit {sha} does not hold"
        )),
        "{edited}"
    );
}

/// `examples/streamflow` as a repository, bundled. The bytes `yidam bundle` wrote.
fn streamflow_bundle() -> Vec<u8> {
    const EXAMPLE: &str = "examples/streamflow/";
    let root = common::repo_root();
    let dir = tempfile::tempdir().unwrap();
    for tracked in common::tracked_under(&root, EXAMPLE) {
        let to = dir.path().join(tracked.strip_prefix(EXAMPLE).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&tracked), &to).unwrap();
    }
    let git = |args: &[&str]| common::git::git_at(dir.path(), args, common::git::FIXTURE_DATE);
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "t@example.com"]);
    git(&["config", "user.name", "t"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "genesis: streamflow"]);
    let out = crate::common::yidam()
        .current_dir(dir.path())
        .arg("bundle")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read(dir.path().join(".yidam/bundle.yiz")).unwrap()
}

/// A file vault holding `bytes` under `digest`, at the path `FileStore` reads it from.
fn file_vault(digest: &str, bytes: &[u8]) -> tempfile::TempDir {
    let vault = tempfile::tempdir().unwrap();
    let dir = vault.path().join("sha256").join(&digest[..2]);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(digest), bytes).unwrap();
    vault
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// The deployment's shape: an exported bundle, pinned by digest in a vault, served from a
/// directory that is not a corpus and answering a `query` over HTTP.
#[test]
fn a_streamflow_bundle_pinned_by_digest_answers_a_query() {
    let bytes = streamflow_bundle();
    let digest = hex(&bytes);
    let vault = file_vault(&digest, &bytes);
    let url = format!("file://{}", vault.path().display());
    // Started somewhere with no corpus, so nothing it answers can have come from the cwd.
    let cwd = tempfile::tempdir().unwrap();
    let server = start(cwd.path(), &["--bundle", &digest, "--vault-url", &url]);

    let response = request(&server.addr, "GET", "/readyz", &[], "");
    assert_eq!(status_of(&response), 200, "{response}");

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let yidam = &v["result"]["capabilities"]["yidam"];
    // What the bundle says it is: scratch has no genesis commit to name the domain and no git
    // to name the commit.
    assert_eq!(yidam["corpus"]["domain"], "streamflow", "{yidam}");
    assert!(
        yidam["corpus"]["commit"]
            .as_str()
            .is_some_and(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit())),
        "the commit is not the bundle's: {yidam}"
    );
    assert_eq!(yidam["act"], false, "a bundle is read-only by construction");

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "query", "arguments": {"query": "*", "limit": 1000}}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_ne!(v["result"]["isError"], true, "{v}");
    let text = v["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        text.contains("canyon-outlet"),
        "the query did not answer from the bundle: {text}"
    );
}

/// A vault that answers a digest with other bytes is not served as the pin.
#[test]
fn a_bundle_whose_bytes_are_not_its_digest_is_refused() {
    let bytes = streamflow_bundle();
    let digest = hex(b"some other bundle");
    let vault = file_vault(&digest, &bytes);
    let url = format!("file://{}", vault.path().display());
    let cwd = tempfile::tempdir().unwrap();
    let out = crate::common::yidam()
        .env_remove(TOKEN_VAR)
        .current_dir(cwd.path())
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .args(["--bundle", &digest, "--vault-url", &url])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("refusing to serve"), "{stderr}");
    assert!(!stderr.contains("http://"), "{stderr}");
}

// ── OAuth (#427) ─────────────────────────────────────────────────────────────────────────────

/// The fixtures under `tests/fixtures/oauth/`: one ES256 public key, and two tokens it signed.
///
/// The private key that signed them was thrown away, so nothing in the repository can mint a
/// token. `subject.jwt` is for this resource and expires in 2100; `other-resource.jwt` carries
/// the same claims with another `aud`. They were minted once, outside the suite.
pub(crate) fn oauth_fixture(name: &str) -> String {
    let path = crate::common::repo_root()
        .join("yidam/cli/tests/fixtures/oauth")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .trim()
        .to_string()
}

/// A key set served from loopback, the way a deployer's IdP serves its `jwks_uri`.
///
/// It answers every connection with the fixture key set and never stops. The thread is detached:
/// it holds a socket, not a child process, and it ends with the test binary.
pub(crate) fn jwks_server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let body = oauth_fixture("jwks.json");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    format!("http://{addr}/keys")
}

/// The private CA in `tests/fixtures/private-ca`: a deployer's internal CA, which no operating
/// system's trust store holds.
fn private_ca() -> PathBuf {
    repo_root().join("yidam/cli/tests/fixtures/private-ca")
}

/// [`jwks_server`] over TLS, with a certificate for `127.0.0.1` that only the private CA signed.
///
/// A connection whose client does not trust the CA fails its handshake, and the server moves on
/// to the next one.
fn jwks_server_behind_a_private_ca() -> String {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let dir = private_ca();
    let chain = vec![CertificateDer::from_pem_file(dir.join("leaf.pem")).unwrap()];
    let key = PrivateKeyDer::from_pem_file(dir.join("leaf.key")).unwrap();
    #[expect(
        deprecated,
        reason = "a loopback test server needs no post-quantum group"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let config = std::sync::Arc::new(
        rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .unwrap(),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let body = oauth_fixture("jwks.json");
    std::thread::spawn(move || {
        for tcp in listener.incoming() {
            let Ok(tcp) = tcp else { continue };
            let conn = rustls::ServerConnection::new(config.clone()).unwrap();
            let mut tls = rustls::StreamOwned::new(conn, tcp);
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match tls.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            if !head.ends_with(b"\r\n\r\n") {
                continue;
            }
            let _ = write!(
                tls,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
    });
    format!("https://{addr}/keys")
}

/// The `--oauth` file for the fixture tokens, naming `jwks_uri` as the key set.
pub(crate) fn oauth_file(dir: &Path, jwks_uri: &str) -> PathBuf {
    let path = dir.join("oauth.toml");
    std::fs::write(
        &path,
        format!(
            "resource = \"https://corpus.example/mcp\"\n\
             authorization_servers = [\"https://idp.example\"]\n\
             issuer = \"https://idp.example\"\n\
             jwks_uri = \"{jwks_uri}\"\n"
        ),
    )
    .unwrap();
    path
}

/// Run `serve --http` with `extra` and the token `token`, expecting it to refuse to start.
/// Returns its stderr.
pub(crate) fn refuses_to_start(repo: &Path, extra: &[&str], token: Option<&str>) -> String {
    let mut command = crate::common::yidam();
    match token {
        Some(t) => command.env(TOKEN_VAR, t),
        None => command.env_remove(TOKEN_VAR),
    };
    let mut child = command
        .current_dir(repo)
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .args(extra)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the server started with {extra:?} and was still serving");
            }
            None => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(!status.success(), "{err}");
    err
}

/// Behind an identity provider the server publishes where tokens come from, points a 401 at
/// that, and serves a token issued for it — and only for it (#427).
#[test]
fn an_oauth_server_publishes_its_metadata_and_serves_a_token_for_itself() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = oauth_file(conf.path(), &jwks_server());
    let server = start(repo.path(), &["--oauth", file.to_str().unwrap()]);
    assert!(
        server
            .banner
            .contains("auth: OAuth access token for https://corpus.example/mcp"),
        "{}",
        server.banner
    );

    // The metadata needs no token: it is how a client learns where to get one.
    let response = request(
        &server.addr,
        "GET",
        "/.well-known/oauth-protected-resource",
        &[],
        "",
    );
    assert_eq!(status_of(&response), 200, "{response}");
    let meta: Value = serde_json::from_str(body_of(&response)).unwrap();
    assert_eq!(meta["resource"], "https://corpus.example/mcp");
    assert_eq!(
        meta["authorization_servers"],
        json!(["https://idp.example"])
    );

    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string();
    let response = request(&server.addr, "POST", "/mcp", &[], &list);
    assert_eq!(status_of(&response), 401, "{response}");
    let lower = response.to_ascii_lowercase();
    assert!(
        lower.contains(
            "www-authenticate: bearer resource_metadata=\"https://corpus.example/.well-known/oauth-protected-resource\""
        ),
        "{response}"
    );
    assert!(
        !lower.contains("invalid_token"),
        "no token was offered:\n{response}"
    );

    let other = format!("Bearer {}", oauth_fixture("other-resource.jwt"));
    let response = request(
        &server.addr,
        "POST",
        "/mcp",
        &[
            ("authorization", &other),
            ("content-type", "application/json"),
        ],
        &list,
    );
    assert_eq!(
        status_of(&response),
        401,
        "a token for another resource:\n{response}"
    );
    assert!(
        response
            .to_ascii_lowercase()
            .contains("error=\"invalid_token\""),
        "{response}"
    );

    let mine = format!("Bearer {}", oauth_fixture("subject.jwt"));
    let response = request(
        &server.addr,
        "POST",
        "/mcp",
        &[
            ("authorization", &mine),
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
        ],
        &list,
    );
    assert_eq!(status_of(&response), 200, "{response}");
    let v: Value = serde_json::from_str(body_of(&response)).unwrap();
    assert!(v["result"]["tools"].is_array(), "{v}");
}

/// Without `--oauth` the metadata path is not served, so no client starts a discovery the server
/// cannot finish.
#[test]
fn without_oauth_there_is_no_metadata() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);
    let response = request(
        &server.addr,
        "GET",
        "/.well-known/oauth-protected-resource",
        &[],
        "",
    );
    assert_ne!(status_of(&response), 200, "{response}");
}

/// A static token beside `--oauth` would be a second way in that names no one, so the pair
/// refuses to start (#427).
#[test]
fn oauth_and_a_static_token_refuse_to_start() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = oauth_file(conf.path(), &jwks_server());
    let err = refuses_to_start(
        repo.path(),
        &["--oauth", file.to_str().unwrap()],
        Some("s3cret"),
    );
    assert!(
        err.contains("--oauth") && err.contains(TOKEN_VAR),
        "the refusal must name both:\n{err}"
    );
    assert!(
        !err.contains("s3cret"),
        "the refusal printed the token:\n{err}"
    );
}

/// A key set that cannot be fetched refuses to start, rather than serving a gate that admits no
/// one (#427).
#[test]
fn an_unreachable_key_set_refuses_to_start() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    // A port that was bound and released: nothing listens there.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let uri = format!("http://127.0.0.1:{port}/keys");
    let file = oauth_file(conf.path(), &uri);
    let err = refuses_to_start(repo.path(), &["--oauth", file.to_str().unwrap()], None);
    assert!(
        err.contains(&uri),
        "the refusal must name the key set:\n{err}"
    );
}

/// A key set address that redirects to another port refuses to start, and the refusal names the
/// address asked and where the redirect points, without its path.
#[test]
fn a_key_set_redirected_to_another_origin_refuses_to_start() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let to = jwks_server();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("http://{}/jwks", listener.local_addr().unwrap());
    let location = to.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) != 0 && line != "\r\n" {
                line.clear();
            }
            let _ = write!(
                stream,
                "HTTP/1.1 302 Found\r\nlocation: {location}\r\ncontent-length: 0\r\n\
                 connection: close\r\n\r\n"
            );
        }
    });
    let file = oauth_file(conf.path(), &uri);
    let err = refuses_to_start(repo.path(), &["--oauth", file.to_str().unwrap()], None);
    let origin = to.strip_suffix("/keys").unwrap();
    assert!(err.contains(&uri), "{err}");
    assert!(
        err.contains(&format!("a redirect to {origin}, which is not followed")),
        "{err}"
    );
}

/// A key set behind a private CA is fetched when `SSL_CERT_FILE` names the CA, and refused when
/// nothing does (#2212).
///
/// Every outbound client is built by `src/outbound.rs`, which hands reqwest a TLS config of its
/// own rather than the one reqwest's `rustls-tls-native-roots` assembled. That config has to load
/// the same native roots, or a private CA an operator trusts today stops working. The refusal is
/// the control: without it, a client that trusted any certificate would pass the first half.
#[test]
fn a_key_set_behind_a_private_ca_is_fetched_once_ssl_cert_file_names_the_ca() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let uri = jwks_server_behind_a_private_ca();
    let file = oauth_file(conf.path(), &uri);

    let err = refuses_to_start(repo.path(), &["--oauth", file.to_str().unwrap()], None);
    assert!(
        err.contains(&uri),
        "the refusal must name the key set:\n{err}"
    );

    let ca = private_ca().join("ca.pem");
    let server = start_with_env(
        repo.path(),
        &["--oauth", file.to_str().unwrap()],
        None,
        &[("SSL_CERT_FILE", ca.as_path())],
    );
    assert!(
        server
            .banner
            .contains("auth: OAuth access token for https://corpus.example/mcp"),
        "{}",
        server.banner
    );
}

/// The write tier over HTTP: a loopback server on a corpus that declares `act` lists
/// `propose`, and a `tools/call propose` writes the branch its answer names (#2204).
///
/// The tool code is shared with stdio, where `mcp_act_tier.rs` drives it. What is not shared
/// is the part this holds: the capability block computed from the bind address, and the
/// per-request dispatch. Without it, the only HTTP tests of `act` are its refusals, and a change
/// that broke the write here, or dropped the tool from this transport's `tools/list`, would
/// fail nothing.
///
/// The corpus is `mcp_act_tier.rs`'s staged streamflow, with `[serve] act = true` and a catalog
/// entry past its TTL, so `propose` has something to draft. Its committer is the identity that
/// staging configured in the checkout.
#[test]
fn a_loopback_server_that_declares_act_proposes_and_the_branch_it_names_exists() {
    let repo = crate::mcp_act_tier::stage_streamflow();
    let root = repo.path();
    let checkout_email = common::git::out(root, &["config", "user.email"]);
    let server = start(root, &[]);

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        v["result"]["capabilities"]["yidam"]["act"], true,
        "a loopback bind on a corpus that declares `act` withheld the tier: {v}\n{}",
        server.banner
    );

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .expect("a tool array")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        names.contains(&"propose"),
        "`propose` missing from the HTTP tools/list: {names:?}"
    );

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
               "params":{"name":"propose","arguments":{}}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert!(v.get("error").is_none(), "propose: {v}");
    let text = v["result"]["content"][0]["text"].as_str().expect("text");
    assert_ne!(
        v["result"]["isError"].as_bool(),
        Some(true),
        "propose errored: {text}"
    );
    let proposed: Value = serde_json::from_str(text).expect("the answer is JSON");
    let branch = proposed["branch"]
        .as_str()
        .unwrap_or_else(|| panic!("the answer names no branch: {proposed}"));
    assert!(
        branch.starts_with("propose/"),
        "the write landed outside `propose/*`: {branch}"
    );

    assert!(
        common::git::succeeded(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}")
            ]
        ),
        "the answer names {branch}, and the corpus repository has no such ref"
    );
    let committer = common::git::out(root, &["log", "-1", "--format=%ce", branch]);
    assert_eq!(
        committer.trim(),
        checkout_email.trim(),
        "the commit on {branch} is not committed by the checkout's identity"
    );
}

/// Two `propose` calls sent at once are answered one after the other, and reads sent beside
/// them are all answered (#2715).
///
/// The first writes the branch and the second is told it stands, which is what the second of
/// two calls sent in turn is told. Run beside each other, both would plan against a commit
/// with no branch on it.
#[test]
fn two_writes_at_once_take_turns_and_the_reads_beside_them_are_answered() {
    let repo = crate::mcp_act_tier::stage_streamflow();
    let server = start(repo.path(), &[]);
    let call = |id: u64, name: &str, arguments: Value| {
        let addr = server.addr.clone();
        let body = json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":arguments}});
        std::thread::spawn(move || {
            let (status, body) = rpc(&addr, body);
            assert_eq!(status, 200, "{body}");
            let v: Value = serde_json::from_str(&body).unwrap();
            assert!(v.get("error").is_none(), "{v}");
            v["result"].clone()
        })
    };

    let writes: Vec<_> = (0..2).map(|i| call(i, "propose", json!({}))).collect();
    let reads: Vec<_> = (2..10)
        .map(|i| call(i, "list_nodes", json!({"limit": 1})))
        .collect();
    for read in reads {
        let answer = read.join().unwrap();
        assert_ne!(answer["isError"], true, "{answer}");
        assert!(answer["structuredContent"]["total"].as_u64() > Some(0));
    }
    let answers: Vec<Value> = writes.into_iter().map(|w| w.join().unwrap()).collect();
    let (wrote, refused): (Vec<&Value>, Vec<&Value>) =
        answers.iter().partition(|a| a["isError"] != true);
    assert_eq!((wrote.len(), refused.len()), (1, 1), "{answers:?}");
    let branch = wrote[0]["structuredContent"]["branch"].as_str().unwrap();
    let why = refused[0]["content"][0]["text"].as_str().unwrap();
    assert!(
        why.starts_with("propose-refused: ") && why.contains(branch),
        "{why}"
    );
}

/// `SIGTERM` and `SIGINT` each end a server with nothing in progress at once, with exit code 0
/// and not by the signal's own action (#2780).
#[cfg(unix)]
#[test]
fn a_signal_ends_an_idle_server_with_exit_code_0() {
    let repo = fixture_repo();
    for signal in ["TERM", "INT"] {
        let mut server = start(repo.path(), &[]);
        let (status, body) = rpc(
            &server.addr,
            json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
        );
        assert_eq!(status, 200, "{body}");
        server.signal(signal);
        let code = server.exit_code(std::time::Duration::from_secs(20));
        assert_eq!(code, Some(0), "SIG{signal}: {}", server.said());
        let said = server.said();
        assert!(
            said.contains(&format!("SIG{signal}: taking no new call. 0 in progress"))
                && said.contains("stopped, with every call in progress answered"),
            "{said}"
        );
    }
}

/// A megabyte is the most a body may hold, declared or chunked, and the server answers the next
/// caller after refusing one.
#[test]
fn a_body_past_the_limit_is_refused_and_the_server_serves_on() {
    let repo = fixture_repo();
    let server = start(repo.path(), &[]);
    let send = |head: &str, body: &[u8]| {
        let mut stream = TcpStream::connect(&server.addr).unwrap();
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: {}\r\n{head}\r\n\r\n",
            server.addr
        );
        stream.write_all(head.as_bytes()).unwrap();
        // The server may answer and close before all of it is sent.
        let _ = stream.write_all(body);
        let mut line = String::new();
        let _ = BufReader::new(stream).read_line(&mut line);
        line
    };
    let big = vec![b' '; (1 << 20) + 1];
    let declared = send(&format!("Content-Length: {}", big.len()), &big);
    assert!(declared.contains("413"), "{declared:?}");
    let mut chunked = format!("{:x}\r\n", big.len()).into_bytes();
    chunked.extend(&big);
    let answered = send("Transfer-Encoding: chunked", &chunked);
    assert!(answered.contains("413"), "{answered:?}");

    let (status, _) = rpc(
        &server.addr,
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
    );
    assert_eq!(status, 200);
}

/// A server out of descriptors stays up, says so once, and answers once they are free (#2778).
///
/// The shortage is real: the shell lowers the limit, then becomes the binary. A connection the
/// server cannot accept still opens, since the kernel queues it, so the clients here learn
/// nothing from connecting and the test waits for the server's own line.
#[cfg(unix)]
#[test]
fn a_server_out_of_descriptors_serves_on_once_they_are_free() {
    use std::time::{Duration, Instant};

    let repo = fixture_repo();
    let mut command = common::cleared("sh");
    command
        .args(["-c", "ulimit -n 40 && exec \"$0\" \"$@\""])
        .arg(common::yidam().get_program());
    let mut server = start_command(command, repo.path(), &[]);

    let idle: Vec<TcpStream> = (0..45)
        .map(|_| TcpStream::connect(&server.addr).unwrap())
        .collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !server.said.lock().unwrap().contains("could not accept") {
        assert!(
            Instant::now() < deadline,
            "45 connections never ran the server out of 40 descriptors, or it said nothing"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // Long enough for the loop to fail again, several times over.
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        server.child.try_wait().unwrap().is_none(),
        "the shortage ended the server"
    );
    drop(idle);

    let mut stream = TcpStream::connect(&server.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert_eq!(status_of(&response), 200, "{response}");

    // By its code: a client dropped from the queue above may be a failure of its own.
    let said = server.said.lock().unwrap();
    assert_eq!(said.matches("(os error 24)").count(), 1, "{said}");
}

// ── A stderr nobody is reading (#2779) ─────────────────────────────────────────────────────

/// A server whose stderr is closed as soon as it has said which port it took.
///
/// It says that when it binds, before the corpus is loaded, so everything after it is written to
/// nobody: the corpus's own warnings, the banner and the address line. Under load it may write
/// some of those before the pipe closes, which asks less of it and never fails a good server.
/// Told a port instead, it could lose it to another process. The line that names the port is the
/// one line no test writes to a closed stderr; `log_line!`'s own test and the lint hold it.
///
/// Returns once `/readyz` answers 200, which is after the last of them.
fn unheard(repo: &Path, extra: &[&str]) -> Server {
    use std::time::{Duration, Instant};

    let mut child = common::yidam()
        .env_remove(TOKEN_VAR)
        .current_dir(repo)
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .args(extra)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    // Read on a thread, so a server that stays up and never says it fails the test rather than
    // hanging it. The thread closes the pipe before it answers.
    let mut stderr = BufReader::new(child.stderr.take().expect("stderr is piped"));
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut banner = String::new();
        let addr = loop {
            let from = banner.len();
            if stderr.read_line(&mut banner).unwrap_or(0) == 0 {
                break None;
            }
            let bound = banner[from..].split_once("yidam: bound ");
            if let Some((addr, _)) = bound.and_then(|(_, rest)| rest.split_once(',')) {
                break Some(addr.to_string());
            }
        };
        drop(stderr);
        let _ = tell.send((addr, banner));
    });
    let (addr, banner) = match told.recv_timeout(Duration::from_secs(60)) {
        Ok((Some(addr), banner)) => (addr, banner),
        never => {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server never said what it bound: {never:?}");
        }
    };
    let mut server = Server {
        child,
        addr,
        banner,
        said: Arc::default(),
        stderr: None,
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            panic!("a server nobody is reading ended: {status}");
        }
        if status_of(&request(&server.addr, "GET", "/readyz", &[], "")) == 200 {
            return server;
        }
        assert!(Instant::now() < deadline, "the server was never ready");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A refused token gets its 401, and the header saying where to get another, though the line
/// saying why it was refused has nobody to read it.
#[test]
fn a_refused_token_gets_its_401_with_stderr_closed() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = oauth_file(conf.path(), &jwks_server());
    let server = unheard(repo.path(), &["--oauth", file.to_str().unwrap()]);
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string();
    let ask = |token: &str| {
        let bearer = format!("Bearer {token}");
        request(
            &server.addr,
            "POST",
            "/mcp",
            &[("authorization", &bearer)],
            &list,
        )
    };

    for token in [&oauth_fixture("other-resource.jwt"), "not-a-jws"] {
        let response = ask(token);
        assert_eq!(status_of(&response), 401, "{response}");
        let lower = response.to_ascii_lowercase();
        assert!(lower.contains("error=\"invalid_token\""), "{response}");
        assert!(
            body_of(&response).starts_with("unauthorized: "),
            "{response}"
        );
    }
    let response = ask(&oauth_fixture("subject.jwt"));
    assert_eq!(status_of(&response), 200, "{response}");
}

/// The other lines a request can cause: the connection error, and what loading the corpus says,
/// which a write causes again by reloading it.
#[test]
fn a_call_is_answered_with_stderr_closed_whatever_it_causes_to_be_said() {
    let repo = crate::mcp_act_tier::stage_streamflow();
    // A first commit that names no domain, which every load of the corpus warns about.
    git(repo.path(), &["commit", "-q", "--amend", "-m", "no domain"]);
    let server = unheard(repo.path(), &[]);

    let mut garbage = TcpStream::connect(&server.addr).unwrap();
    garbage.write_all(b"nonsense\r\n\r\n").unwrap();
    let mut answer = String::new();
    let _ = garbage.read_to_string(&mut answer);

    let (status, body) = rpc(
        &server.addr,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": "propose", "arguments": {}}}),
    );
    assert_eq!(status, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert!(v.get("error").is_none(), "propose: {v}");
    let text = v["result"]["content"][0]["text"].as_str().expect("text");
    let proposed: Value = serde_json::from_str(text).expect("the answer is JSON");
    assert!(proposed["branch"].is_string(), "{proposed}");
}

// ── Declared-private material (#2541) ────────────────────────────────────────────────────────

/// A corpus that declares part of itself private, committed.
fn declaring_repo() -> tempfile::TempDir {
    let repo = fixture_repo();
    std::fs::write(
        repo.path().join(".yidam/private-paths"),
        ".yidam/corpus/concept/\n",
    )
    .unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "declare"]);
    repo
}

/// Loopback is this machine, with or without a token, and is served as it always was.
#[test]
fn a_private_path_is_served_on_loopback() {
    let repo = declaring_repo();
    for token in [None, Some("s3cret")] {
        let server = start_with_token(repo.path(), &[], token);
        let response = request(&server.addr, "GET", "/readyz", &[], "");
        assert_eq!(status_of(&response), 200, "{response}");
    }
}

/// `--oauth` says that callers elsewhere will hold tokens for it, whatever it binds.
#[test]
fn a_private_path_is_not_served_behind_an_identity_provider() {
    let repo = declaring_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = oauth_file(conf.path(), &jwks_server());
    let err = refuses_to_start(repo.path(), &["--oauth", file.to_str().unwrap()], None);
    assert!(
        err.contains("refusing to serve")
            && err.contains("--oauth")
            && err.contains(".yidam/corpus/concept"),
        "{err}"
    );
}

/// A corpus read through a `path` dependency is served beside this one, so its own declaration
/// counts, and the refusal names the dependency.
#[test]
fn a_dependency_that_declares_a_private_path_is_not_served_off_loopback() {
    let dep = declaring_repo();
    let repo = fixture_repo();
    std::fs::write(
        repo.path().join(".yidam/tonpa.toml"),
        format!(
            "[dependencies.sibling]\npath = {:?}\n",
            dep.path().to_str().unwrap()
        ),
    )
    .unwrap();
    let err = refuses_to_start(repo.path(), &["--bind", "0.0.0.0"], None);
    assert!(
        err.contains("refusing to serve") && err.contains("`sibling`"),
        "{err}"
    );
    drop(start(repo.path(), &[]));
}

/// A branch bundle has the checkout's declaration in it and is refused by it. A `.yiz` has none:
/// `yidam bundle` is where that corpus was refused.
#[test]
fn a_branch_bundle_carries_its_declaration_and_a_yiz_does_not() {
    let repo = declaring_repo();
    let out = tempfile::TempDir::new().unwrap();
    let file = out.path().join("branch.bundle");
    let branch = common::git::out(repo.path(), &["branch", "--show-current"]);
    git(
        repo.path(),
        &[
            "bundle",
            "create",
            "-q",
            file.to_str().unwrap(),
            branch.trim(),
        ],
    );
    let err = refuses_to_start(
        out.path(),
        &["--bind", "0.0.0.0", "--bundle", file.to_str().unwrap()],
        None,
    );
    assert!(err.contains("refusing to serve"), "{err}");

    let yiz = out.path().join("corpus.yiz");
    std::fs::write(&yiz, streamflow_bundle()).unwrap();
    drop(start(
        out.path(),
        &["--bind", "0.0.0.0", "--bundle", yiz.to_str().unwrap()],
    ));
}
