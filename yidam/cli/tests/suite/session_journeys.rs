//! Four journeys whose middle is a server that stays up: an agent's MCP session over stdio, a
//! reader's doubt over the same transport (#2304), a session against `serve --http` over a
//! bundle in a vault (#2143, part of #2138), and a third party's question answered from a
//! corpus over stdio (#2309).
//!
//! `mcp_serve.rs` runs 38 cases against a server it starts and stops inside one test, one
//! corpus per case, and `serve_http.rs` answers one request per server after `/readyz`. Neither
//! has a session: a write followed by a read of what it wrote, a refusal followed by its repair,
//! a disconnect and a reconnect that finds the state where the first connection left it, one
//! server answering requests that its origin, token and bind policy each accept and refuse.
//!
//! | journey | tag | over |
//! |---|---|---|
//! | an agent session: read, write, refused, repaired, reconnected | smoke | `sdks/parity/mcp/corpus-acting` |
//! | a reader doubts a node: drafted, written, repeated, appended, merged | smoke | `sdks/parity/mcp/corpus-acting` |
//! | an HTTP session over an exported bundle | smoke | `examples/streamflow` |
//! | a third party asks: found, read, claimed with its standing and source | smoke | `examples/incidents` |
//!
//! The journey helper runs commands to completion. A server does not complete, so each exchange
//! with one is written into the transcript with [`Journey::note`]: the request the test sent
//! and the reply the server gave. A failure prints them in order beside the commands that ran
//! between, and so does a passing run when `YIDAM_JOURNEY_TRANSCRIPT` is set.
//!
//! Every read from a child and every wait for one is bounded ([`WAIT`]). A server that stops
//! answering fails the journey with the transcript so far, where an unbounded read would block
//! until the job's own timeout names no test.

use crate::common;
use common::journey::{Journey, Scratch};

use serde_json::{json, Value};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The longest any read from a child, or wait for one, may take. The slowest exchange in either
/// journey is a corpus walk; a second or two on a loaded machine.
const WAIT: Duration = Duration::from_secs(30);

const TOKEN_VAR: &str = yidam::env::SERVE_TOKEN.name;

/// Lines from a child's pipe, delivered as they arrive, by a thread that ends at end of file.
///
/// A thread and a channel rather than `read_line` on the pipe, because only a channel can be
/// waited on with a deadline. The thread also keeps the pipe drained, which a server that logs
/// to stderr needs: one whose reader has gone away dies on its next write.
fn pump<R: Read + Send + 'static>(r: R) -> (Receiver<String>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut r = BufReader::new(r);
        loop {
            let mut line = String::new();
            match r.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx
                        .send(line.trim_end_matches(['\r', '\n']).to_string())
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    (rx, handle)
}

/// Run one exchange and record it. The closure writes into the client's log; this moves the
/// log into the journey's transcript whether the exchange worked or not, then fails the journey
/// if it did not.
fn exchange<C, T>(
    j: &mut Journey,
    client: &mut C,
    what: &str,
    log: impl Fn(&mut C) -> String,
    f: impl FnOnce(&mut C) -> Result<T, String>,
) -> T {
    let t = Instant::now();
    let r = f(client);
    j.note(what, &log(client), t.elapsed());
    match r {
        Ok(v) => v,
        Err(why) => j.fail(&format!("{what}: {why}")),
    }
}

// ── 1. an agent's MCP session ─────────────────────────────────────────────────────────────

/// `j.expect` with its condition evaluated first: conditions here read the journey.
macro_rules! check {
    ($j:ident, $cond:expr, $what:expr $(,)?) => {{
        let holds = $cond;
        $j.expect(holds, $what)
    }};
}

/// What a `tools/call` came back with.
struct Reply {
    is_error: bool,
    /// `structuredContent`, which a successful call also renders as its text block.
    value: Value,
    text: String,
}

/// `yidam serve --mcp` as an agent's client holds it: one child, a request at a time.
struct Mcp {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<String>,
    err: Receiver<String>,
    readers: Vec<JoinHandle<()>>,
    next_id: u64,
    log: String,
}

impl Mcp {
    fn connect(root: &Path) -> Self {
        let mut child = common::yidam()
            .args(["serve", "--mcp"])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawning yidam serve --mcp");
        let stdin = child.stdin.take();
        let (out, a) = pump(child.stdout.take().unwrap());
        let (err, b) = pump(child.stderr.take().unwrap());
        Self {
            child,
            stdin,
            out,
            err,
            readers: vec![a, b],
            next_id: 1,
            log: String::new(),
        }
    }

    fn take_log(&mut self) -> String {
        std::mem::take(&mut self.log)
    }

    fn send(&mut self, msg: &Value) -> Result<(), String> {
        let _ = writeln!(self.log, "→ {msg}");
        let stdin = self.stdin.as_mut().ok_or("the connection is closed")?;
        writeln!(stdin, "{msg}")
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("writing to the server: {e}"))
    }

    /// One request and its reply, in the order the server answers: the next line is the answer.
    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let line = match self.out.recv_timeout(WAIT) {
            Ok(l) => l,
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!("no reply to `{method}` within {WAIT:?}"))
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "the server closed its output before answering `{method}`"
                ))
            }
        };
        let mut reply: Value =
            serde_json::from_str(&line).map_err(|e| format!("not JSON ({e}): {line}"))?;
        if reply["id"] != id {
            return Err(format!(
                "answered id {} to request {id}: {line}",
                reply["id"]
            ));
        }
        // The prose an agent is told on every handshake is 2 KB and the same every time; its
        // length stands for it, so the transcript is the exchange and not the preamble.
        if let Some(i) = reply["result"].get_mut("instructions") {
            *i = json!(format!(
                "<{} bytes of instructions>",
                i.as_str().map_or(0, str::len)
            ));
        }
        // A tool's text block repeats `structuredContent`; the log keeps the structured one.
        let mut shown = reply.clone();
        if shown["result"].get("structuredContent").is_some() {
            shown["result"].as_object_mut().unwrap().remove("content");
        }
        let _ = writeln!(self.log, "← {shown}");
        if let Some(e) = reply.get("error") {
            return Err(format!("`{method}` returned a protocol error: {e}"));
        }
        Ok(reply["result"].clone())
    }

    /// The handshake, and the `yidam` capability block it returns.
    fn initialize(&mut self) -> Result<Value, String> {
        let init = self.request("initialize", json!({"protocolVersion": "2024-11-05"}))?;
        if init["serverInfo"]["name"] != "yidam" {
            return Err(format!("not a yidam server: {init}"));
        }
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(init["capabilities"]["yidam"].clone())
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Result<Reply, String> {
        let r = self.request("tools/call", json!({"name": name, "arguments": arguments}))?;
        let text = r["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let is_error = r["isError"].as_bool() == Some(true);
        if !is_error
            && r["structuredContent"] != serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)
        {
            return Err(format!(
                "{name}: structuredContent is not the text block's value"
            ));
        }
        Ok(Reply {
            is_error,
            value: r["structuredContent"].clone(),
            text,
        })
    }

    /// Close the connection the way a client does, by closing its end, and wait for the server
    /// to end of its own accord. Returns what the server said on stderr.
    fn disconnect(&mut self) -> Result<String, String> {
        self.log.push_str("× the client closes its end\n");
        self.stdin = None;
        let deadline = Instant::now() + WAIT;
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Ok(None) => {
                    return Err(format!(
                        "the server was still running {WAIT:?} after its input closed"
                    ))
                }
                Err(e) => return Err(format!("waiting for the server: {e}")),
            }
        };
        let mut said = String::new();
        while let Ok(l) = self.err.recv_timeout(Duration::from_millis(200)) {
            said.push_str(&l);
            said.push('\n');
        }
        let _ = writeln!(self.log, "× the server exited: {status}");
        for l in said.lines() {
            let _ = writeln!(self.log, "  stderr: {l}");
        }
        if !status.success() {
            return Err(format!("the server exited {status} on a clean disconnect"));
        }
        Ok(said)
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for t in self.readers.drain(..) {
            let _ = t.join();
        }
    }
}

