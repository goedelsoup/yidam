//! What this server was asked, so a corpus can say whether it has ever been read.
//!
//! # The asymmetry this closes
//!
//! This repository can tell you, for every node, who asserted it, when, under what review, and
//! what it looked like at any commit. Until this module it could not tell you whether any node
//! had ever been *read*. `serve --mcp` wrote nothing at all — not a log, not a counter — and
//! thirteen tools dispatched, returned, and the process forgot.
//!
//! RFC-0015 exists specifically to make testimony visible rather than merely asserted, on the
//! argument that a philosophy you cannot see is a philosophy you cannot use. The same argument
//! applies unchanged to the consumption side, where nothing was visible at all. Four questions
//! a corpus could not ask about itself, and can once a record exists:
//!
//! - Which queries returned nothing? That set is the most direct empirical evidence of what a
//!   corpus is missing, and [`super::tools::call`] used to discard it.
//! - Did the degraded keyword path serve real traffic? `retrieve` reported `degraded: true`
//!   per call and nothing aggregated it, so *this corpus has been answering from keyword
//!   search for a month* was not a statement anyone could make.
//! - Did anything act on a clock? Four freshness clocks, and no closing evidence that a single
//!   one was ever discharged through this surface.
//! - How much of the corpus is the read surface actually reaching?
//!
//! # What it may author, which RFC-0026 already settled
//!
//! > A run authors **operational** commits directly. Every **epistemic** commit it produces
//! > goes to a proposal branch, and nothing merges itself.
//!
//! A record of what was retrieved is unambiguously operational — it is closest to `index:` in
//! the commit vocabulary's own table — so this lands on the permitted side of an invariant that
//! already exists and needs no new authority concept. It is the reason this is scoped against
//! RFC-0026 rather than built standalone.
//!
//! # Why a gitignored file and not a commit per call
//!
//! *The history is the graph* is this repository's premise, and an orchestrator that "ran steps
//! and wrote a log file would be the first component to contradict the premise" — #460's own
//! words. The premise is kept and the hot path is not: every call appends a line here, and
//! folding the file into a `refresh:`-class commit is a scheduled run rather than something a
//! `tools/call` does. `git commit-tree` on the read path would make the cheapest tool call the
//! most expensive thing the server does, and would give `serve` a git-write path that
//! RFC-0029's identity gate currently guards for the `act` tier alone.
//!
//! The file is therefore a staging buffer, not the record of last resort, and [`ensure_ignored`]
//! refuses to open it anywhere git would offer to commit it. The fold is `yidam record --fold`
//! (#1018, `cmd/record/fold.rs`), which reads this file and never writes to it.
//!
//! # Why no plaintext query
//!
//! [`digest`] and never the words. A corpus served over `--http` is answering callers it cannot
//! authenticate, and a plaintext record would be a file of third parties' questions accumulating
//! in a working tree. The digest answers every question above — *which queries came back empty*
//! is a set with counts either way — and answers them identically on both transports, so there
//! is no transport-conditional record shape for anyone to reason about.
//!
//! The digest is plain, so whoever can read this file can check a guess against it. It stays on
//! this machine for that reason. The fold commits it only keyed (#2552, `cmd/record/key.rs`).
//!
//! # Which nodes, and what that gives away
//!
//! The last question above — how much of the corpus the read surface reaches — was not
//! answerable from a row count. `results: 3` says three nodes came back and not which three, so
//! *which nodes has `retrieve` never once returned* (#719's lead question, and the consumption
//! side of `lint`'s uncited check) had no complement to compute. [`node_ids`] is that set, on
//! `retrieve` lines only (#1020).
//!
//! **`retrieve` and no other tool.** `get_node` returns the node its caller named, so recording
//! it would answer *was this reached*, a different question with its own answer already in
//! `args_digest`. The listing and graph tools return what their arguments select rather than
//! what a question surfaced. `retrieve` is the one tool whose answer the corpus chose.
//!
//! **That second question was asked (#2303), and `yidam record --node` reads its answer out of
//! `args_digest`** (`cmd/record/by_node.rs`). An operator who withdraws a node wants the calls
//! that reached it. The lookup digests what a client would send to ask for the node and compares.
//! So the argument above holds, and no line changed. What a caller named is an argument, and an
//! argument is what this file keeps only a digest of. Writing the id beside it would name in the
//! clear what the digest withholds, for every node, to answer about one.
//!
//! **The lookup tells its reader nothing the file did not.** It checks guesses against a plain
//! digest, which anyone who can read this file can already do. It guesses node ids and the
//! contract's own arguments, never a caller's text. It reads only the local file: the fold's
//! digests are keyed, and it does not try them.
//!
//! **What it costs is certainty.** An unfiltered `claims` may have returned the node, and its
//! digest does not say. The lookup counts such calls each time and calls its answer a lower
//! bound. Recording what every tool returned would close that, at the price above.
//!
//! **This is closer to the query than a count is, and the argument above is reaffirmed rather
//! than assumed.** A returned id set is not the words, but it is a better index into them than
//! a digest: two calls that got the same ids asked related things, and the ids say roughly
//! what about. It is kept anyway, for three reasons. Every id is a name the served corpus
//! already publishes to any caller through `list_nodes`, so the line carries no text the
//! operator does not hold. No line names a caller — no address, no token, no session — so what
//! the ids link is one anonymous call to another. And an empty answer, the case most likely to
//! carry a question the corpus could not answer, records an empty set: the questions a corpus
//! is missing stay digests. What would change this argument is a line that names the caller,
//! and none does.
//!
//! # How many words `covers` could not place
//!
//! [`unmatched`] is the one number from a `covers` answer the line keeps (#1906): how many of the
//! question's content words matched no name in the corpus. Null on every other tool's line and on
//! a refusal. A count says *this question reached past the corpus's vocabulary*, which is the
//! gap signal, and says nothing a digest does not already withhold.
//!
//! # Which words, only when the corpus asks for them
//!
//! The words a corpus has no name for are the most identifying part of a question, the part a
//! reader could reconstruct it from. `[serve] record = true` therefore still keeps none of
//! them. `[serve] record_words = true` is a second declaration, and it adds `words`: what
//! `covers` could not place, and the class or relationship a query named that this corpus does
//! not have (#2135). It is off by default and never inferred from the first key, because every
//! corpus that set the first was told no text would be kept.
//!
//! The words stay in this file. The file is gitignored, and the fold counts a line without
//! copying its words, so no tracked file ever holds one (RFC-0095 §2).
//!
//! # Why it held nothing
//!
//! `reason`, `class` and `relationship` are kept for every recording corpus, because none of the
//! three is the caller's text. The code is from a frozen list, and the names are ones the corpus
//! has. [`super::reason`] holds that check.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{bail, Result};
use serde_json::{json, Value};

