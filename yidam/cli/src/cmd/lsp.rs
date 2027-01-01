//! `yidam serve --lsp` — the checks and the graph, spoken over LSP.
//!
//! # Why this exists when a VS Code extension already does most of it
//!
//! Two reasons, and the second is the larger one.
//!
//! **Rename.** `textDocument/rename` is [`crate::cmd::rename`]'s natural trigger: F2 on a
//! node, every inbound `target:` rewritten in one transaction, refused outright if anything
//! would dangle. That is a judgement, and RFC-0016 puts judgements on this side of the
//! process boundary.
//!
//! **Neovim and Helix.** `yidam schema --settings` has named them as targets since before any
//! editor surface existed. They have no extension and are not going to get one; over LSP they
//! get diagnostics, navigation, and rename without anybody writing a line for them.
//!
//! # Live, not on-save
//!
//! The checks read the working tree, which is right for a gate and wrong for an editor: the
//! file you are typing into is the one whose findings you want, and it is the one on disk
//! that is stale. [`Overlay`] closes that — every check reads through it without knowing it
//! exists, so the diagnostics are about the buffer and are still computed by the same
//! functions `yidam lint` runs.
//!
//! # Not gated behind `index`
//!
//! An LSP that required the ML stack would be one nobody could install, so this one never
//! did. `serve --mcp` has since joined it in the light default — only the *semantic*
//! retrieval path inside it still needs fastembed and an ONNX runtime. Neither transport is
//! gated any more; see `cmd::serve::vector`.

use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, Read, Write};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use super::graph::{graph_data, GraphReport};
use super::lint::model::FixEdit;
use super::lint::{fix, run_checks_with, Options};
use super::rename;
use super::rename_questions;
use crate::corpus::Overlay;
use crate::paths::yidam_corpus_dir;

/// LSP `DiagnosticSeverity`.
const ERROR: u8 = 1;
const WARNING: u8 = 2;
const INFORMATION: u8 = 3;
const HINT: u8 = 4;

struct Server {
    root: PathBuf,
    corpus: PathBuf,
    overlay: Overlay,
    /// Open buffers by URI. The overlay is keyed by path; this keeps the reverse.
    docs: HashMap<String, String>,
    /// URIs we last published diagnostics for, so they can be cleared when they go clean.
    /// Without it a finding that is fixed stays on screen until the client is restarted.
    published: HashSet<String>,
    graph: Option<GraphReport>,
    /// The last error shown for the baseline or the lock, so a broken one is said once and not on
    /// every keystroke.
    unread_error: Option<String>,
    /// The findings of the last [`Server::publish`] that carry a repair. An editor asks for
    /// code actions every time the cursor moves, so the answer is read from here and never
    /// from another lint.
    fixable: Vec<Fixable>,
    /// Why the last change was not judged, so what the client was last told is not about the
    /// text it holds. Set to [`PANICKED`] before a change is applied, and settled by
    /// [`Server::judge`]: a panic between the two leaves it set (#2781).
    unjudged: Option<String>,
    /// `initialize` was answered. Until it is, nothing else is.
    initialized: bool,
    shutdown: bool,
}

/// Why a change was not judged, where nothing got as far as saying so.
const PANICKED: &str = "see the server's stderr";

/// The code and the message a request is refused with.
type Refusal = (i32, String);

/// A published finding and the repair its check attached, which is the one `lint --fix` makes.
struct Fixable {
    /// The file the diagnostic is on, and its 1-based line.
    path: PathBuf,
    line: usize,
    /// As it was published, so a client can match the two.
    diagnostic: Value,
    check: &'static str,
    fix: Vec<FixEdit>,
}

// ── uris ─────────────────────────────────────────────────────────────────────

/// `file:///a/b%20c.yml` → `/a/b c.yml`.
///
/// Hand-rolled rather than a `url` dependency: the only scheme an editor sends here is `file:`.
///
/// **A percent-escape is a byte, not a character.** This used to push each decoded byte
/// straight into a `String` as a `char`, which is Latin-1 and not UTF-8 — so an editor opening
/// a corpus under `/Users/josé/` sent `%C3%A9` and got back `Ã©`, a path that does not exist.
/// The same line mangled *un*escaped input for the same reason: every byte of a raw multi-byte
/// character became its own `char`. So escapes and literal bytes both accumulate into a byte
/// buffer and the whole thing is decoded once, at the end.
///
/// Invalid UTF-8 yields `None` rather than a lossy path. A `file:` URI is required to be
/// UTF-8, every caller already handles `None`, and the alternative is what this function used
/// to do: hand back a plausible path naming a different file.
///
/// **A `%` with no two hex digits after it is a literal `%`.** The digits are read as bytes: a
/// slice of the text there can end inside a character, and it panicked on one (#2793).
pub(crate) fn uri_to_path(uri: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    assert_ne!(uri, PANICS, "a panic a test asked for");
    let rest = uri.strip_prefix("file://")?;
    // A network share, `file://host/share/a`: only Windows has a path for it.
    let share = match cfg!(windows) && !rest.starts_with('/') {
        true => format!("//{rest}"),
        false => String::new(),
    };
    let rest = if share.is_empty() { rest } else { &share };
    let mut out: Vec<u8> = Vec::with_capacity(rest.len());
    let mut left = rest.as_bytes();
    while let [first, after @ ..] = left {
        let (byte, after) = match crate::paths::escaped_byte(after) {
            Some(byte) if *first == b'%' => (byte, &after[2..]),
            _ => (*first, after),
        };
        out.push(byte);
        left = after;
    }
    let decoded = String::from_utf8(out).ok()?;
    Some(PathBuf::from(crate::paths::from_url_path(&decoded)))
}

/// The URI that panics [`uri_to_path`] in a debug build, and names no file in a release.
///
/// `tests/suite/serve_lsp.rs` holds the real process to what a panic costs (#2781), so it needs
/// one it can cause. A defect it borrows is gone once that is fixed, as #2793 was.
#[cfg(debug_assertions)]
const PANICS: &str = "yidam-test:panic";

/// `/a/b c.yml` → `file:///a/b%20c.yml`.
///
/// **Escapes everything outside RFC 3986's unreserved set**, byte by byte, keeping `/` as the
/// separator. It used to escape a space and nothing else, which left `#` to truncate the URI at
/// a fragment, `%` to be read as an escape that is not one, and `?` to open a query — each of
/// which produces a URI naming some other file, or no file, without erroring.
///
/// A Windows path takes the form an editor sends, `file:///C%3A/a`.
///
/// Byte-wise rather than char-wise so a multi-byte character is emitted as the sequence
/// [`uri_to_path`] reads back. The two are inverses, and
/// `a_path_survives_the_round_trip` is what holds them to it.
pub(crate) fn path_to_uri(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::from("file://");
    for byte in crate::paths::to_url_path(path).as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(*byte as char);
            }
            other => {
                out.push('%');
                out.push(HEX[(other >> 4) as usize] as char);
                out.push(HEX[(other & 0x0F) as usize] as char);
            }
        }
    }
    out
}

// ── framing ──────────────────────────────────────────────────────────────────

/// The longest body this server reads: 64 MiB. A buffer arrives whole on every change, so this
/// has to hold the largest file a person edits, and it is far past that. It is checked before
/// anything is allocated: a length is a claim, and one of 99999999999999999 aborted the process
/// (#2781).
const MAX_BODY: u64 = 64 * 1024 * 1024;

/// The longest header block. A real one is under a hundred bytes.
const MAX_HEADER: u64 = 8 * 1024;

/// Read one `Content-Length`-framed body, or `None` where the input ends between two messages.
///
/// LSP frames differ from the MCP stdio transport's line-delimited JSON, which is why this
/// is not shared with `serve/mod.rs`: same idea, different wire.
///
/// An error is a stream whose next message cannot be found, so there is nothing to read on to.
/// A body that is not JSON is not one: its end is known, and [`run`] answers it.
fn read_frame<R: BufRead>(input: &mut R) -> Result<Option<Vec<u8>>, String> {
    let mut length: Option<u64> = None;
    let mut header = input.by_ref().take(MAX_HEADER);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = header
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("reading a header: {e}"))?;
        if !line.ends_with(b"\n") {
            return match header.limit() {
                0 => Err(format!("a header block over {MAX_HEADER} bytes")),
                MAX_HEADER if read == 0 => Ok(None),
                _ => Err("the input ended inside a header".to_string()),
            };
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        if text.is_empty() {
            break;
        }
        // Header names are HTTP's, so their case does not matter.
        match text.split_once(':') {
            Some((name, value)) if name.eq_ignore_ascii_case("Content-Length") => {
                let value = value.trim();
                length = Some(value.parse().map_err(|_| {
                    format!("`{value}` is not a `Content-Length` this server can read")
                })?);
            }
            _ => {}
        }
    }
    let length = length.ok_or("a header block with no `Content-Length`")?;
    if length > MAX_BODY {
        return Err(format!(
            "a message of {length} bytes, and the limit is {MAX_BODY}"
        ));
    }
    let mut body = Vec::new();
    let read = input
        .by_ref()
        .take(length)
        .read_to_end(&mut body)
        .map_err(|e| format!("reading a message: {e}"))?;
    if (read as u64) < length {
        return Err(format!(
            "the input ended after {read} of {length} bytes of a message"
        ));
    }
    Ok(Some(body))
}

pub(crate) fn frame(value: &Value) -> String {
    let body = serde_json::to_string(value).unwrap_or_default();
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Answer `id` with a result.
fn reply(out: &mut dyn Write, id: &Value, result: &Value) {
    let _ = write!(
        out,
        "{}",
        frame(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
    );
    let _ = out.flush();
}

/// Answer `id` with an error.
fn refuse(out: &mut dyn Write, id: &Value, code: i32, message: &str) {
    let _ = write!(
        out,
        "{}",
        frame(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": code, "message": message},
        }))
    );
    let _ = out.flush();
}

/// Put `message` in front of the person at the editor.
fn show_error(out: &mut dyn Write, message: &str) {
    let _ = write!(
        out,
        "{}",
        frame(&json!({
            "jsonrpc": "2.0",
            "method": "window/showMessage",
            // MessageType.Error, which is not a diagnostic severity.
            "params": {"type": 1, "message": message},
        }))
    );
    let _ = out.flush();
}

/// One line on stderr. A client that closed its end of it loses the line and nothing else, which
/// is why this is not `eprintln!`: that panics.
fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "yidam serve --lsp: {line}");
}

/// The id to refuse `message` under where it is not a JSON-RPC request or notification, or none
/// where it is one. JSON-RPC 2.0 §4 allows an id that is a string, a number or null, and §5 asks
/// for null where it could not be read.
fn not_a_request(message: &Value) -> Option<Value> {
    let id = &message["id"];
    let readable = id.is_string() || id.is_number() || id.is_null();
    match message["method"].is_string() && readable {
        true => None,
        false if readable => Some(id.clone()),
        false => Some(Value::Null),
    }
}

/// The whole text a `didOpen` or `didChange` leaves a buffer with, or none where it names none.
///
/// Full sync only: the capability declares it, so a client owes the whole text. A change with a
/// `range` is a fragment, and taking it for the buffer is the same damage as taking a missing
/// text for an empty one (#2781). Changes apply in order, so the last whole text stands.
fn whole_text<'m>(method: &str, params: &'m Value) -> Option<&'m str> {
    if method == "textDocument/didOpen" {
        return params["textDocument"]["text"].as_str();
    }
    let changes = params["contentChanges"].as_array()?;
    changes
        .iter()
        .rev()
        .filter(|c| c["range"].is_null())
        .find_map(|c| c["text"].as_str())
}

// ── mapping ──────────────────────────────────────────────────────────────────

/// RFC-0016's severity table, in one place.
///
/// **Baseline membership outranks severity in both directions.** `yidam lint` does not ask
/// *is the corpus clean?* — it asks *did this change make it less clean?* — so inherited debt
/// is a Hint however severe the finding is, and a fresh `info` is still only Information.
///
/// The severity this takes is the **violation's**, which is not always its check's: a
/// property a class declared `required: true` and a finding that has outlived
/// `escalate_after` both raise one past the level its check is declared at. Callers pass
/// `violation.severity`; `Check::severity_of` is what computed it.
///
/// The VS Code extension carries the same table in TypeScript for its own providers, because
/// the alternative is an editor that cannot render a diagnostic without a subprocess per
/// keystroke. Two transcriptions of four rows, both pinned to
/// `yidam/sdks/parity/fixtures/diagnostic_severity/` — each was previously pinned only by
/// its own hand-written expectations, which leaves the two free to be independently right
/// about different tables.
pub(crate) fn severity_of(severity: &str, in_baseline: bool) -> u8 {
    if in_baseline {
        return HINT;
    }
    match severity {
        "error" => ERROR,
        "warn" => WARNING,
        _ => INFORMATION,
    }
}

/// A whole-line range, 0-based, from a 1-based line number.
fn line_range(line: usize) -> Value {
    let line = line.saturating_sub(1);
    json!({
        "start": {"line": line, "character": 0},
        "end": {"line": line, "character": 0},
    })
}

impl Server {
    fn new(root: PathBuf) -> Self {
        let corpus = yidam_corpus_dir(&root);
        Self {
            root,
            corpus,
            overlay: Overlay::default(),
            docs: HashMap::new(),
            published: HashSet::new(),
            graph: None,
            unread_error: None,
            fixable: Vec::new(),
            unjudged: None,
            initialized: false,
            shutdown: false,
        }
    }

    fn text_of(&self, uri: &str) -> String {
        self.docs.get(uri).cloned().unwrap_or_default()
    }