/// A commit id as either side of the comparison below writes one: seven or forty hex digits
/// standing alone. Each run of the journey makes its own commits, so the ids in the README are
/// the ids of the run it was cut from and of no other.
fn without_commit_ids(line: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut before: Option<char> = None;
    let flush = |run: &mut String, out: &mut String, before: Option<char>, after: Option<char>| {
        let alone =
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric);
        if alone && matches!(run.len(), 7 | 40) {
            out.push_str("<id>");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    let mut prev: Option<char> = None;
    for c in line.chars() {
        if c.is_ascii_digit() || ('a'..='f').contains(&c) {
            if run.is_empty() {
                before = prev;
            }
            run.push(c);
        } else {
            flush(&mut run, &mut out, before, Some(c));
            out.push(c);
        }
        prev = Some(c);
    }
    flush(&mut run, &mut out, before, None);
    out
}

/// The fenced block `README.md` marks as cut from `journey`'s transcript.
fn readme_session(journey: &str) -> Vec<String> {
    let readme = std::fs::read_to_string(common::repo_root().join("README.md")).unwrap();
    let marker = format!("<!-- session: {journey} -->");
    let mut after = readme.lines().skip_while(|l| l.trim() != marker).skip(1);
    assert!(
        after.next().is_some_and(|l| l.starts_with("```")),
        "README.md has no fenced block directly under `{marker}`. The marker is how the \
         session the README shows is found, and held to this journey (#2098)."
    );
    after
        .take_while(|l| !l.starts_with("```"))
        .map(str::to_string)
        .collect()
}

/// Hold the session `README.md` shows to the transcript it says it was cut from.
///
/// Every line shown has to be a line this run printed, in the order it printed them. A line
/// that opens with `~` or `$` is a step, and has to be a step's label whole. Any other line is
/// output, and `…` in it is a cut: the pieces between the cuts have to occur, in order, within
/// one line of output; a line with no cut has to be a line of output whole. Commit ids are
/// compared as ids, not as digits ([`without_commit_ids`]). On a line that is not one, this
/// answers with the line.
fn shown_in_transcript(shown: &[String], transcript: &str) -> Result<(), String> {
    let steps = shown
        .iter()
        .filter(|l| l.trim_start().starts_with(['~', '$']))
        .count();
    // Without a floor, a README that kept the marker over an empty block would pass.
    if shown.len() < 8 || steps < 4 {
        return Err(format!(
            "the session README.md shows is {} line(s) with {steps} step(s) among them; it was \
             eleven lines and six steps when this was written, and a block cut down to \
             nothing would otherwise be held to nothing",
            shown.len()
        ));
    }
    let printed: Vec<String> = transcript.lines().map(without_commit_ids).collect();
    // A step as the transcript writes it: `[7] ~ propose  → exit 0, 0.02s`.
    let label = |line: &str| -> Option<String> {
        let rest = line.strip_prefix('[')?.split_once("] ")?.1;
        Some(rest.rsplit_once("  → exit ")?.0.to_string())
    };
    let mut at = 0;
    for line in shown {
        let want = without_commit_ids(line.trim());
        let found = printed.iter().enumerate().skip(at).find(|(_, p)| {
            if want.starts_with(['~', '$']) {
                label(p).is_some_and(|l| l == want)
            } else if want.contains('…') {
                let mut rest = p.as_str();
                want.split('…')
                    .map(str::trim)
                    .filter(|piece| !piece.is_empty())
                    .all(|piece| match rest.find(piece) {
                        Some(i) => {
                            rest = &rest[i + piece.len()..];
                            true
                        }
                        None => false,
                    })
            } else {
                p.trim() == want
            }
        });
        match found {
            Some((i, _)) => at = i + 1,
            None => {
                return Err(format!(
                    "README.md shows a line this session did not print, or printed earlier \
                     than the line shown above it:\n\n  {}\n\nThe block under the \
                     `<!-- session: … -->` marker is cut from this transcript; cut it again \
                     from the one below (#2098).",
                    line.trim()
                ))
            }
        }
    }
    Ok(())
}

/// An agent's session against a corpus that declares `act`, scripted call by call.
///
/// The calls are literal, so the run is the same every time: the transcript the journey prints
/// (`YIDAM_JOURNEY_TRANSCRIPT=1`) is the one #2098 wants shown, and `README.md` shows lines cut
/// from it. The journey's last act is to hold those lines to the transcript it has just made.
/// The corpus is the contract's own
/// `corpus-acting`: two `concept` nodes and one catalog source whose TTL ran out in 2020, which
/// is the one thing `propose` has to say about it.
///
/// What it asserts, step by step, is what the session left behind and not that a reply came
/// back: the ref `propose` wrote and what is on it, that the working tree and `HEAD` did not
/// move, that the reads after the write are the reads before it (contract 0.22.0 says no
/// response differs, because `propose` builds its commits in a temporary index), that the
/// second write is refused and the branch is as it was, and that after the person merges the
/// branch and the agent reconnects, the server is serving the merged commit and has nothing
/// left to propose.
#[test]
fn journey_smoke_an_agent_session_writes_a_proposal_is_refused_and_reconnects() {
    let src = common::repo_root().join("yidam/sdks/parity/mcp/corpus-acting");
    let mut j = Journey::over(
        Scratch::staged(&src, "genesis: an acting corpus"),
        "sdks/parity/mcp/corpus-acting",
    );
    let root = j.root();
    let catalog = ".yidam/catalog/operating-record.md";
    let trim = |s: &str| s.trim().to_string();

    let head = trim(&j.git(&["rev-parse", "--short", "HEAD"]).stdout);
    let branch = format!("propose/{head}");
    check!(
        j,
        j.git(&["for-each-ref", "refs/heads/propose"])
            .stdout
            .trim()
            .is_empty(),
        "the corpus starts with no proposal branch",
    );
    let catalog_before = std::fs::read_to_string(root.join(catalog)).unwrap();

    // ── connect, and read ────────────────────────────────────────────────────────────────
    let mut c = Mcp::connect(&root);
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut c, $what, Mcp::take_log, $f)
        };
    }

    let cap = step!("initialize", |c| c.initialize());
    check!(
        j,
        cap["act"] == true,
        "the handshake declares act: this corpus is where `propose` is served"
    );
    check!(
        j,
        cap["corpus"]["nodes"] == 2,
        "the handshake counts the corpus's nodes"
    );
    check!(
        j,
        cap["corpus"]["commit"] == head.as_str(),
        "the handshake names the commit the corpus was loaded at",
    );

    let listed = step!("tools/list", |c| c.request("tools/list", json!({})));
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .map(|t| t.iter().filter_map(|t| t["name"].as_str()).collect())
        .unwrap_or_default();
    check!(
        j,
        names.contains(&"propose") && names.contains(&"cycle") && names.contains(&"get_node"),
        "the act tools are served beside the read ones",
    );

    let node = step!("get_node concept/release-schedule", |c| c
        .tool("get_node", json!({"id": "concept/release-schedule"})));
    check!(
        j,
        !node.is_error && node.value["label"] == "Release schedule",
        "a node reads back by its id",
    );
    let cycle_before = step!("cycle", |c| c.tool("cycle", json!({})));
    check!(
        j,
        !cycle_before.is_error
            && cycle_before.value["due"] == 1
            && cycle_before.value["next"][0]["act"]
                .as_str()
                .is_some_and(|a| a.contains("propose")),
        "the loop says one clock is due and the next act is `propose`",
    );

    // ── the write ────────────────────────────────────────────────────────────────────────
    let wrote = step!("propose", |c| c.tool("propose", json!({})));
    check!(j, !wrote.is_error, "the write is accepted");
    check!(
        j,
        wrote.value["written"]["branch"] == branch.as_str(),
        "the write names the branch for this HEAD",
    );
    let p = &wrote.value["proposals"][0];
    check!(
        j,
        wrote.value["proposals"]
            .as_array()
            .is_some_and(|a| a.len() == 1)
            && p["verb"] == "open"
            && p["check"] == "catalog-expired"
            && p["node"] == catalog,
        "one proposal: an `open` about the expired source, and no other verb",
    );
    // What the write left behind is in git, not in the reply.
    let tip = trim(
        &j.git(&["rev-parse", "--verify", &format!("refs/heads/{branch}")])
            .stdout,
    );
    let on_branch = j
        .git(&["log", "--format=%s", &format!("main..{branch}")])
        .stdout;
    check!(
        j,
        on_branch.lines().count() == 1 && on_branch.starts_with("open:"),
        "the branch holds one `open:` commit above main",
    );
    check!(
        j,
        j.git(&["diff", "--name-only", &format!("main..{branch}")])
            .stdout
            .trim()
            == catalog,
        "the commit touches the catalog entry and nothing else",
    );
    check!(
        j,
        trim(&j.git(&["rev-parse", "--short", "main"]).stdout) == head,
        "main did not move",
    );
    check!(
        j,
        j.git(&["status", "--porcelain"]).stdout.trim().is_empty(),
        "the working tree is clean: the write went through a temporary index",
    );
    check!(
        j,
        std::fs::read_to_string(root.join(catalog)).unwrap() == catalog_before,
        "the catalog entry on disk is the one that was committed",
    );

    // ── the reads after it ───────────────────────────────────────────────────────────────
    let node_after = step!("get_node concept/release-schedule (after the write)", |c| c
        .tool("get_node", json!({"id": "concept/release-schedule"})));
    check!(
        j,
        node_after.value == node.value,
        "a read after the write is the read before it, as contract 0.22.0 says",
    );
    let cycle_after = step!("cycle (after the write)", |c| c.tool("cycle", json!({})));
    check!(
        j,
        cycle_after.value["due"] == cycle_before.value["due"],
        "the clock is still due: an unmerged proposal discharges nothing",
    );
    let again = step!("propose, dry run (after the write)", |c| c
        .tool("propose", json!({"dry_run": true})));
    check!(
        j,
        !again.is_error
            && again.value["written"].is_null()
            && again.value["proposals"][0]["check"] == "catalog-expired",
        "a dry run still drafts the same proposal, and writes nothing",
    );

    // ── the refused write ────────────────────────────────────────────────────────────────
    let refused = step!("propose (a second time at this HEAD)", |c| c
        .tool("propose", json!({})));
    check!(j, refused.is_error, "the second write is an error result");
    check!(
        j,
        refused.text.starts_with("propose-refused") && refused.text.contains(&branch),
        "the refusal is `propose-refused` and names the branch that already stands",
    );
    check!(
        j,
        !refused.text.contains("--force"),
        "the refusal offers no --force, which this tool does not take (#2159)",
    );
    check!(
        j,
        trim(
            &j.git(&["rev-parse", &format!("refs/heads/{branch}")])
                .stdout
        ) == tip,
        "the refused write left the branch where it was",
    );

    // ── the repair is a person's: merge the branch ───────────────────────────────────────
    j.git(&["merge", "--ff-only", "-q", &branch]);
    let merged = trim(&j.git(&["rev-parse", "--short", "HEAD"]).stdout);
    check!(j, merged != head, "main moved onto the proposal");
    check!(
        j,
        std::fs::read_to_string(root.join(catalog)).unwrap().len() > catalog_before.len(),
        "the catalog entry on disk now carries what the proposal recorded",
    );

    // ── disconnect, reconnect ────────────────────────────────────────────────────────────
    let said = step!("disconnect", |c| c.disconnect());
    check!(
        j,
        said.contains("act: DECLARED"),
        "the server said, on stderr, that it serves act"
    );
    drop(c);

    let mut c = Mcp::connect(&root);
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut c, $what, Mcp::take_log, $f)
        };
    }
    let cap = step!("initialize (a new connection)", |c| c.initialize());
    check!(
        j,
        cap["corpus"]["commit"] == merged.as_str(),
        "the new connection serves the commit the merge made",
    );
    let node_again = step!("get_node concept/release-schedule (reconnected)", |c| c
        .tool("get_node", json!({"id": "concept/release-schedule"})));
    check!(
        j,
        node_again.value == node.value,
        "the node reads as it did on the first connection"
    );
    let nothing = step!("propose, dry run (reconnected)", |c| c
        .tool("propose", json!({"dry_run": true})));
    check!(
        j,
        !nothing.is_error
            && nothing.value["proposals"]
                .as_array()
                .is_some_and(Vec::is_empty)
            && nothing.value["branch"] == format!("propose/{merged}").as_str(),
        "the merged proposal is what leaves nothing to propose, at the new HEAD's branch",
    );
    step!("disconnect", |c| c.disconnect());
    check!(
        j,
        j.git(&["for-each-ref", "refs/heads/propose"])
            .stdout
            .lines()
            .count()
            == 1,
        "the session left exactly one proposal branch behind",
    );

    // What README.md shows of this session is what this session printed.
    let shown = readme_session(
        "journey_smoke_an_agent_session_writes_a_proposal_is_refused_and_reconnects",
    );
    if let Err(why) = shown_in_transcript(&shown, &j.transcript()) {
        j.fail(&why);
    }
}