use super::reason::Reason;
use super::refusal::Refusal;
use crate::stderr::log_line;

/// The file every `tools/call` appends one line to, relative to the corpus root.
///
/// Under a directory of its own rather than a bare `.yidam/calls.jsonl`, because `.yidam/` is
/// otherwise entirely committed content and a single ignored file in it is an exception a reader
/// has to know about. A directory is the shape `.yidam/vault/` already established for bytes
/// that are produced rather than asserted.
pub(crate) const PATH: &str = ".yidam/record/calls.jsonl";

/// [`PATH`]'s directory.
///
/// Spelled out rather than taken from `Path::new(PATH).parent()`, which is an `Option` this
/// module would have to `expect` its way out of. The invariant is real — a relative path with a
/// separator in it has a parent — but asserting it at runtime spends an `#[expect]` on something
/// two constants in the same file can be checked against each other for, and every such
/// `expect` is a decision. [`the_two_constants_name_one_file`] is that check.
const DIR: &str = ".yidam/record";

/// An open, append-only record of what this server was asked.
///
/// `None` on [`ServerState`](super::ServerState) is the whole of the default behaviour: a corpus
/// that has not declared `[serve] record` gets a server that writes nothing, which is every
/// server this repository shipped before this module.
pub(crate) struct Record {
    file: std::fs::File,
    path: PathBuf,
    /// `[serve] record_words`: whether a line keeps the words the corpus had no name for.
    words: bool,
    /// Set by the first failed write, so a record that cannot be written degrades to silence
    /// rather than to one line of stderr per tool call.
    ///
    /// **Silence after one warning, and not a refusal.** A server's job is to answer, and a
    /// full disk is not a reason to stop answering; but a record that has silently stopped
    /// recording is a file somebody will later read as evidence that nothing was retrieved.
    /// The warning is the difference, and it is on stderr where the startup banner is.
    broken: AtomicBool,
}