    /// Corpus-relative id of a URI, or none when it is outside the corpus.
    fn node_id(&self, uri: &str) -> Option<String> {
        let path = uri_to_path(uri)?;
        let rel = path.strip_prefix(&self.corpus).ok()?;
        Some(crate::corpus::NodePath::under_corpus(&crate::paths::slash(rel)).into_string())
    }

    #[expect(
        clippy::expect_used,
        reason = "the `if` above stores `Some` when it was `None`, and the borrow returned by this method cannot be had without it; a `?` would need an `Option` return that no caller could meaningfully handle"
    )]
    fn graph(&mut self) -> &GraphReport {
        if self.graph.is_none() {
            self.graph = Some(graph_data(&crate::corpus::Corpus::open(&self.root)));
        }
        self.graph.as_ref().expect("just built")
    }

    /// The `target:` value under a cursor, resolved to a corpus id, with its columns.
    fn target_at(
        &self,
        uri: &str,
        line: usize,
        character: usize,
    ) -> Option<(String, usize, usize)> {
        let id = self.node_id(uri)?;
        let text = self.text_of(uri);
        // A record's words are not the node's edges (#2374). The tool writes a `detail` on one
        // line behind its key, which this never read; a block scalar written by hand can put
        // `target:` at the head of a line.
        let text = crate::findings::mask(&text);
        let line_text = text.lines().nth(line)?;
        // A flow list can hold several targets on one line, so the cursor picks.
        let (start, end, value) = rename::targets_on(line_text)
            .into_iter()
            .map(|(start, end, value)| {
                let (start, end) = columns(line_text, start, end);
                (start, end, value)
            })
            .find(|(start, end, _)| (*start..=*end).contains(&character))?;
        let resolved = crate::paths::slash(&crate::corpus::resolve_target(Path::new(&id), &value));
        (!resolved.is_empty()).then_some((resolved, start, end))
    }

    /// Publish on what the last change left, with nothing kept from before it.
    fn judge(&mut self, out: &mut dyn Write) {
        self.graph = None;
        self.unjudged = self.publish(out).err();
    }

    /// Run every check through the overlay and publish, clearing what has gone clean. An error
    /// is why nothing was published.
    fn publish(&mut self, out: &mut dyn Write) -> Result<(), String> {
        // Emptied first, so a baseline that does not parse leaves nothing to offer: `lint --fix`
        // refuses to run under one.
        self.fixable.clear();
        let checks = run_checks_with(&self.root, &Options::default(), &self.overlay);
        // A baseline that does not parse fails `yidam lint`, so it is said here rather than
        // read as an empty one, which would mark every inherited finding a regression. The
        // diagnostics already on screen stay until the baseline reads again (#1613). A lock in a
        // later format is said the same way: the checks above read it as no dependencies (#3287).
        let report = crate::deps::refuse_later_lock(&self.root)
            .and_then(|()| super::lint::build_report(&self.root, &checks));
        let report = match report {
            Ok(report) => {
                self.unread_error = None;
                report
            }
            Err(e) => {
                let why = format!("{e:#}");
                let message = format!("yidam: {why}");
                if self.unread_error.as_deref() != Some(message.as_str()) {
                    show_error(out, &message);
                    self.unread_error = Some(message);
                }
                return Err(why);
            }
        };

        // The checks degrade where one of these files does not load, and `lint --fix` refuses. A
        // broken authorship manifest is the case that matters: its regions would be unguarded.
        let config = crate::config::Config::at(&self.root);
        let fixes = super::lint::refuse_unloadable(&self.root, &config).is_ok();

        let mut by_uri: HashMap<String, Vec<Value>> = HashMap::new();
        // `build_report` keeps the checks and their findings in order, so the two run together.
        for (check, ran) in report.checks.iter().zip(&checks) {
            for (v, found) in check.violations.iter().zip(&ran.violations) {
                // `node` is repo-relative, and for three checks it carries `:line`.
                let path_part = v.node.rsplit_once(':').map_or(v.node.as_str(), |(p, _)| p);
                let path = self.root.join(path_part);
                let line = v.span.map(|s| s.line).unwrap_or(1);
                let diagnostic = json!({
                    "range": line_range(line),
                    // The *violation's* severity, never the check's. `Check::severity_of`
                    // has already run — `v.severity` is what it returned — and a finding
                    // raised past its check's level by a `required: true` property or by
                    // residence time is exactly the finding that gates. Reading
                    // `check.severity` here published a Warning for something failing CI —
                    // `missing-property` is declared `warn`, and the one omission it raises
                    // to `error` is the one the ontology wrote a contract about.
                    "severity": severity_of(v.severity, v.in_baseline),
                    "code": check.id,
                    "source": if v.in_baseline { "yidam (baseline)" } else { "yidam" },
                    "message": format!("{}\n\n{}", v.detail, check.rationale),
                });
                by_uri
                    .entry(path_to_uri(&path))
                    .or_default()
                    .push(diagnostic.clone());
                if fixes && !found.fix.is_empty() {
                    self.fixable.push(Fixable {
                        path,
                        line,
                        diagnostic,
                        check: check.id,
                        fix: found.fix.clone(),
                    });
                }
            }
        }

        // Clear what was published before and no longer has findings. A finding that stays
        // on screen after it is fixed is worse than one that never appeared.
        for uri in self.published.clone() {
            by_uri.entry(uri).or_default();
        }
        self.published = by_uri.keys().cloned().collect();
        for (uri, diagnostics) in by_uri {
            let _ = write!(
                out,
                "{}",
                frame(&json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": {"uri": uri, "diagnostics": diagnostics},
                }))
            );
        }
        let _ = out.flush();
        Ok(())
    }

    /// Act on one message, and say whether the session goes on.
    ///
    /// A message with an `id` is a request and is answered; one without is a notification and
    /// never is (JSON-RPC 2.0 §4.1). A method is one or the other, so a request method sent with
    /// no id is a notification nobody defined, and is ignored: `shutdown` with no id shuts
    /// nothing down. `exit` is the exception. It ends the session at any time and in either
    /// form, because a server that will not stop is worse than a client that is out of order.
    fn handle(&mut self, message: &Value, out: &mut dyn Write) -> bool {
        let method = message["method"].as_str().unwrap_or("");
        let params = &message["params"];
        match message.get("id") {
            _ if method == "exit" => return false,
            Some(id) => {
                let answer = match self.untimely(method) {
                    Some(refusal) => Err(refusal),
                    None => self.answer(method, params),
                };
                match answer {
                    Ok(result) => reply(out, id, &result),
                    Err((code, why)) => refuse(out, id, code, &why),
                }
            }
            // LSP 3.17 drops one that comes before `initialize`, and allows a client none but
            // `exit` after `shutdown`.
            None if self.initialized && !self.shutdown => self.notice(method, params, out),
            None => {}
        }
        true
    }

    /// Why a request cannot be answered at this point in the session, whatever it asks. LSP 3.17,
    /// *Server lifecycle*. The `$/` methods are not excepted: a barrier before `initialize` or
    /// after `shutdown` has no judged change to speak for (#2794).
    fn untimely(&self, method: &str) -> Option<Refusal> {
        let (code, why) = match (method, self.initialized) {
            _ if self.shutdown => (-32600, "the server was shut down, and takes only `exit`"),
            ("initialize", true) => (-32600, "the server is already initialized"),
            ("initialize", false) | (_, true) => return None,
            (_, false) => (
                -32002,
                "the server is not initialized: send `initialize` first",
            ),
        };
        Some((code, why.to_string()))
    }

    /// The result of a request that came in time.
    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, Refusal> {
        Ok(match method {
            "initialize" => {
                if let Some(root) = params["rootUri"].as_str().and_then(uri_to_path) {
                    // The client's workspace wins over the cwd: an editor opened elsewhere
                    // still means the folder it was pointed at.
                    if root.join(".yidam").is_dir() {
                        *self = Self::new(root);
                    }
                }
                // Here, and not at `initialized`: the web editor's bridge can send a change and
                // its barrier straight after this request, before it has read the answer.
                self.initialized = true;
                self.capabilities()
            }
            "shutdown" => {
                self.shutdown = true;
                Value::Null
            }
            "textDocument/definition" => self.definition(params),
            "textDocument/hover" => self.hover(params),
            "textDocument/references" => self.references(params),
            "textDocument/completion" => self.completion(params),
            "textDocument/codeAction" => self.code_actions(params),
            "textDocument/prepareRename" => self.prepare_rename(params),
            // A refusal is an error, not an empty edit: an editor that showed "renamed" and
            // changed nothing would be the worst outcome available.
            "textDocument/rename" => self.rename(params).map_err(|why| (-32803, why))?,
            // The web editor's marker (#607), sent after a change to learn that the change has
            // been judged. `null` says it has, and that editor then shows what was published, or
            // a clean node where nothing was. So where judging panicked, or the baseline did not
            // load (#2808), this is an error, which it reports as no verdict.
            "$/yidam/barrier" => match &self.unjudged {
                Some(why) => {
                    return Err((-32603, format!("the last change was not judged: {why}")));
                }
                None => Value::Null,
            },
            _ => return Err((-32601, format!("method not found: {method}"))),
        })
    }

    /// Act on a notification. One this server does not know is ignored, and so is `initialized`,
    /// which it does not wait for: a request is answered as soon as `initialize` has been.
    fn notice(&mut self, method: &str, params: &Value, out: &mut dyn Write) {
        match method {
            "textDocument/didOpen" | "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                // Nothing to judge, so the buffer and the verdict on it stay as they were. A
                // notification has no reply to say so in.
                let Some(text) = whole_text(method, params).map(str::to_string) else {
                    say(&format!(
                        "ignored a `{method}` with no whole text for `{uri}`"
                    ));
                    return;
                };
                self.unjudged = Some(PANICKED.to_string());
                if let Some(path) = uri_to_path(&uri) {
                    self.overlay.set(path, text.clone());
                }
                self.docs.insert(uri, text);
                self.judge(out);
            }
            "textDocument/didSave" => {
                self.unjudged = Some(PANICKED.to_string());
                self.judge(out);
            }
            "textDocument/didClose" => {
                let uri = params["textDocument"]["uri"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                self.unjudged = Some(PANICKED.to_string());
                if let Some(path) = uri_to_path(&uri) {
                    self.overlay.clear(&path);
                }
                self.docs.remove(&uri);
                self.judge(out);
            }
            _ => {}
        }
    }

    fn capabilities(&self) -> Value {
        json!({
            "capabilities": {
                // 1 = full. See the didChange arm for why not 2.
                "textDocumentSync": {"openClose": true, "change": 1, "save": true},
                "definitionProvider": true,
                "referencesProvider": true,
                "hoverProvider": true,
                "renameProvider": {"prepareProvider": true},
                "codeActionProvider": {"codeActionKinds": [QUICKFIX]},
                // The extension's three, so a list opens where it opens there.
                "completionProvider": {"triggerCharacters": [" ", "/", "."]},
                // What this server does beyond the standard, declared where the standard
                // says to declare it, so a client can read it rather than guess from a
                // version number.
                //
                // `unsavedInstances`: a buffer for a file not yet on disk is linted as a
                // node (`Overlay::unsaved_instances`, #607). Before it, an unsaved buffer got
                // no diagnostics at all — indistinguishable, from the client's side, from a
                // clean one. The web editor's node form is a buffer that is never saved, so
                // it reads this before promising a verdict, and says so when it is absent.
                "experimental": {"yidam": {"unsavedInstances": true}},
            },
            "serverInfo": {"name": "yidam", "version": env!("CARGO_PKG_VERSION")},
        })
    }

    fn position(params: &Value) -> (String, usize, usize) {
        (
            params["textDocument"]["uri"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            params["position"]["line"].as_u64().unwrap_or(0) as usize,
            params["position"]["character"].as_u64().unwrap_or(0) as usize,
        )
    }

    /// Offered without an existence check, exactly as the extension does it.
    ///
    /// `exists` is the gate's answer. A second one here could disagree with `lint` about
    /// which edges are broken, and an editor that quietly declined to jump would be the
    /// least informative way to say so.
    fn definition(&mut self, params: &Value) -> Value {
        let (uri, line, character) = Self::position(params);
        let Some((target, _, _)) = self.target_at(&uri, line, character) else {
            return Value::Null;
        };
        json!({
            "uri": path_to_uri(&self.corpus.join(target)),
            "range": line_range(1),
        })
    }

    fn hover(&mut self, params: &Value) -> Value {
        let (uri, line, character) = Self::position(params);
        let Some((target, start, end)) = self.target_at(&uri, line, character) else {
            return Value::Null;
        };
        let graph = self.graph();
        let Some(node) = graph.nodes.iter().find(|n| n.node == target) else {
            return Value::Null;
        };
        let inbound = graph
            .nodes
            .iter()
            .flat_map(|n| n.links.iter())
            .filter(|l| l.resolved == target)
            .count();
        let text = format!(
            "**{}** — `{}` · {} out · {inbound} in\n\n{}",
            if node.label.is_empty() {
                &node.node
            } else {
                &node.label
            },
            node.class,
            node.links.len(),
            node.description
        );
        json!({
            "contents": {"kind": "markdown", "value": text},
            "range": {
                "start": {"line": line, "character": start},
                "end": {"line": line, "character": end},
            },
        })
    }

    /// Inbound edges — to the target under the cursor, or to the file itself.
    fn references(&mut self, params: &Value) -> Value {
        let (uri, line, character) = Self::position(params);
        let subject = match self.target_at(&uri, line, character) {
            Some((target, _, _)) => Some(target),
            None => self.node_id(&uri),
        };
        let Some(subject) = subject else {
            return json!([]);
        };
        let corpus = self.corpus.clone();
        let graph = self.graph();
        let mut out = Vec::new();
        for n in &graph.nodes {
            for l in &n.links {
                if l.resolved != subject {
                    continue;
                }
                let path = corpus.join(&n.node);
                // Through the mask: a record above `links:` whose `detail` names the path
                // was the first line holding it, and the reference landed on the record (#2374).
                let line = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| {
                        crate::findings::mask(&t)
                            .lines()
                            .position(|x| x.contains(&l.target))
                    })
                    .map(|i| i + 1)
                    .unwrap_or(1);
                out.push(json!({"uri": path_to_uri(&path), "range": line_range(line)}));
            }
        }
        Value::Array(out)
    }

    /// A quick fix for each repairable finding on the lines asked about.
    ///
    /// The repairs are the ones `yidam lint --fix` makes, the ones it withholds left out. The
    /// client applies the edit; nothing here writes. A finding the baseline accepts is offered
    /// its repair too, as `--fix` repairs it.
    fn code_actions(&self, params: &Value) -> Value {
        let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
        let Some(asked) = uri_to_path(uri) else {
            return json!([]);
        };
        if !wants_quickfix(&params["context"]["only"]) {
            return json!([]);
        }
        let lines = asked_lines(&params["range"]);
        // The diagnostic is a guess at one line, so the line the edit is on counts as well.
        let here = |f: &Fixable| {
            (f.path == asked && lines.contains(&f.line))
                || f.fix
                    .iter()
                    .any(|e| self.root.join(&e.path) == asked && lines.contains(&e.line))
        };
        self.fixable
            .iter()
            .filter(|f| here(f))
            .filter_map(|f| self.quickfix(f))
            .collect()
    }

    /// One repair as a code action, or none where the text no longer holds what it replaces.
    fn quickfix(&self, f: &Fixable) -> Option<Value> {
        let edits = fix::offered(&self.root, &self.overlay, &f.fix)?;
        let mut said: Vec<String> = Vec::new();
        let mut changes: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
        for e in &edits {
            let path = self.root.join(&e.path);
            let text = self.overlay.try_read(&path)?;
            let at = e.offset_in(&text)?;
            let (start, end) = columns(&text[at.start - e.start..], e.start, e.end);
            changes.entry(path).or_default().push(json!({
                "range": {
                    "start": {"line": e.line - 1, "character": start},
                    "end": {"line": e.line - 1, "character": end},
                },
                "newText": e.replacement,
            }));
            said.push(format!("`{}` → `{}`", e.found, e.replacement));
        }
        let changes: Vec<Value> = changes
            .into_iter()
            .map(|(path, edits)| {
                json!({
                    "textDocument": {"uri": path_to_uri(&path), "version": null},
                    "edits": edits,
                })
            })
            .collect();
        Some(json!({
            "title": format!("Fix {}: {}", f.check, said.join(", ")),
            "kind": QUICKFIX,
            "diagnostics": [f.diagnostic],
            "edit": {"documentChanges": changes},
        }))
    }

    /// F2 is offered on a corpus node and nowhere else, with its stem pre-filled.
    fn prepare_rename(&mut self, params: &Value) -> Value {
        let (uri, _, _) = Self::position(params);
        let Some(id) = self.node_id(&uri) else {
            return Value::Null;
        };
        // Instance only. A `<class>.ont.yml` is a class definition, and renaming one without
        // its directory breaks every instance in the class — see `rename::plan`.
        if !self.corpus.join(&id).is_file() || !id.contains('/') || id.ends_with(".ont.yml") {
            return Value::Null;
        }
        let stem = Path::new(&id)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        json!({"range": line_range(1), "placeholder": stem})
    }

    /// The whole rename as one `WorkspaceEdit`, refused outright if anything would dangle.
    ///
    /// The client applies it, which is what keeps undo working — and what keeps the server
    /// from writing to a tree the editor has unsaved changes in.
    fn rename(&mut self, params: &Value) -> Result<Value, String> {
        let (uri, _, _) = Self::position(params);
        let new_name = params["newName"].as_str().unwrap_or("").trim();
        let id = self.node_id(&uri).ok_or("not a corpus node")?;
        let class = Path::new(&id)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        // A bare stem stays in its class; a `class/name` moves between them.
        let target = match new_name.contains('/') {
            true => new_name.to_string(),
            false => format!("{class}/{new_name}"),
        };

        let plan = rename::plan(&self.root, &self.corpus, &id, &target);
        if !plan.blocked.is_empty() {
            return Err(plan.blocked.join("; "));
        }

        let old_path = self.corpus.join(&plan.from);
        let new_path = self.corpus.join(&plan.to);
        let mut changes: HashMap<String, Vec<Value>> = HashMap::new();
        // The mover's own edits, which `plan` reports under its new name. That file does not
        // exist until the move is applied, so its text is read at the old name — the move does
        // not change it — and the edits go after the move (#1193). Read at the new name, every
        // one of them came back empty and was dropped, and a cross-class rename left each of
        // the node's relative links pointing one directory wrong.
        let mut mover: Vec<Value> = vec![];
        let mut placed: HashSet<(PathBuf, usize, usize)> = HashSet::new();
        for e in &plan.edits {
            let path = self.root.join(&e.file);
            let moving = path == new_path;
            let text = self.overlay.read(if moving { &old_path } else { &path });
            // The span the planner read, not the first text that matches it: a flow mapping can
            // hold the path twice on a line, and each edit takes its own. A line the buffer no
            // longer has is a refusal, for the reason `apply_edits` gives.
            let line_text = text.lines().nth(e.line - 1).unwrap_or_default();
            // The question set and the goal set name a node by id, under keys of their own (#2670).
            let written = match rename_questions::set_at(&e.file) {
                Some(set) => set
                    .citations(&text)
                    .into_iter()
                    .filter(|c| c.line == e.line)
                    .map(|c| (c.start, c.end, c.id))
                    .collect(),
                None => rename::targets_on(line_text),
            };
            let found = written
                .into_iter()
                .find(|(at, _, v)| *v == e.from && placed.insert((path.clone(), e.line, *at)));
            let Some((at, till, _)) = found else {
                return Err(rename::unplaced(e));
            };
            let (start, end) = columns(line_text, at, till);
            let edit = json!({
                "range": {
                    "start": {"line": e.line - 1, "character": start},
                    "end": {"line": e.line - 1, "character": end},
                },
                "newText": e.to,
            });
            match moving {
                true => mover.push(edit),
                false => changes.entry(path_to_uri(&path)).or_default().push(edit),
            }
        }

        // `documentChanges` rather than `changes`: only the former can carry the file
        // rename, and a rename whose edits landed without the move would be exactly the
        // broken state the gate forbids.
        let mut document_changes: Vec<Value> = changes
            .into_iter()
            .map(|(uri, edits)| json!({"textDocument": {"uri": uri, "version": null}, "edits": edits}))
            .collect();
        document_changes.push(json!({
            "kind": "rename",
            "oldUri": path_to_uri(&old_path),
            "newUri": path_to_uri(&new_path),
        }));
        // After the move, because it edits the file at its new name. The text is the old
        // name's: the move does not change it. One edit list with the mover's link edits,
        // whose lines it cannot share: it replaces a `moved-from:` line or adds one past the
        // last.
        if let Some(e) = &plan.moved_from {
            let text = self.overlay.read(&old_path);
            let lines: Vec<&str> = text.lines().collect();
            let line = rename::moved_from_text(e);
            let (range, new_text) = match lines.get(e.line - 1) {
                Some(old) => (
                    json!({"start": {"line": e.line - 1, "character": 0},
                           "end": {"line": e.line - 1, "character": units(old)}}),
                    line,
                ),
                // Past the end. A file without a final newline needs one before the new line.
                None => {
                    let (at, new_text) = match lines.last() {
                        Some(last) if !text.ends_with('\n') => (
                            json!({"line": lines.len() - 1, "character": units(last)}),
                            format!("\n{line}\n"),
                        ),
                        _ => (
                            json!({"line": lines.len(), "character": 0}),
                            format!("{line}\n"),
                        ),
                    };
                    (json!({"start": at, "end": at}), new_text)
                }
            };
            mover.push(json!({"range": range, "newText": new_text}));
        }
        if !mover.is_empty() {
            document_changes.push(json!({
                "textDocument": {"uri": path_to_uri(&new_path), "version": null},
                "edits": mover,
            }));
        }

        Ok(json!({"documentChanges": document_changes}))
    }

    /// A relationship where one is being written, a node where a target is.
    ///
    /// The extension's `corpusCompletion`, over LSP. The candidates come from the graph
    /// report the extension asks `yidam graph --format json` for, built here in process by
    /// the same [`graph_data`]; the line, and the relationship a target is written under,
    /// come from the buffer. Anywhere else the answer is an empty list, not an error.
    fn completion(&mut self, params: &Value) -> Value {
        let (uri, line, character) = Self::position(params);
        let Some(id) = self.node_id(&uri) else {
            return json!([]);
        };
        let text = self.text_of(&uri);
        let lines: Vec<&str> = text.lines().collect();
        let Some(line_text) = lines.get(line).copied() else {
            return json!([]);
        };
        let key = if after_key(line_text, "relationship").is_some() {
            "relationship"
        } else if after_key(line_text, "target").is_some() {
            "target"
        } else {
            return json!([]);
        };
        let under = (key == "target").then(|| relationship_near(&lines, line));

        let graph = self.graph();
        let candidates = match &under {
            None => {
                let class = graph
                    .nodes
                    .iter()
                    .find(|n| n.node == id)
                    .map_or("", |n| n.class.as_str());
                relationship_candidates(graph, class)
            }
            Some(relationship) => target_candidates(graph, &id, relationship),
        };

        // Replace whatever is already typed after the key, so a partial path does not end
        // up concatenated with the completion. The extension's arithmetic, in UTF-16 units
        // as LSP counts them, including `vscode.Range`'s habit of ordering its two ends.
        let written = scalar_at(line_text, character, key);
        let key_end = line_text
            .find(':')
            .map_or(0, |b| units(&line_text[..b]) + 1);
        let start = written
            .as_ref()
            .map_or((key_end + 1).min(units(line_text)), |w| w.1);
        let end = character.max(written.as_ref().map_or(0, |w| w.2));
        let range = json!({
            "start": {"line": line, "character": start.min(end)},
            "end": {"line": line, "character": start.max(end)},
        });
        // LSP's numbering: EnumMember for a relationship, File for a target.
        let kind = if under.is_none() { 20 } else { 17 };

        let items: Vec<Value> = sorted(candidates)
            .into_iter()
            .map(|(c, sort_text)| {
                let mut item = json!({
                    "label": c.label,
                    "kind": kind,
                    "detail": c.detail,
                    "sortText": sort_text,
                    "textEdit": {"range": range, "newText": c.label},
                });
                if !c.documentation.is_empty() {
                    item["documentation"] = json!({"kind": "markdown", "value": c.documentation});
                }
                item
            })
            .collect();
        Value::Array(items)
    }
}