/// A reading agent finds a node wrong and says so, and the baseline is untouched (#2304).
///
/// Before `doubt` an agent's only write was `propose`, which takes `dry_run` and drafts from the
/// corpus's own findings. An agent that read a node and disagreed could tell its user and
/// nobody else. This is that session, over the same `corpus-acting`: read a node, record a
/// doubt against it, and look at what the call left in git.
///
/// What it asserts is RFC-0088's sentence, a clause at a time. One `open:` commit, authored by
/// the tool, on `propose/doubt/<head>`. The commit touches the doubted node's file and carries
/// the reader's words. `main`, the index and the working tree are where they were. The same
/// words again write nothing. A second doubt appends. `propose` still has its own branch at
/// this HEAD. And once a person merges the doubts, the corpus still lints clean and `propose`
/// does not offer to close what no tool opened.
#[test]
fn journey_smoke_a_reader_doubts_a_node_and_the_baseline_is_untouched() {
    let src = common::repo_root().join("yidam/sdks/parity/mcp/corpus-acting");
    let mut j = Journey::over(
        Scratch::staged(&src, "genesis: an acting corpus"),
        "sdks/parity/mcp/corpus-acting",
    );
    let root = j.root();
    let rule = ".yidam/corpus/concept/operating-rule.yml";
    let schedule = ".yidam/corpus/concept/release-schedule.yml";
    let words =
        "The rule names one schedule, and the operating record lists a second for the dry season.";
    let trim = |s: &str| s.trim().to_string();
    let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");

    let head = trim(&j.git(&["rev-parse", "--short", "HEAD"]).stdout);
    let branch = format!("propose/doubt/{head}");
    let rule_before = std::fs::read_to_string(root.join(rule)).unwrap();
    j.ok(&["lint"]);

    // ── connect, and read ────────────────────────────────────────────────────────────────
    let mut c = Mcp::connect(&root);
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut c, $what, Mcp::take_log, $f)
        };
    }
    let cap = step!("initialize", |c| c.initialize());
    check!(j, cap["act"] == true, "the handshake declares act");
    let listed = step!("tools/list", |c| c.request("tools/list", json!({})));
    check!(
        j,
        listed["tools"]
            .as_array()
            .is_some_and(|t| t.iter().any(|t| t["name"] == "doubt")),
        "`doubt` is listed where act is declared",
    );
    let node = step!("get_node concept/operating-rule", |c| c
        .tool("get_node", json!({"id": "concept/operating-rule"})));
    check!(
        j,
        !node.is_error && node.value["label"] == "Operating rule",
        "the node the reader is about to doubt reads back",
    );

    // ── the draft, which writes nothing ──────────────────────────────────────────────────
    let draft = step!("doubt, dry run", |c| c.tool(
        "doubt",
        json!({"id": "concept/operating-rule", "detail": words, "dry_run": true})
    ));
    check!(
        j,
        !draft.is_error && draft.value["written"].is_null() && draft.value["already"] == false,
        "a dry run drafts the record and writes nothing",
    );
    check!(
        j,
        j.git(&["for-each-ref", "refs/heads/propose"])
            .stdout
            .trim()
            .is_empty(),
        "the dry run left no branch",
    );

    // ── the write ────────────────────────────────────────────────────────────────────────
    let wrote = step!("doubt", |c| c.tool(
        "doubt",
        json!({"id": "concept/operating-rule", "detail": words})
    ));
    check!(j, !wrote.is_error, "the doubt is accepted");
    check!(
        j,
        wrote.value["branch"] == branch.as_str()
            && wrote.value["written"]["branch"] == branch.as_str()
            && wrote.value["written"]["commits"]
                .as_array()
                .is_some_and(|a| a.len() == 1),
        "the call names `propose/doubt/<head>` and the one commit it wrote",
    );
    check!(
        j,
        wrote.value["finding"]["check"] == "reader-doubt"
            && wrote.value["finding"]["detail"] == words
            && wrote.value["finding"]["standing"] == "open"
            && wrote.value["node"] == rule
            && wrote.value["finding"] == draft.value["finding"],
        "the record is the one the dry run drafted: the reader's words, under `reader-doubt`",
    );
    // What the write left behind is in git, not in the reply.
    let tip = trim(
        &j.git(&["rev-parse", "--verify", &format!("refs/heads/{branch}")])
            .stdout,
    );
    let on_branch = j
        .git(&["log", "--format=%s", &format!("main..{branch}")])
        .stdout;
    check!(
        j,
        on_branch.lines().count() == 1 && on_branch.starts_with("open:"),
        "the branch holds one `open:` commit above main",
    );
    check!(
        j,
        trim(&j.git(&["log", "-1", "--format=%ae", &branch]).stdout) == "doubt@yidam",
        "the tool is the author, so the commit does not borrow a person's name",
    );
    check!(
        j,
        j.git(&["diff", "--name-only", &format!("main..{branch}")])
            .stdout
            .trim()
            == rule,
        "the commit touches the doubted node's file and nothing else",
    );
    let body = j.git(&["log", "-1", "--format=%B", &branch]).stdout;
    check!(
        j,
        squeeze(&body).contains(words),
        "the commit message carries the reader's words",
    );
    check!(
        j,
        body.contains(&format!("Finding: reader-doubt {rule}"))
            && body.contains(&format!("Proposed-from: {head}")),
        "the trailers name the record and the commit the reader was looking at",
    );
    let recorded = j.git(&["show", &format!("{branch}:{rule}")]).stdout;
    check!(
        j,
        recorded.contains("reader-doubt") && squeeze(&recorded).contains(words),
        "the node on the branch holds the record",
    );
    check!(
        j,
        trim(&j.git(&["rev-parse", "--short", "main"]).stdout) == head,
        "main did not move",
    );
    check!(
        j,
        j.git(&["show", &format!("main:{rule}")]).stdout == rule_before
            && !rule_before.contains("yidam:"),
        "the node on main is the node that was committed, with no record under it",
    );
    check!(
        j,
        j.git(&["status", "--porcelain"]).stdout.trim().is_empty()
            && std::fs::read_to_string(root.join(rule)).unwrap() == rule_before,
        "the working tree is clean and the file on disk is unchanged",
    );

    // ── the reads after it ───────────────────────────────────────────────────────────────
    let node_after = step!("get_node concept/operating-rule (after the doubt)", |c| c
        .tool("get_node", json!({"id": "concept/operating-rule"})));
    check!(
        j,
        node_after.value == node.value,
        "a read after the write is the read before it: the doubt is on a branch",
    );

    // ── the same words again, and then different ones ────────────────────────────────────
    let again = step!("doubt (the same words again)", |c| c.tool(
        "doubt",
        json!({"id": "concept/operating-rule", "detail": words})
    ));
    check!(
        j,
        !again.is_error
            && again.value["already"] == true
            && again.value["written"].is_null()
            && again.value["finding"] == wrote.value["finding"],
        "the same words are already on file: an answer, with the standing record, and no write",
    );
    check!(
        j,
        trim(
            &j.git(&["rev-parse", &format!("refs/heads/{branch}")])
                .stdout
        ) == tip,
        "the repeated call left the branch where it was",
    );
    let second = step!("doubt (a second node)", |c| {
        c.tool(
        "doubt",
        json!({
            "id": "concept/release-schedule",
            "detail": "This reads as the current schedule, and the record it cites ran out in 2020.",
        })
    )
    });
    check!(
        j,
        !second.is_error && second.value["written"]["branch"] == branch.as_str(),
        "a second doubt at this HEAD lands on the same branch",
    );
    check!(
        j,
        trim(
            &j.git(&["rev-parse", &format!("refs/heads/{branch}~1")])
                .stdout
        ) == tip,
        "it was appended: the first doubt's commit is its parent",
    );
    let touched = j
        .git(&["diff", "--name-only", &format!("main..{branch}")])
        .stdout;
    check!(
        j,
        touched.lines().collect::<Vec<_>>() == [rule, schedule],
        "two doubts, two commits, two node files",
    );

    // ── a refusal ────────────────────────────────────────────────────────────────────────
    let tagged = step!("doubt (words carrying an evidence tag)", |c| c.tool(
        "doubt",
        json!({
            "id": "concept/operating-rule",
            "detail": "The schedule changed in 2019 [verified] and the node does not say so.",
        })
    ));
    check!(
        j,
        tagged.is_error && tagged.text.starts_with("doubt-refused"),
        "words that would count as the node's own claim are refused",
    );

    // ── `propose` is not in its way, nor it in `propose`'s ───────────────────────────────
    let proposed = step!("propose", |c| c.tool("propose", json!({})));
    check!(
        j,
        !proposed.is_error
            && proposed.value["written"]["branch"] == format!("propose/{head}").as_str(),
        "`propose` writes its own branch at this HEAD beside the doubts",
    );
    check!(
        j,
        j.git(&["for-each-ref", "refs/heads/propose"])
            .stdout
            .lines()
            .count()
            == 2,
        "two proposal branches stand: the corpus's findings, and the reader's doubts",
    );

    // ── a person merges the doubts ───────────────────────────────────────────────────────
    j.git(&["merge", "--ff-only", "-q", &branch]);
    let merged = trim(&j.git(&["rev-parse", "--short", "HEAD"]).stdout);
    check!(j, merged != head, "main moved onto the doubts");
    j.ok(&["lint"]);
    step!("disconnect", |c| c.disconnect());
    drop(c);

    let mut c = Mcp::connect(&root);
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut c, $what, Mcp::take_log, $f)
        };
    }
    let cap = step!("initialize (a new connection)", |c| c.initialize());
    check!(
        j,
        cap["corpus"]["commit"] == merged.as_str() && cap["corpus"]["nodes"] == 2,
        "the new connection serves the merged commit, and a doubt added no node",
    );
    let served = step!("get_node concept/operating-rule (reconnected)", |c| c
        .tool("get_node", json!({"id": "concept/operating-rule"})));
    check!(
        j,
        served.value["content"]
            .as_str()
            .is_some_and(|t| t.contains("reader-doubt") && squeeze(t).contains(words)),
        "the merged doubt is served with the node, under the name that says whose words it is",
    );
    check!(
        j,
        served.value["links"] == node.value["links"]
            && served.value["description"] == node.value["description"],
        "and the node's own description and links are what they were",
    );
    let after = step!("propose, dry run (reconnected)", |c| c
        .tool("propose", json!({"dry_run": true})));
    check!(
        j,
        !after.is_error
            && after.value["proposals"].as_array().is_some_and(|a| a
                .iter()
                .all(|p| p["verb"] != "close" && p["check"] != "reader-doubt")),
        "`propose` drafts no `close` for a doubt: no tool opened it, and no tool retires it",
    );
    let standing = step!("doubt (the merged words, reconnected)", |c| c.tool(
        "doubt",
        json!({"id": "concept/operating-rule", "detail": words})
    ));
    check!(
        j,
        !standing.is_error
            && standing.value["already"] == true
            && standing.value["written"].is_null(),
        "the merged words are on the baseline, so saying them again writes nothing",
    );
    step!("disconnect", |c| c.disconnect());
}