impl Record {
    /// Open the record this corpus declared, or `None` where it declared none.
    ///
    /// Called from [`ServerState::load`](super::ServerState::load) before the corpus is walked,
    /// for `act_declared`'s reason: a server told to record and unable to must fail at the
    /// command rather than at the first call, and loading ten thousand nodes first would be the
    /// same refusal, later and more expensively.
    pub(crate) fn open(root: &Path, config: &crate::config::Config) -> Result<Option<Self>> {
        let serve = &config.strict()?.serve;
        let words = serve.record_words;
        if !serve.record {
            if words {
                bail!(
                    "`[serve] record_words = true` in {} without `record = true`.\n  The words \
                     are kept on the lines of the record, so there is nowhere to keep them.",
                    root.join(".yidam/config.toml").display()
                );
            }
            return Ok(None);
        }
        let path = root.join(PATH);
        let dir = root.join(DIR);
        ensure_ignored(root, &dir)?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| anyhow::anyhow!("creating {} ({e})", dir.display()))?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| {
                anyhow::anyhow!(
                    "`[serve] record = true` in {}, and {} could not be opened for appending \
                     ({e}).\n  A server that was told to record and cannot is a deployment that \
                     believes something false about itself.",
                    root.join(".yidam/config.toml").display(),
                    path.display()
                )
            })?;
        Ok(Some(Self {
            file,
            path,
            words,
            broken: false.into(),
        }))
    }

    /// Append one line for one `tools/call`.
    ///
    /// `commit` is read from the live snapshot rather than cached at [`Self::open`], because an
    /// `act` call reloads that snapshot and a record naming the commit the server *started* at
    /// would attribute a post-write read to the pre-write corpus.
    pub(crate) fn append(
        &self,
        commit: &str,
        tool: &str,
        args: &Value,
        outcome: &Result<Value, Refusal>,
        reason: &Reason,
        elapsed: Duration,
    ) {
        if self.broken.load(Ordering::Relaxed) {
            return;
        }
        let mut line = entry(commit, tool, args, outcome, reason, self.words, elapsed).to_string();
        line.push('\n');
        // One `write_all` of one line, on a handle opened `O_APPEND`, so two concurrent
        // appenders cannot interleave halves of a line. Over HTTP they are concurrent (#2715):
        // two calls answered at once each append here, in the order they finish.
        if let Err(e) = (&self.file).write_all(line.as_bytes()) {
            // Said by the first appender to fail and by no other.
            if self.broken.swap(true, Ordering::Relaxed) {
                return;
            }
            log_line!(
                "warning: could not append to {} ({e}) — this server is still answering, and \
                 has stopped recording. The record below this point is not evidence that \
                 nothing was retrieved.",
                self.path.display()
            );
        }
    }
}