// ── code actions ─────────────────────────────────────────────────────────────

/// LSP `CodeActionKind.QuickFix`, the only kind this server offers.
const QUICKFIX: &str = "quickfix";

/// Whether `context.only` admits a quick fix. A kind names everything under it, so the empty
/// kind admits all of them and `quickfix.x` asks for something narrower than this. No list, or
/// an empty one, is no filter.
fn wants_quickfix(only: &Value) -> bool {
    match only.as_array() {
        None => true,
        Some(kinds) if kinds.is_empty() => true,
        Some(kinds) => kinds.iter().any(|k| k == QUICKFIX || k == ""),
    }
}

/// The 1-based lines a range touches. A selection of whole lines ends at column 0 of the line
/// after them, which is not one of them.
fn asked_lines(range: &Value) -> std::ops::RangeInclusive<usize> {
    let at = |end: &str, field: &str| range[end][field].as_u64().unwrap_or(0) as usize;
    let first = at("start", "line");
    let last = at("end", "line");
    let whole = last > first && at("end", "character") == 0;
    first + 1..=last + usize::from(!whole)
}

// ── completion ───────────────────────────────────────────────────────────────
//
// A transcription of `yidam/editors/vscode/src/graph.ts`, which ranks the same list for the
// extension. Both read `yidam/sdks/parity/fixtures/link_completion/`, so the two answer one
// question. Neither decides a verdict: a wrong list fails by not helping, and `lint` still
// says which edges are broken.

/// One offer. `rank` 0 sorts first: declared beats observed beats everything.
struct Candidate {
    label: String,
    detail: String,
    documentation: String,
    rank: u8,
}

/// Length in UTF-16 code units, which is what an LSP `character` counts.
fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The LSP columns of the bytes `start..end` of `line`. Every range this server sends that is
/// not a whole line goes through here or [`units`]: a byte offset and a `char` count both
/// agree with a column on ASCII, and so look right until a node is named `café` or `𝒜`.
fn columns(line: &str, start: usize, end: usize) -> (usize, usize) {
    let from = units(&line[..start]);
    (from, from + units(&line[start..end]))
}

/// The byte just past `key:` when the key is in key position — indentation, then at most one
/// list dash — or none. `graph.ts`'s `^\s*(?:-\s*)?key:`.
fn after_key(line: &str, key: &str) -> Option<usize> {
    let indented = line.trim_start();
    let rest = indented.strip_prefix('-').map_or(indented, str::trim_start);
    rest.strip_prefix(key)?.strip_prefix(':')?;
    Some(line.len() - rest.len() + key.len() + 1)
}