// ── 2. an HTTP session ────────────────────────────────────────────────────────────────────

/// `serve --mcp --http` as a platform reaches it: a child, the address it announced, and the
/// requests sent to it.
struct Http {
    child: Child,
    addr: SocketAddr,
    /// Every stderr line from the start up to the announced address.
    banner: String,
    err: Receiver<String>,
    reader: Option<JoinHandle<()>>,
    log: String,
}

/// What a request came back with.
struct Resp {
    status: u16,
    head: String,
    body: String,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then_some(v.trim())
        })
    }
}

/// Start the binary the way `serve_http.rs` does, with `token` set or removed, so a token in
/// the environment running the suite cannot turn the journey into a 401.
fn http_command(dir: &Path, cache: &Path, token: Option<&str>, args: &[&str]) -> Command {
    let mut c = common::yidam();
    match token {
        Some(t) => c.env(TOKEN_VAR, t),
        None => c.env_remove(TOKEN_VAR),
    };
    c.env("YIDAM_CACHE_DIR", cache)
        .current_dir(dir)
        .args(["serve", "--mcp", "--http", "--port", "0"])
        .args(args);
    c
}

impl Http {
    fn start(dir: &Path, cache: &Path, token: Option<&str>, args: &[&str]) -> Result<Self, String> {
        let mut child = http_command(dir, cache, token, args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawning the server: {e}"))?;
        let (err, reader) = pump(child.stderr.take().unwrap());
        let mut me = Self {
            child,
            addr: "0.0.0.0:0".parse().unwrap(),
            banner: String::new(),
            err,
            reader: Some(reader),
            log: String::new(),
        };
        // The announced address is how this waits for the corpus to load: the line comes after
        // it. A server that exits first, or says nothing, is a failure and not a hang.
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match me.err.recv_timeout(left) {
                Ok(line) => {
                    me.banner.push_str(&line);
                    me.banner.push('\n');
                    if let Some(rest) = line.split_once("http://") {
                        let host = rest.1.split('/').next().unwrap_or("").trim();
                        if let Ok(a) = host.parse() {
                            me.addr = a;
                            break;
                        }
                    }
                }
                Err(_) => {
                    return Err(format!(
                        "the server never announced an address within {WAIT:?}:\n{}",
                        me.banner
                    ))
                }
            }
        }
        let _ = writeln!(me.log, "server listening on {}", me.addr);
        for l in me.banner.lines() {
            let _ = writeln!(me.log, "  stderr: {l}");
        }
        Ok(me)
    }