/// One record line.
///
/// Every field is present on every line, including the ones that are null for the tool in hand.
/// That is the convention `degraded_reason`, `rejected` and `origin` already follow on the wire
/// and it exists for the same reason here: a reader testing a key must never have to
/// distinguish *nothing to report* from *a writer too old to report it*.
fn entry(
    commit: &str,
    tool: &str,
    args: &Value,
    outcome: &Result<Value, Refusal>,
    reason: &Reason,
    keep_words: bool,
    elapsed: Duration,
) -> Value {
    let body = outcome.as_ref().ok();
    json!({
        "at": unix_now(),
        // WHICH CORPUS ANSWERED. A reading is attributable to a corpus state the way every
        // other claim in this repository is; without it the record says a query came back
        // empty and cannot say what it was asked of.
        "commit": commit,
        "tool": tool,
        "args_digest": digest(args),
        // A REFUSAL IS A READING. The failure path is the one that answers "which queries
        // returned nothing", so it is recorded on the same line shape as a success rather
        // than dropped — which is what `tools::call` did with it before this module.
        "outcome": match outcome {
            Ok(_) => "ok",
            Err(_) => "error",
        },
        "results": body.and_then(results),
        "node_ids": body.and_then(|b| node_ids(tool, b)),
        "unmatched": body.and_then(|b| unmatched(tool, b)),
        "degraded": body.and_then(|b| b.get("degraded").and_then(Value::as_bool)),
        // A REJECTION IS NOT AN ABSENCE — `retrieve`'s own distinction, carried here because
        // collapsing it would put a caller's typo and a hole in the corpus in the same bucket,
        // and the empty-result set is the reason this record exists.
        "rejected": body.and_then(|b| b.get("rejected").map(|r| !r.is_null())),
        // WHY IT HELD NOTHING, as a code this repository froze and a name this corpus has. See
        // [`super::reason`] for what checks the name.
        "reason": reason.code,
        "class": reason.class,
        "relationship": reason.relationship,
        // THE CALLER'S OWN WORDS, and null unless the corpus asked for them by name. Null
        // rather than empty, so a reader can tell *not kept* from *none to keep*.
        "words": keep_words.then_some(&reason.words),
        "ms": elapsed.as_millis() as u64,
    })
}

/// How many rows a tool answered with, or `None` for a shape this cannot read.
///
/// **Exactly one top-level array, or nothing.** The tools do not share a key — `retrieve` and
/// `query` say `results`, `neighbors` says `neighbors`, `list_nodes` says `nodes`, `claims` says
/// `claims`, `licensed_edges` says `edges` — and a per-tool table here would be a second copy
/// of every response shape, drifting silently against the contract that froze them. The
/// structural rule needs no table and is honest about what it cannot count: a response with no
/// array, or with two, records `null` rather than a number somebody would read as a row count.
///
/// A count and not the ids. The ids are [`node_ids`], and only for `retrieve`.
fn results(body: &Value) -> Option<u64> {
    let mut arrays = body.as_object()?.values().filter_map(Value::as_array);
    let first = arrays.next()?;
    match arrays.next() {
        None => Some(first.len() as u64),
        Some(_) => None,
    }
}

/// Which nodes `retrieve` answered with, in rank order, or `None` for any other tool.
///
/// Each row's `id`, as the response spelled it: a local id, `pkg::class/name` for an installed
/// dependency, or a `yidam://` reference for a row from another corpus. A row whose id is null
/// — a path the resolver could not place — names no node and is left out, so the array can be
/// shorter than `results`. A rejection answers with no rows and records `[]`; the `rejected`
/// key already says why.
///
/// Read by tool name rather than by shape, unlike [`results`]: the question is about one tool,
/// and a structural rule would sweep `neighbors` and `list_nodes` into an answer about what
/// retrieval surfaced. See the module doc for why no other tool.
fn node_ids(tool: &str, body: &Value) -> Option<Vec<String>> {
    if tool != "retrieve" {
        return None;
    }
    let rows = body.get("results")?.as_array()?;
    Some(
        rows.iter()
            .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
            .collect(),
    )
}