/// `scalarAt`: the value of `key:` on this line, if the cursor is inside it, with its range
/// in UTF-16 units. Quotes and a trailing comment are not part of it.
fn scalar_at(line: &str, character: usize, key: &str) -> Option<(String, usize, usize)> {
    let after = after_key(line, key)?;
    let rest = &line[after..];
    let value = rest.trim_start();
    let start = after + (rest.len() - value.len());
    let value = value.find(" #").map_or(value, |h| &value[..h]).trim_end();
    if value.is_empty() {
        return None;
    }
    let quoted = (value.starts_with('"') && value.ends_with('"'))
        || (value.starts_with('\'') && value.ends_with('\''));
    let value = match quoted {
        true if value.len() < 2 => return None,
        true => &value[1..value.len() - 1],
        false => value,
    };
    let start = start + usize::from(quoted);
    let (from, to) = columns(line, start, start + value.len());
    (from..=to)
        .contains(&character)
        .then(|| (value.to_string(), from, to))
}

/// `relationshipNear`: the relationship on the nearest `relationship:` line of this link
/// entry, looking up at most seven lines, and stopping at a new entry rather than borrowing
/// the previous link's.
fn relationship_near(lines: &[&str], line: usize) -> String {
    for i in (line.saturating_sub(7)..=line).rev() {
        let Some(text) = lines.get(i) else { continue };
        if let Some(after) = after_key(text, "relationship") {
            let word = text[after..]
                .trim_start()
                .split(char::is_whitespace)
                .next()
                .unwrap_or("");
            if !word.is_empty() {
                let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
                return word.strip_suffix(['"', '\'']).unwrap_or(word).to_string();
            }
        }
        if i < line && opens_entry(text) {
            break;
        }
    }
    String::new()
}

/// `^\s*-\s*\w+:` — a list entry that already has a key.
fn opens_entry(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix('-') else {
        return false;
    };
    let rest = rest.trim_start();
    let word = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .count();
    word > 0 && rest[word..].starts_with(':')
}

/// `relativeFrom`: `gauge/g.yml` seen from `concept/tailwater.yml` → `../gauge/g.yml`.
fn relative_from(node_id: &str, target_id: &str) -> String {
    let from: Vec<&str> = node_id.split('/').collect();
    let from = &from[..from.len() - 1];
    let to: Vec<&str> = target_id.split('/').collect();
    let mut i = 0;
    while i < from.len() && i + 1 < to.len() && from[i] == to[i] {
        i += 1;
    }
    let down = to[i..].join("/");
    match "../".repeat(from.len() - i) + &down {
        both if both.is_empty() => down,
        both => both,
    }
}

/// `String.prototype.localeCompare`, near enough for the labels a corpus has: case folded
/// first and lower case before upper on a tie, and `_` ahead of the other punctuation, as
/// the root collation puts it. Labels outside ASCII may order differently from the
/// extension.
fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    let fold = |s: &str| -> String {
        s.chars()
            .map(|c| if c == '_' { '\u{1}' } else { c })
            .flat_map(char::to_lowercase)
            .collect()
    };
    let swap = |s: &str| -> String {
        s.chars()
            .map(|c| match c.is_ascii_uppercase() {
                true => c.to_ascii_lowercase(),
                false => c.to_ascii_uppercase(),
            })
            .collect()
    };
    fold(a).cmp(&fold(b)).then_with(|| swap(a).cmp(&swap(b)))
}

/// `sorted`: by rank, then label, each with the `sortText` that keeps a client to that order.
fn sorted(mut cs: Vec<Candidate>) -> Vec<(Candidate, String)> {
    cs.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| collate(&a.label, &b.label))
    });
    cs.into_iter()
        .enumerate()
        .map(|(i, c)| {
            let key = format!("{}{i:04}", c.rank);
            (c, key)
        })
        .collect()
}

/// `declaredOut`: what the class declares it authors. An `in` edge is written on the other
/// side.
fn declared_out<'g>(
    graph: &'g GraphReport,
    class: &str,
    relationship: Option<&str>,
) -> Vec<&'g super::graph::OntEdge> {
    graph
        .classes
        .iter()
        .find(|c| c.class == class)
        .map(|c| {
            c.edges
                .iter()
                .filter(|e| e.direction != "in")
                .filter(|e| relationship.is_none_or(|r| e.relationship == r))
                .collect()
        })
        .unwrap_or_default()
}

/// `relationshipCandidates`: out-edges the class declares, one offer per relationship however
/// many classes it is declared against, then the relationships its instances already use.
fn relationship_candidates(graph: &GraphReport, class: &str) -> Vec<Candidate> {
    let mut grouped: Vec<(&str, Vec<&super::graph::OntEdge>)> = vec![];
    for e in declared_out(graph, class, None) {
        match grouped.iter_mut().find(|(r, _)| *r == e.relationship) {
            Some((_, edges)) => edges.push(e),
            None => grouped.push((&e.relationship, vec![e])),
        }
    }
    let mut out: Vec<Candidate> = grouped
        .iter()
        .map(|(relationship, edges)| {
            let targets: Vec<&str> = edges
                .iter()
                .map(|e| e.target.as_str())
                .filter(|t| !t.is_empty())
                .collect();
            let documentation: Vec<String> = edges
                .iter()
                .map(|e| match edges.len() > 1 && !e.target.is_empty() {
                    true => format!("**{}** — {}", e.target, e.description),
                    false => e.description.clone(),
                })
                .filter(|d| !d.is_empty())
                .collect();
            Candidate {
                label: relationship.to_string(),
                detail: match targets.is_empty() {
                    true => "declared".to_string(),
                    false => format!("→ {}", targets.join(" | ")),
                },
                documentation: documentation.join("\n\n"),
                rank: 0,
            }
        })
        .collect();

    let named: HashSet<String> = out.iter().map(|c| c.label.clone()).collect();
    let mut in_use: Vec<(&str, usize)> = vec![];
    for n in graph.nodes.iter().filter(|n| n.class == class) {
        for l in &n.links {
            if l.relationship.is_empty() || named.contains(&l.relationship) {
                continue;
            }
            match in_use.iter_mut().find(|(r, _)| *r == l.relationship) {
                Some((_, count)) => *count += 1,
                None => in_use.push((&l.relationship, 1)),
            }
        }
    }
    for (relationship, count) in in_use {
        out.push(Candidate {
            label: relationship.to_string(),
            detail: format!("in use — {count}×"),
            documentation: format!(
                "Used by {count} `{class}` node(s) and not declared in `{class}.ont.yml`. \
                 Nothing gates relationships against the ontology, so this is offered rather \
                 than hidden — but it is worth knowing the ontology does not describe it."
            ),
            rank: 1,
        });
    }
    out
}

/// `targetCandidates`: what an edge under `relationship` may point at, as a path from the
/// editing node. Declared destinations, then what the corpus already does with the
/// relationship, then — only when both are silent — everything.
fn target_candidates(graph: &GraphReport, from_id: &str, relationship: &str) -> Vec<Candidate> {
    let node = |id: &str| graph.nodes.iter().find(|n| n.node == id);
    let class = node(from_id).map_or("", |n| n.class.as_str());
    let declared = declared_out(graph, class, Some(relationship));

    let mut candidates: std::collections::BTreeMap<String, Candidate> = Default::default();
    let mut offer = |id: &str, detail: String, documentation: String, rank: u8| {
        if id == from_id || candidates.get(id).is_some_and(|c| c.rank <= rank) {
            return;
        }
        let label = relative_from(from_id, id);
        candidates.insert(
            id.to_string(),
            Candidate {
                label,
                detail,
                documentation,
                rank,
            },
        );
    };
    let named = |n: &super::graph::GraphNode| match n.label.is_empty() {
        true => n.node.clone(),
        false => n.label.clone(),
    };

    for edge in &declared {
        if edge.target.is_empty() {
            continue;
        }
        for n in graph.nodes.iter().filter(|n| n.class == edge.target) {
            let detail = format!("{} · {}", named(n), edge.target);
            offer(&n.node, detail, edge.description.clone(), 0);
        }
    }

    for n in graph.nodes.iter().filter(|n| n.class == class) {
        for l in &n.links {
            if l.relationship != relationship || l.resolved.is_empty() {
                continue;
            }
            match node(&l.resolved) {
                Some(target) => {
                    for sibling in graph.nodes.iter().filter(|s| s.class == target.class) {
                        let detail = format!("{} · {}", named(sibling), target.class);
                        offer(&sibling.node, detail, String::new(), 1);
                    }
                }
                None => offer(
                    &l.resolved,
                    "in use".to_string(),
                    format!("Targeted by {} under the same relationship.", n.node),
                    1,
                ),
            }
        }
    }

    let mut out: Vec<Candidate> = candidates.into_values().collect();
    if out.is_empty() && declared.is_empty() {
        out = graph
            .nodes
            .iter()
            .filter(|n| n.node != from_id)
            .map(|n| Candidate {
                label: relative_from(from_id, &n.node),
                detail: format!("{} · {}", named(n), n.class),
                documentation: String::new(),
                rank: 2,
            })
            .collect();
    }
    out
}

/// Serve LSP over stdio until the client says `exit`.
///
/// Exits 1 where `exit` came with no `shutdown` first, as the specification asks, and 2 where the
/// input could not be read on. Input that ends between two messages is a client that has gone,
/// which the specification does not give a code: 0, as it always was.
pub fn serve_lsp(root: Option<&Path>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::corpus_is_optional();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match run(&mut input, &mut out, Server::new(root)) {
        Ok(Ended::Politely) => Ok(()),
        Ok(Ended::WithoutShutdown) => {
            say("the client sent `exit` without `shutdown`");
            Err(crate::report::GateFailed::default().into())
        }
        Err(why) => {
            say(&format!("cannot read on, so the session is over: {why}"));
            Err(crate::report::CouldNotRun.into())
        }
    }
}

/// How a session ended that the client ended.
#[derive(Debug, PartialEq)]
enum Ended {
    Politely,
    WithoutShutdown,
}