    fn take_log(&mut self) -> String {
        std::mem::take(&mut self.log)
    }

    /// One request, hand-written, so the bytes are exactly the ones a platform would send.
    fn request(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<Resp, String> {
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n",
            self.addr,
            body.len()
        );
        // The token is a credential, in a transcript that is printed and stored: it shows as
        // its scheme and nothing else.
        let mut shown = format!("→ {method} {path}");
        for (k, v) in headers {
            let _ = writeln!(req, "{k}: {v}\r");
            let v = if k.eq_ignore_ascii_case("authorization") {
                v.split_whitespace().next().unwrap_or("").to_string() + " <redacted>"
            } else {
                (*v).to_string()
            };
            let _ = write!(shown, "  [{k}: {v}]");
        }
        req.push_str("\r\n");
        req.push_str(body);
        if !body.is_empty() {
            let _ = write!(shown, "  {body}");
        }
        let _ = writeln!(self.log, "{shown}");

        let mut stream = TcpStream::connect_timeout(&self.addr, WAIT)
            .map_err(|e| format!("connecting to {}: {e}", self.addr))?;
        stream.set_read_timeout(Some(WAIT)).unwrap();
        stream.set_write_timeout(Some(WAIT)).unwrap();
        stream
            .write_all(req.as_bytes())
            .and_then(|()| stream.flush())
            .map_err(|e| format!("sending the request: {e}"))?;
        let mut raw = String::new();
        stream
            .read_to_string(&mut raw)
            .map_err(|e| format!("reading the response: {e} (got {raw:?})"))?;
        let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw.as_str(), ""));
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| format!("no status line in {raw:?}"))?;
        let shown: String = body.chars().take(300).collect();
        let more = if shown.len() < body.len() {
            format!(" … ({} bytes)", body.len())
        } else {
            String::new()
        };
        let _ = writeln!(self.log, "← {status}  {}{more}", shown.replace('\n', " "));
        Ok(Resp {
            status,
            head: head.to_string(),
            body: body.to_string(),
        })
    }

    fn rpc(&mut self, headers: &[(&str, &str)], body: Value) -> Result<Resp, String> {
        let mut h = vec![
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
        ];
        h.extend_from_slice(headers);
        self.request("POST", "/mcp", &h, &body.to_string())
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.reader.take() {
            let _ = t.join();
        }
    }
}

