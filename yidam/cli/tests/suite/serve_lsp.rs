//! What `yidam serve --lsp` does with input it cannot use (#2781).
//!
//! Each test holds the real process over pipes, as an editor does, because three of the four
//! faults were in how the process ended: silently, by aborting, or with the wrong code. The unit
//! tests in `cmd/lsp.rs` drive the loop in memory and cannot see an exit.
//!
//! Every wait is bounded by [`WAIT`] and [`Editor`]'s `Drop` kills the child, so a server that
//! hangs fails its test and does not hold the suite.

use crate::common::{self, Example};

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// How long a reply or an exit may take. Generous, because the suite runs under load.
const WAIT: Duration = Duration::from_secs(60);

const NODE: &str = ".yidam/corpus/service/checkout-api.yml";

/// One `serve --lsp` child over `examples/incidents`.
struct Editor {
    example: Example,
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<Value>,
    err: Receiver<String>,
}

impl Editor {
    fn start() -> Self {
        Self::spawn(true)
    }

    /// With the read end of stderr closed, so every write the server makes to it fails.
    fn unheard() -> Self {
        Self::spawn(false)
    }

    fn spawn(heard: bool) -> Self {
        let example = Example::materialize("incidents");
        let mut child = common::yidam()
            .args(["serve", "--lsp"])
            .current_dir(example.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawning yidam serve --lsp");
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let stderr = child.stderr.take().filter(|_| heard);
        let (send, out) = channel();
        std::thread::spawn(move || messages(stdout, |m| send.send(m).is_ok()));
        let (send, err) = channel();
        std::thread::spawn(move || {
            let mut said = String::new();
            let _ = stderr.map(|mut from| from.read_to_string(&mut said));
            let _ = send.send(said);
        });
        Self {
            example,
            child,
            stdin,
            out,
            err,
        }
    }

    /// Bytes as they are. A failed write is left to the assertion that follows it: a server that
    /// has gone is what several of these tests are about.
    fn raw(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("the connection is open");
        let _ = stdin.write_all(bytes).and_then(|()| stdin.flush());
    }

    fn body(&mut self, body: &[u8]) {
        self.raw(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
        self.raw(body);
    }

    fn notify(&mut self, method: &str, params: Value) {
        let message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        self.body(message.to_string().as_bytes());
    }

    fn request(&mut self, id: i64, method: &str, params: Value) {
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.body(message.to_string().as_bytes());
    }

    fn uri(&self, rel: &str) -> String {
        let path = self.example.path().join(rel);
        let path = path.to_string_lossy().replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    }

    #[track_caller]
    fn next(&self) -> Value {
        self.out
            .recv_timeout(WAIT)
            .unwrap_or_else(|e| panic!("no message from the server: {e}"))
    }

    /// The answer to `id`, and every notification that arrived before it.
    #[track_caller]
    fn answer(&self, id: i64) -> (Value, Vec<Value>) {
        let mut before = Vec::new();
        loop {
            let message = self.next();
            if message["id"] == id && message.get("method").is_none() {
                return (message, before);
            }
            before.push(message);
        }
    }

    /// The handshake, answered with the capabilities: the session is alive and serving. Once in a
    /// session, as `initialize` is.
    #[track_caller]
    fn is_serving(&mut self) {
        let root = self.uri("");
        // The root as this test spells it: on macOS the temporary directory is behind a link, and
        // the server's own root would be the other spelling, under which no buffer is a node.
        self.request(1, "initialize", json!({"rootUri": root}));
        let (answer, _) = self.answer(1);
        assert_eq!(answer["result"]["serverInfo"]["name"], "yidam", "{answer}");
    }

    /// Wait for the process to end by itself, with stdin still open unless a test closed it.
    #[track_caller]
    fn code(&mut self) -> Option<i32> {
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the server was still running after {WAIT:?}");
    }

    #[track_caller]
    fn stderr(&self) -> String {
        self.err.recv_timeout(WAIT).expect("the server's stderr")
    }

    /// The polite end, which is exit code 0.
    #[track_caller]
    fn ends_cleanly(&mut self) {
        self.request(99, "shutdown", Value::Null);
        self.answer(99);
        self.notify("exit", Value::Null);
        assert_eq!(self.code(), Some(0));
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Hand each framed message to `each` until the stream ends or nobody is listening.
fn messages(mut from: impl BufRead, each: impl Fn(Value) -> bool) {
    loop {
        let mut length = 0;
        loop {
            let mut line = String::new();
            if from.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            match line.trim_end().strip_prefix("Content-Length:") {
                Some(n) => length = n.trim().parse().unwrap(),
                None if line.trim_end().is_empty() => break,
                None => {}
            }
        }
        let mut body = vec![0; length];
        if from.read_exact(&mut body).is_err() || !each(serde_json::from_slice(&body).unwrap()) {
            return;
        }
    }
}

// ── the four faults ──────────────────────────────────────────────────────────

/// Row one: a body that is not JSON was read as the end of input, so the session ended with
/// code 0 and nothing said. JSON-RPC 2.0 §5: the id is null where it could not be read.
#[test]
fn a_body_that_is_not_json_is_answered_and_the_session_goes_on() {
    let mut editor = Editor::start();
    for body in [&b"{not json"[..], b"", b"\"\xff\""] {
        editor.body(body);
        let refused = editor.next();
        assert_eq!(refused["error"]["code"], -32700, "{refused}");
        assert_eq!(refused.get("id"), Some(&Value::Null), "{refused}");
    }
    editor.is_serving();
    editor.ends_cleanly();
}

/// Row two: the length was allocated before it was checked, and the process aborted. Stdin stays
/// open here, so the refusal cannot be waiting for the body.
#[test]
fn a_length_over_the_limit_is_refused_and_not_allocated() {
    for length in ["99999999999999999", "67108865"] {
        let mut editor = Editor::start();
        editor.raw(format!("Content-Length: {length}\r\n\r\n").as_bytes());
        assert_eq!(editor.code(), Some(2), "Content-Length: {length}");
        let said = editor.stderr();
        assert!(said.contains(length) && said.contains("67108864"), "{said}");
        assert!(!said.contains("allocation"), "{said}");
    }
}

/// Row three: a change with no usable text emptied the buffer, and a clean node then showed five
/// findings. A range is an edit this server never offered to take, and its text is a fragment.
#[test]
fn a_change_with_no_whole_text_leaves_the_buffer_as_it_was() {
    let mut editor = Editor::start();
    editor.is_serving();
    let uri = editor.uri(NODE);
    let text = std::fs::read_to_string(editor.example.path().join(NODE)).unwrap();
    editor.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "text": text}}),
    );
    let range = json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}});
    for (id, params) in (10..).zip([
        json!({"textDocument": {"uri": uri}, "contentChanges": []}),
        json!({"textDocument": {"uri": uri}, "contentChanges": [{}]}),
        json!({"textDocument": {"uri": uri}}),
        json!({"textDocument": {"uri": uri}, "contentChanges": [{"range": range, "text": "x"}]}),
    ]) {
        editor.notify("textDocument/didChange", params.clone());
        editor.request(id, "$/yidam/barrier", json!({}));
        let (_, before) = editor.answer(id);
        let mine = findings(&before, &uri);
        assert!(mine.is_empty(), "after {params}:\n{mine:#?}");
    }

    // The same server still reports a buffer that is broken, so the silence above is a verdict.
    // Two whole texts in one message apply in order, and the last one stands.
    editor.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri}, "contentChanges": [{"text": text}, {"text": ""}]}),
    );
    editor.request(20, "$/yidam/barrier", json!({}));
    let (_, before) = editor.answer(20);
    assert!(!findings(&before, &uri).is_empty(), "{before:#?}");
    editor.ends_cleanly();
}