/// How many of a `covers` question's words matched nothing, or `None` for any other tool.
///
/// Read by tool name, as [`node_ids`] is: another tool's `unmatched` key, if one ever grew one,
/// would answer a different question. The count and never the words; the module doc says why.
fn unmatched(tool: &str, body: &Value) -> Option<u64> {
    if tool != "covers" {
        return None;
    }
    body.get("unmatched")?.as_u64()
}

/// A stable digest of the arguments, and never the arguments.
///
/// Two spellings of the same call digest alike, which is what makes *this query has been asked
/// before* and *these forty calls were the same question* answerable at all. It holds because
/// `serde_json::Map` is a `BTreeMap` in this build — `preserve_order` is off, and
/// `a_digest_ignores_key_order` is the case that goes red if it is ever turned on.
pub(crate) fn digest(args: &Value) -> String {
    format!(
        "sha256:{}",
        crate::deps::sha256_hex(args.to_string().as_bytes())
    )
}

/// Seconds since the epoch, the shape `index/meta.json` already writes its `generated_at` in.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Refuse to open the record anywhere git would offer to commit it.
///
/// [`crate::cmd::vault`]'s guard, applied to the other directory under `.yidam/` that holds
/// produced rather than asserted bytes, and for the reason that makes it worth a refusal rather
/// than a warning: this repository's own protocols prescribe `git add -A`, so a tracked
/// `calls.jsonl` would be swept into the next commit and would then dirty the working tree after
/// every session anyone served.
///
/// `git check-ignore` is the authority rather than a `.gitignore` grep, because ignoring can come
/// from `.git/info/exclude` or a global file and a grep would report a correctly configured
/// repository as broken. **The probe is a file inside the directory, not the directory itself**:
/// `.yidam/record/` is a directory-only pattern and git cannot tell that a path it is asked about
/// is a directory when the directory does not exist yet — which is the state the first recorded
/// call runs in.
fn ensure_ignored(root: &Path, dir: &Path) -> Result<()> {
    // Named from `root`, because git runs in `root` and reads the path from there. `dir` is
    // `root` joined with what the caller wrote, so under a relative `--root ../repo` it begins
    // `../repo`, which from inside the repository is outside it (#1915).
    let rel = dir.strip_prefix(root).unwrap_or(dir);
    refuse_unless_ignored(
        root,
        &rel.join("probe"),
        rel,
        "`[serve] record` appends to it on every tool call.\n  \
         Add `.yidam/record/` to `.gitignore`. A tracked record is a working tree that is \
         dirty after every session anyone served, arriving through `git add -A`.",
    )
}