/// Start the server with arguments it must refuse, and return what it said. Bounded, because
/// the failure this catches is a server that starts, which never exits on its own.
fn refused_start(
    dir: &Path,
    cache: &Path,
    token: Option<&str>,
    args: &[&str],
) -> Result<(i32, String), String> {
    let mut child = http_command(dir, cache, token, args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawning the server: {e}"))?;
    let (err, reader) = pump(child.stderr.take().unwrap());
    let deadline = Instant::now() + WAIT;
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(());
            }
            Err(e) => return Err(format!("waiting for the server: {e}")),
        }
    };
    let _ = reader.join();
    let said: Vec<String> = err.try_iter().collect();
    let said = said.join("\n");
    match outcome {
        Ok(s) => Ok((s.code().unwrap_or(-1), said)),
        Err(()) => Err(format!(
            "the server started and was still serving after {WAIT:?}:\n{said}"
        )),
    }
}

/// An exported bundle, pushed to a `file://` vault, served over HTTP, and asked by callers the
/// server's policies accept and refuse.
///
/// The first half is the deployment's shape and runs through the binary, step by step: `bundle`
/// writes the `.yiz`, `vault push --bundle` sends it to a vault the corpus's own config names
/// and records its digest in `index.lock`. The server is then started over the digest alone,
/// from a directory that is not a corpus, so nothing it answers can have come from the
/// checkout.
///
/// The second half is one server answering one sequence, each policy with a request it accepts
/// and a request it refuses:
///
/// | policy | accepted | refused |
/// |---|---|---|
/// | probe | `/readyz` with no origin and no token | |
/// | token | the right bearer token | none, a wrong one, the wrong scheme |
/// | origin | no `Origin`; the one `--allow-origin` named | an origin nobody named |
/// | method | `POST` | `GET`, which this server does not stream |
/// | write | `query` | `propose`, which a bundle does not back |
/// | bind | loopback; `0.0.0.0` with a token | a name (`localhost`); an empty token |
///
/// The vault URL is absolute: a relative `file://` path is refused today (#2148).
#[test]
fn journey_smoke_an_http_session_over_a_bundle_in_a_vault_applies_origin_token_and_bind() {
    let mut j = Journey::example("streamflow");
    let root = j.root();
    let vault = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    // A directory that is not a corpus: the server's cwd, so a bundle is the only corpus it has.
    let elsewhere = tempfile::tempdir().unwrap();
    let vault_url = yidam::vault::file_url(vault.path());
    let cache_env = [("YIDAM_CACHE_DIR", cache.path())];

    // ── export: bundle, vault, digest ────────────────────────────────────────────────────
    j.act("point the corpus at a file vault", |root| {
        std::fs::write(
            root.join(".yidam/config.toml"),
            format!(
                "[vault.default]\nurl = \"{vault_url}\"\naudience = \"anyone who can read this \
                 example\"\n"
            ),
        )
        .unwrap();
    });
    j.git(&["add", "-A"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "refresh: point the corpus at a file vault",
    ]);
    let made = j.yidam_env_in(&root, &cache_env, &["bundle"]);
    check!(
        j,
        made.code == 0 && root.join(".yidam/bundle.yiz").is_file(),
        "`bundle` writes .yidam/bundle.yiz",
    );
    let pushed = j.yidam_env_in(&root, &cache_env, &["vault", "push", "--bundle"]);
    check!(j, pushed.code == 0, "`vault push --bundle` succeeds");
    let digest = pushed
        .said()
        .split_whitespace()
        .skip_while(|w| *w != "bundle")
        .nth(1)
        .unwrap_or("")
        .to_string();
    check!(
        j,
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "the push names the bundle by its sha256",
    );
    let stored = vault.path().join("sha256").join(&digest[..2]).join(&digest);
    check!(
        j,
        stored.is_file(),
        "the vault holds the bundle under its digest"
    );
    check!(
        j,
        std::fs::read(&stored).unwrap() == std::fs::read(root.join(".yidam/bundle.yiz")).unwrap(),
        "the vault holds the bytes `bundle` wrote",
    );
    let lock = std::fs::read_to_string(root.join(".yidam/index.lock")).unwrap_or_default();
    check!(
        j,
        lock.contains(&digest) && lock.contains("[bundle]"),
        "index.lock records the digest, which is what a deployment pins",
    );

    // ── the arguments the server refuses to start with ───────────────────────────────────
    let serve_args = [
        "--bundle",
        digest.as_str(),
        "--vault-url",
        vault_url.as_str(),
    ];
    let try_start = |j: &mut Journey, what: &str, token: Option<&str>, extra: &[&str]| {
        let args: Vec<&str> = serve_args.iter().chain(extra).copied().collect();
        let t = Instant::now();
        let r = refused_start(elsewhere.path(), cache.path(), token, &args);
        let note = match &r {
            Ok((code, said)) => format!("exit {code}\n{said}\n"),
            Err(why) => format!("{why}\n"),
        };
        j.note(what, &note, t.elapsed());
        match r {
            Ok(r) => r,
            Err(why) => j.fail(&format!("{what}: {why}")),
        }
    };
    let (code, said) = try_start(
        &mut j,
        "serve --bind localhost (refused: a name is not an address)",
        None,
        &["--bind", "localhost"],
    );
    check!(j, code != 0, "a bind named by a name does not start");
    check!(
        j,
        said.contains("localhost") && !said.contains("http://"),
        "the refusal names the bind and the server never announced an address",
    );
    let (code, said) = try_start(&mut j, "serve with an empty token (refused)", Some(""), &[]);
    check!(j, code != 0, "an empty token does not start a server open");
    check!(
        j,
        said.contains(TOKEN_VAR) && said.contains("empty"),
        "the refusal names the variable"
    );

    // ── one server, one sequence ─────────────────────────────────────────────────────────
    let token = "journey-token";
    let mut s = {
        let t = Instant::now();
        let r = Http::start(
            elsewhere.path(),
            cache.path(),
            Some(token),
            &[
                serve_args.as_slice(),
                &["--allow-origin", "https://chat.example"],
            ]
            .concat(),
        );
        match r {
            Ok(mut s) => {
                j.note(
                    "serve --http --bundle <digest> (loopback, token, one origin)",
                    &s.take_log(),
                    t.elapsed(),
                );
                s
            }
            Err(why) => j.fail(&format!("starting the server: {why}")),
        }
    };
    check!(j, s.addr.ip().is_loopback(), "the default bind is loopback");
    check!(
        j,
        s.banner.contains("auth: bearer token required") && !s.banner.contains(token),
        "the banner says a token is required and does not print it",
    );

    let bearer = format!("Bearer {token}");
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut s, $what, Http::take_log, $f)
        };
    }

    // probe: answered to a caller with nothing
    let r = step!("GET /readyz, no origin, no token (accepted)", |s| s
        .request("GET", "/readyz", &[], ""));
    check!(
        j,
        r.status == 200,
        "the readiness probe answers without a token"
    );

    // token: refused three ways, accepted one
    for (what, headers) in [
        ("initialize with no token (refused)", vec![]),
        (
            "initialize with the wrong token (refused)",
            vec![("authorization", "Bearer wrong")],
        ),
        (
            "initialize with the wrong scheme (refused)",
            vec![("authorization", "Basic journey-token")],
        ),
    ] {
        let r = step!(what, |s| s.rpc(&headers, init.clone()));
        check!(j, r.status == 401, &format!("{what}: 401, and not served"));
        check!(
            j,
            r.header("www-authenticate")
                .is_some_and(|v| v.to_ascii_lowercase().starts_with("bearer")),
            &format!("{what}: the 401 names its scheme"),
        );
        check!(
            j,
            !r.body.contains("capabilities"),
            &format!("{what}: the body holds nothing of the corpus")
        );
    }
    let r = step!("GET /elsewhere with no token (refused: every path)", |s| s
        .request("GET", "/elsewhere", &[], ""));
    check!(
        j,
        r.status == 401,
        "a path that is not the endpoint is not told apart from one that is"
    );

    let r = step!("initialize with the token (accepted)", |s| s
        .rpc(&[("authorization", &bearer)], init.clone()));
    check!(j, r.status == 200, "the right token is served");
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    let y = &v["result"]["capabilities"]["yidam"];
    check!(
        j,
        y["corpus"]["domain"] == "the streamflow example",
        "the handshake names the bundle's corpus"
    );
    check!(
        j,
        y["act"] == false,
        "a bundle is read-only by construction"
    );

    // origin: an unnamed one refused, the named one and none accepted
    let r = step!(
        "initialize, token and an Origin nobody named (refused)",
        |s| s.rpc(
            &[("authorization", &bearer), ("origin", "http://evil.test")],
            init.clone()
        )
    );
    check!(
        j,
        r.status == 403 && r.body.contains("origin-not-allowed"),
        "an unnamed origin is a 403 `origin-not-allowed`"
    );
    let r = step!("initialize, token and the allowed Origin (accepted)", |s| s
        .rpc(
            &[
                ("authorization", &bearer),
                ("origin", "https://chat.example")
            ],
            init.clone()
        ));
    check!(j, r.status == 200, "the named origin is served");
    let r = step!("initialize, an Origin and no token (refused)", |s| s
        .rpc(&[("origin", "https://chat.example")], init.clone()));
    check!(j, r.status == 401, "a named origin is not a credential");

    // the read, and the write a bundle does not back
    let q = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "query", "arguments": {"query": "*", "limit": 1000}}});
    let r = step!("tools/call query * (accepted)", |s| s
        .rpc(&[("authorization", &bearer)], q.clone()));
    check!(
        j,
        r.status == 200 && r.body.contains("canyon-outlet"),
        "the query answers from the bundle's corpus"
    );
    let p = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "propose", "arguments": {}}});
    let r = step!("tools/call propose (refused: a bundle is read-only)", |s| s
        .rpc(&[("authorization", &bearer)], p.clone()));
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    check!(
        j,
        v["result"]["isError"] == true && r.body.contains("capability-not-supported"),
        "a write against a bundle is refused as an unsupported capability",
    );
    check!(
        j,
        j.git(&["for-each-ref", "refs/heads/propose"])
            .stdout
            .trim()
            .is_empty(),
        "and no proposal branch exists anywhere afterwards",
    );

    // method
    let r = step!(
        "GET /mcp with the token (refused: nothing is streamed)",
        |s| s.request("GET", "/mcp", &[("authorization", &bearer)], "")
    );
    check!(j, r.status == 405, "GET is a 405");
    drop(s);

    // ── bind: off loopback is accepted with a token ──────────────────────────────────────
    let mut s = {
        let t = Instant::now();
        let r = Http::start(
            elsewhere.path(),
            cache.path(),
            Some(token),
            &[serve_args.as_slice(), &["--bind", "0.0.0.0"]].concat(),
        );
        match r {
            Ok(mut s) => {
                j.note(
                    "serve --bind 0.0.0.0 with a token (accepted)",
                    &s.take_log(),
                    t.elapsed(),
                );
                s
            }
            Err(why) => j.fail(&format!("starting the server off loopback: {why}")),
        }
    };
    check!(
        j,
        s.banner.contains("auth: bearer token required")
            && !s.banner.contains("authenticates nobody")
            && s.banner.contains("sent in cleartext"),
        "off loopback with a token says auth is required and that the token is sent in cleartext",
    );
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut s, $what, Http::take_log, $f)
        };
    }
    // The listener is on every interface; the request goes to loopback.
    s.addr = SocketAddr::from(([127, 0, 0, 1], s.addr.port()));
    let r = step!(
        "initialize on the off-loopback server, no token (refused)",
        |s| s.rpc(&[], init.clone())
    );
    check!(
        j,
        r.status == 401,
        "the policy is the same where the bind is wider"
    );
    let r = step!(
        "initialize on the off-loopback server, token (accepted)",
        |s| s.rpc(&[("authorization", &bearer)], init.clone())
    );
    check!(j, r.status == 200, "and so is what it serves");
}