fn findings(messages: &[Value], uri: &str) -> Vec<Value> {
    let name = uri.rsplit('/').next().unwrap();
    messages
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics")
        .filter(|m| m["params"]["uri"].as_str().unwrap().ends_with(name))
        .flat_map(|m| m["params"]["diagnostics"].as_array().unwrap().clone())
        .collect()
}

/// Row four: LSP 3.17, *Exit Notification*, asks for 1 where no `shutdown` came first.
#[test]
fn exit_without_shutdown_is_code_one() {
    let mut editor = Editor::start();
    editor.is_serving();
    editor.notify("exit", Value::Null);
    assert_eq!(editor.code(), Some(1));
    let said = editor.stderr();
    assert!(said.contains("without `shutdown`"), "{said}");

    let mut editor = Editor::start();
    editor.is_serving();
    editor.ends_cleanly();
}

// ── the rest of the same rule ────────────────────────────────────────────────

/// A stream whose next message cannot be found ends the session, and says why.
#[test]
fn a_stream_that_cannot_be_framed_ends_with_a_reason() {
    for (sent, why) in [
        (&b"Content-Type: x\r\n\r\n{}"[..], "no `Content-Length`"),
        (b"Content-Length: many\r\n\r\n{}", "`many`"),
        (b"Content-Length: 40\r\n\r\n{}", "2 of 40"),
        (b"Content-Length: 40\r\n", "inside a header"),
    ] {
        let mut editor = Editor::start();
        editor.raw(sent);
        editor.stdin = None;
        let sent = String::from_utf8_lossy(sent);
        assert_eq!(editor.code(), Some(2), "{sent:?}");
        let said = editor.stderr();
        assert!(said.contains(why), "{sent:?}: {said}");
    }

    // A header that never ends is refused with the connection still open.
    let mut editor = Editor::start();
    editor.raw(&[b'a'; 9000]);
    assert_eq!(editor.code(), Some(2));

    // Input that ends between two messages is a client that has gone, and not a fault.
    let mut editor = Editor::start();
    editor.is_serving();
    editor.stdin = None;
    assert_eq!(editor.code(), Some(0));
}