/// Refuse unless git ignores `file`, named from `root`. The refusal calls it `named`, and `why`
/// finishes the sentence *"it is not ignored by git, and …"* and says what to do about it.
///
/// Asked about a tracked file, `git check-ignore` says it is not ignored whatever the rules say,
/// which is the answer wanted here.
pub(crate) fn refuse_unless_ignored(
    root: &Path,
    file: &Path,
    named: &Path,
    why: &str,
) -> Result<()> {
    let out = match crate::git::Git::new(root)
        .args(["check-ignore", "-q"])
        .names([file])
        .output()
    {
        Ok(o) => o,
        Err(e) => bail!(
            "could not ask git whether {} is ignored ({e}).\n  \
             Refusing to write to a working tree without knowing that.",
            named.display()
        ),
    };
    match out.status.code() {
        Some(0) => Ok(()),
        Some(1) => bail!("{} is not ignored by git, and {why}", named.display()),
        // Anything but 0 and 1 is git failing to answer, which is not a statement about the
        // ignore rules and must not send the reader to edit them.
        other => {
            let status = other.map_or_else(
                || "ended by a signal".to_string(),
                |c| format!("exit status {c}"),
            );
            let said = String::from_utf8_lossy(&out.stderr);
            let said = said.trim();
            bail!(
                "git could not answer whether {} is ignored ({status}{}).\n  \
                 Refusing to write to a working tree without knowing that.",
                named.display(),
                if said.is_empty() {
                    String::new()
                } else {
                    format!(": {said}")
                }
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::serve::refusal::Code;

    /// A line whose answer gave no reason, from a corpus that keeps no words.
    fn entry(
        commit: &str,
        tool: &str,
        args: &Value,
        outcome: &Result<Value, Refusal>,
        elapsed: Duration,
    ) -> Value {
        super::entry(
            commit,
            tool,
            args,
            outcome,
            &Reason::default(),
            false,
            elapsed,
        )
    }

    /// The caller's words reach the line under the second key alone. Without it they are null,
    /// which is not an empty list.
    #[test]
    fn words_are_kept_only_where_the_corpus_asked() {
        let reason = Reason {
            code: Some("unknown-class".to_string()),
            words: vec!["hospital".to_string()],
            ..Reason::default()
        };
        let line = |keep| {
            super::entry(
                "c",
                "retrieve",
                &json!({"query": "beds", "class": "hospital"}),
                &ok(json!({"results": []})),
                &reason,
                keep,
                Duration::ZERO,
            )
        };
        assert_eq!(line(true)["words"], json!(["hospital"]));
        let without = line(false);
        assert!(without["words"].is_null(), "{without}");
        assert!(!without.to_string().contains("hospital"), "{without}");
        assert_eq!(without["reason"], "unknown-class");
    }

    /// The invariant `open` would otherwise have asserted with an `expect`.
    ///
    /// `DIR` exists so the one place that needs a directory does not spend an `#[expect]` on it.
    /// That trade is only sound while the two constants agree, and nothing in the type system
    /// makes them: they are two independent string literals. This is what holds them together.
    #[test]
    fn the_two_constants_name_one_file() {
        assert_eq!(
            Path::new(PATH).parent(),
            Some(Path::new(DIR)),
            "`DIR` must be `PATH`'s directory — `open` creates the first and appends to the \
             second, so a disagreement here is a file written outside the directory that was \
             checked against gitignore"
        );
    }

    #[test]
    fn the_guard_answers_from_the_root_and_reports_a_git_that_cannot() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join(DIR);
        // Not a repository: git exits 128, which is not a statement about the ignore rules.
        let err = ensure_ignored(tmp.path(), &dir).unwrap_err().to_string();
        assert!(err.contains("git could not answer"), "{err}");
        assert!(err.contains("exit status 128"), "{err}");
        assert!(!err.contains("gitignore"), "{err}");

        crate::git::fixture::init(tmp.path());
        let err = ensure_ignored(tmp.path(), &dir).unwrap_err().to_string();
        assert!(err.starts_with(".yidam/record is not ignored"), "{err}");
        assert!(err.contains("`.gitignore`"), "{err}");

        crate::git::fixture::write(tmp.path(), ".gitignore", ".yidam/record/\n");
        ensure_ignored(tmp.path(), &dir).unwrap();
    }

    fn ok(body: Value) -> Result<Value, Refusal> {
        Ok(body)
    }

    #[test]
    fn a_digest_ignores_key_order() {
        // The property the digest is worth having: two spellings of the same call are the same
        // question, so "this query has been asked before" is answerable. It holds because
        // `serde_json::Map` is a `BTreeMap` here — this case is what goes red if
        // `preserve_order` is ever turned on for this workspace.
        let a = json!({"query": "traversal", "k": 5});
        let b = json!({"k": 5, "query": "traversal"});
        assert_eq!(digest(&a), digest(&b));
        assert_ne!(digest(&a), digest(&json!({"query": "traversal", "k": 6})));
    }

    #[test]
    fn a_digest_carries_none_of_the_words() {
        let d = digest(&json!({"query": "the incidence of latent tuberculosis"}));
        assert!(d.starts_with("sha256:"));
        assert!(!d.contains("tuberculosis"), "{d}");
        assert!(!d.contains("latent"), "{d}");
    }

    /// Every tool this server serves, counted by the structural rule rather than by a table.
    ///
    /// The keys differ per tool — `results`, `neighbors`, `nodes`, `claims`, `edges` — which is
    /// exactly why there is no table: one here would be a second copy of five response shapes,
    /// drifting against the contract that froze them.
    #[test]
    fn a_row_count_reads_whichever_key_the_tool_used() {
        assert_eq!(results(&json!({"results": [1, 2, 3]})), Some(3));
        assert_eq!(
            results(&json!({"id": "concept/x", "neighbors": []})),
            Some(0)
        );
        assert_eq!(results(&json!({"nodes": [1]})), Some(1));
        assert_eq!(
            results(&json!({"claims": [1, 2], "returned": 2, "total": 9})),
            Some(2)
        );
        // `retrieve`'s real shape: five scalar keys and one array.
        assert_eq!(
            results(&json!({
                "degraded": true,
                "scope": "local",
                "degraded_reason": "no_index",
                "rejected": null,
                "absence": null,
                "results": [1, 2],
            })),
            Some(2)
        );
    }

    /// Null, never a guess, for a shape this cannot count.
    ///
    /// A number here would be read as a row count by whoever folds this file, and a response
    /// with two arrays does not have one.
    #[test]
    fn a_shape_with_no_single_array_records_null() {
        assert_eq!(results(&json!({"edges": [1], "rejected": [2]})), None);
        assert_eq!(results(&json!({"ok": true})), None);
        assert_eq!(results(&json!("a string")), None);
    }

    /// Which nodes came back, and they are those nodes (#1020).
    #[test]
    fn a_retrieve_records_the_ids_it_returned() {
        let e = entry(
            "abc1234",
            "retrieve",
            &json!({"query": "x"}),
            &ok(json!({
                "degraded": true,
                "rejected": null,
                "results": [
                    {"id": "concept/a", "path": ".yidam/corpus/concept/a.yml"},
                    {"id": "dep::concept/b", "path": ".yidam/tonpa/dep/corpus/concept/b.yml"},
                    {"id": "yidam://other/node/concept/c", "corpus": "other"},
                ],
            })),
            Duration::ZERO,
        );
        assert_eq!(e["results"], 3);
        assert_eq!(
            e["node_ids"],
            json!([
                "concept/a",
                "dep::concept/b",
                "yidam://other/node/concept/c"
            ])
        );
    }

    /// A row the resolver could not name is not a node, and an empty answer is an empty set.
    #[test]
    fn an_unnamed_row_is_left_out_and_an_empty_answer_records_no_ids() {
        let unnamed = ok(json!({"results": [{"id": null, "path": "x"}, {"id": "concept/a"}]}));
        let e = entry("c", "retrieve", &json!({}), &unnamed, Duration::ZERO);
        assert_eq!(e["node_ids"], json!(["concept/a"]));

        let empty = ok(json!({"rejected": null, "results": []}));
        let e = entry("c", "retrieve", &json!({}), &empty, Duration::ZERO);
        assert_eq!(e["node_ids"], json!([]));
    }

    /// `get_node` returns what its caller named, so it is not what retrieval surfaced; and a
    /// refusal returned nothing to name.
    #[test]
    fn only_an_answered_retrieve_records_ids() {
        for (tool, outcome) in [
            ("get_node", ok(json!({"results": [{"id": "concept/a"}]}))),
            ("list_nodes", ok(json!({"nodes": [{"id": "concept/a"}]}))),
            (
                "retrieve",
                Err(Code::InvalidArgument.refuse("query is required")),
            ),
        ] {
            let e = entry("c", tool, &json!({}), &outcome, Duration::ZERO);
            assert!(e["node_ids"].is_null(), "{tool}: {e}");
        }
    }

    /// A `covers` line keeps how many words matched nothing, never which; every other tool's
    /// line, and a refused `covers`, records null.
    #[test]
    fn only_an_answered_covers_records_unmatched_and_never_the_words() {
        let answer = ok(json!({
            "words": [
                {"word": "knowledge", "matched": true, "kinds": ["label"], "as": "knowledge"},
                {"word": "hospitals", "matched": false, "kinds": [], "as": null},
            ],
            "matched": 1,
            "unmatched": 1,
            "share": 0.5,
            "covered": false,
            "advisory": "x",
            "rejected": null,
            "absence": null,
        }));
        let e = entry(
            "c",
            "covers",
            &json!({"question": "knowledge hospitals"}),
            &answer,
            Duration::ZERO,
        );
        assert_eq!(e["unmatched"], 1);
        assert_eq!(e["results"], 2);
        assert!(!e.to_string().contains("hospitals"), "{e}");

        for (tool, outcome) in [
            ("retrieve", ok(json!({"unmatched": 3, "results": []}))),
            (
                "covers",
                Err(Code::InvalidArgument.refuse("question is required")),
            ),
        ] {
            let e = entry("c", tool, &json!({}), &outcome, Duration::ZERO);
            assert!(e["unmatched"].is_null(), "{tool}: {e}");
        }
    }

    #[test]
    fn an_entry_names_the_commit_it_answered_from() {
        let e = entry(
            "abc1234",
            "retrieve",
            &json!({"query": "x"}),
            &ok(json!({"degraded": false, "rejected": null, "results": []})),
            Duration::from_millis(12),
        );
        assert_eq!(e["commit"], "abc1234");
        assert_eq!(e["tool"], "retrieve");
        assert_eq!(e["outcome"], "ok");
        assert_eq!(e["results"], 0);
        assert_eq!(e["degraded"], false);
        assert_eq!(e["rejected"], false);
        assert_eq!(e["ms"], 12);
    }

    /// A refusal is a reading, and the record says which it was.
    #[test]
    fn a_refusal_records_the_outcome_and_no_rows() {
        let e = entry(
            "abc1234",
            "retrieve",
            &json!({}),
            &Err(Code::InvalidArgument.refuse("query is required")),
            Duration::ZERO,
        );
        assert_eq!(e["outcome"], "error");
        // Null and not zero: "returned no rows" and "there was no answer to count rows in" are
        // different facts, and only the first is evidence about the corpus.
        assert!(e["results"].is_null());
        assert!(e["degraded"].is_null());
        assert!(e["rejected"].is_null());
        // And never the refusal's words either — a message can quote the argument it rejected.
        assert!(!e.to_string().contains("is required"));
    }

    /// Every field on every line, including the ones that do not apply.
    ///
    /// The convention `degraded_reason` and `origin` already follow on the wire: a reader
    /// testing a key must never have to distinguish *nothing to report* from *a writer too old
    /// to report it*.
    #[test]
    fn every_line_carries_every_key() {
        let expected = [
            "at",
            "commit",
            "tool",
            "args_digest",
            "outcome",
            "results",
            "node_ids",
            "unmatched",
            "degraded",
            "rejected",
            "reason",
            "class",
            "relationship",
            "words",
            "ms",
        ];
        for outcome in [
            ok(json!({"nodes": []})),
            Err(Code::InvalidArgument.refuse("refused")),
        ] {
            let e = entry(
                "abc1234",
                "list_nodes",
                &json!({}),
                &outcome,
                Duration::ZERO,
            );
            let keys: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
            for key in expected {
                assert!(keys.contains(&key), "{key} is absent from {e}");
            }
            assert_eq!(keys.len(), expected.len(), "an unexpected key in {e}");
        }
    }
}