fn run<R: BufRead, W: Write>(
    input: &mut R,
    out: &mut W,
    mut server: Server,
) -> Result<Ended, String> {
    while let Some(body) = read_frame(input)? {
        let message: Value = match serde_json::from_slice(&body) {
            Ok(message) => message,
            Err(e) => {
                refuse(out, &Value::Null, -32700, &format!("parse error: {e}"));
                continue;
            }
        };
        if let Some(id) = not_a_request(&message) {
            // A reply has no method either, and is not a request to refuse. This server asks
            // its client nothing, so there is nothing to match it to.
            if message.get("result").is_none() && message.get("error").is_none() {
                refuse(out, &id, -32600, "not a JSON-RPC request");
            }
            continue;
        }
        // A panic is a defect here, and the client's next message is not where to pay for it.
        // The panic hook has said where it was. What it left half done is built again by the
        // next change that is judged, and until then `unjudged` says so.
        let unjudged = server.unjudged.clone();
        let handled =
            std::panic::catch_unwind(AssertUnwindSafe(|| server.handle(&message, &mut *out)));
        match handled {
            Ok(true) => {}
            Ok(false) if server.shutdown => return Ok(Ended::Politely),
            Ok(false) => return Ok(Ended::WithoutShutdown),
            Err(_) => match message.get("id") {
                Some(id) => refuse(out, id, -32603, "internal error: see the server's stderr"),
                // A notification has no reply, and the findings on screen are now about older
                // text. Said once, and not on every keystroke until a change is judged.
                None if server.unjudged.is_some() && server.unjudged != unjudged => show_error(
                    out,
                    "yidam: could not judge the last change, so the findings shown are out of \
                     date. See the server's stderr",
                ),
                None => {}
            },
        }
    }
    Ok(Ended::Politely)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::TempDir;

    mod code_actions;

    /// The bug this replaced: a decoded byte pushed as a `char` is Latin-1. A corpus opened
    /// from a checkout with a non-ASCII path is the ordinary case that hit it.
    #[test]
    fn a_percent_escape_decodes_as_utf8_and_not_latin1() {
        assert_eq!(
            uri_to_path("file:///Users/jos%C3%A9/repo/x.yml"),
            Some(PathBuf::from("/Users/josé/repo/x.yml"))
        );
        // The same defect on the other arm: raw multi-byte input, no escapes at all.
        assert_eq!(
            uri_to_path("file:///Users/josé/repo/x.yml"),
            Some(PathBuf::from("/Users/josé/repo/x.yml"))
        );
    }

    /// A space was the only character escaped on the way out, so every other reserved one
    /// produced a URI naming a different file — or none — without erroring.
    #[test]
    fn every_reserved_character_is_escaped_on_the_way_out() {
        let uri = path_to_uri(Path::new("/a/b c/d#e/f%g/h?i/j.yml"));
        assert_eq!(uri, "file:///a/b%20c/d%23e/f%25g/h%3Fi/j.yml");
        // The invariant, stated rather than spot-checked: nothing outside RFC 3986's unreserved
        // set survives in the path, and `%` appears only as the head of an escape.
        for ch in uri[7..].chars() {
            assert!(
                ch.is_ascii_alphanumeric() || "-._~/%".contains(ch),
                "unescaped {ch:?} in {uri}"
            );
        }
    }

    /// The two are inverses, and this is the property that keeps them so. Each case is a
    /// character class that broke one direction or the other before.
    #[test]
    fn a_path_survives_the_round_trip() {
        for p in [
            "/plain/path/node.yml",
            "/with space/node.yml",
            "/josé/ünïcode/node.yml",
            "/hash#in/path/node.yml",
            "/percent%20literal/node.yml",
            "/question?mark/node.yml",
            "/emoji🎉/node.yml",
            "/trailing/",
            "/",
        ] {
            let path = PathBuf::from(p);
            assert_eq!(
                uri_to_path(&path_to_uri(&path)),
                Some(path.clone()),
                "round trip lost {p:?} via {}",
                path_to_uri(&path)
            );
        }
    }

    /// What an editor on Windows sends, and what goes back to it (#1673).
    #[cfg(windows)]
    #[test]
    fn a_windows_uri_names_a_windows_path() {
        for uri in ["file:///c%3A/a%20b/x.yml", "file:///C:/a%20b/x.yml"] {
            assert_eq!(uri_to_path(uri), Some(PathBuf::from(r"C:\a b\x.yml")));
        }
        assert_eq!(
            uri_to_path("file://host/share/x.yml"),
            Some(PathBuf::from(r"\\host\share\x.yml"))
        );
        for path in [r"C:\a b\x.yml", r"\\?\C:\a b\x.yml"] {
            assert_eq!(path_to_uri(Path::new(path)), "file:///C%3A/a%20b/x.yml");
        }
    }

    /// Not a `file:` URI at all, and invalid UTF-8 once decoded. Both are `None` rather than a
    /// path that names something else.
    #[test]
    fn what_is_not_a_readable_file_uri_is_none() {
        assert_eq!(uri_to_path("yidam://corpus/concept/x"), None);
        assert_eq!(uri_to_path("https://example.com/x.yml"), None);
        assert_eq!(uri_to_path("file:///bad/%FF%FE/x.yml"), None);
    }

    /// A `%` that heads no escape is a `%`, whatever stands after it. The multi-byte rows
    /// panicked (#2793), and the signed ones were read as an escape.
    #[test]
    fn a_percent_that_heads_no_escape_is_a_percent() {
        for tail in [
            "%", "%4", "%zz", "%4z", "%z4", "%+1", "%-1", "%é", "%aé", "%éa", "%🎉", "%a🎉", "%%",
            "a%b",
        ] {
            assert_eq!(
                uri_to_path(&format!("file:///{tail}")),
                Some(PathBuf::from(format!("/{tail}"))),
                "{tail}"
            );
        }
        // An escape is still read where it ends the text, in either case, and after a `%`.
        for (tail, read) in [
            ("%41", "A"),
            ("%c3%A9", "é"),
            ("%%41", "%A"),
            ("%2541", "%41"),
        ] {
            assert_eq!(
                uri_to_path(&format!("file:///{tail}")),
                Some(PathBuf::from(format!("/{read}"))),
                "{tail}"
            );
        }
    }

    /// Escapes that decode to no text: a byte that starts nothing, a character cut short by the
    /// end or by a literal, and a surrogate.
    #[test]
    fn escapes_that_are_not_utf8_name_no_path() {
        for tail in ["%FF", "%C3", "%C3x", "%C3é", "%ED%A0%80"] {
            assert_eq!(uri_to_path(&format!("file:///{tail}")), None, "{tail}");
        }
    }

    /// The way back, over every byte a Unix name can hold that is text, beside a `%`.
    #[cfg(unix)]
    #[test]
    fn every_character_beside_a_percent_survives_the_round_trip() {
        for c in (1..=0x7f_u8).map(char::from).chain(['é', '€', '🎉']) {
            for p in [
                format!("/%{c}"),
                format!("/%a{c}"),
                format!("/{c}%"),
                format!("/{c}41"),
            ] {
                let path = PathBuf::from(p);
                assert_eq!(uri_to_path(&path_to_uri(&path)), Some(path));
            }
        }
    }

    fn fixture() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        let corpus = root.join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("concept")).unwrap();
        std::fs::write(
            corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit of understanding.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\ndescription: The first.\nlinks:\n  - target: ../concept/b.yml\n    relationship: relates-to\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("concept/b.yml"),
            "class: concept\nlabel: B\ndescription: The second.\nlinks:\n  - target: ../concept/a.yml\n    relationship: relates-to\n",
        )
        .unwrap();
        (tmp, root)
    }

    fn initialize() -> Value {
        json!({"jsonrpc": "2.0", "id": "initialize", "method": "initialize", "params": {}})
    }

    /// Drive the server the way an editor does: framed messages in, framed messages out. The
    /// handshake goes first where `messages` does not open with one of its own.
    fn exchange(root: &Path, mut messages: Vec<Value>) -> Vec<Value> {
        if messages.first().is_none_or(|m| m["method"] != "initialize") {
            messages.insert(0, initialize());
        }
        let mut input = String::new();
        for m in &messages {
            input.push_str(&frame(m));
        }
        let mut reader = Cursor::new(input.into_bytes());
        let mut out: Vec<u8> = Vec::new();
        run(&mut reader, &mut out, Server::new(root.to_path_buf())).unwrap();

        let text = String::from_utf8_lossy(&out).to_string();
        let mut parsed = Vec::new();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("\r\n\r\n") {
            let header = &rest[..at];
            let len: usize = header
                .rsplit("Content-Length:")
                .next()
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            let body = &rest[at + 4..at + 4 + len];
            parsed.push(serde_json::from_str::<Value>(body).unwrap());
            rest = &rest[at + 4 + len..];
        }
        parsed
    }

    /// The next message, or none at the end of the stream.
    fn read_message<R: BufRead>(input: &mut R) -> Option<Value> {
        read_frame(input)
            .unwrap()
            .map(|body| serde_json::from_slice(&body).unwrap())
    }

    fn uri(root: &Path, id: &str) -> String {
        path_to_uri(&root.join(".yidam/corpus").join(id))
    }

    fn open(root: &Path, id: &str, text: &str) -> Value {
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {"textDocument": {"uri": uri(root, id), "text": text}},
        })
    }

    #[test]
    fn a_frame_round_trips() {
        let value = json!({"jsonrpc": "2.0", "id": 1});
        let mut reader = Cursor::new(frame(&value).into_bytes());
        assert_eq!(read_message(&mut reader).unwrap(), value);
    }

    /// Headers other than `Content-Length` are ignored, and its own case does not matter.
    #[test]
    fn framing_tolerates_what_clients_actually_send() {
        let body = r#"{"jsonrpc":"2.0"}"#;
        let raw = format!(
            "Content-Type: application/vscode-jsonrpc\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        let mut reader = Cursor::new(raw.into_bytes());
        assert!(read_message(&mut reader).is_some());
        assert!(read_message(&mut reader).is_none(), "clean end of stream");
    }

    /// The form the language server writes, pinned for every shape a URI takes (#1637): the
    /// path under the corpus directory as a `Path` prefix, slashed, `.yml` kept, and no id at
    /// all outside the corpus. `prepare_rename` relies on the result naming a file under the
    /// corpus and on `.ont.yml` surviving.
    #[test]
    fn node_id_is_the_path_under_the_corpus_directory_and_none_outside_it() {
        let server = Server::new(PathBuf::from("/r"));
        let backslash = if cfg!(windows) { "a/x.yml" } else { r"a\x.yml" };
        for (uri, written) in [
            (
                "file:///r/.yidam/corpus/gage/canyon-outlet.yml",
                Some("gage/canyon-outlet.yml"),
            ),
            ("file:///r/.yidam/corpus/a/b/x.yml", Some("a/b/x.yml")),
            ("file:///r/.yidam/corpus/gage.ont.yml", Some("gage.ont.yml")),
            ("file:///r/.yidam/corpus/a/x", Some("a/x")),
            // A separator on Windows, and elsewhere a character of the file's own name (#2952).
            ("file:///r/.yidam/corpus/a%5Cx.yml", Some(backslash)),
            ("file:///r/.yidam/corpus", Some("")),
            ("file:///r/.yidam/catalog/c.md", None),
            ("file:///r/.yidam/tonpa/other/corpus/gage/x.yml", None),
            ("file:///r/.yidam/corpusx/gage/x.yml", None),
            ("file:///elsewhere/.yidam/corpus/gage/x.yml", None),
            ("https://example.com/x.yml", None),
        ] {
            assert_eq!(server.node_id(uri).as_deref(), written, "{uri}");
        }
    }

    #[test]
    fn a_file_uri_round_trips_through_a_space() {
        let path = PathBuf::from("/a b/c.yml");
        assert_eq!(path_to_uri(&path), "file:///a%20b/c.yml");
        assert_eq!(uri_to_path("file:///a%20b/c.yml").unwrap(), path);
    }

    /// The level name the fixtures speak, mapped to this server's numbering.
    ///
    /// The fixtures carry a name rather than a number because neither side's numbering is
    /// shared: LSP counts from 1, and `vscode.DiagnosticSeverity` counts from 0. A fixture
    /// holding either would make one of the two transcriptions assert a translation it does
    /// not perform.
    fn level(name: &str) -> u8 {
        match name {
            "error" => ERROR,
            "warning" => WARNING,
            "information" => INFORMATION,
            "hint" => HINT,
            other => panic!("fixture names a level this server has no numbering for: {other}"),
        }
    }

    /// RFC-0016's table, read rather than restated.
    ///
    /// Baseline membership outranks check severity in both directions, and this rule is the
    /// one place RFC-0016 licenses a client to recompute a verdict — the alternative being an
    /// editor that cannot render a diagnostic without a subprocess per keystroke. So it lives
    /// in two languages, and the fixtures are what keep the two answering the same question.
    /// The VS Code extension's `diagnostics.test.ts` reads these same files.
    #[test]
    fn the_severity_table_is_the_shared_fixture() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sdks/parity/fixtures/diagnostic_severity");
        let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        cases.sort();
        assert!(!cases.is_empty(), "no fixtures in {}", dir.display());

        for path in &cases {
            let fx: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let severity = fx["input"]["severity"].as_str().unwrap();
            let in_baseline = fx["input"]["in_baseline"].as_bool().unwrap();
            let expected = level(fx["expected"]["level"].as_str().unwrap());
            assert_eq!(
                severity_of(severity, in_baseline),
                expected,
                "{name}: {}",
                fx["description"].as_str().unwrap_or("")
            );
        }
    }

    #[test]
    fn initialize_declares_what_this_server_actually_does() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})],
        );
        let caps = &out[0]["result"]["capabilities"];
        assert_eq!(caps["definitionProvider"], true);
        assert_eq!(caps["referencesProvider"], true);
        assert_eq!(caps["hoverProvider"], true);
        assert_eq!(caps["renameProvider"]["prepareProvider"], true);
        assert_eq!(
            caps["codeActionProvider"]["codeActionKinds"],
            json!(["quickfix"])
        );
        // Full sync, because that is what the didChange arm implements.
        assert_eq!(caps["textDocumentSync"]["change"], 1);
        // The unsaved-buffer promise, declared — the test below is what makes it true.
        assert_eq!(caps["experimental"]["yidam"]["unsavedInstances"], true);
    }

    /// A buffer that is not a file yet gets a verdict — the capability above, exercised
    /// over the wire. The web editor's node form is exactly this: a node authored in a
    /// buffer that nothing writes, judged before it exists.
    #[test]
    fn a_node_that_exists_only_as_a_buffer_is_reported() {
        let (_t, root) = fixture();
        assert!(!root.join(".yidam/corpus/concept/new.yml").exists());
        let broken = "class: concept\nlabel: New\ndescription: Not saved.\nlinks:\n  - target: ../concept/gone.yml\n    relationship: relates-to\n";
        let out = exchange(&root, vec![open(&root, "concept/new.yml", broken)]);
        let mine = out
            .iter()
            .filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .find(|m| m["params"]["uri"] == uri(&root, "concept/new.yml"))
            .expect("diagnostics for a buffer with no file behind it");
        let diagnostics = mine["params"]["diagnostics"].as_array().unwrap();
        assert!(
            diagnostics.iter().any(|d| d["code"] == "dangling-edge"),
            "{diagnostics:#?}"
        );
        assert!(!root.join(".yidam/corpus/concept/new.yml").exists());
    }

    /// A request sent after a change is answered after that change's diagnostics.
    ///
    /// The server is one loop reading one message at a time, and `publish` flushes before
    /// `handle` returns — so whatever follows a `didChange` on the wire is answered only once
    /// every `publishDiagnostics` that change produced has been written. The web editor's
    /// bridge (#607) leans on that: a `publishDiagnostics` for a clean buffer that had no
    /// findings before is never sent, so "no diagnostics yet" and "clean" look identical
    /// until something after the change is answered. It sends `$/yidam/barrier`, which `handle`
    /// answers with `null`, and treats the reply as the barrier. This pins the ordering that
    /// makes that sound.
    #[test]
    fn a_request_after_a_change_is_answered_after_its_diagnostics() {
        let (_t, root) = fixture();
        let broken = "class: concept\nlabel: A\ndescription: d\nlinks:\n  - target: ../concept/gone.yml\n    relationship: r\n";
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/a.yml", broken),
                json!({"jsonrpc": "2.0", "id": 7, "method": "$/yidam/barrier", "params": {}}),
            ],
        );
        let barrier = out
            .iter()
            .position(|m| m["id"] == 7)
            .expect("the barrier is answered");
        // The whole answer: `["result"] == Null` also holds of an error, which has no result.
        assert_eq!(
            out[barrier],
            json!({"jsonrpc": "2.0", "id": 7, "result": null})
        );
        let published = out
            .iter()
            .position(|m| {
                m["method"] == "textDocument/publishDiagnostics"
                    && m["params"]["uri"] == uri(&root, "concept/a.yml")
            })
            .expect("diagnostics for the open file");
        assert!(
            published < barrier,
            "diagnostics at {published} arrived after the barrier at {barrier}"
        );
    }

    /// The point of the overlay: findings about the buffer, not about the file.
    #[test]
    fn a_broken_edge_typed_but_not_saved_is_reported() {
        let (_t, root) = fixture();
        let broken = "class: concept\nlabel: A\ndescription: The first.\nlinks:\n  - target: ../concept/gone.yml\n    relationship: relates-to\n";
        let out = exchange(&root, vec![open(&root, "concept/a.yml", broken)]);

        let published: Vec<&Value> = out
            .iter()
            .filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .collect();
        let mine = published
            .iter()
            .find(|m| m["params"]["uri"] == uri(&root, "concept/a.yml"))
            .expect("diagnostics for the open file");
        let diagnostics = mine["params"]["diagnostics"].as_array().unwrap();
        assert!(
            diagnostics.iter().any(|d| d["code"] == "dangling-edge"),
            "{diagnostics:#?}"
        );
        // The file on disk is fine, so nothing but the buffer could have produced this.
        assert!(root.join(".yidam/corpus/concept/b.yml").exists());
    }

    /// A finding is published at *its* severity, not at its check's.
    ///
    /// `missing-property` is declared `warn` and raises the one omission a class wrote
    /// `required: true` about to `error`, so the two disagree — and the finding they
    /// disagree about is the one that fails CI. Reading `check.severity` here published it
    /// as a Warning: an editor telling a reader that the thing breaking their build is
    /// advisory. The second assertion is the load-bearing one; without it the first passes
    /// on a server that reads either field, since `claim_tag` is `warn` either way.
    #[test]
    fn a_finding_escalated_past_its_check_publishes_at_its_own_severity() {
        let (_t, root) = fixture();
        let corpus = root.join(".yidam/corpus");
        // One property the class demands and one it merely declares, so the check's own
        // findings disagree with each other about severity.
        std::fs::write(
            corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit of understanding.\nproperties:\n  - name: datum\n    type: string\n    required: true\n  - name: claim_tag\n    type: claim\n",
        )
        .unwrap();
        let out = exchange(
            &root,
            vec![open(
                &root,
                "concept/a.yml",
                &std::fs::read_to_string(corpus.join("concept/a.yml")).unwrap(),
            )],
        );

        let mine = out
            .iter()
            .filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .find(|m| m["params"]["uri"] == uri(&root, "concept/a.yml"))
            .expect("diagnostics for the open file");
        let diagnostics = mine["params"]["diagnostics"].as_array().unwrap();
        let of = |property: &str| {
            diagnostics
                .iter()
                .find(|d| {
                    d["code"] == "missing-property"
                        && d["message"].as_str().unwrap_or("").contains(property)
                })
                .unwrap_or_else(|| panic!("no `{property}` finding in {diagnostics:#?}"))
        };
        assert_eq!(of("`datum`")["severity"], ERROR, "{diagnostics:#?}");
        assert_eq!(of("`claim_tag`")["severity"], WARNING, "{diagnostics:#?}");
    }

    /// A finding that stays on screen after it is fixed is worse than one that never
    /// appeared, so a clean file gets an explicit empty array.
    #[test]
    fn fixing_a_finding_clears_it() {
        let (_t, root) = fixture();
        let broken = "class: concept\nlabel: A\ndescription: d\nlinks:\n  - target: ../concept/gone.yml\n    relationship: r\n";
        let fixed = "class: concept\nlabel: A\ndescription: d\nlinks:\n  - target: ../concept/b.yml\n    relationship: r\n";
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/a.yml", broken),
                json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didChange",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/a.yml")},
                        "contentChanges": [{"text": fixed}],
                    },
                }),
            ],
        );
        let last = out
            .iter()
            .filter(|m| {
                m["method"] == "textDocument/publishDiagnostics"
                    && m["params"]["uri"] == uri(&root, "concept/a.yml")
            })
            .next_back()
            .unwrap();
        let diagnostics = last["params"]["diagnostics"].as_array().unwrap();
        assert!(
            !diagnostics.iter().any(|d| d["code"] == "dangling-edge"),
            "{diagnostics:#?}"
        );
    }

    #[test]
    fn definition_resolves_the_target_under_the_cursor() {
        let (_t, root) = fixture();
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/a.yml", &text),
                json!({
                    "jsonrpc": "2.0", "id": 2, "method": "textDocument/definition",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/a.yml")},
                        "position": {"line": 4, "character": 20},
                    },
                }),
            ],
        );
        let result = &out.iter().find(|m| m["id"] == 2).unwrap()["result"];
        assert_eq!(result["uri"], uri(&root, "concept/b.yml"));
    }

    #[test]
    fn the_cursor_has_to_be_on_the_value() {
        let (_t, root) = fixture();
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/a.yml", &text),
                json!({
                    "jsonrpc": "2.0", "id": 2, "method": "textDocument/definition",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/a.yml")},
                        "position": {"line": 4, "character": 5},
                    },
                }),
            ],
        );
        assert_eq!(
            out.iter().find(|m| m["id"] == 2).unwrap()["result"],
            Value::Null
        );
    }

    #[test]
    fn hover_names_the_node_and_its_degree() {
        let (_t, root) = fixture();
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/a.yml", &text),
                json!({
                    "jsonrpc": "2.0", "id": 3, "method": "textDocument/hover",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/a.yml")},
                        "position": {"line": 4, "character": 20},
                    },
                }),
            ],
        );
        let value = out.iter().find(|m| m["id"] == 3).unwrap()["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(value.contains("**B**"), "{value}");
        assert!(value.contains("1 out · 1 in"), "{value}");
    }

    #[test]
    fn references_finds_the_inbound_edge() {
        let (_t, root) = fixture();
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/b.yml", &text),
                json!({
                    "jsonrpc": "2.0", "id": 4, "method": "textDocument/references",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/b.yml")},
                        "position": {"line": 0, "character": 0},
                        "context": {"includeDeclaration": false},
                    },
                }),
            ],
        );
        let refs = out.iter().find(|m| m["id"] == 4).unwrap()["result"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0]["uri"], uri(&root, "concept/a.yml"));
        assert_eq!(refs[0]["range"]["start"]["line"], 4);
    }

    /// A record's words are not an edge (#2374). `findings::write` puts a new block at the end
    /// of the file, so a record sits above `links:` once somebody appends links below it.
    #[test]
    fn references_lands_on_the_edge_and_not_on_a_record_naming_it() {
        use crate::findings::fixture::{carrying, LOADED};
        let (_t, root) = fixture();
        let a = root.join(".yidam/corpus/concept/a.yml");
        let carried = carrying(
            "class: concept\nlabel: A\ndescription: The first.\n",
            &format!("{LOADED} and ../concept/b.yml is the edge in doubt"),
        );
        let record_lines = carried.lines().count();
        let detail = carried
            .lines()
            .position(|l| l.contains("../concept/b.yml"))
            .unwrap();
        std::fs::write(
            &a,
            format!(
                "{carried}links:\n  - target: ../concept/b.yml\n    relationship: relates-to\n"
            ),
        )
        .unwrap();
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        let out = exchange(
            &root,
            vec![
                open(&root, "concept/b.yml", &text),
                json!({
                    "jsonrpc": "2.0", "id": 4, "method": "textDocument/references",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/b.yml")},
                        "position": {"line": 0, "character": 0},
                        "context": {"includeDeclaration": false},
                    },
                }),
            ],
        );
        let refs = out.iter().find(|m| m["id"] == 4).unwrap()["result"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(refs.len(), 1);
        assert_ne!(refs[0]["range"]["start"]["line"], detail);
        assert_eq!(refs[0]["range"]["start"]["line"], record_lines + 1);
    }

    /// No line of a record is a `target:` under the cursor: not one the tool wrote, where the
    /// words sit behind `detail:`, and not a block scalar written by hand, where they can
    /// open a line (#2374).
    #[test]
    fn a_record_line_is_not_a_target_under_the_cursor() {
        use crate::findings::fixture::{carrying, LOADED};
        let (_t, root) = fixture();
        let node = std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        let written = carrying(&node, &format!("{LOADED} target: ../concept/b.yml"));
        let by_hand = format!(
            "{node}yidam:\n  findings:\n    - id: 4f2a1c9d0e11\n      check: reader-doubt\n      detail: |\n        the edge in doubt is\n        target: ../concept/b.yml\n      standing: open\n"
        );
        for text in [written, by_hand] {
            let from = node.lines().count();
            let mut messages = vec![open(&root, "concept/a.yml", &text)];
            for (n, line) in text.lines().enumerate().skip(from) {
                messages.push(json!({
                    "jsonrpc": "2.0", "id": 100 + n, "method": "textDocument/definition",
                    "params": {
                        "textDocument": {"uri": uri(&root, "concept/a.yml")},
                        "position": {"line": n, "character": line.len().saturating_sub(4)},
                    },
                }));
            }
            let out = exchange(&root, messages);
            for n in from..text.lines().count() {
                assert_eq!(
                    out.iter().find(|m| m["id"] == 100 + n).unwrap()["result"],
                    Value::Null,
                    "line {n} of:\n{text}"
                );
            }
            // The node's own edge, above the block, still resolves.
            let out = exchange(
                &root,
                vec![
                    open(&root, "concept/a.yml", &text),
                    json!({
                        "jsonrpc": "2.0", "id": 2, "method": "textDocument/definition",
                        "params": {
                            "textDocument": {"uri": uri(&root, "concept/a.yml")},
                            "position": {"line": 4, "character": 20},
                        },
                    }),
                ],
            );
            assert_eq!(
                out.iter().find(|m| m["id"] == 2).unwrap()["result"]["uri"],
                uri(&root, "concept/b.yml")
            );
        }
    }

    /// F2 on a corpus node offers its stem; F2 anywhere else offers nothing.
    #[test]
    fn prepare_rename_is_offered_only_on_a_node() {
        let (_t, root) = fixture();
        let ask = |id: &str| {
            json!({
                "jsonrpc": "2.0", "id": 5, "method": "textDocument/prepareRename",
                "params": {
                    "textDocument": {"uri": uri(&root, id)},
                    "position": {"line": 0, "character": 0},
                },
            })
        };
        let out = exchange(&root, vec![ask("concept/a.yml")]);
        assert_eq!(
            out.iter().find(|m| m["id"] == 5).unwrap()["result"]["placeholder"],
            "a"
        );
        let out = exchange(&root, vec![ask("concept.ont.yml")]);
        assert_eq!(
            out.iter().find(|m| m["id"] == 5).unwrap()["result"],
            Value::Null,
            "a class definition is not a node"
        );
    }

    /// The whole rename as one edit: the inbound rewrite *and* the file move.
    ///
    /// A rename whose edits landed without the move would be exactly the broken state the
    /// gate forbids, which is why this uses `documentChanges` — `changes` cannot carry it.
    #[test]
    fn rename_produces_one_workspace_edit_carrying_the_move() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![json!({
                "jsonrpc": "2.0", "id": 6, "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri(&root, "concept/b.yml")},
                    "position": {"line": 0, "character": 0},
                    "newName": "beta",
                },
            })],
        );
        let changes = out.iter().find(|m| m["id"] == 6).unwrap()["result"]["documentChanges"]
            .as_array()
            .unwrap()
            .clone();

        let mv = changes.iter().find(|c| c["kind"] == "rename").unwrap();
        assert_eq!(mv["oldUri"], uri(&root, "concept/b.yml"));
        assert_eq!(mv["newUri"], uri(&root, "concept/beta.yml"));

        let edit = changes
            .iter()
            .find(|c| c["textDocument"]["uri"] == uri(&root, "concept/a.yml"))
            .expect("a.yml points at b.yml");
        let range = &edit["edits"][0]["range"];
        assert_eq!(edit["edits"][0]["newText"], "../concept/beta.yml");
        assert_eq!(range["start"]["line"], 4);
        // The span covers the value and not the key.
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        let line = text.lines().nth(4).unwrap();
        let start = range["start"]["character"].as_u64().unwrap() as usize;
        let end = range["end"]["character"].as_u64().unwrap() as usize;
        assert_eq!(&line[start..end], "../concept/b.yml");

        // Nothing was written: the client applies it, which is what keeps undo working.
        assert!(root.join(".yidam/corpus/concept/b.yml").is_file());
    }

    /// F2 is a mover like the command, so it records where the node came from (#1180). The
    /// edit follows the move and names the new file, which is the only one that exists once
    /// the move has been applied.
    #[test]
    fn a_rename_records_where_the_node_came_from_after_the_move() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![json!({
                "jsonrpc": "2.0", "id": 6, "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri(&root, "concept/b.yml")},
                    "position": {"line": 0, "character": 0},
                    "newName": "beta",
                },
            })],
        );
        let changes = out.iter().find(|m| m["id"] == 6).unwrap()["result"]["documentChanges"]
            .as_array()
            .unwrap()
            .clone();

        let mv = changes.iter().position(|c| c["kind"] == "rename").unwrap();
        let at = changes
            .iter()
            .position(|c| c["textDocument"]["uri"] == uri(&root, "concept/beta.yml"))
            .expect("an edit to the moved node under its new name");
        assert!(at > mv, "the edit must follow the move: {changes:?}");
        let edit = &changes[at]["edits"][0];
        assert_eq!(edit["newText"], "moved-from: ../concept/b.yml\n");
        let text = std::fs::read_to_string(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        assert_eq!(
            edit["range"]["start"]["line"],
            text.lines().count(),
            "{edit}"
        );
    }

    /// A cross-class move re-relativizes the mover's own links, and F2 carries those edits
    /// (#1193). They name the file at its new path, which exists only once the move is
    /// applied, so they must follow it — and their text is the old path's.
    #[test]
    fn a_cross_class_rename_rewrites_the_movers_own_links_after_the_move() {
        let (_t, root) = fixture();
        let corpus = root.join(".yidam/corpus");
        std::fs::write(
            corpus.join("gauge.ont.yml"),
            "class: gauge\nlabel: Gauge\ndescription: An instrument.\n",
        )
        .unwrap();
        std::fs::create_dir_all(corpus.join("gauge")).unwrap();
        std::fs::write(
            corpus.join("concept/c.yml"),
            "class: concept\nlabel: C\ndescription: The third.\nlinks:\n  - target: ./a.yml\n    relationship: relates-to\n",
        )
        .unwrap();
        let out = exchange(
            &root,
            vec![json!({
                "jsonrpc": "2.0", "id": 6, "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri(&root, "concept/c.yml")},
                    "position": {"line": 0, "character": 0},
                    "newName": "gauge/c",
                },
            })],
        );
        let changes = out.iter().find(|m| m["id"] == 6).unwrap()["result"]["documentChanges"]
            .as_array()
            .unwrap()
            .clone();

        let mv = changes.iter().position(|c| c["kind"] == "rename").unwrap();
        let at = changes
            .iter()
            .position(|c| c["textDocument"]["uri"] == uri(&root, "gauge/c.yml"))
            .expect("edits to the moved node under its new name");
        assert!(at > mv, "the edits must follow the move: {changes:?}");
        let edits = changes[at]["edits"].as_array().unwrap();
        let link = edits
            .iter()
            .find(|e| e["newText"] == "../concept/a.yml")
            .unwrap_or_else(|| panic!("the mover's link edit was dropped: {edits:?}"));
        let range = &link["range"];
        assert_eq!(range["start"]["line"], 4);
        let text = std::fs::read_to_string(corpus.join("concept/c.yml")).unwrap();
        let line = text.lines().nth(4).unwrap();
        let start = range["start"]["character"].as_u64().unwrap() as usize;
        let end = range["end"]["character"].as_u64().unwrap() as usize;
        assert_eq!(&line[start..end], "./a.yml");
        assert!(
            edits
                .iter()
                .any(|e| e["newText"] == "moved-from: ../concept/c.yml\n"),
            "{edits:?}"
        );
        assert_eq!(
            changes
                .iter()
                .filter(|c| c["textDocument"]["uri"] == uri(&root, "gauge/c.yml"))
                .count(),
            1,
            "one edit list for the moved node: {changes:?}"
        );
    }

    // ── columns ──────────────────────────────────────────────────────────────
    //
    // An LSP `character` counts UTF-16 code units. `é` is two bytes, one `char` and one unit;
    // `𝒜` is four bytes, one `char` and two units. So a byte count is wrong on both, and a
    // `char` count is wrong on the second only.

    /// The text a client selects for `range` in `text`, counting columns as it does. Panics
    /// on a column past the end of the line, which a client would clamp and hide.
    fn selected(text: &str, range: &Value) -> String {
        let at = |end: &str, field: &str| range[end][field].as_u64().unwrap() as usize;
        assert_eq!(at("start", "line"), at("end", "line"), "{range}");
        let line = text.lines().nth(at("start", "line")).unwrap();
        let line: Vec<u16> = line.encode_utf16().collect();
        let (start, end) = (at("start", "character"), at("end", "character"));
        assert!(end <= line.len(), "{range} ends past column {}", line.len());
        String::from_utf16(&line[start..end]).unwrap()
    }

    /// `concept/a.yml` pointing at `concept/<stem>.yml`, which exists; the text of the former.
    fn point_at(root: &Path, stem: &str) -> String {
        let concept = root.join(".yidam/corpus/concept");
        std::fs::rename(concept.join("b.yml"), concept.join(format!("{stem}.yml"))).unwrap();
        let text = format!(
            "class: concept\nlabel: A\ndescription: The first.\nlinks:\n  - target: \"../concept/{stem}.yml\" # é𝒜\n    relationship: relates-to\n"
        );
        std::fs::write(concept.join("a.yml"), &text).unwrap();
        text
    }

    /// One request at a position, against `id` opened with `text`.
    fn ask(root: &Path, method: &str, id: &str, text: &str, at: (usize, usize)) -> Value {
        let out = exchange(
            root,
            vec![
                open(root, id, text),
                json!({
                    "jsonrpc": "2.0", "id": 20, "method": method,
                    "params": {
                        "textDocument": {"uri": uri(root, id)},
                        "position": {"line": at.0, "character": at.1},
                        "newName": "beta",
                    },
                }),
            ],
        );
        out.iter().find(|m| m["id"] == 20).unwrap()["result"].clone()
    }

    /// The edits a rename to `beta` makes to `id`.
    fn rename_edits(root: &Path, from: &str, id: &str) -> Vec<Value> {
        let text = on_disk(root, from);
        let result = ask(root, "textDocument/rename", from, &text, (0, 0));
        result["documentChanges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["textDocument"]["uri"] == uri(root, id))
            .unwrap_or_else(|| panic!("no edits to {id}: {result}"))["edits"]
            .as_array()
            .unwrap()
            .clone()
    }

    /// The question set's citations are in the same edit, each at its own span (#2670).
    #[test]
    fn a_rename_edits_the_question_sets_citations() {
        let (_t, root) = fixture();
        let bench = root.join(".yidam/bench");
        std::fs::create_dir_all(&bench).unwrap();
        let row = "  - {id: é, question: What is concept/b?, kind: multi-hop, \
                   cites: [concept/a, concept/b], also: [[concept/b, concept/c]]}";
        let text = format!("version: 1\nquestions:\n{row}\n");
        std::fs::write(bench.join("questions.yml"), &text).unwrap();
        let node = on_disk(&root, "concept/b.yml");
        let result = ask(&root, "textDocument/rename", "concept/b.yml", &node, (0, 0));
        let set = path_to_uri(&bench.join("questions.yml"));
        let changes = result["documentChanges"].as_array().unwrap();
        let of_set = changes.iter().find(|c| c["textDocument"]["uri"] == set);
        let edits = of_set.unwrap()["edits"].as_array().unwrap();
        assert_eq!(edits.len(), 2, "{edits:?}");
        for e in edits {
            assert_eq!(selected(&text, &e["range"]), "concept/b");
            assert_eq!(e["newText"], "concept/beta");
        }
        assert_ne!(edits[0]["range"], edits[1]["range"]);
        assert!(edits.iter().all(|e| {
            let at = e["range"]["start"]["character"].as_u64().unwrap() as usize;
            at > row.chars().position(|c| c == '[').unwrap()
        }));
    }

    /// So are the goal set's expected answers, each in the form it was written in (#2718).
    #[test]
    fn a_rename_edits_the_goal_sets_expected_answers() {
        let (_t, root) = fixture();
        let bench = root.join(".yidam/bench");
        std::fs::create_dir_all(&bench).unwrap();
        let text = "version: 1\ngoals:\n  - {id: é, flat: concept/b, anchored: concept, \
                    expect: [concept/a, concept/b.yml]}\n";
        std::fs::write(bench.join("goals.yml"), text).unwrap();
        let node = on_disk(&root, "concept/b.yml");
        let result = ask(&root, "textDocument/rename", "concept/b.yml", &node, (0, 0));
        let set = path_to_uri(&bench.join("goals.yml"));
        let changes = result["documentChanges"].as_array().unwrap();
        let of_set = changes.iter().find(|c| c["textDocument"]["uri"] == set);
        let edits = of_set.unwrap()["edits"].as_array().unwrap();
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(selected(text, &edits[0]["range"]), "concept/b.yml");
        assert_eq!(edits[0]["newText"], "concept/beta.yml");
    }

    #[test]
    fn a_rename_selects_the_whole_of_an_accented_target() {
        let (_t, root) = fixture();
        let text = point_at(&root, "café");
        let edits = rename_edits(&root, "concept/café.yml", "concept/a.yml");
        assert_eq!(selected(&text, &edits[0]["range"]), "../concept/café.yml");
    }

    #[test]
    fn a_rename_selects_the_whole_of_a_target_outside_the_bmp() {
        let (_t, root) = fixture();
        let text = point_at(&root, "𝒜𝒷");
        let edits = rename_edits(&root, "concept/𝒜𝒷.yml", "concept/a.yml");
        assert_eq!(selected(&text, &edits[0]["range"]), "../concept/𝒜𝒷.yml");
    }

    /// Each target in a flow list is its own: the cursor picks one to follow, and a rename
    /// selects every one that names the node rather than the first text that matches.
    #[test]
    fn a_flow_mappings_targets_are_followed_and_renamed_each_at_its_own_span() {
        let (_t, root) = fixture();
        let line = "links: [{relationship: \"../concept/b.yml\", target: ../concept/b.yml}, {relationship: y, target: ../concept/b.yml}, {relationship: z, target: ../concept/a.yml}]";
        let text = format!("class: concept\nlabel: A\n{line}\n");
        std::fs::write(root.join(".yidam/corpus/concept/a.yml"), &text).unwrap();
        let spans: Vec<usize> = line
            .match_indices("target: ")
            .map(|(i, t)| i + t.len())
            .collect();

        for (at, id) in spans
            .iter()
            .zip(["concept/b.yml", "concept/b.yml", "concept/a.yml"])
        {
            let found = ask(
                &root,
                "textDocument/definition",
                "concept/a.yml",
                &text,
                (2, at + 3),
            );
            assert_eq!(found["uri"], uri(&root, id));
        }
        let edits = rename_edits(&root, "concept/b.yml", "concept/a.yml");
        let starts: Vec<u64> = edits
            .iter()
            .map(|e| e["range"]["start"]["character"].as_u64().unwrap())
            .collect();
        assert_eq!(starts, [spans[0] as u64, spans[1] as u64]);
        for e in &edits {
            assert_eq!(selected(&text, &e["range"]), "../concept/b.yml");
        }
    }

    /// The line being replaced names the node's previous stem.
    #[test]
    fn a_rename_replaces_the_whole_moved_from_line() {
        let (_t, root) = fixture();
        let old = "moved-from: ../concept/𝒜𝒷.yml";
        let text = format!("class: concept\nlabel: B\ndescription: The second.\n{old}\n");
        std::fs::write(root.join(".yidam/corpus/concept/b.yml"), &text).unwrap();
        let edits = rename_edits(&root, "concept/b.yml", "concept/beta.yml");
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(selected(&text, &edits[0]["range"]), old);
    }

    /// With no final newline the new line is inserted at the end of the last one, and a
    /// column short of it splits what the author wrote.
    #[test]
    fn a_moved_from_line_is_added_past_the_end_of_an_unterminated_line() {
        for last in ["description: Un café", "description: The set 𝒜𝒷"] {
            let (_t, root) = fixture();
            let text = format!("class: concept\nlabel: B\n{last}");
            std::fs::write(root.join(".yidam/corpus/concept/b.yml"), &text).unwrap();
            let edits = rename_edits(&root, "concept/b.yml", "concept/beta.yml");
            assert_eq!(edits.len(), 1, "{edits:?}");
            assert_eq!(
                edits[0]["range"]["start"],
                json!({"line": 2, "character": last.encode_utf16().count()}),
                "{last}"
            );
        }
    }

    #[test]
    fn hover_selects_the_whole_of_a_non_ascii_target() {
        for stem in ["café", "𝒜𝒷"] {
            let (_t, root) = fixture();
            let text = point_at(&root, stem);
            let hover = ask(&root, "textDocument/hover", "concept/a.yml", &text, (4, 14));
            assert_eq!(
                selected(&text, &hover["range"]),
                format!("../concept/{stem}.yml")
            );
        }
    }

    /// The cursor is on the target up to the value's last column and not past it, for each
    /// request that reads one. `references` off a target answers for the file itself, whose
    /// one inbound edge is in the other node.
    #[test]
    fn a_cursor_past_a_non_ascii_target_is_not_on_it() {
        for stem in ["café", "𝒜𝒷"] {
            let (_t, root) = fixture();
            let text = point_at(&root, stem);
            let target = format!("concept/{stem}.yml");
            // `  - target: "` is thirteen columns.
            let end = 13 + format!("../{target}").encode_utf16().count();
            let at = |method: &str, column: usize| {
                ask(&root, method, "concept/a.yml", &text, (4, column))
            };

            let on = at("textDocument/definition", end);
            assert_eq!(on["uri"], uri(&root, &target));
            assert_eq!(at("textDocument/definition", end + 1), Value::Null);

            assert_ne!(at("textDocument/hover", end), Value::Null);
            assert_eq!(at("textDocument/hover", end + 1), Value::Null);

            let on = at("textDocument/references", end);
            assert_eq!(on[0]["uri"], uri(&root, "concept/a.yml"));
            let off = at("textDocument/references", end + 1);
            assert_eq!(off[0]["uri"], uri(&root, &target));
        }
    }

    /// Completion counted UTF-16 units before the others did; this keeps it there.
    #[test]
    fn completion_replaces_the_whole_of_a_non_ascii_target() {
        for stem in ["café", "𝒜𝒷"] {
            let (_t, root) = fixture();
            let text = point_at(&root, stem);
            let end = 13 + format!("../concept/{stem}.yml").encode_utf16().count();
            let items = complete(&root, "concept/a.yml", &text, 4, end);
            assert_eq!(
                selected(&text, &items[0]["textEdit"]["range"]),
                format!("../concept/{stem}.yml")
            );
        }
    }

    /// A refusal is an error, not an empty edit.
    ///
    /// An editor that showed "renamed" and changed nothing is the worst outcome available.
    #[test]
    fn a_rename_onto_an_existing_node_is_refused_as_an_error() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![json!({
                "jsonrpc": "2.0", "id": 7, "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri(&root, "concept/b.yml")},
                    "position": {"line": 0, "character": 0},
                    "newName": "a",
                },
            })],
        );
        let message = out.iter().find(|m| m["id"] == 7).unwrap();
        assert!(message["result"].is_null());
        assert!(message["error"]["message"]
            .as_str()
            .unwrap()
            .contains("already exists"));
    }

    /// `class/name` moves between classes; a bare stem stays put.
    #[test]
    fn a_new_name_with_a_slash_moves_the_node() {
        let (_t, root) = fixture();
        std::fs::write(
            root.join(".yidam/corpus/gauge.ont.yml"),
            "class: gauge\nlabel: Gauge\ndescription: An instrument.\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join(".yidam/corpus/gauge")).unwrap();
        let out = exchange(
            &root,
            vec![json!({
                "jsonrpc": "2.0", "id": 8, "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri(&root, "concept/b.yml")},
                    "position": {"line": 0, "character": 0},
                    "newName": "gauge/moved",
                },
            })],
        );
        let changes = out.iter().find(|m| m["id"] == 8).unwrap()["result"]["documentChanges"]
            .as_array()
            .unwrap()
            .clone();
        let mv = changes.iter().find(|c| c["kind"] == "rename").unwrap();
        assert_eq!(mv["newUri"], uri(&root, "gauge/moved.yml"));
    }

    #[test]
    fn exit_ends_the_loop() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![
                json!({"jsonrpc": "2.0", "id": 9, "method": "shutdown"}),
                json!({"jsonrpc": "2.0", "method": "exit"}),
                json!({"jsonrpc": "2.0", "id": 10, "method": "shutdown"}),
            ],
        );
        assert!(out.iter().any(|m| m["id"] == 9));
        assert!(
            !out.iter().any(|m| m["id"] == 10),
            "nothing is served after exit"
        );
    }

    /// An unknown request gets an error rather than silence, and not a `null` that says it worked.
    ///
    /// A client blocking forever on a method this server does not implement is a hang, and a
    /// hang reads as a broken install.
    #[test]
    fn an_unknown_request_is_answered() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![
                json!({"jsonrpc": "2.0", "id": 11, "method": "textDocument/codeLens", "params": {}}),
            ],
        );
        let answer = out.iter().find(|m| m["id"] == 11).unwrap();
        assert_eq!(answer["error"]["code"], -32601, "{answer}");
    }

    // ── completion ───────────────────────────────────────────────────────────

    /// A corpus whose ontology has something to say: two declared out-edges, one `in` edge
    /// that is written on the other side, and one relationship in use that nobody declares.
    fn completion_fixture() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        let corpus = root.join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("concept")).unwrap();
        std::fs::create_dir_all(corpus.join("gauge")).unwrap();
        std::fs::write(
            corpus.join("concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit of understanding.\nedges:\n  - relationship: relates-to\n    target: concept\n    direction: out\n    description: A bare association.\n  - relationship: measured-by\n    target: gauge\n    direction: out\n    description: A gauge measures this.\n  - relationship: observed-by\n    target: gauge\n    direction: in\n    description: Authored on the gauge.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("gauge.ont.yml"),
            "class: gauge\nlabel: Gauge\ndescription: An instrument.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("concept/a.yml"),
            "class: concept\nlabel: A\ndescription: The first.\nlinks:\n  - relationship: relates-to\n    target: ../concept/b.yml\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("concept/b.yml"),
            "class: concept\nlabel: B\ndescription: The second.\nlinks:\n  - relationship: mentions\n    target: ../gauge/g.yml\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("gauge/g.yml"),
            "class: gauge\nlabel: G\ndescription: A gauge.\n",
        )
        .unwrap();
        (tmp, root)
    }

    /// Open `id` with `text` and ask for completion at `line`:`character`; the reply's result.
    fn complete(root: &Path, id: &str, text: &str, line: usize, character: usize) -> Value {
        let out = exchange(
            root,
            vec![
                open(root, id, text),
                json!({
                    "jsonrpc": "2.0", "id": 12, "method": "textDocument/completion",
                    "params": {
                        "textDocument": {"uri": uri(root, id)},
                        "position": {"line": line, "character": character},
                    },
                }),
            ],
        );
        out.iter().find(|m| m["id"] == 12).unwrap()["result"].clone()
    }

    fn labels(result: &Value) -> Vec<String> {
        result
            .as_array()
            .unwrap_or_else(|| panic!("a list, not {result}"))
            .iter()
            .map(|i| i["label"].as_str().unwrap().to_string())
            .collect()
    }

    fn on_disk(root: &Path, id: &str) -> String {
        std::fs::read_to_string(root.join(".yidam/corpus").join(id)).unwrap()
    }

    /// The extension's three trigger characters: a space after the key, and the two a path
    /// is typed with.
    #[test]
    fn completion_is_declared() {
        let (_t, root) = fixture();
        let out = exchange(
            &root,
            vec![json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})],
        );
        assert_eq!(
            out[0]["result"]["capabilities"]["completionProvider"]["triggerCharacters"],
            json!([" ", "/", "."])
        );
    }

    /// On a `relationship:` line: the class's declared out-edges first, then the one its
    /// instances use undeclared. `observed-by` is declared `in`, so it is written elsewhere.
    #[test]
    fn a_relationship_position_offers_the_ontologys_relationships() {
        let (_t, root) = completion_fixture();
        // `    relationship: relates-to`, the cursor inside the value.
        let result = complete(
            &root,
            "concept/a.yml",
            &on_disk(&root, "concept/a.yml"),
            4,
            20,
        );
        assert_eq!(labels(&result), ["measured-by", "relates-to", "mentions"]);
        let items = result.as_array().unwrap();
        assert_eq!(items[0]["kind"], 20, "EnumMember");
        assert_eq!(items[0]["detail"], "→ gauge");
        assert_eq!(items[2]["detail"], "in use — 1×");
        let sort: Vec<&str> = items
            .iter()
            .map(|i| i["sortText"].as_str().unwrap())
            .collect();
        assert_eq!(sort, ["00000", "00001", "10002"], "licensed edges first");
        // What is typed is replaced, not appended to.
        assert_eq!(
            items[1]["textEdit"],
            json!({
                "range": {"start": {"line": 4, "character": 18}, "end": {"line": 4, "character": 28}},
                "newText": "relates-to",
            })
        );
    }

    /// On a `target:` line: nodes of the class the relationship above it declares, as paths
    /// from the editing node, never the node itself.
    #[test]
    fn a_target_position_offers_nodes() {
        let (_t, root) = completion_fixture();
        // `    target: ../concept/b.yml`, under `relates-to`.
        let result = complete(
            &root,
            "concept/a.yml",
            &on_disk(&root, "concept/a.yml"),
            5,
            14,
        );
        assert_eq!(labels(&result), ["b.yml"]);
        let item = &result[0];
        assert_eq!(item["kind"], 17, "File");
        assert_eq!(item["detail"], "B · concept");
        assert_eq!(
            item["textEdit"]["range"],
            json!({"start": {"line": 5, "character": 12}, "end": {"line": 5, "character": 28}})
        );
    }

    /// Anywhere else is an empty list — not `null`, and not an error a client reports.
    #[test]
    fn a_position_that_is_neither_offers_nothing() {
        let (_t, root) = completion_fixture();
        let text = on_disk(&root, "concept/a.yml");
        for (line, character) in [(1, 8), (3, 3), (40, 0)] {
            let result = complete(&root, "concept/a.yml", &text, line, character);
            assert_eq!(result, json!([]), "line {line}");
        }
    }

    /// The line and the relationship it sits under are read from the buffer, so an edge typed
    /// but not saved completes. On disk, line 7 does not exist.
    #[test]
    fn completion_reads_the_unsaved_buffer() {
        let (_t, root) = completion_fixture();
        let saved = on_disk(&root, "concept/a.yml");
        let typed = format!("{saved}  - relationship: measured-by\n    target: \n");
        let result = complete(&root, "concept/a.yml", &typed, 7, 12);
        assert_eq!(labels(&result), ["../gauge/g.yml"]);
        assert_eq!(result[0]["detail"], "G · gauge");
        assert_eq!(on_disk(&root, "concept/a.yml"), saved);
    }

    /// RFC-0072 §6: link completion is unchanged for edges that declare a bound. The same
    /// fixture with `cardinality:` on every edge answers both positions exactly as without.
    #[test]
    fn a_declared_cardinality_leaves_completion_as_it_was() {
        let answers = |root: &Path| {
            let text = on_disk(root, "concept/a.yml");
            let typed = format!("{text}  - relationship: measured-by\n    target: \n");
            (
                complete(root, "concept/a.yml", &text, 4, 20),
                complete(root, "concept/a.yml", &text, 5, 14),
                complete(root, "concept/a.yml", &typed, 7, 12),
            )
        };
        let (_t, plain) = completion_fixture();
        let (_u, bounded) = completion_fixture();
        let class = bounded.join(".yidam/corpus/concept.ont.yml");
        let text = std::fs::read_to_string(&class).unwrap();
        let with = text
            .replace(
                "direction: out\n    description: A bare association.\n",
                "direction: out\n    description: A bare association.\n    cardinality: one\n",
            )
            .replace(
                "direction: out\n    description: A gauge measures this.\n",
                "direction: out\n    cardinality: zero-or-one\n    description: A gauge measures this.\n",
            )
            .replace(
                "direction: in\n",
                "direction: in\n    cardinality: many\n",
            );
        assert_eq!(with.matches("cardinality:").count(), 3, "{with}");
        std::fs::write(&class, with).unwrap();

        let (bounded_answers, plain_answers) = (answers(&bounded), answers(&plain));
        assert_eq!(
            labels(&bounded_answers.0),
            ["measured-by", "relates-to", "mentions"]
        );
        assert_eq!(bounded_answers, plain_answers);
    }

    /// `declared_out` reads an edge that declares a bound as it reads one that does not: by
    /// its direction alone, with no direction meaning `out`.
    #[test]
    fn declared_out_reads_an_edge_that_declares_a_bound() {
        let (_t, root) = completion_fixture();
        std::fs::write(
            root.join(".yidam/corpus/concept.ont.yml"),
            "class: concept\nlabel: Concept\ndescription: A unit.\nedges:\n\
             \x20 - relationship: relates-to\n    target: concept\n    cardinality: one\n\
             \x20 - relationship: measured-by\n    target: gauge\n    direction: out\n    \
             cardinality: many\n\
             \x20 - relationship: observed-by\n    target: gauge\n    direction: in\n    \
             cardinality: one\n",
        )
        .unwrap();
        let graph = graph_data(&crate::corpus::Corpus::open(&root));
        let out: Vec<(&str, Option<&str>)> = declared_out(&graph, "concept", None)
            .iter()
            .map(|e| (e.relationship.as_str(), e.cardinality.as_deref()))
            .collect();
        assert_eq!(
            out,
            [("relates-to", Some("one")), ("measured-by", Some("many"))]
        );
        assert_eq!(
            declared_out(&graph, "concept", Some("relates-to")).len(),
            1,
            "a bound does not hide the edge from the relationship filter"
        );
    }

    /// RFC-0071 §6 and RFC-0072 §6: the three class checks reach the editor as diagnostics on
    /// the class file, as every lint check does, with each check's own level.
    #[test]
    fn the_metric_and_cardinality_checks_are_diagnostics_on_the_class_file() {
        let (_t, root) = fixture();
        let class = "class: concept\nlabel: Concept\ndescription: A unit of understanding.\n\
                     properties:\n  - name: share\n    type: number\n    unit: percent\n    \
                     description: A share.\n\
                     edges:\n  - relationship: relates-to\n    target: concept\n    \
                     cardinality: one\n\
                     \x20 - relationship: relates-to\n    target: concept\n    \
                     direction: out\n    cardinality: many\n\
                     metrics:\n  - name: total_share\n    aggregate: sum\n    over: share\n\
                     \x20 - name: middle\n    aggregate: median\n    over: share\n";
        std::fs::write(root.join(".yidam/corpus/concept.ont.yml"), class).unwrap();
        let out = exchange(&root, vec![open(&root, "concept.ont.yml", class)]);
        let mine = out
            .iter()
            .filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .find(|m| m["params"]["uri"] == uri(&root, "concept.ont.yml"))
            .unwrap_or_else(|| panic!("no diagnostics for the class file: {out:#?}"));
        let diagnostics = mine["params"]["diagnostics"].as_array().unwrap();
        for (code, severity) in [
            ("metric-declaration-invalid", ERROR),
            ("metric-sums-a-ratio", WARNING),
            ("edge-cardinality-invalid", ERROR),
        ] {
            let d = diagnostics
                .iter()
                .find(|d| d["code"] == code)
                .unwrap_or_else(|| panic!("no `{code}`: {diagnostics:#?}"));
            assert_eq!(d["severity"], severity, "{d:#}");
        }
    }

    /// The ranking, read from the files `graph.test.ts` reads, so the server and the
    /// extension cannot each be right about a different list.
    #[test]
    fn the_completion_ranking_is_the_shared_fixture() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sdks/parity/fixtures/link_completion");
        let graph: GraphReport =
            serde_json::from_str(&std::fs::read_to_string(dir.join("graph.json")).unwrap())
                .unwrap();
        let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        cases.sort();
        assert!(!cases.is_empty(), "no fixtures in {}", dir.display());

        for path in &cases {
            let fx: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let input = &fx["input"];
            let candidates = match input["kind"].as_str().unwrap() {
                "relationship" => relationship_candidates(&graph, input["class"].as_str().unwrap()),
                "target" => target_candidates(
                    &graph,
                    input["from"].as_str().unwrap(),
                    input["relationship"].as_str().unwrap(),
                ),
                other => panic!("{name}: no completion kind {other}"),
            };
            let got = sorted(candidates);
            let strings = |key: &str| -> Vec<String> {
                fx["expected"][key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect()
            };
            let ranks: Vec<u8> = fx["expected"]["ranks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_integer().unwrap() as u8)
                .collect();
            let labels: Vec<String> = got.iter().map(|(c, _)| c.label.clone()).collect();
            assert_eq!(labels, strings("labels"), "{name}");
            let got_ranks: Vec<u8> = got.iter().map(|(c, _)| c.rank).collect();
            assert_eq!(got_ranks, ranks, "{name}");
            let details: Vec<String> = got.iter().map(|(c, _)| c.detail.clone()).collect();
            assert_eq!(details, strings("details"), "{name}");
        }
    }
}