// ── 3. a third party's question, answered from the corpus ────────────────────────────────

/// #2309: what an agent holds when somebody who does not keep the corpus asks it a question.
/// `docs/walkthroughs/agent-facing-knowledge-base.md` names this test as the place its claims
/// about the contract are checked, and `plugin/skills/answering-from-a-corpus` is the habit the
/// exchanges are for.
///
/// The question lands on a remediation the incidents corpus holds as `[open]`: the change is
/// recorded as merged and nobody verified it. The journey asserts what the contract returns at
/// each step. It does not grade an answer, because the server composes none.
///
/// There is no `check_citation` step. Nothing on this path cites a dependency, which the
/// journey asserts, so the call would have nothing to check.
#[test]
fn journey_smoke_a_third_party_question_finds_standing_and_source_on_claims() {
    const NODE: &str = "remediation/load-shed";
    const SOURCE: &str = ".yidam/catalog/incident-record.md";

    let mut j = Journey::example("incidents");
    let root = j.root();
    let mut c = Mcp::connect(&root);
    macro_rules! step {
        ($what:expr, $f:expr) => {
            exchange(&mut j, &mut c, $what, Mcp::take_log, $f)
        };
    }
    let cap = step!("initialize", |c| c.initialize());
    check!(
        j,
        cap["act"] == false,
        "a corpus that opts into nothing only reads"
    );

    // ── find ─────────────────────────────────────────────────────────────────────────────
    let found = step!("retrieve", |c| c.tool(
        "retrieve",
        json!({"query": "do you reject requests when the queue is full"})
    ));
    let hits = found.value["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    check!(
        j,
        !found.is_error && hits.first().is_some_and(|h| h["id"] == NODE),
        "the question finds the load-shedding remediation first",
    );
    check!(
        j,
        hits.iter()
            .all(|h| h.get("standing").is_none() && h.get("sources").is_none()),
        "a retrieval result has no field for standing or sources",
    );

    // ── read ─────────────────────────────────────────────────────────────────────────────
    let node = step!("get_node", |c| c.tool("get_node", json!({"id": NODE})));
    check!(
        j,
        !node.is_error
            && node.value.get("standing").is_none()
            && node.value.get("sources").is_none(),
        "a node read has no field for standing or sources either",
    );
    check!(
        j,
        node.value["description"]
            .as_str()
            .is_some_and(|d| d.contains("[open]")),
        "the tag is there, inline in the prose, where nothing has parsed it",
    );
    check!(
        j,
        node.value["links"]
            .as_array()
            .is_some_and(|l| !l.is_empty() && l.iter().all(|l| l["relationship"] != "cites")),
        "nothing here cites a dependency, so there is no citation to check",
    );

    // ── the claims, with what each is worth ──────────────────────────────────────────────
    let claimed = step!("claims", |c| c.tool("claims", json!({"node": NODE})));
    let claims = claimed.value["claims"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    check!(
        j,
        !claimed.is_error && !claims.is_empty(),
        "the node's claims come back",
    );
    check!(
        j,
        claims.iter().all(|c| c["standing"] == "open"),
        "every claim carries its standing, and here each is open",
    );
    check!(
        j,
        claims
            .iter()
            .all(|c| c["sources"] == json!([SOURCE]) && c["node"] == NODE),
        "every claim names the source its node cites",
    );
    let source = step!("get_node on the source", |c| c
        .tool("get_node", json!({"id": SOURCE})));
    check!(
        j,
        source.is_error,
        "the source is named and its text is not served: `get_node` reads nodes",
    );

    // ── a question the corpus does not hold still finds something ────────────────────────
    let other = step!("retrieve, off the corpus", |c| c.tool(
        "retrieve",
        json!({"query": "will you refund me for the downtime"})
    ));
    let hits = other.value["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    check!(
        j,
        !other.is_error && !hits.is_empty() && other.value["absence"].is_null(),
        "keyword hits come back and no absence is declared: a hit is not an answer",
    );
    let said = step!("claims, asking about a refund", |c| c
        .tool("claims", json!({})));
    check!(
        j,
        said.value["claims"]
            .as_array()
            .is_some_and(|a| !a.is_empty()
                && a.len() as u64 == said.value["total"].as_u64().unwrap_or(0)
                && a.iter().all(|c| !c["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains("refund"))),
        "no claim in the corpus mentions a refund",
    );

    let stderr = step!("disconnect", |c| c.disconnect());
    check!(j, !stderr.contains("panic"), "the server ends cleanly");
}