/// JSON that is not a request is `-32600`, with its id where it has one. A reply is not a request.
#[test]
fn json_that_is_not_a_request_is_an_invalid_request() {
    let mut editor = Editor::start();
    for (body, id) in [
        ("[]", Value::Null),
        ("7", Value::Null),
        ("{}", Value::Null),
        (r#"{"id": 5}"#, json!(5)),
        (r#"{"id": "a", "method": 1}"#, json!("a")),
        (r#"{"id": {}, "method": 1}"#, Value::Null),
        (r#"{"id": [1], "method": "shutdown"}"#, Value::Null),
    ] {
        editor.body(body.as_bytes());
        let refused = editor.next();
        assert_eq!(refused["error"]["code"], -32600, "{body}: {refused}");
        assert_eq!(refused.get("id"), Some(&id), "{body}: {refused}");
    }
    editor.is_serving();
    editor.body(br#"{"jsonrpc": "2.0", "id": 3, "result": null}"#);
    editor.request(4, "$/yidam/barrier", json!({}));
    assert_eq!(editor.next()["id"], 4, "a reply is not answered");
    editor.ends_cleanly();
}

/// `null` said a method this server has never heard of had worked.
#[test]
fn an_unknown_request_is_not_found_and_an_unknown_notification_is_ignored() {
    let mut editor = Editor::start();
    editor.is_serving();
    editor.notify("$/nothing", json!({}));
    editor.request(1, "textDocument/nothing", json!({}));
    let refused = editor.next();
    assert_eq!(refused["id"], 1, "{refused}");
    assert_eq!(refused["error"]["code"], -32601, "{refused}");

    // The one extension the web editor sends, which every release of it reads as answered.
    editor.request(2, "$/yidam/barrier", json!({}));
    let barrier = editor.next();
    assert_eq!(barrier, json!({"jsonrpc": "2.0", "id": 2, "result": null}));
    editor.ends_cleanly();
}

/// The URI a debug build panics on, for these tests: `PANICS` in `cmd/lsp.rs`. It is not in a
/// release build, so against one of those they fail.
const PANICS: &str = "yidam-test:panic";

/// #2793: an escape cut short by a multi-byte character panicked, and is a URI that names no
/// node, like the one beside it.
#[test]
fn an_escape_cut_short_by_a_multi_byte_character_names_no_file() {
    let mut editor = Editor::start();
    editor.is_serving();
    for (id, uri) in [(10, "file:///%a\u{e9}"), (20, "file:///nothing-here")] {
        let at = json!({
            "textDocument": {"uri": uri, "text": ""},
            "position": {"line": 0, "character": 0},
        });
        editor.notify("textDocument/didOpen", at.clone());
        for (id, method) in [(id, "textDocument/hover"), (id + 1, "$/yidam/barrier")] {
            editor.request(id, method, at.clone());
            let (answer, before) = editor.answer(id);
            let none = json!({"jsonrpc": "2.0", "id": id, "result": null});
            assert_eq!(answer, none, "{uri}: {method}");
            assert!(
                before.iter().all(|m| m["method"] != "window/showMessage"),
                "{uri}: {before:#?}"
            );
        }
    }
    editor.ends_cleanly();
}

/// A panic answers its own request and leaves the session up, with nobody reading stderr either:
/// the server was going to say something there, and the client gets the same answer without it.
#[test]
fn a_handler_that_panics_costs_its_own_request_and_no_more() {
    for silent in [false, true] {
        let mut editor = match silent {
            false => Editor::start(),
            true => Editor::unheard(),
        };
        editor.is_serving();
        let at = |uri| {
            json!({
                "textDocument": {"uri": uri, "text": ""},
                "position": {"line": 0, "character": 0},
            })
        };
        editor.notify("textDocument/didOpen", at(PANICS));
        editor.request(2, "textDocument/hover", at(PANICS));
        let (refused, _) = editor.answer(2);
        assert_eq!(refused["error"]["code"], -32603, "{refused}");
        editor.request(3, "textDocument/hover", at("file:///nothing-here"));
        let served = json!({"jsonrpc": "2.0", "id": 3, "result": null});
        assert_eq!(editor.next(), served, "the session goes on");

        editor.raw(b"Content-Length: 99999999999999999\r\n\r\n");
        assert_eq!(editor.code(), Some(2), "stderr closed: {silent}");
    }
}

/// A change whose judging panicked has no verdict. The barrier is how the web editor learns that
/// one is in, and it shows a clean node where the barrier succeeds and nothing was published. So
/// the barrier fails until a change is judged, and an editor that sends none is told once.
#[test]
fn a_change_that_was_not_judged_is_not_reported_as_judged() {
    let mut editor = Editor::start();
    editor.is_serving();
    let bad = json!({"textDocument": {"uri": PANICS, "text": ""}});
    for (id, shown) in [(10, 1), (11, 0)] {
        editor.notify("textDocument/didOpen", bad.clone());
        editor.request(id, "$/yidam/barrier", json!({}));
        let (refused, before) = editor.answer(id);
        assert_eq!(refused["error"]["code"], -32603, "{refused}");
        assert_eq!(before.len(), shown, "{before:#?}");
        assert!(
            before.iter().all(|m| m["method"] == "window/showMessage"),
            "{before:#?}"
        );
    }

    let text = std::fs::read_to_string(editor.example.path().join(NODE)).unwrap();
    let good = json!({"textDocument": {"uri": editor.uri(NODE), "text": text}});
    editor.notify("textDocument/didOpen", good);
    editor.request(12, "$/yidam/barrier", json!({}));
    let (judged, _) = editor.answer(12);
    assert_eq!(judged, json!({"jsonrpc": "2.0", "id": 12, "result": null}));
    editor.ends_cleanly();
}

/// #2808. A baseline that does not load judges nothing either, so the barrier is refused the same
/// way and says why. A panic under that baseline is its own news, with its own reason.
#[test]
fn a_change_under_a_baseline_that_does_not_load_is_not_reported_as_judged() {
    let mut editor = Editor::start();
    let baseline = editor.example.path().join(".yidam/lint-baseline.yml");
    let before = std::fs::read(&baseline).ok();
    std::fs::write(&baseline, "not: [valid").unwrap();
    editor.is_serving();
    let node = editor.uri(NODE);
    for (id, uri, shown, why) in [
        (10, node.as_str(), 1, "lint-baseline.yml"),
        (11, node.as_str(), 0, "lint-baseline.yml"),
        (12, PANICS, 1, "stderr"),
    ] {
        let opened = json!({"textDocument": {"uri": uri, "text": ""}});
        editor.notify("textDocument/didOpen", opened);
        editor.request(id, "$/yidam/barrier", json!({}));
        let (refused, before) = editor.answer(id);
        assert_eq!(refused["error"]["code"], -32603, "{refused}");
        let said = refused["error"]["message"].as_str().unwrap();
        assert!(said.contains("not judged") && said.contains(why), "{said}");
        assert_eq!(before.len(), shown, "{before:#?}");
        assert!(
            before.iter().all(|m| m["method"] == "window/showMessage"),
            "{before:#?}"
        );
    }

    match before {
        Some(bytes) => std::fs::write(&baseline, bytes).unwrap(),
        None => std::fs::remove_file(&baseline).unwrap(),
    }
    editor.notify("textDocument/didSave", json!({}));
    editor.request(13, "$/yidam/barrier", json!({}));
    let (judged, before) = editor.answer(13);
    assert_eq!(judged, json!({"jsonrpc": "2.0", "id": 13, "result": null}));
    let mine = findings(&before, &node);
    assert!(!mine.is_empty(), "the empty buffer has findings");
    editor.ends_cleanly();
}

/// #3287: judged without its lock, a corpus reads as one with no dependencies. The editor is told
/// which format the lock is in, and no finding is published over it.
#[test]
fn a_change_beside_a_lock_in_a_later_format_is_not_reported_as_judged() {
    let mut editor = Editor::start();
    let lock = editor.example.path().join(".yidam/tonpa/tonpa.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "format_version = 2\n").unwrap();
    editor.is_serving();
    let node = editor.uri(NODE);
    let opened = json!({"textDocument": {"uri": node, "text": ""}});
    for (id, shown) in [(10, 1), (11, 0)] {
        editor.notify("textDocument/didOpen", opened.clone());
        editor.request(id, "$/yidam/barrier", json!({}));
        let (refused, before) = editor.answer(id);
        let said = refused["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains("tonpa.lock is in format 2"), "{refused}");
        assert_eq!(before.len(), shown, "{before:#?}");
    }
    std::fs::write(&lock, "format_version = 1\n").unwrap();
    editor.notify("textDocument/didSave", json!({}));
    editor.request(12, "$/yidam/barrier", json!({}));
    let (judged, before) = editor.answer(12);
    assert_eq!(judged, json!({"jsonrpc": "2.0", "id": 12, "result": null}));
    assert!(!findings(&before, &node).is_empty(), "{before:#?}");
    editor.ends_cleanly();
}

// ── the lifecycle ────────────────────────────────────────────────────────────

/// Requests of every kind: the standard's, this server's own, and one nobody has.
const REQUESTS: [&str; 5] = [
    "textDocument/hover",
    "shutdown",
    "$/yidam/barrier",
    "$/nothing",
    "textDocument/nothing",
];

impl Editor {
    /// `method` with no id, whatever it is: a notification.
    fn unanswered(&mut self, method: &str) {
        let root = self.uri("");
        self.notify(method, json!({"rootUri": root}));
    }

    /// The next message refuses `method` with `code`, so nothing was said before it either.
    #[track_caller]
    fn refuses(&mut self, id: i64, method: &str, code: i64) {
        let root = self.uri("");
        self.request(id, method, json!({"rootUri": root}));
        let refused = self.next();
        assert_eq!(refused["id"], id, "{method}: {refused}");
        assert_eq!(refused["error"]["code"], code, "{method}: {refused}");
    }

    /// Put `text` in the buffer of [`NODE`].
    fn open(&mut self, text: &str) {
        let uri = self.uri(NODE);
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "text": text}}),
        );
    }
}

/// #2794. LSP 3.17, *Server lifecycle*: before `initialize`, a request is `-32002` and a
/// notification is dropped. Dropped and not kept: the buffer is not there afterwards either.
#[test]
fn nothing_is_served_before_initialize() {
    let mut editor = Editor::start();
    editor.open("");
    // With no id it is a notification like the others, and begins nothing.
    editor.unanswered("initialize");
    editor.unanswered("initialized");
    for (id, method) in (10..).zip(REQUESTS) {
        editor.refuses(id, method, -32002);
    }
    editor.is_serving();
    editor.request(20, "$/yidam/barrier", json!({}));
    assert_eq!(editor.next()["id"], 20, "the early buffer was judged");
    editor.notify("textDocument/didSave", json!({}));
    editor.request(21, "$/yidam/barrier", json!({}));
    let (_, before) = editor.answer(21);
    let mine = findings(&before, &editor.uri(NODE));
    assert!(mine.is_empty(), "the early buffer was kept: {mine:#?}");
    editor.ends_cleanly();
}

/// A message sent straight after `initialize`, with its answer unread and no `initialized` yet, is
/// in the session. The web editor's bridge sends an edit made during the handshake this way.
#[test]
fn a_change_sent_behind_initialize_is_judged() {
    let mut editor = Editor::start();
    let root = editor.uri("");
    editor.request(1, "initialize", json!({"rootUri": root}));
    editor.open("");
    editor.request(2, "$/yidam/barrier", json!({}));
    let (answer, _) = editor.answer(1);
    assert_eq!(answer["result"]["serverInfo"]["name"], "yidam", "{answer}");
    let (barrier, before) = editor.answer(2);
    assert_eq!(barrier, json!({"jsonrpc": "2.0", "id": 2, "result": null}));
    let mine = findings(&before, &editor.uri(NODE));
    assert!(!mine.is_empty(), "{before:#?}");
    editor.ends_cleanly();
}

/// A null id is an id: JSON-RPC 2.0 §4.1 makes a notification of a message with no `id` member.
/// So it is answered, under the null it was sent with.
#[test]
fn a_request_with_a_null_id_is_answered() {
    let barrier = br#"{"jsonrpc": "2.0", "id": null, "method": "$/yidam/barrier"}"#;
    let mut editor = Editor::start();
    editor.body(barrier);
    let refused = editor.next();
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert_eq!(refused.get("id"), Some(&Value::Null), "{refused}");
    editor.is_serving();
    editor.body(barrier);
    let served = json!({"jsonrpc": "2.0", "id": null, "result": null});
    assert_eq!(editor.next(), served);
    editor.ends_cleanly();
}

/// `exit` is taken at any time. With no session there was no `shutdown`, and one that was refused
/// is not one: 1.
#[test]
fn exit_before_initialize_is_code_one() {
    let mut editor = Editor::start();
    editor.notify("exit", Value::Null);
    assert_eq!(editor.code(), Some(1));

    let mut editor = Editor::start();
    editor.refuses(1, "shutdown", -32002);
    editor.notify("exit", Value::Null);
    assert_eq!(editor.code(), Some(1));
}

/// #2794. LSP 3.17, *Shutdown Request*: a request after it is `-32600`. The web editor's
/// `initialized` can arrive after its `shutdown`, where the last page left during the handshake.
#[test]
fn nothing_is_served_after_shutdown() {
    let mut editor = Editor::start();
    editor.is_serving();
    editor.request(2, "shutdown", Value::Null);
    let shut = json!({"jsonrpc": "2.0", "id": 2, "result": null});
    assert_eq!(editor.next(), shut);
    editor.unanswered("initialized");
    editor.open("");
    for (id, method) in (10..).zip(REQUESTS.into_iter().chain(["initialize"])) {
        editor.refuses(id, method, -32600);
    }
    editor.notify("exit", Value::Null);
    assert_eq!(editor.code(), Some(0));
}

/// A second `initialize` would start the server over and lose what it has published, and a
/// finding fixed after that would stay on screen. LSP 3.17: it "may only be sent once".
#[test]
fn a_second_initialize_is_refused_and_the_session_is_kept() {
    let mut editor = Editor::start();
    editor.is_serving();
    let uri = editor.uri(NODE);
    editor.open("");
    editor.request(2, "$/yidam/barrier", json!({}));
    let (_, before) = editor.answer(2);
    assert!(!findings(&before, &uri).is_empty(), "{before:#?}");

    editor.refuses(3, "initialize", -32600);

    let text = std::fs::read_to_string(editor.example.path().join(NODE)).unwrap();
    editor.open(&text);
    editor.request(4, "$/yidam/barrier", json!({}));
    let (_, before) = editor.answer(4);
    let name = NODE.rsplit('/').next().unwrap();
    let cleared = before
        .iter()
        .filter(|m| {
            m["params"]["uri"]
                .as_str()
                .is_some_and(|u| u.ends_with(name))
        })
        .collect::<Vec<_>>();
    assert_eq!(cleared.len(), 1, "the finding is cleared: {before:#?}");
    assert_eq!(cleared[0]["params"]["diagnostics"], json!([]));
    editor.ends_cleanly();
}

/// #2794. JSON-RPC 2.0 §4.1: a message with no id is not answered. It was, under a null id.
/// Nor does it do anything, so a `shutdown` with no id leaves `exit` its code 1.
#[test]
fn a_request_with_no_id_is_neither_answered_nor_acted_on() {
    let mut editor = Editor::start();
    editor.is_serving();
    for method in REQUESTS
        .into_iter()
        .chain(["initialize", "textDocument/rename"])
    {
        editor.unanswered(method);
    }
    editor.request(2, "$/yidam/barrier", json!({}));
    let served = json!({"jsonrpc": "2.0", "id": 2, "result": null});
    assert_eq!(editor.next(), served);
    editor.notify("exit", Value::Null);
    assert_eq!(editor.code(), Some(1));
}

/// The other way round: a notification sent with an id asks for an answer, and got none. It is a
/// request for a method there is none of. `exit` alone is taken in either form.
#[test]
fn a_notification_with_an_id_is_an_unknown_request() {
    let mut editor = Editor::start();
    editor.is_serving();
    let uri = editor.uri(NODE);
    let empty = json!({"textDocument": {"uri": uri, "text": ""}});
    editor.request(2, "textDocument/didOpen", empty);
    let refused = editor.next();
    assert_eq!(refused["id"], 2, "{refused}");
    assert_eq!(refused["error"]["code"], -32601, "{refused}");
    editor.request(3, "shutdown", Value::Null);
    editor.answer(3);
    editor.request(4, "exit", Value::Null);
    assert_eq!(editor.code(), Some(0));
}
