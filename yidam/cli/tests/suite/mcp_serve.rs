//! End-to-end test of `yidam serve --mcp`: spawn the real binary against a
//! fixture corpus (no vector index → keyword-degraded retrieve), speak MCP
//! over its stdio, and assert on the responses.
//!
//! This file used to open `#![cfg(feature = "index")]`, which meant the shared MCP
//! conformance suite ran only in the full-feature job — on `main` and the weekly schedule,
//! never on a pull request. It first spoke up *after* the merge that broke it.
//!
//! The gate was never about what the test needs. Every case here runs against a fixture
//! with no vector index, on the keyword path; the feature was required only because
//! `serve` itself was behind it. Now that it is not, the conformance suite runs on every
//! PR in the light build, which is also the build most consumers actually have.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::common;

use common::git::git;
use common::repo_root;

/// Stage the contract's own fixture corpus as a git repository.
///
/// The corpus used to be written here, as heredocs in this file. That made the shared
/// conformance corpus a detail of one language's test: the case files assert counts over it
/// — `open_questions` returns 3, `neighbors` from `traversal` returns 1 — and the only way
/// to learn which corpus those counts describe was to read Rust. A consumer running these
/// cases against its own server did the reasonable thing and re-expressed every `count` and
/// `equals` against a corpus of its own, which is a conformance suite asserting that a
/// server agrees with itself.
///
/// So the corpus ships at `mcp/corpus/`, where `mcp/README.md` always said it was, and this
/// copies it. The staging — copy, `git init`, one commit — is the same recipe
/// `report_goldens.rs` uses, and is what another language's harness re-implements in ten
/// lines rather than transcribing the corpus out of this file by hand.
fn make_fixture_repo() -> tempfile::TempDir {
    stage_corpus("corpus")
}

/// The same recipe against a corpus the contract ships by name (#358).
///
/// `corpus/` is not the only one any more. `class-undeclared` is a frozen `retrieve` code
/// that no case over `corpus/` can force a server to implement — that corpus declares
/// `concept` and `note`, so its class set is never empty and the branch is unreachable from
/// every case in the directory. `corpus-unschematised/` is the corpus on which it is the only
/// honest answer, and `corpora.json` says what each one decides about the handshake.
pub(super) fn stage_corpus(name: &str) -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let from = contract_dir().join(name);
    assert!(
        from.is_dir(),
        "no fixture corpus at {} — a case or `corpora.json` names one that does not ship",
        from.display()
    );
    copy_dir(&from, root);

    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "t@t.co"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["add", "."]);
    git(
        root,
        &["commit", "-q", "-m", "chore: genesis — mcp fixture"],
    );
    tmp
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_map(Result::ok)
    {
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

pub(super) struct McpClient {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
    next_id: u64,
}

impl McpClient {
    pub(super) fn spawn(cwd: &Path) -> Self {
        Self::spawn_with(cwd, &[])
    }

    /// The same server against a corpus named rather than entered (#428, #918).
    ///
    /// `examples/streamflow` cannot be served by `cd`-ing into it: `git rev-parse
    /// --show-toplevel` from there answers with *this* repository, which has no `.yidam/`.
    /// `--root` is the flag that exists for it, and serving the checked-in directory rather
    /// than a copy is the point — a copy is a corpus this repository does not ship.
    fn spawn_root(root: &Path) -> Self {
        Self::spawn_with(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            &["--root", &root.display().to_string()],
        )
    }

    pub(super) fn spawn_with(cwd: &Path, extra: &[&str]) -> Self {
        let mut child = crate::common::yidam()
            .args(["serve", "--mcp"])
            .args(extra)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawning yidam serve --mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    pub(super) fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();

        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let resp: Value = serde_json::from_str(&line).expect("response is JSON");
        assert_eq!(resp["id"], id, "response id matches request");
        assert!(
            resp.get("error").is_none(),
            "{method} returned an error: {resp}"
        );
        resp["result"].clone()
    }

    pub(super) fn notify(&mut self, method: &str) {
        let msg = json!({"jsonrpc": "2.0", "method": method});
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Handshake, returning the `yidam` capability block.
    pub(super) fn initialize(&mut self) -> Value {
        let init = self.request("initialize", json!({"protocolVersion": "2024-11-05"}));
        assert_eq!(init["serverInfo"]["name"], "yidam");
        self.notify("notifications/initialized");
        init["capabilities"]["yidam"].clone()
    }

    pub(super) fn tool_json(&mut self, name: &str, arguments: Value) -> Value {
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        assert!(
            result["isError"].as_bool() != Some(true),
            "tool {name} errored: {result}"
        );
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        // Every call in this file is also a check of `structuredContent` (contract 0.39.0):
        // the value a 2025-06-18 client reads is the value the text block renders.
        assert_eq!(
            result["structuredContent"], text,
            "{name}: structuredContent is not the text block's value"
        );
        text
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn mcp_server_end_to_end() {
    let repo = make_fixture_repo();
    let mut client = McpClient::spawn(repo.path());

    // Handshake. What this server declares it backs is read once, and everything below is
    // checked against it — a capability claimed and not served, or served and not claimed,
    // is the failure an agent would otherwise meet as a tool-not-found on the call it
    // cared about.
    let capabilities = client.initialize();
    assert_eq!(capabilities["contract"], contract()["contract"]);
    assert_eq!(capabilities["graph"], true);
    assert_eq!(capabilities["resources"], true);
    // No working git repository is read by this server, so both are honestly false.
    assert_eq!(capabilities["phases"], false);
    assert_eq!(capabilities["sangha"], false);
    // The fixture has no vector index, which is the same fact every `retrieve` reports —
    // and the handshake now says *why*, in the value the call will repeat verbatim.
    assert_eq!(capabilities["retrieve"]["vector"], false);
    assert_eq!(capabilities["retrieve"]["reason"], "no_index");

    // Resources: all five kinds listable, instance fetchable
    let listed = client.request("resources/list", json!({}));
    let uris: Vec<&str> = listed["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert!(uris.contains(&"yidam://graph/summary"));
    assert!(uris.contains(&"yidam://corpus/concept"));
    assert!(uris.contains(&"yidam://corpus/concept/knowledge-graph"));

    let node = client.request(
        "resources/read",
        json!({"uri": "yidam://corpus/concept/knowledge-graph"}),
    );
    assert!(node["contents"][0]["text"]
        .as_str()
        .unwrap()
        .contains("label: Knowledge graph"));

    // Resource templates (#1677): the four shapes with a variable in them, and each one this
    // corpus can fill read back over the wire. It holds no skill and no decision, so those
    // two are filled in the unit tests beside the reader, which has a state that does.
    let listed = client.request("resources/templates/list", json!({}));
    let templates: Vec<&str> = listed["resourceTemplates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["uriTemplate"].as_str().unwrap())
        .collect();
    assert_eq!(
        templates,
        [
            "yidam://corpus/{class}",
            "yidam://corpus/{class}/{name}",
            "yidam://skills/{name}",
            "yidam://decisions/{name}",
        ]
    );
    for template in &templates[..2] {
        let uri = template
            .replace("{class}", "concept")
            .replace("{name}", "knowledge-graph");
        assert!(uris.contains(&uri.as_str()), "{uri} is not listed");
        let read = client.request("resources/read", json!({"uri": uri}));
        assert_eq!(read["contents"][0]["uri"], uri.as_str());
    }

    // The tool list, the tool dispatch and every case in `cases/` moved to
    // `every_corpus_the_contract_ships_answers_its_own_cases`, which runs them against each
    // corpus the contract ships rather than against this one. They were never about the
    // default corpus in particular, and on it the capability checks are vacuous: this server
    // backs every tier there is a tool for when pointed at `corpus/`.

    // retrieve — no index in the fixture, so keyword-degraded. `no_index` and not
    // `no_vector_support` even when this binary has no vector support: the corpus is
    // missing the artefact, which is the repair under either build.
    let retrieved = client.tool_json("retrieve", json!({"query": "knowledge graph"}));
    assert_eq!(retrieved["degraded"], true);
    assert_eq!(retrieved["degraded_reason"], "no_index");
    let results = retrieved["results"].as_array().unwrap();
    assert!(!results.is_empty(), "retrieve returns at least one result");
    assert_eq!(results[0]["label"], "Knowledge graph");

    // get_node + neighbors + open_questions
    let node = client.tool_json("get_node", json!({"id": "concept/knowledge-graph"}));
    assert_eq!(node["links"][0]["target"], "concept/traversal");

    let neigh = client.tool_json("neighbors", json!({"id": "concept/knowledge-graph"}));
    assert_eq!(neigh["neighbors"][0]["id"], "concept/traversal");

    let open = client.tool_json("open_questions", json!({}));
    let flagged: Vec<&str> = open["open_questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["id"].as_str().unwrap())
        .collect();
    // One node per arm, named. The case file pins the count; this pins *which* node each
    // arm is supposed to have found, so a server that gains one arm and loses another still
    // fails here rather than passing on an accidental total.
    assert!(flagged.contains(&"concept/traversal"), "{flagged:?}"); // ? label
    assert!(flagged.contains(&"concept/retrieval"), "{flagged:?}"); // [open] in the body
    assert!(
        flagged.contains(&"concept/embedding-space"), // claim_tag: open, declared
        "the declared-claim-field arm found nothing: {flagged:?}"
    );
}

/// Prompts over the wire (#1677): a skill written into the corpus is listed as a prompt, and
/// fetching it returns the text `resources/read` returns for the skill.
///
/// The contract's corpus holds no skill, so one is written into the staged copy. The server
/// reads the working tree, so it needs no commit.
#[test]
fn a_skill_is_served_as_a_prompt_holding_its_resource_text() {
    let repo = make_fixture_repo();
    let skill = "---\nname: triage\ndescription: Sort what arrived.\n---\n\nRead it first.\n";
    let dir = repo.path().join(".yidam/skills");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("triage.md"), skill).unwrap();

    let mut client = McpClient::spawn(repo.path());
    let init = client.request("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert!(init["capabilities"]["prompts"].is_object(), "{init}");
    client.notify("notifications/initialized");

    let listed = client.request("prompts/list", json!({}));
    // The corpus's own skill first, then the plugin's, compiled into the binary (#2229).
    assert_eq!(
        listed["prompts"][0],
        json!({"name": "triage", "description": "Sort what arrived."})
    );
    let names: Vec<&str> = listed["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"reading-a-corpus"), "{names:?}");
    assert!(!names.contains(&"starting-a-corpus"), "{names:?}");
    let got = client.request("prompts/get", json!({"name": "triage"}));
    let read = client.request("resources/read", json!({"uri": "yidam://skills/triage"}));
    assert_eq!(read["contents"][0]["text"], skill);
    assert_eq!(
        got,
        json!({
            "description": "Sort what arrived.",
            "messages": [{"role": "user", "content": {"type": "text", "text": skill}}]
        })
    );
}

/// A build with no vector support, pointed at a corpus that *has* an index.
///
/// This is the case the `index` gate used to make unreachable: before `serve` moved into
/// the light set there was no such binary, so there was nothing to observe. Now it is the
/// build most people run, and it must not tell them to build an index they already built.
///
/// Light-only by necessity rather than by preference. The staged `corpus.arrow` is not real
/// Arrow — a build that *can* decode would try, and refuse to start, which is the correct
/// behaviour there and a different test. What matters is that a build without vector support
/// reads `meta.json`, notices the artefact, and says `no_vector_support`.
///
/// The gate is `vector-read`, not `index`. It was `index` until #442 split reading an index
/// from building one, and the two stopped being the same question: a `vector-read` build has
/// no lancedb and no protoc and decodes this stub perfectly well enough to reject it.
#[test]
#[cfg(not(feature = "vector-read"))]
fn an_index_this_build_cannot_read_is_not_reported_as_a_missing_index() {
    let tmp = make_fixture_repo();
    let index_dir = tmp.path().join(".yidam/index");
    std::fs::create_dir_all(&index_dir).unwrap();
    std::fs::write(index_dir.join("corpus.arrow"), b"not really arrow").unwrap();
    std::fs::write(
        index_dir.join("meta.json"),
        br#"{"model_name": "Xenova/all-MiniLM-L6-v2", "indexed_commit": "deadbee"}"#,
    )
    .unwrap();

    let mut client = McpClient::spawn(tmp.path());
    let capabilities = client.initialize();
    assert_eq!(capabilities["retrieve"]["vector"], false);
    assert_eq!(capabilities["retrieve"]["reason"], "no_vector_support");

    let retrieved = client.tool_json("retrieve", json!({"query": "knowledge graph"}));
    assert_eq!(retrieved["degraded"], true);
    assert_eq!(
        retrieved["degraded_reason"], "no_vector_support",
        "an index is on disk; telling the user to build one is the wrong repair"
    );
    // Every other tool is unaffected — that is the claim that made this move safe.
    assert!(!retrieved["results"].as_array().unwrap().is_empty());
    let node = client.tool_json("get_node", json!({"id": "concept/knowledge-graph"}));
    assert_eq!(node["links"][0]["target"], "concept/traversal");
}

// ── a worktree and the main checkout's index (RFC-0069) ─────────────────────

/// An index staged as `index-build` would leave it, stamped with `commit`. Its bytes are not
/// Arrow, so only what reads `meta.json` can be asked about it.
fn stage_index(root: &Path, commit: &str) {
    let index_dir = root.join(".yidam/index");
    std::fs::create_dir_all(&index_dir).unwrap();
    std::fs::write(index_dir.join("corpus.arrow"), b"not really arrow").unwrap();
    std::fs::write(
        index_dir.join("meta.json"),
        format!(
            r#"{{"model_name": "Xenova/all-MiniLM-L6-v2", "indexed_commit": "{commit}",
                 "generated_at": 1, "node_count": 6}}"#
        ),
    )
    .unwrap();
}

/// The fixture as a main checkout, and a linked worktree of it on its own branch.
/// Both directories are dropped with the returned guards; the worktree's is empty when git
/// is handed it, which `worktree add` accepts.
fn main_and_worktree() -> ((tempfile::TempDir, tempfile::TempDir), PathBuf, PathBuf) {
    let tmp = make_fixture_repo();
    let wt_tmp = tempfile::TempDir::new().unwrap();
    let main = tmp.path().to_path_buf();
    let wt = wt_tmp.path().to_path_buf();
    git(
        &main,
        &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()],
    );
    ((tmp, wt_tmp), main, wt)
}

fn short_head(dir: &Path) -> String {
    common::git::out(dir, &["rev-parse", "--short", "HEAD"])
}

fn yidam_stdout(dir: &Path, args: &[&str]) -> String {
    let out = crate::common::yidam()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A worktree with no index of its own reads the main checkout's, and every surface that
/// reports on the index says so (#1517). Before, `.yidam/index` was read from the worktree
/// alone, and 136 of one corpus's 244 `retrieve` calls were answered by keyword.
#[test]
fn a_worktree_reads_the_main_index_built_at_an_ancestor() {
    let (_tmp, main, wt) = main_and_worktree();
    stage_index(&main, &short_head(&main));
    std::fs::write(wt.join("later.txt"), "later").unwrap();
    git(&wt, &["add", "later.txt"]);
    git(&wt, &["commit", "-q", "-m", "observe: later"]);

    let report: Value =
        serde_json::from_str(&yidam_stdout(&wt, &["index", "status", "--format", "json"])).unwrap();
    assert_eq!(report["index_present"], true, "{report}");
    assert_eq!(report["index_source"], "shared", "{report}");
    common::assert_prints("index status", [&report], &["index_source = shared"]);
    let path = PathBuf::from(report["index_path"].as_str().unwrap());
    assert_eq!(
        path.canonicalize().unwrap(),
        main.join(".yidam/index").canonicalize().unwrap()
    );

    // The main checkout reads its own, and says so.
    let report: Value = serde_json::from_str(&yidam_stdout(
        &main,
        &["index", "status", "--format", "json"],
    ))
    .unwrap();
    assert_eq!(report["index_source"], "local", "{report}");

    common::assert_prints(
        "index status",
        [&report],
        &[
            "index_source = local",
            "stale_dependencies[].name",
            "stale_dependencies[].reason",
            "stale_dependencies[].reason = not_indexed",
        ],
    );
    let doctor = yidam_stdout(&wt, &["doctor"]);
    assert!(doctor.contains("the main worktree's"), "{doctor}");
}

/// The handshake names the shared index, and `stale` is computed against it. Light-only for
/// the reason `an_index_this_build_cannot_read_is_not_reported_as_a_missing_index` is: the
/// staged index is not Arrow, and a build that can decode it would refuse to start.
#[test]
#[cfg(not(feature = "vector-read"))]
fn a_worktree_handshake_names_the_shared_index() {
    let (_tmp, main, wt) = main_and_worktree();
    stage_index(&main, &short_head(&main));
    std::fs::write(wt.join("later.txt"), "later").unwrap();
    git(&wt, &["add", "later.txt"]);
    git(&wt, &["commit", "-q", "-m", "observe: later"]);

    let mut client = McpClient::spawn(&wt);
    let capabilities = client.initialize();
    assert_eq!(capabilities["corpus"]["index_source"], "shared");
    assert_eq!(capabilities["corpus"]["stale"], true);
    assert_eq!(capabilities["retrieve"]["reason"], "no_vector_support");

    // Degraded, so no index answered, whatever was loaded.
    let retrieved = client.tool_json("retrieve", json!({"query": "knowledge graph"}));
    assert_eq!(retrieved["degraded"], true);
    assert_eq!(retrieved["index_source"], Value::Null, "{retrieved}");
}

/// An index built at a commit the worktree's branch does not contain is refused, and
/// `doctor` names the commit and both repairs (RFC-0069 §2).
#[test]
fn an_index_the_branch_does_not_contain_is_refused_and_named() {
    let (_tmp, main, wt) = main_and_worktree();
    std::fs::write(main.join("ahead.txt"), "ahead").unwrap();
    git(&main, &["add", "ahead.txt"]);
    git(&main, &["commit", "-q", "-m", "observe: ahead"]);
    let ahead = short_head(&main);
    stage_index(&main, &ahead);

    let report: Value =
        serde_json::from_str(&yidam_stdout(&wt, &["index", "status", "--format", "json"])).unwrap();
    assert_eq!(report["index_present"], false, "{report}");
    assert_eq!(report["index_source"], Value::Null, "{report}");

    let doctor = yidam_stdout(&wt, &["doctor"]);
    assert!(
        doctor.contains(&ahead),
        "doctor must name {ahead}:\n{doctor}"
    );
    assert!(doctor.contains("merge the baseline"), "{doctor}");
}

// ── conformance ──────────────────────────────────────────────────────────────

/// Every case, against the corpus it names — and every corpus, against the capability block
/// it decides (#358).
///
/// # One fixture could not express the code it froze
///
/// MCP contract 0.10.0 froze six `retrieve` absence codes and two of them had cases —
/// `class-unpopulated` and `no-term-match`. `query-no-terms` turned out to be one line of
/// JSON away and was written alongside this; `class-unindexed` and `index-empty` need a
/// vector index no fixture here has, and stay frozen and unforced for the reason
/// `stale_contract` does. `class-undeclared` was the one that had none and *could not* have
/// one, because it is derivable only where nothing declares a
/// class at all: a server with no `.ont.yml` can reject no unknown class, because none is
/// declared, and can call none unpopulated, because nothing declares it a class. `corpus/`
/// declares `concept` and `note`, so its class set is never empty and that branch was
/// unreachable from every case in the directory. A conforming server could answer
/// `class-unpopulated` for an unschematised corpus — the precise thing the contract states as
/// a MUST NOT, because it asserts an ontology the server does not have — and pass the whole
/// suite.
///
/// The `capability` key could not close it either: it gates cases by SERVER, and the problem
/// was the CORPUS. This repository's server declares `ontology: true` against `corpus/`
/// because that fixture has class files.
///
/// # What a corpus decides, and what it does not
///
/// `corpora.json` freezes only the part of the handshake the corpus itself settles. Not
/// `retrieve.vector`, which depends on the build; not `phases`/`sangha`, which depend on
/// whether the server reads a working git repository. Freezing those would pin a fact about a
/// binary onto a directory of YAML.
///
/// # The tier checks are only non-vacuous here
///
/// `tools/list` agreeing with the capability block, and an unbacked tool refusing the call,
/// both used to run against a corpus where this server backs every tier there is a tool for —
/// so neither could fail. Pointed at `corpus-unschematised/`, `query`, `pack`, `estimate` and
/// `licensed_edges` all go unbacked, and the second check caught the server answering `query`
/// anyway: absent from `tools/list` and dispatched regardless, reporting `class-unpopulated`
/// on a corpus that declares nothing.
#[test]
fn every_corpus_the_contract_ships_answers_its_own_cases() {
    let mut by_corpus: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for case in contract_cases() {
        by_corpus.entry(case_corpus(&case)).or_default().push(case);
    }

    for (corpus, cases) in &by_corpus {
        let repo = stage_corpus(corpus);
        let mut client = McpClient::spawn(repo.path());
        let capabilities = client.initialize();

        // What this corpus decides about the handshake, from `corpora.json` rather than from
        // a list written here — the same reason the tool names are read from `tools.json`.
        for (name, expected) in declared_capabilities(corpus) {
            assert_eq!(
                capabilities[&name], expected,
                "pointed at `{corpus}/` a server must declare `{name}: {expected}` — \
                 corpora.json says what this corpus settles, and the handshake disagrees"
            );
        }

        // Tools list — checked against the frozen contract, not against a list written here.
        // This assertion used to be `assert_eq!(names, vec![...])`, which made this file a
        // second freeze: the contract could grow a tool and the only thing that noticed was a
        // test nobody edits when writing a server in another language.
        let tools = client.request("tools/list", json!({}));
        let names: Vec<String> = tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            expected_tool_names(&capabilities),
            "{corpus}: {names:?}"
        );
        // And each listed tool carries the contract's `outputSchema` verbatim (contract
        // 0.39.0). A server that listed a schema of its own would be checked by every client
        // against something no case ever ran against.
        for listed in tools["tools"].as_array().unwrap() {
            let name = listed["name"].as_str().unwrap();
            assert_eq!(
                listed["outputSchema"],
                output_schema(name),
                "{corpus}: `{name}` lists an outputSchema other than the contract's"
            );
            // And its `annotations` (contract 0.53.0, #2447): a client prompts for a call
            // from these, so a server's own reading of what writes is not the contract's.
            assert_eq!(
                listed["annotations"],
                frozen_tool(name)["annotations"],
                "{corpus}: `{name}` lists annotations other than the contract's"
            );
        }
        let validators = output_validators();

        // Every tool this server LISTS must answer a call. The two halves are independent:
        // `tools/list` is derived from the contract and `tools/call` is a hand-written match,
        // so a tool added to the contract and not to the match is advertised and errors — and
        // the assertion above still passes, because both sides of it read the same file. That
        // is a green build for a server that cannot do what it says it can.
        //
        // Arguments are deliberately empty. A tool that needs one answers "class is
        // required", which is a tool doing its job; the failure this catches says "unknown
        // tool".
        for name in &names {
            let result = client.request("tools/call", json!({"name": name, "arguments": {}}));
            // `request` returns the `result` object, not the envelope. Reading `["result"]`
            // here yielded null, `unwrap_or("")` swallowed it, and the assertion below could
            // not fail — a check that looked exactly like one doing work. Caught by deleting
            // a dispatch arm and watching this pass, which is the only way that class of
            // defect ever announces itself.
            let text = result["content"][0]["text"].as_str().unwrap_or_default();
            assert!(
                !text.starts_with("unknown-tool:"),
                "{corpus}: {name} is listed and not implemented — the contract and the \
                 dispatch disagree about what this server can do, and the list assertion \
                 above cannot see it because both sides of it read the same file"
            );
        }

        // And every tool it does NOT list must refuse by name. The capability block exists so
        // a client learns the holes at connect time instead of discovering them through a
        // tool-not-found error; a server that leaves an unbacked tool dispatchable has
        // re-opened that hole from the other side, and one that answers `unknown-tool` sends
        // the caller hunting for a spelling mistake in a name the contract froze.
        for tool in contract()["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            if names.iter().any(|listed| listed == name) {
                continue;
            }
            let result = client.request("tools/call", json!({"name": name, "arguments": {}}));
            let text = result["content"][0]["text"].as_str().unwrap_or_default();
            assert_eq!(
                result["isError"],
                true,
                "{corpus}: `{name}` sits at the `{}` tier, is absent from tools/list, and \
                 answered the call anyway — a server declining a capability must decline the \
                 tool, not merely omit it from the list\n{text}",
                tool["tier"].as_str().unwrap_or("core")
            );
            assert!(
                text.contains("capability-not-supported"),
                "{corpus}: `{name}` is unbacked and refused with something other than \
                 capability-not-supported — a caller cannot tell a capability it does not \
                 have from a name it mistyped\n{text}"
            );
        }

        // Every case that names this corpus, run against this server.
        for case in cases {
            if let Some(c) = case["capability"].as_str() {
                if !capabilities[c].as_bool().unwrap_or(false) {
                    continue; // declared absent — its cases are skipped, not passed
                }
            }
            let tool = case["tool"].as_str().unwrap();
            // A case whose `expect` is a `refused` text is a call the server must refuse as a
            // tool error carrying that text (contract 0.41.0). An error has no
            // `structuredContent`, so there is no `outputSchema` to check it against.
            if let Some(refused) = case["expect"]["refused"].as_str() {
                let text = client.tool_refusal(tool, case["call"].clone());
                assert!(
                    text.contains(refused),
                    "{corpus}: `{tool}` refused {} without `{refused}`: {text}\n{}",
                    case["call"],
                    case["why"]
                );
                continue;
            }
            let response = client.tool_json(tool, case["call"].clone());
            check_case(case, &response);
            // Every case is also a check of the tool's `outputSchema` (#1677). A 2025-06-18
            // client validates `structuredContent` against it and refuses a result that does
            // not conform, so a schema stricter than the server is a tool that stops working.
            let errors: Vec<String> = validators[tool]
                .iter_errors(&response)
                .map(|e| format!("{} at {}", e, e.instance_path()))
                .collect();
            assert!(
                errors.is_empty(),
                "{corpus}: `{tool}` answered {} outside its outputSchema:\n{}",
                case["call"],
                errors.join("\n")
            );
        }
    }
}

/// The contract's entry for the tool named `name`.
fn frozen_tool(name: &str) -> Value {
    contract()["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("the contract has no tool `{name}`"))
        .clone()
}

/// Every tool states MCP's four behaviour hints, and each agrees with the tool's tier (#2447).
///
/// All four are stated because the protocol's defaults are the unsafe reading: an absent
/// `readOnlyHint` is a possible write, and an absent `destructiveHint` a destructive one. The
/// tiers are where a write and a publisher's endpoint already have to be declared, so a hint
/// that disagrees with its tier is a mistake in one of the two: only an `act` tool may write,
/// and only a `sources` tool reaches an open world. Nothing in the contract replaces what it
/// finds, so no tool is destructive.
#[test]
fn every_tool_states_its_behaviour_hints() {
    const HINTS: [&str; 4] = [
        "readOnlyHint",
        "destructiveHint",
        "idempotentHint",
        "openWorldHint",
    ];
    for tool in contract()["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let tier = tool["tier"].as_str().unwrap();
        let annotations = tool["annotations"]
            .as_object()
            .unwrap_or_else(|| panic!("`{name}` carries no annotations"));
        let mut keys: Vec<&str> = annotations.keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut expected = HINTS.to_vec();
        expected.sort_unstable();
        assert_eq!(keys, expected, "`{name}` must state exactly the four hints");
        let hint = |key: &str| {
            annotations[key]
                .as_bool()
                .unwrap_or_else(|| panic!("`{name}`'s {key} is not a boolean"))
        };
        assert!(!hint("destructiveHint"), "`{name}` says it is destructive");
        assert!(
            hint("readOnlyHint") || tier == "act",
            "`{name}` writes, and only the `act` tier may"
        );
        assert!(
            !hint("openWorldHint") || tier == "sources",
            "`{name}` reaches an open world, and only the `sources` tier does"
        );
    }
}

/// Every tool's frozen `outputSchema`, by name.
fn output_schema(name: &str) -> Value {
    contract()["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .map(|t| t["outputSchema"].clone())
        .unwrap_or(Value::Null)
}

/// One compiled validator per tool, from the contract's `outputSchema`.
pub(crate) fn output_validators() -> BTreeMap<String, jsonschema::Validator> {
    contract()["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let name = t["name"].as_str().unwrap().to_string();
            let validator = jsonschema::validator_for(&t["outputSchema"])
                .unwrap_or_else(|e| panic!("`{name}`'s outputSchema does not compile: {e}"));
            (name, validator)
        })
        .collect()
}

/// Every tool freezes an output schema, and it is one a 2025-06-18 client accepts (#1677).
///
/// The revision requires `type: object` at the root. `required` must name only keys the
/// schema describes, or a reader of the contract cannot tell what a required key holds. And
/// `response` carries prose only: the required keys moved into the schema at 0.39.0, and a
/// second list beside it would be a second freeze.
#[test]
fn every_tool_freezes_an_output_schema() {
    for tool in contract()["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let schema = &tool["outputSchema"];
        assert_eq!(
            schema["type"], "object",
            "`{name}` has no outputSchema whose root is an object"
        );
        jsonschema::validator_for(schema)
            .unwrap_or_else(|e| panic!("`{name}`'s outputSchema does not compile: {e}"));
        let required = schema["required"]
            .as_array()
            .unwrap_or_else(|| panic!("`{name}`'s outputSchema names no required keys"));
        assert!(!required.is_empty(), "`{name}` requires no response key");
        for key in required {
            let key = key.as_str().unwrap();
            assert!(
                schema["properties"].get(key).is_some(),
                "`{name}` requires `{key}` and its outputSchema does not describe it"
            );
        }
        assert!(
            tool["response"].get("required").is_none(),
            "`{name}` lists its required keys in `response` as well as in its outputSchema"
        );
    }
}

/// A corpus that ships, one that is registered, and one that a case names are one set (#358).
///
/// Three registers of the same fact, each of which rots on its own: a directory no case names
/// is a fixture nothing runs, a `corpora.json` entry with no directory stages nothing, and a
/// case naming an unregistered corpus asserts against a handshake nobody froze. Discovered
/// rather than listed — a hardcoded set here would stop covering the third corpus without
/// ever going red.
#[test]
fn every_fixture_corpus_is_registered_and_run() {
    let on_disk: BTreeSet<String> = std::fs::read_dir(contract_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name == "corpus" || name.starts_with("corpus-"))
        .collect();
    let registered: BTreeSet<String> = corpora().keys().cloned().collect();
    let named_by_cases: BTreeSet<String> = contract_cases().iter().map(case_corpus).collect();

    assert_eq!(
        on_disk, registered,
        "the fixture corpora on disk and the ones `corpora.json` registers differ — an \
         unregistered corpus has no frozen capability block, and a registered one that does \
         not ship cannot be staged"
    );
    assert_eq!(
        named_by_cases, registered,
        "a registered corpus no case names is a fixture nothing runs, and a case naming an \
         unregistered corpus asserts against a handshake nobody froze"
    );
}

/// The MCP `query` tool and `yidam query` must answer the same thing (#263).
///
/// They are two front doors onto one function, and the case files can only ever see one of
/// them. The risk is specific rather than theoretical: the server answers from a corpus it
/// parsed at startup and the CLI parses one per invocation, so a divergence would look like
/// staleness on whichever surface was read less — and an agent asking through MCP would get a
/// confidently wrong answer with a cost block attached.
///
/// `results`, `matched` and `cost` only. The envelope differs by design: the CLI wraps the
/// payload in the RFC-0016 report envelope with a root and a build commit, and the tool
/// returns the payload bare.
#[test]
fn the_mcp_tool_and_the_cli_answer_the_same_query() {
    let repo = make_fixture_repo();
    let mut client = McpClient::spawn(repo.path());

    for query in [
        "concept -enables-> concept",
        "concept <-enables- concept",
        "*[claim_tag=open]",
        "concept~\"embedding space\"",
        // A rejection too: both surfaces must reject it, and for the same reason. The CLI
        // exits 1 here and the tool does not error — the difference is in how the verdict
        // travels, never in what it is.
        "concpet",
    ] {
        let served = client.tool_json("query", json!({"query": query}));
        let out = crate::common::yidam()
            .args(["query", query, "--format", "json"])
            .current_dir(repo.path())
            .output()
            .unwrap();
        let envelope: Value = serde_json::from_slice(&out.stdout).unwrap();
        for field in [
            "results",
            "matched",
            "cost",
            "rejected",
            "anchor",
            "diagnostics",
        ] {
            assert_eq!(
                served[field], envelope[field],
                "`{query}`: the MCP tool and the CLI disagree about `{field}`"
            );
        }
    }
}

/// A hop's filter on its link (RFC-0097) reads the same over MCP as on the command line: which
/// links are followed, and which names and values are refused. `pack` and `estimate` take the
/// same text.
#[test]
fn a_link_qualifier_filters_a_hop_in_every_tool_that_takes_a_query() {
    let repo = crate::link_qualifiers::permits();
    let mut client = McpClient::spawn(repo.path());
    let mut both = |query: &str| {
        let served = client.tool_json("query", json!({"query": query}));
        let cli = crate::common::run(repo.path(), &["query", query, "--format", "json"]).json();
        for field in ["results", "matched", "rejected", "absence"] {
            assert_eq!(served[field], cli[field], "`{query}`: `{field}`");
        }
        served
    };
    assert_eq!(both("agency -permits-> site")["matched"], 2);
    let pending = both("agency[code=epa] -permits[status=pending]-> site");
    assert_eq!(pending["matched"], 1, "{pending}");
    assert_eq!(pending["results"][0]["node"], "site/mill.yml");
    for (query, code) in [
        (
            "agency -permits[state=pending]-> site",
            "undeclared-property",
        ),
        (
            "agency -permits[status=held]-> site",
            "unsatisfiable-predicate",
        ),
        ("agency -permits[status>=pending]-> site", "parse"),
    ] {
        assert_eq!(both(query)["rejected"]["code"], code, "{query}");
    }

    let query = json!({"query": "agency[code=epa] -permits[status=pending]-> site"});
    let pack = client.tool_json("pack", query.clone());
    assert_eq!(pack["reachable"], 1, "{pack}");
    let estimate = client.tool_json("estimate", query);
    assert_eq!(estimate["matched"], 1, "{estimate}");
}

pub(super) fn contract_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/mcp")
}

pub(super) fn contract() -> Value {
    serde_json::from_str(&std::fs::read_to_string(contract_dir().join("tools.json")).unwrap())
        .unwrap()
}

/// The tools a server declaring these capabilities must serve, in contract order.
fn expected_tool_names(capabilities: &Value) -> Vec<String> {
    contract()["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            let tier = t["tier"].as_str().unwrap();
            tier == "core" || capabilities[tier].as_bool().unwrap_or(false)
        })
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

/// The corpus a case runs against, defaulting to the one every case ran against before
/// there was a second (#358) — so adding one touches no existing file.
fn case_corpus(case: &Value) -> String {
    case["corpus"].as_str().unwrap_or("corpus").to_string()
}

/// The fixture corpora and what each settles about the handshake.
fn corpora() -> serde_json::Map<String, Value> {
    let registry: Value = serde_json::from_str(
        &std::fs::read_to_string(contract_dir().join("corpora.json")).unwrap(),
    )
    .unwrap();
    registry["corpora"]
        .as_object()
        .expect("corpora.json has a `corpora` object")
        .clone()
}

/// The capability values a server pointed at this corpus must declare.
pub(super) fn declared_capabilities(corpus: &str) -> Vec<(String, Value)> {
    corpora()[corpus]["capabilities"]
        .as_object()
        .unwrap_or_else(|| panic!("corpora.json entry for `{corpus}` has no `capabilities`"))
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn contract_cases() -> Vec<Value> {
    let mut cases = Vec::new();
    for tool_dir in walkdir::WalkDir::new(contract_dir().join("cases"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
    {
        cases.push(
            serde_json::from_str(&std::fs::read_to_string(tool_dir.path()).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", tool_dir.path().display())),
        );
    }
    assert!(!cases.is_empty(), "no cases found — the scan is broken");
    cases
}

/// Follow a dotted path — `neighbors.0.direction` — through a response.
fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    let mut current = value;
    for part in path.split('.') {
        current = match part.parse::<usize>() {
            Ok(i) => &current[i],
            Err(_) => &current[part],
        };
    }
    current
}

/// An array at a dotted path, or a failure naming the case rather than `Option::unwrap`.
fn array<'a>(response: &'a Value, path: &str, tool: &str, why: &str) -> &'a Vec<Value> {
    at(response, path)
        .as_array()
        .unwrap_or_else(|| panic!("{tool}.{path} is not an array\n{why}\n{response}"))
}

/// #1225's acceptance: every path the `paths` tool returns, sent back through the `query`
/// tool, returns a result whose `node` is `to`.
///
/// `every_printed_path_returns_the_target_when_run` holds this for the CLI. This holds it for
/// the tool, over every ordered pair of distinct nodes in the fixture rather than a chosen few,
/// so a pair walked against its edges is covered because the corpus has one.
#[test]
fn every_path_the_tool_returns_returns_the_target_through_query() {
    let repo = make_fixture_repo();
    let mut client = McpClient::spawn(repo.path());

    let nodes: Vec<String> = client.tool_json("query", json!({"query": "*", "limit": 1000}))
        ["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["node"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(nodes.len(), 4, "the fixture's node count moved: {nodes:?}");

    let mut checked = 0;
    for from in &nodes {
        for to in nodes.iter().filter(|to| *to != from) {
            let found = client.tool_json("paths", json!({"from": from, "to": to}));
            assert!(found["rejected"].is_null(), "{from} → {to}: {found}");
            for path in found["paths"].as_array().unwrap() {
                let text = path["query"].as_str().unwrap();
                let ran = client.tool_json("query", json!({"query": text, "limit": 1000}));
                assert!(
                    ran["results"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|row| row["node"] == *to),
                    "{from} → {to}: `{text}` was returned by `paths` and its answer does not \
                     contain the target\n{ran}"
                );
                assert_eq!(
                    ran["matched"], path["matched"],
                    "{from} → {to}: `paths` reported a different answer size for `{text}`"
                );
                checked += 1;
            }
        }
    }
    // The fixture is one chain of four, so every ordered pair is joined within the default four
    // hops by exactly one class path. Fewer would mean pairs answered empty and passed vacuously.
    assert_eq!(
        checked, 12,
        "paths checked across the fixture's twelve ordered pairs"
    );
}

/// Every key an `expect` block may hold. `refused` is read before [`check_case`] runs, because
/// a refusal has no `structuredContent` to check.
///
/// A key outside this list is a failure and not a no-op. Before #2025 a case could carry an
/// assertion this harness did not read, and it passed here while saying something nothing
/// checked — which is how a case's `why` comes to claim more than its `expect`.
pub(super) const ASSERTIONS: &[&str] = &[
    "fields",
    "equals",
    "equalsAt",
    "nonEmpty",
    "count",
    "each",
    "everyItemHas",
    "absentAt",
    "presentAt",
    "refused",
];

/// The keys of an `expect` block this harness does not read.
fn unknown_assertions(case: &Value) -> Vec<String> {
    case["expect"]
        .as_object()
        .map(|expect| {
            expect
                .keys()
                .filter(|k| !ASSERTIONS.contains(&k.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Every case asserts only what the harness reads, including the cases a capability skips.
#[test]
fn every_case_expects_only_what_the_harness_asserts() {
    for case in contract_cases() {
        assert!(
            case["expect"].is_object(),
            "`{}` has no `expect` object\n{}",
            case["tool"],
            case["why"]
        );
        let unknown = unknown_assertions(&case);
        assert!(
            unknown.is_empty(),
            "`{}` expects {unknown:?}, which this harness does not assert — a case that passes \
             on an assertion nobody runs says more than it checks\n{}",
            case["tool"],
            case["why"]
        );
    }
}

/// Whether the key at a dotted path is present in a response. A key holding null is present.
///
/// [`at`] cannot answer this: indexing a `serde_json::Value` by a missing key gives null, so
/// `"cardinality": null` and no `cardinality` at all read the same through it. The parent must
/// exist, or a path that names nothing (`edges.9.cardinality` on two edges) would pass as
/// absent and assert nothing. Both `absentAt` and `presentAt` fail on such a path.
fn present(response: &Value, path: &str) -> Result<bool, String> {
    let (parent, last) = match path.rsplit_once('.') {
        Some((parent, last)) => (at(response, parent), last),
        None => (response, path),
    };
    match parent {
        Value::Object(map) => Ok(map.contains_key(last)),
        Value::Array(items) => last
            .parse::<usize>()
            .map(|i| i < items.len())
            .map_err(|_| format!("`{path}` names a key of an array")),
        _ => Err(format!(
            "`{path}`'s parent is not an object or an array, so the path names no key and \
             asserts nothing"
        )),
    }
}

/// Assert one case's expectations.
///
/// Shape and invariants only: never a score. A score is a property of a model, and a
/// contract that pinned one would fail on every server that legitimately embeds differently
/// — which is the thing `degraded` exists to report rather than forbid.
///
/// **Every name here is a dotted path**, not just `equalsAt`'s. `query` is the first tool
/// whose response has structure below the top level — `cost.nodes_read`, `anchor.entries`,
/// `steps.0.classes` — and a harness that could only assert on top-level keys would have had
/// its cases written against a flattened response, which is a second shape for one answer. A
/// single segment resolves to exactly what `response[name]` used to, so the existing cases
/// mean what they meant.
///
/// **`absentAt` is the one assertion about a key that is not there** (#2025). Every other
/// assertion reads through [`at`], where a missing key and a null read the same, so a case
/// could say a key is absent and pin nothing. `absentAt` lists dotted paths whose last key must
/// not be present; a key holding null is present, which is exactly the shape it exists to tell
/// apart.
///
/// **`presentAt` is its counterpart** (#2044): dotted paths whose last key must be present,
/// null allowed. It is what a case says when the contract has a key *null rather than absent*
/// below the top level, where `equalsAt`'s null passes on a missing key and the `outputSchema`
/// does not always require it. Over every item of an array, `each` already says the same.
pub(super) fn check_case(case: &Value, response: &Value) {
    let tool = case["tool"].as_str().unwrap();
    let expect = &case["expect"];
    let why = case["why"].as_str().unwrap_or("");

    let unknown = unknown_assertions(case);
    assert!(
        unknown.is_empty(),
        "{tool}: the case expects {unknown:?}, which this harness does not assert\n{why}"
    );

    if let Some(fields) = expect["fields"].as_array() {
        for f in fields {
            let name = f.as_str().unwrap();
            let there = present(response, name)
                .unwrap_or_else(|e| panic!("{tool}.{name}: {e}\n{why}\n{response}"));
            assert!(
                there,
                "{tool}: response has no `{name}`.\n{why}\n{response}"
            );
        }
    }
    if let Some(equals) = expect["equals"].as_object() {
        for (k, v) in equals {
            assert_eq!(&response[k], v, "{tool}.{k}\n{why}");
        }
    }
    if let Some(equals) = expect["equalsAt"].as_object() {
        for (path, v) in equals {
            assert_eq!(at(response, path), v, "{tool}.{path}\n{why}");
        }
    }
    if let Some(names) = expect["nonEmpty"].as_array() {
        for n in names {
            let name = n.as_str().unwrap();
            // A string counts. `pack.text` is the first response field whose emptiness is the
            // thing worth asserting and which is not a list — and a case forced to say
            // `count: {text: …}` about prose would be pinning the renderer's byte layout on
            // every server, which is exactly what that case's `why` says it must not do.
            let empty = match at(response, name) {
                Value::String(s) => s.is_empty(),
                _ => array(response, name, tool, why).is_empty(),
            };
            assert!(!empty, "{tool}.{name} is empty\n{why}");
        }
    }
    if let Some(counts) = expect["count"].as_object() {
        for (name, n) in counts {
            assert_eq!(
                array(response, name, tool, why).len(),
                n.as_u64().unwrap() as usize,
                "{tool}.{name}\n{why}\n{response}"
            );
        }
    }
    if let Some(each) = expect["each"].as_object() {
        for (name, fields) in each {
            for item in array(response, name, tool, why) {
                for f in fields.as_array().unwrap() {
                    let field = f.as_str().unwrap();
                    assert!(
                        item.get(field).is_some(),
                        "{tool}.{name}[] has no `{field}`\n{why}\n{item}"
                    );
                }
            }
        }
    }
    if let Some(every) = expect["everyItemHas"].as_object() {
        for (name, pairs) in every {
            for item in array(response, name, tool, why) {
                for (k, v) in pairs.as_object().unwrap() {
                    assert_eq!(&item[k], v, "{tool}.{name}[].{k}\n{why}");
                }
            }
        }
    }
    if let Some(paths) = expect.get("absentAt") {
        let paths = paths
            .as_array()
            .unwrap_or_else(|| panic!("{tool}: `absentAt` is a list of dotted paths\n{why}"));
        for p in paths {
            let path = p.as_str().unwrap();
            let found = present(response, path)
                .unwrap_or_else(|e| panic!("{tool}.{path}: {e}\n{why}\n{response}"));
            assert!(
                !found,
                "{tool}.{path} is present and the case says it is absent — a key holding null \
                 is present\n{why}\n{response}"
            );
        }
    }
    if let Some(paths) = expect.get("presentAt") {
        let paths = paths
            .as_array()
            .unwrap_or_else(|| panic!("{tool}: `presentAt` is a list of dotted paths\n{why}"));
        for p in paths {
            let path = p.as_str().unwrap();
            let found = present(response, path)
                .unwrap_or_else(|e| panic!("{tool}.{path}: {e}\n{why}\n{response}"));
            assert!(
                found,
                "{tool}.{path} is absent and the case says it is present — a key holding null \
                 is present, a missing one is not\n{why}\n{response}"
            );
        }
    }
}

/// Whether [`check_case`] fails on this response, and with what message.
///
/// The panic hook is left alone: it is global to the test binary, and swapping it here would
/// silence a test failing on another thread. The expected panics print into this test's
/// captured output and nowhere else.
fn check_case_fails(case: &Value, response: &Value) -> Option<String> {
    std::panic::catch_unwind(|| check_case(case, response))
        .err()
        .map(|payload| {
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default()
        })
}

/// `absentAt` fails on a key that is there, whatever it holds — null and the empty string
/// included, which are the two shapes #2025 names — and passes only where the key is missing.
#[test]
fn absent_at_fails_on_a_key_that_is_present_even_holding_null() {
    let case = json!({
        "tool": "licensed_edges",
        "why": "",
        "call": {},
        "expect": {"absentAt": ["edges.1.cardinality"]}
    });
    let with = |cardinality: Option<Value>| {
        let mut unbounded = json!({"relationship": "relates-to", "target": "concept"});
        if let Some(v) = cardinality {
            unbounded["cardinality"] = v;
        }
        json!({"edges": [{"relationship": "enables", "cardinality": "many"}, unbounded]})
    };

    assert_eq!(check_case_fails(&case, &with(None)), None);
    for held in [Value::Null, json!(""), json!("one")] {
        let failure = check_case_fails(&case, &with(Some(held.clone())))
            .unwrap_or_else(|| panic!("`absentAt` passed a `cardinality` holding {held}"));
        assert!(
            failure.contains("edges.1.cardinality is present"),
            "{failure}"
        );
    }

    // A path that names nothing is not an absence: on one edge there is no `edges.1`.
    let one_edge = json!({"edges": [{"relationship": "enables", "cardinality": "many"}]});
    let failure = check_case_fails(&case, &one_edge).expect("a missing parent passed as absent");
    assert!(failure.contains("asserts nothing"), "{failure}");

    // A top-level key works the same way.
    let top = json!({"tool": "t", "why": "", "expect": {"absentAt": ["note"]}});
    assert_eq!(check_case_fails(&top, &json!({"class": "c"})), None);
    assert!(check_case_fails(&top, &json!({"note": null})).is_some());
}

/// `presentAt` passes on a key that is there, null included — the shape #2044 names — and
/// fails where the key is missing or its parent is.
#[test]
fn present_at_fails_on_a_missing_key_and_passes_on_a_present_null() {
    let case = json!({
        "tool": "paths",
        "why": "",
        "call": {},
        "expect": {"presentAt": ["rejected.step"]}
    });
    let with = |step: Option<Value>| {
        let mut rejected = json!({"code": "unknown-node", "message": "names no node"});
        if let Some(v) = step {
            rejected["step"] = v;
        }
        json!({"rejected": rejected, "paths": []})
    };

    for held in [Value::Null, json!(0)] {
        assert_eq!(
            check_case_fails(&case, &with(Some(held.clone()))),
            None,
            "`presentAt` failed a `step` holding {held}"
        );
    }
    let failure = check_case_fails(&case, &with(None)).expect("`presentAt` passed a missing key");
    assert!(failure.contains("rejected.step is absent"), "{failure}");

    // A path whose parent is missing, or null, names no key: a failure, not a pass.
    for parent in [json!({"paths": []}), json!({"rejected": null, "paths": []})] {
        let failure =
            check_case_fails(&case, &parent).expect("`presentAt` passed under a missing parent");
        assert!(failure.contains("asserts nothing"), "{failure}");
    }

    // An index past the end of an array is absent, and a top-level key works the same way.
    let indexed = json!({"tool": "t", "why": "", "expect": {"presentAt": ["results.1.origin"]}});
    let one = json!({"results": [{"origin": null}]});
    assert!(check_case_fails(&indexed, &one).is_some());
    let top = json!({"tool": "t", "why": "", "expect": {"presentAt": ["note"]}});
    assert_eq!(check_case_fails(&top, &json!({"note": null})), None);
    assert!(check_case_fails(&top, &json!({"class": "c"})).is_some());
}

/// `fields` is the presence assertion, so a dotted name holding null passes it, as a top-level
/// one always did (#2048). It once looked the whole name up as one top-level key.
#[test]
fn fields_passes_on_a_dotted_path_holding_null_and_fails_on_a_missing_one() {
    let case = json!({
        "tool": "budgeted",
        "why": "",
        "call": {},
        "expect": {"fields": ["budget.tokens"]}
    });
    for held in [Value::Null, json!(0), json!(512)] {
        assert_eq!(
            check_case_fails(&case, &json!({"budget": {"tokens": held.clone()}})),
            None,
            "`fields` failed a nested `tokens` holding {held}"
        );
    }
    let failure = check_case_fails(&case, &json!({"budget": {"spent": 1}}))
        .expect("`fields` passed a missing nested key");
    assert!(
        failure.contains("response has no `budget.tokens`"),
        "{failure}"
    );

    // A missing, or null, parent names no key: a failure carrying the reason.
    for parent in [json!({"class": "c"}), json!({"budget": null})] {
        let failure =
            check_case_fails(&case, &parent).expect("`fields` passed under a missing parent");
        assert!(failure.contains("asserts nothing"), "{failure}");
    }

    // A top-level null is present, and a missing top-level key is not.
    let top = json!({"tool": "t", "why": "", "expect": {"fields": ["note"]}});
    assert_eq!(check_case_fails(&top, &json!({"note": null})), None);
    assert!(check_case_fails(&top, &json!({"class": "c"})).is_some());
}

/// An assertion this harness does not read fails the case rather than passing it unread.
#[test]
fn an_unknown_assertion_fails_the_case() {
    let case = json!({
        "tool": "licensed_edges",
        "why": "",
        "expect": {"absentAT": ["edges.1.cardinality"]}
    });
    let failure = check_case_fails(&case, &json!({"edges": []}))
        .expect("an assertion the harness does not read passed");
    assert!(failure.contains("absentAT"), "{failure}");
}

/// Every frozen tool has a row in the document that tells an agent when to reach for it.
///
/// The same procedural hole RFC-0017 closed one layer out. There, a tool added to
/// `tools.json` and not to `tools/call` was advertised by the server and errored on
/// invocation, and the E2E list assertion still passed because both halves read the same
/// file. Here, a tool added to the contract and not to `docs/mcp-server.md` is served
/// correctly, conforms fully, and is invisible to the only reader who decides whether to call
/// it. `query` shipped at contract 0.6.0 and spent a release exactly like that.
///
/// The row is the assertion and the prose is not: the table is what an agent scans, and a
/// tool that has one is discoverable whatever else the page does or does not say about it.
#[test]
fn every_tool_in_the_contract_is_in_the_document_an_agent_reads() {
    let doc = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcp-server.md"),
    )
    .expect("docs/mcp-server.md is readable");
    let table: Vec<&str> = doc.lines().filter(|l| l.starts_with("| `")).collect();
    let missing: Vec<String> = contract()["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .filter(|name| {
            !table
                .iter()
                .any(|row| row.starts_with(&format!("| `{name}` |")))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "docs/mcp-server.md's tool table has no row for {missing:?} — a conforming server \
         serves them and no agent reading the documentation knows they exist"
    );
}

/// The handshake the document prints is the one its own example corpus sends (#948).
///
/// #906 caught the `contract` key two minor versions stale and gated that one value against
/// `tools.json`. Every other key in the block was still nobody's, and one of them was wrong:
/// it declared `"dependencies": true` over a corpus with no `.yidam/tonpa/`. That is not a
/// cosmetic disagreement. `dependencies` is one of the two keys that decide *which tools
/// exist*, so the page promised a `tools/list` of thirteen names where the server sends
/// twelve — and then said "the thirteen read tools" twice in prose on the strength of it.
///
/// So the block is read as a **prediction** rather than diffed against a second hardcoded
/// copy of the truth: [`expected_tool_names`] turns the documented capabilities into the set
/// a conforming server must serve, and that is held to the set this one does serve. A
/// capability the page gets wrong fails here whether or not anybody also wrote the count out
/// in words, which is the half of #948 that prose alone cannot hold.
///
/// **`corpus.commit` is exempt, and only it.** `a1b2c3d` is visibly a placeholder, and the
/// example is served in place, so the value the server reports is this repository's HEAD.
/// Every other field is asserted, `nodes`/`skills`/`decisions` included — those are facts
/// about a corpus that ships here, and a page quoting a banner nobody sees any more is the
/// same defect one paragraph up.
#[test]
fn the_documented_handshake_is_the_one_its_example_corpus_sends() {
    let doc = std::fs::read_to_string(repo_root().join("docs/mcp-server.md"))
        .expect("docs/mcp-server.md is readable");
    let documented = documented_handshake(&doc);

    let example = repo_root().join("examples/streamflow");
    assert!(
        example.join(".yidam").is_dir(),
        "the page's handshake example names a corpus this repository does not ship at {}",
        example.display()
    );
    // Served in place, so a server that wrote anything would dirty this repository's own
    // working tree — and the next gate to notice would be some unrelated one complaining
    // about an unexpected file. `[serve] record` is off unless a corpus asks for it and the
    // read tier writes nothing at all, both of which this holds rather than assumes.
    let before = tree_of(&example);
    assert!(
        before.len() > 1,
        "the before-and-after snapshot of {} read {} file(s), so the comparison below \
         compares nothing",
        example.display(),
        before.len()
    );

    let mut client = McpClient::spawn_root(&example);
    let sent = client.initialize();

    // Both directions. A key the server sends and the page omits is a capability a reader
    // never learns to look for — `act` was missing from this block for the whole of the
    // write tier — and one the page sends and the server does not is a key a client would
    // branch on and never see.
    let keys = |v: &Value| -> BTreeSet<String> { v.as_object().unwrap().keys().cloned().collect() };
    assert_eq!(
        keys(&documented),
        keys(&sent),
        "docs/mcp-server.md's handshake example and the handshake `examples/streamflow` \
         sends do not carry the same keys"
    );

    for key in keys(&sent) {
        let mut want = documented[&key].clone();
        if key == "corpus" {
            want["commit"] = sent[&key]["commit"].clone();
        }
        assert_eq!(
            want, sent[&key],
            "docs/mcp-server.md's handshake example declares `{key}` as {want} and a server \
             pointed at `examples/streamflow` sends {}",
            sent[&key]
        );
    }

    // The consequence, stated. Every key above is asserted exactly, so today this fails only
    // where that loop already does. It is here because it is the claim #948 was actually
    // about and the one a reader checks by running the handshake — and because the loop
    // grows exemptions (`commit` is one already) while this depends on precisely the keys
    // that decide the tool set.
    let served: Vec<String> = client.request("tools/list", json!({}))["tools"]
        .as_array()
        .expect("tools/list returns an array")
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        expected_tool_names(&documented),
        served,
        "a client that believed docs/mcp-server.md's handshake example would expect a \
         different `tools/list` than `examples/streamflow` actually serves"
    );

    drop(client);
    assert_eq!(
        before,
        tree_of(&example),
        "serving `examples/streamflow` changed it. This test points at the checked-in \
         directory rather than a copy, so a server that writes into the corpus it serves \
         dirties this repository"
    );
}

/// Every file under a directory, by path and length — enough to see a write.
fn tree_of(dir: &Path) -> BTreeMap<String, u64> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(dir).unwrap().display().to_string(),
                e.metadata().map(|m| m.len()).unwrap_or_default(),
            )
        })
        .collect()
}

/// The capability block `docs/mcp-server.md` shows a client receiving on `initialize`.
///
/// Located by **shape** — the one fenced `json` block carrying a `corpus` key — and not by
/// position, so moving the section or adding an example above it repoints nothing. Exactly
/// one, rather than the first match: a second handshake example on the page is a thing to
/// decide about, not to silently pick between.
fn documented_handshake(doc: &str) -> Value {
    let mut found: Vec<Value> = Vec::new();
    let mut block: Option<String> = None;
    for line in doc.lines() {
        match (block.as_mut(), line.trim_end()) {
            (None, "```json") => block = Some(String::new()),
            (Some(_), "```") => {
                let text = block.take().expect("inside a fence");
                match serde_json::from_str::<Value>(&text) {
                    Ok(v) if v.get("corpus").is_some() => found.push(v),
                    _ => {}
                }
            }
            (Some(buf), _) => {
                buf.push_str(line);
                buf.push('\n');
            }
            (None, _) => {}
        }
    }
    assert_eq!(
        found.len(),
        1,
        "docs/mcp-server.md carries {} fenced json blocks with a `corpus` key. This reads \
         the `initialize` handshake example, and there is exactly one of those",
        found.len()
    );
    found.pop().expect("exactly one")
}

/// Spanning is `query`-only, and that is a decision rather than an omission (#333).
///
/// `covers` takes an `across` too since contract 0.68.0 (RFC-0100 §3.1, #2800), and it is the
/// one other tool that may. It returns no node of any corpus: it says which corpus has a name
/// for each word, which is how a caller learns whether to ask `query` to span.
///
/// `pack` and `estimate` take no `across`, for the reason `cmd::pack::run` states: a pack is
/// context an agent writes *from*, and one mixing two corpora would put a dependency's prose
/// in a context window under this repository's class names — where `omitted_by_class` would
/// report `concept: 12` over two corpora that each mean something different by `concept`. The
/// receipt would be arithmetic over a category nobody declared.
///
/// The danger is not that someone argues against that. It is that `across` looks like an
/// input three sibling tools obviously ought to share, and adding it to `pack` is a one-line
/// diff that reads as consistency. This makes the omission deliberate in a place a diff has to
/// touch, and the contract carries the reason.
#[test]
fn only_query_spans_the_dependency_set() {
    let contract = contract();
    let tools = contract["tools"].as_array().unwrap();

    let spanning: Vec<&str> = tools
        .iter()
        .filter(|t| !t["inputSchema"]["properties"]["across"].is_null())
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        spanning,
        vec!["covers", "query"],
        "`across` belongs to `query`, which spans, and to `covers`, which says where a word is \
         named and returns no node. A pack or a quote that spanned would be a receipt over a \
         category nobody declared — if that changed, it changed in the contract's notes first, \
         and this test with it"
    );

    let notes = tools
        .iter()
        .find(|t| t["name"] == "query")
        .and_then(|t| t["response"]["notes"].as_str())
        .expect("query documents its response");
    assert!(
        notes.contains("SPANNING IS `query`-ONLY")
            && notes.contains("`covers` takes an `across` of its own"),
        "the contract must say why `pack` and `estimate` have no `across`; an omission nobody \
         wrote down is indistinguishable from one nobody thought of, which is what #333 found"
    );
}

/// A server that starts outside a corpus answers an agent from a corpus that is not there.
///
/// This is RFC-0005's `absence` argument one level up, and it was measured before it was
/// fixed (#549). `serve` located the corpus with `git rev-parse --show-toplevel`, fell back to
/// the working directory, and asked neither whether it had found one — so in an ordinary git
/// repository with no `.yidam/` it exited 0, served, and answered `initialize` with a
/// handshake **identical in shape** to a repository bootstrapped an hour ago: `nodes: 0`,
/// `skills: 0`, `decisions: 0` in both. The only field that differed was `domain`, which
/// `load_domain_model` had fabricated from the directory basename.
///
/// So the assertion has to be a *pair*. Refusing everything with no nodes would be the same
/// defect with the sign flipped — `require_yidam_repo` admits the empty corpus on purpose,
/// because a repository nobody has written into yet is a legitimate corpus and telling its
/// author otherwise is the one thing this must not do. What the two halves pin is the
/// distinction, not the refusal.
#[test]
fn serve_refuses_a_non_corpus_and_still_admits_an_empty_one() {
    fn bare_repo(with_yidam: bool) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        if with_yidam {
            std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();
        }
        std::fs::write(root.join("README.md"), "a repository\n").unwrap();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "t@t.co"]);
        git(root, &["config", "user.name", "Test"]);
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "genesis: empty"]);
        tmp
    }

    /// Run `serve --mcp` to completion with one `initialize` on stdin.
    fn serve_in(cwd: &Path) -> std::process::Output {
        use std::io::Write as _;
        let mut child = crate::common::yidam()
            .args(["serve", "--mcp"])
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawning yidam serve --mcp");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(
                br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}
"#,
            )
            .ok();
        child.wait_with_output().expect("serve terminates")
    }

    // A git repository that is not a corpus.
    let plain = bare_repo(false);
    let out = serve_in(plain.path());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "serve started in a directory with no .yidam/ and exited {:?}. stdout was:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).trim().is_empty(),
        "serve refused and still answered the handshake:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        stderr.contains("not a yidam repository"),
        "the refusal does not say what is wrong:\n{stderr}"
    );
    // The repair, not just the diagnosis. Whoever hits this has a client config pointing at
    // the wrong directory and no way to know that is what happened.
    assert!(
        stderr.contains("yidam overlay") || stderr.contains("yidam clone"),
        "the refusal names no repair:\n{stderr}"
    );
    // The fabricated domain was the sharp end of this: the handshake presented a corpus
    // named after whatever folder the client happened to start in.
    let basename = plain.path().file_name().unwrap().to_string_lossy();
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains(basename.as_ref()),
        "the directory basename still reaches a client as a domain name"
    );

    // A corpus that exists and has nothing in it yet. `require_yidam_repo` tests `.yidam/`
    // rather than corpus content for exactly this case.
    let empty = bare_repo(true);
    let out = serve_in(empty.path());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let handshake: Value = serde_json::from_str(stdout.lines().next().unwrap_or_default())
        .unwrap_or_else(|e| {
            panic!(
                "serve refused a bootstrapped repository with an empty corpus ({e}). \
                 stderr:\n{}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
    assert_eq!(
        handshake["result"]["capabilities"]["yidam"]["corpus"]["nodes"], 0,
        "the empty corpus is served, and served as empty"
    );
}

// ── the consumption record (#719) ─────────────────────────────────────────────
//
// This repository could say, for every node, who asserted it and when, and could not say
// whether any node had ever been read. These cases are the closing evidence: a server that
// served N calls and exited leaves a record with N entries, each naming the corpus commit it
// answered from.

/// A fixture that has declared `[serve] record`, and gitignores what the record writes to.
///
/// Both files, because `serve` refuses to open the record in a tree where git would offer to
/// commit it — `absent_gitignore_refuses_the_server` is the case for the other arm.
fn recording_repo() -> tempfile::TempDir {
    let repo = make_fixture_repo();
    std::fs::write(
        repo.path().join(".yidam/config.toml"),
        "[serve]\nrecord = true\n",
    )
    .unwrap();
    std::fs::write(repo.path().join(".gitignore"), ".yidam/record/\n").unwrap();
    repo
}

/// Every line of the record, parsed.
///
/// Reading it at all is the point: before #719 there was no file to read, and so no answer to
/// "has this corpus ever been queried" that did not come from someone's memory.
fn record_lines(root: &Path) -> Vec<Value> {
    let path = root.join(".yidam/record/calls.jsonl");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {} ({e})", path.display()));
    text.lines()
        .map(|l| serde_json::from_str(l).expect("each record line is one JSON object"))
        .collect()
}

/// The head commit as every other `serve` surface spells it, which every record entry names.
///
/// `--short`, because the record carries `ServerState::commit` — the same value the banner
/// prints, the handshake reports and `stale_index` compares. A record with a second spelling of
/// the commit would be one file in this server disagreeing with every other about which corpus
/// answered.
fn head(root: &Path) -> String {
    common::git::out(root, &["rev-parse", "--short", "HEAD"])
}

#[test]
fn a_recording_server_leaves_one_entry_per_tool_call() {
    let repo = recording_repo();
    let commit = head(repo.path());
    {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        client.tool_json("retrieve", json!({"query": "knowledge graph", "k": 3}));
        client.tool_json("list_nodes", json!({}));
        client.tool_json("open_questions", json!({}));
    }

    let lines = record_lines(repo.path());
    assert_eq!(
        lines.len(),
        3,
        "three tool calls, and the record does not have three entries:\n{lines:#?}"
    );
    let tools: Vec<&str> = lines.iter().map(|l| l["tool"].as_str().unwrap()).collect();
    assert_eq!(tools, ["retrieve", "list_nodes", "open_questions"]);

    for line in &lines {
        // A reading is attributable to a corpus state the way every other claim here is.
        assert_eq!(
            line["commit"], commit,
            "an entry does not name the corpus commit it was served from:\n{line}"
        );
        assert_eq!(line["outcome"], "ok");
        assert!(line["at"].as_u64().unwrap() > 0, "no timestamp: {line}");
        assert!(line["ms"].is_u64(), "no latency: {line}");
        // NEVER THE WORDS. A corpus served over `--http` is answering callers it cannot
        // authenticate, and the digest is what keeps their questions out of the working tree.
        let digest = line["args_digest"].as_str().unwrap();
        assert!(digest.starts_with("sha256:"), "{line}");
        assert!(
            !line.to_string().contains("knowledge graph"),
            "the query text reached the record:\n{line}"
        );
    }

    // The degraded keyword path served real traffic, and now something says so. The fixture
    // has no vector index, so `retrieve` reports it per call — and this is the aggregate that
    // was not previously anyone's to make.
    let retrieve = &lines[0];
    assert_eq!(retrieve["degraded"], true, "{retrieve}");
    assert_eq!(retrieve["rejected"], false, "{retrieve}");
    assert!(
        retrieve["results"].as_u64().unwrap() > 0,
        "the row count is not recorded:\n{retrieve}"
    );
    // A tool whose response carries no `degraded` key records null rather than false: a reader
    // testing the key must not have to tell "not degraded" from "not applicable".
    assert!(lines[1]["degraded"].is_null(), "{}", lines[1]);
}

/// The mutation the write site is built against: record only the `Ok` arm and this goes red.
///
/// The failure path is the one that answers *which queries returned nothing* — the most direct
/// empirical evidence of what a corpus is missing — so it is the path whose coverage is worth
/// pinning. Both refusals here are recorded, and neither reaches the `Ok` arm at all: one is a
/// name the contract does not carry, the other a required argument that is absent.
#[test]
fn a_refusal_is_recorded() {
    let repo = recording_repo();
    {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        for (name, args) in [
            ("no_such_tool", json!({})),
            // `retrieve` without its required `query`.
            ("retrieve", json!({})),
        ] {
            let result = client.request("tools/call", json!({"name": name, "arguments": args}));
            assert_eq!(
                result["isError"], true,
                "{name} was expected to refuse: {result}"
            );
        }
    }

    let lines = record_lines(repo.path());
    assert_eq!(lines.len(), 2, "a refusal is a reading:\n{lines:#?}");
    for line in &lines {
        assert_eq!(
            line["outcome"], "error",
            "a refusal is recorded as a success:\n{line}"
        );
        // Nothing was returned, and the record says so with null rather than 0 — "no rows"
        // and "no answer to read rows out of" are different facts about the same call.
        assert!(line["results"].is_null(), "{line}");
        assert!(line["degraded"].is_null(), "{line}");
    }
}

/// An empty answer is recorded as an answer, which is the question the record exists for.
#[test]
fn a_query_that_returned_nothing_is_recorded_as_zero_rows() {
    let repo = recording_repo();
    {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        // One token and a nonsense one: the keyword fallback matches a term as a substring,
        // so a sentence of ordinary words matches rows on "this" and "corpus" and would not
        // be the empty answer this case is about. BM25 changed the order of a non-empty
        // answer and not which queries have one (#1026).
        client.tool_json("retrieve", json!({"query": "zzqqxxwv"}));
    }
    let line = &record_lines(repo.path())[0];
    assert_eq!(line["outcome"], "ok", "{line}");
    assert_eq!(line["results"], 0, "{line}");
    // A REJECTION IS NOT AN ABSENCE. This query is well-formed and the corpus is quiet; a
    // record that collapsed the two would put a caller's typo in the same bucket as a hole.
    assert_eq!(line["rejected"], false, "{line}");
}

/// A `covers` line keeps how many words the corpus had no name for, and never which (#1906).
///
/// The unmatched words are the most identifying part of a question, so they are what the record
/// must not hold; the count is the gap signal without them. Every other tool's line carries the
/// key as null, so a reader never has to tell *not applicable* from *a writer too old to say*.
#[test]
fn a_recorded_covers_keeps_the_unmatched_count_and_never_the_words() {
    let repo = recording_repo();
    let question = "Which knowledge graph enables zzqqxxwv hospitals?";
    let answer = {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        let answer = client.tool_json("covers", json!({"question": question}));
        client.tool_json("list_nodes", json!({}));
        answer
    };
    assert_eq!(answer["unmatched"], 2, "{answer}");

    let lines = record_lines(repo.path());
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert_eq!(lines[0]["tool"], "covers");
    assert_eq!(lines[0]["unmatched"], answer["unmatched"], "{}", lines[0]);
    assert!(
        lines[1].get("unmatched").is_some_and(Value::is_null),
        "every line carries the key, null where it does not apply: {}",
        lines[1]
    );

    let text = std::fs::read_to_string(repo.path().join(".yidam/record/calls.jsonl")).unwrap();
    for word in question.split(|c: char| !c.is_alphanumeric()) {
        if word.len() > 3 {
            assert!(
                !text.to_lowercase().contains(&word.to_lowercase()),
                "the question word {word:?} reached the record:\n{text}"
            );
        }
    }
}

/// Which nodes came back, and they are those nodes (#1020).
///
/// A row count answered *which queries came back empty* and not *which nodes were never
/// returned* — #719's lead question. The ids on the line are held to the ids the client was
/// sent, and the reader's complement to the corpus `list_nodes` reports, so a writer and a
/// reader that disagreed on how an id is spelled would put every node in `unreached` here.
#[test]
fn a_recorded_retrieve_names_its_nodes_and_the_rest_are_unreached() {
    let repo = recording_repo();
    let (sent, all) = {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        let answer = client.tool_json("retrieve", json!({"query": "knowledge graph", "k": 2}));
        let listed = client.tool_json("list_nodes", json!({}));
        let ids = |rows: &Value| -> Vec<String> {
            rows.as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().to_string())
                .collect()
        };
        (ids(&answer["results"]), ids(&listed["nodes"]))
    };
    assert!(!sent.is_empty(), "the fixture answers this query");
    assert!(all.len() > sent.len(), "some node must go unreturned");

    let lines = record_lines(repo.path());
    assert_eq!(lines[0]["node_ids"], json!(sent), "{}", lines[0]);
    assert!(
        lines[1]["node_ids"].is_null(),
        "list_nodes is not retrieval"
    );

    let out = crate::common::yidam()
        .args(["record", "--format", "json"])
        .current_dir(repo.path())
        .output()
        .expect("spawning yidam record");
    assert!(out.status.success(), "{out:?}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    let reach = &doc["consumption"]["reach"];
    let mut expected: Vec<&String> = all.iter().filter(|id| !sent.contains(id)).collect();
    expected.sort();
    assert_eq!(reach["unreached"], json!(expected), "{reach:#}");
    assert_eq!(reach["nodes"], all.len(), "{reach:#}");
    assert_eq!(reach["returned"], sent.len(), "{reach:#}");
    assert_eq!(reach["calls"], 1, "{reach:#}");
    assert_eq!(reach["unrecorded"], 0, "{reach:#}");
}

/// The record has a reader (#1019): what a server wrote, `yidam record` reports.
///
/// Through the binary on both sides, because the unit tests in `cmd/record.rs` read lines this
/// file's author wrote by hand, and a reader and a writer that agree only with a fixture can
/// disagree with each other. Here the server writes and the reader reads, and the counts are
/// held to the file's own line count — *N recorded calls are reported as N*.
#[test]
fn a_recorded_session_is_reported_by_yidam_record() {
    let repo = recording_repo();
    {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        client.tool_json("retrieve", json!({"query": "knowledge graph", "k": 3}));
        // Empty for `a_query_that_returned_nothing_is_recorded_as_zero_rows`'s reason.
        client.tool_json("retrieve", json!({"query": "zzqqxxwv"}));
        client.tool_json("list_nodes", json!({}));
        let refused = client.request(
            "tools/call",
            json!({"name": "no_such_tool", "arguments": {}}),
        );
        assert_eq!(refused["isError"], true, "{refused}");
    }
    let written = record_lines(repo.path()).len();
    assert_eq!(written, 4);

    let yidam = |args: &[&str]| {
        let out = crate::common::yidam()
            .args(args)
            .current_dir(repo.path())
            .output()
            .expect("spawning yidam record");
        assert!(out.status.success(), "{args:?} failed: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let doc: Value = serde_json::from_str(&yidam(&["record", "--format", "json"])).unwrap();
    let c = &doc["consumption"];
    assert_eq!(c["calls"], written, "{c:#}");
    assert_eq!(c["unreadable"], 0, "{c:#}");
    assert_eq!(c["declared"], true);
    assert_eq!(c["present"], true);
    assert_eq!(c["commits"], 1);
    assert_eq!(c["empty"], 1, "{c:#}");
    assert_eq!(c["empty_questions"], 1, "{c:#}");
    assert_eq!(c["errors"], 1, "{c:#}");
    let row = |tool: &str| {
        c["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["tool"] == tool)
            .unwrap_or_else(|| panic!("no row for {tool}: {c:#}"))
            .clone()
    };
    // The fixture has no vector index, so every retrieve was keyword search — the aggregate
    // #719 said nobody could state.
    let retrieve = row("retrieve");
    assert_eq!(retrieve["calls"], 2);
    assert_eq!(retrieve["degraded"], 2, "{retrieve}");
    assert_eq!(retrieve["reported_degraded"], 2, "{retrieve}");
    assert_eq!(retrieve["tier"], "core");
    assert!(row("list_nodes")["degraded"].is_null());
    // A name the contract does not carry has no tier, rather than a guessed one.
    assert!(row("no_such_tool")["tier"].is_null());
    let never: Vec<&str> = c["never_called"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(never.contains(&"get_node"), "{never:?}");
    assert!(!never.contains(&"retrieve"), "{never:?}");

    let text = yidam(&["record"]);
    for expected in [
        "4 calls over 1 commit",
        "1 call returned nothing, across 1 distinct question.",
        "Every retrieve was served degraded",
        "Nothing acted on a clock",
        "1 call was refused.",
    ] {
        assert!(
            text.contains(expected),
            "`{expected}` missing from:\n{text}"
        );
    }

    // The shared fixture keeps no record, so no golden has a row of this.
    common::assert_declared("record", [&doc]);
    common::assert_field_printed("record", "consumption", [&doc], &[]);
}

/// A withdrawn node's reads are found again (#2303), through the digests a real server wrote.
///
/// The three calls the issue names, then what surrounds them: a read of another node, which is
/// ruled out, an unfiltered `claims`, which may have returned the node and is counted, and a
/// torn line. The node is then deleted, because that is when an operator asks.
#[test]
fn a_recorded_session_names_the_calls_that_reached_a_node() {
    let repo = recording_repo();
    let root = repo.path();
    let commit = head(root);
    let (id, other) = {
        let mut client = McpClient::spawn(root);
        client.initialize();
        let nodes = client.tool_json("list_nodes", json!({}));
        let id = |i: usize| nodes["nodes"][i]["id"].as_str().unwrap().to_string();
        (id(0), id(1))
    };
    std::fs::remove_file(root.join(".yidam/record/calls.jsonl")).unwrap();
    {
        let mut client = McpClient::spawn(root);
        client.initialize();
        let name = id.split('/').nth(1).unwrap().replace('-', " ");
        let found = client.tool_json("retrieve", json!({"query": name, "k": 50}));
        assert!(found.to_string().contains(&id), "{found:#}");
        client.tool_json("get_node", json!({"id": id}));
        client.tool_json("claims", json!({"node": id, "standing": "verified"}));
        client.tool_json("get_node", json!({"id": other}));
        client.tool_json("claims", json!({"node": other}));
        client.tool_json("claims", json!({}));
    }
    let mut record = std::fs::OpenOptions::new()
        .append(true)
        .open(root.join(".yidam/record/calls.jsonl"))
        .unwrap();
    record
        .write_all(b"{\"at\":1758758400,\"tool\":\"get_n")
        .unwrap();
    std::fs::remove_file(root.join(format!(".yidam/corpus/{id}.yml"))).unwrap();

    let yidam = |args: &[&str]| -> String {
        let out = crate::common::yidam()
            .args(args)
            .current_dir(root)
            .output()
            .expect("spawning yidam record");
        assert!(out.status.success(), "{args:?} failed: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let doc: Value =
        serde_json::from_str(&yidam(&["record", "--node", &id, "--format", "json"])).unwrap();
    let n = &doc["node_calls"];
    let tools: Vec<&str> = n["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["tool"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["retrieve", "get_node", "claims"], "{n:#}");
    for call in n["calls"].as_array().unwrap() {
        assert_eq!(call["commit"], commit, "{call:#}");
        assert_eq!(call["outcome"], "ok", "{call:#}");
        assert!(call["at"].as_u64().unwrap() > 0, "{call:#}");
    }
    assert_eq!(n["searched"], 6, "{n:#}");
    assert_eq!(n["unreadable"], 1, "{n:#}");
    assert_eq!(n["unmatched"]["calls"], 1, "{n:#}");
    assert_eq!(n["unmatched"]["tools"][0]["tool"], "claims", "{n:#}");
    assert!(n["note"].as_str().unwrap().contains("lower bound"), "{n:#}");
    assert_eq!(n["state"], "removed", "{n:#}");
    assert_eq!(n["last_commit"], commit, "{n:#}");

    let text = yidam(&["record", "--node", &id]);
    for expected in [
        "3 recorded calls returned it or asked for it, of 6 in",
        "It is not in the corpus now. Commit",
        "1 more call may have returned it, and the record cannot say:",
        "1 line could not be read.",
        "This is a lower bound",
        "If the node was renamed",
    ] {
        assert!(
            text.contains(expected),
            "`{expected}` missing from:\n{text}"
        );
    }

    // A mistyped id is told apart from a node nobody read.
    let typo = yidam(&["record", "--node", &format!("{id}x")]);
    assert!(typo.contains("0 recorded calls"), "{typo}");
    assert!(typo.contains("Check the spelling."), "{typo}");
    let unread = yidam(&["record", "--node", &other]);
    assert!(!unread.contains("not in the corpus now"), "{unread}");

    // Every emitted path is declared; the golden fixture keeps no record to emit them from.
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`record --node` emits `{path}`, which report.schema.json does not declare"
        );
    }
    // Asked of the node after it is gone, which is recorded as an error, and then of a node that is
    // there, one that never was, and one in a dependency this corpus does not have.
    record.write_all(b"\n").unwrap();
    {
        let mut client = McpClient::spawn(root);
        client.initialize();
        client.tool_refusal("get_node", json!({"id": id}));
    }
    let ask = |node: &str| -> Value {
        serde_json::from_str(&yidam(&["record", "--node", node, "--format", "json"])).unwrap()
    };
    let asked = [&id, &other, &format!("{id}x"), "nosuch::concept/a"].map(ask);
    let docs = [&doc, &asked[0], &asked[1], &asked[2], &asked[3]];
    common::assert_emits("record", docs, &["consumption", "fold"]);
    common::assert_declared("record", docs);
    common::assert_field_printed("record", "node_calls", docs, &[]);
    assert!(
        emitted.contains("node_calls.calls[].results"),
        "{emitted:?}"
    );
    assert!(
        emitted.contains("node_calls.unmatched.tools[].why"),
        "{emitted:?}"
    );
}

/// The record reaches the history (#1018): `--fold` commits what the file holds as one
/// operational commit, and loses no line a server is writing while it runs.
///
/// A half-written last line stands in for the concurrent append: it is what the fold sees
/// when a server's write lands between the fold's read and its commit. The fold must leave it,
/// and the next fold must take it.
#[test]
fn a_fold_commits_the_record_and_loses_no_line() {
    let repo = recording_repo();
    let root = repo.path();
    {
        let mut client = McpClient::spawn(root);
        client.initialize();
        client.tool_json("retrieve", json!({"query": "knowledge graph", "k": 2}));
        client.tool_json("retrieve", json!({"query": "zzqqxxwv"}));
        client.tool_json("list_nodes", json!({}));
    }
    assert_eq!(record_lines(root).len(), 3);
    let late = r#"{"at":1758758400,"commit":"abc1234","tool":"retrieve","args_digest":"sha256:late","outcome":"ok","results":0,"node_ids":[],"degraded":true,"rejected":false,"ms":1}"#;
    let (torn, rest) = late.split_at(40);
    let record = root.join(".yidam/record/calls.jsonl");
    let append = |text: &str| {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&record)
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    };
    append(torn);

    let yidam = |args: &[&str]| -> Value {
        let out = crate::common::yidam()
            .args(args)
            .args(["--format", "json"])
            .current_dir(root)
            .output()
            .expect("spawning yidam record");
        assert!(out.status.success(), "{args:?} failed: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let subject = || common::git::out(root, &["log", "-1", "--format=%s"]);

    let doc = yidam(&["record", "--fold"]);
    let fold = &doc["fold"];
    assert_eq!(
        fold["calls"], 3,
        "the torn line is not a call yet: {fold:#}"
    );
    assert_eq!(
        subject(),
        "refresh: fold 3 calls from the consumption record"
    );
    assert_eq!(fold["commit"]["subject"], subject());
    assert_eq!(
        yidam_core::git::classify_commit("", &subject()).kind,
        yidam_core::git::CommitKind::Operational
    );
    assert_eq!(
        common::git::out(root, &["show", "--format=", "--name-only", "HEAD"]),
        ".yidam/consumption.json",
        "the commit holds the fold and nothing else"
    );
    assert_eq!(
        common::git::out(root, &["log", "-1", "--format=%an <%ae>"]),
        "yidam record <record@yidam>"
    );

    // The write lands after the fold read the file, and another follows it.
    append(&format!("{rest}\n"));
    append(&format!("{late}\n"));
    let c = &yidam(&["record"])["consumption"];
    assert_eq!(
        (c["calls"].clone(), c["folded"].clone()),
        (json!(5), json!(3)),
        "{c:#}"
    );
    assert_eq!(c["empty"], 3, "{c:#}");

    let fold = &yidam(&["record", "--fold"])["fold"];
    assert_eq!(fold["calls"], 2, "{fold:#}");
    assert_eq!(fold["total"], 5, "{fold:#}");
    assert_eq!(
        subject(),
        "refresh: fold 2 calls from the consumption record"
    );

    // Nothing new is no commit, so the fold is safe on a clock.
    let head = common::git::out(root, &["rev-parse", "HEAD"]);
    let again = yidam(&["record", "--fold"]);
    assert!(again["fold"]["commit"].is_null(), "{again:#}");
    assert_eq!(common::git::out(root, &["rev-parse", "HEAD"]), head);

    // The file is never cut; deleting it after a fold loses nothing from the report.
    assert_eq!(record_lines(root).len(), 5);
    std::fs::remove_file(&record).unwrap();
    let c = &yidam(&["record"])["consumption"];
    assert_eq!(c["present"], false);
    assert_eq!(
        (c["calls"].clone(), c["folded"].clone()),
        (json!(5), json!(5)),
        "{c:#}"
    );

    // Every path the fold emits is declared, which the golden cannot hold: its fixture writes
    // no commits, so `fold` is held here.
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`record --fold` emits `{path}`, which report.schema.json does not declare"
        );
    }
    assert!(emitted.contains("fold.commit.sha"), "{emitted:?}");
    common::assert_emits("record", [&doc], &["consumption", "node_calls"]);
    common::assert_declared("record", [&doc]);
    common::assert_field_printed("record", "fold", [&doc], &[]);
}

/// The default, which is every server this repository shipped before #719.
#[test]
fn a_corpus_that_declares_nothing_is_not_recorded() {
    let repo = make_fixture_repo();
    {
        let mut client = McpClient::spawn(repo.path());
        client.initialize();
        client.tool_json("list_nodes", json!({}));
    }
    assert!(
        !repo.path().join(".yidam/record").exists(),
        "a corpus that declared no record has one"
    );
}

/// A server told to record into a tree where git would commit the record refuses to start.
///
/// `vault materialize`'s rule, and the same reason it is a refusal rather than a warning: this
/// repository's protocols prescribe `git add -A`, so a record in a tracked path is a working
/// tree that is dirty after every session anyone served.
#[test]
fn a_committable_record_refuses_the_server() {
    let repo = make_fixture_repo();
    std::fs::write(
        repo.path().join(".yidam/config.toml"),
        "[serve]\nrecord = true\n",
    )
    .unwrap();
    // No `.gitignore`, which is the whole of the defect.

    let out = crate::common::yidam()
        .args(["serve", "--mcp"])
        .current_dir(repo.path())
        .stdin(Stdio::null())
        .output()
        .expect("spawning yidam serve --mcp");
    assert!(!out.status.success(), "the server started anyway");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(".yidam/record"),
        "the refusal does not name the path:\n{stderr}"
    );
    assert!(
        stderr.contains(".gitignore"),
        "the refusal names no repair:\n{stderr}"
    );
    assert!(
        !repo.path().join(".yidam/record").exists(),
        "the directory was created by a server that then refused to use it"
    );
}

// ── source packs over MCP (#1319) ────────────────────────────────────────────────────────

impl McpClient {
    /// A call the server must refuse, returning the refusal's text.
    pub(super) fn tool_refusal(&mut self, name: &str, arguments: Value) -> String {
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        assert_eq!(
            result["isError"], true,
            "{name} {arguments} answered: {result}"
        );
        result["content"][0]["text"].as_str().unwrap().to_string()
    }
}

/// `resolve_source` returns the entry `source add` writes, byte for byte, and writes nothing.
///
/// The two share their functions, and this holds them to it through both binaries' doors: an
/// MCP answer an agent read and the file the command then wrote must not disagree about one
/// line. Held in whichever build runs it, because the draft differs between builds and the
/// agreement must not.
#[test]
fn resolve_source_is_the_entry_source_add_writes() {
    let repo = stage_corpus("corpus-sourced");
    let root = repo.path();
    let doi = "doi:10.1167/tvst.8.5.14";
    let answer = {
        let mut client = McpClient::spawn(root);
        client.initialize();
        client.tool_json("resolve_source", json!({"identifier": doi}))
    };
    let status = common::git::out(root, &["status", "--porcelain"]);
    assert_eq!(
        status, "",
        "resolve_source wrote into the corpus:\n{status}"
    );

    let out = crate::common::yidam()
        .args(["source", "--root"])
        .arg(root)
        .args(["add", doi, "--offline"])
        .output()
        .expect("running yidam source add");
    assert!(out.status.success(), "source add failed: {out:?}");
    let written = std::fs::read_to_string(root.join(answer["path"].as_str().unwrap()))
        .unwrap_or_else(|e| panic!("source add wrote no {}: {e}", answer["path"]));
    let promised = format!(
        "---\n{}---\n\n{}",
        answer["frontmatter"].as_str().unwrap(),
        answer["body"].as_str().unwrap()
    );
    assert_eq!(written, promised);
}

/// What the command refuses, the tool refuses, as a tool error naming the repair.
#[test]
fn the_source_tools_refuse_what_the_command_refuses() {
    let repo = stage_corpus("corpus-sourced");
    let mut client = McpClient::spawn(repo.path());
    client.initialize();

    let no_pack = client.tool_refusal(
        "search_sources",
        json!({"pack": "nonesuch", "query": "retinal imaging"}),
    );
    assert!(no_pack.contains("scholarly"), "{no_pack}");
    // Offline, a query the pack recorded no answer for is refused and names the ones it did.
    let unrecorded = client.tool_refusal(
        "search_sources",
        json!({"pack": "scholarly", "query": "glaucoma"}),
    );
    assert!(unrecorded.contains("`retinal imaging`"), "{unrecorded}");
    let no_query = client.tool_refusal("search_sources", json!({"pack": "scholarly"}));
    assert!(no_query.contains("query is required"), "{no_query}");

    let no_scheme = client.tool_refusal("resolve_source", json!({"identifier": "isbn:123"}));
    assert!(!no_scheme.is_empty(), "{no_scheme}");
    let no_id = client.tool_refusal("resolve_source", json!({}));
    assert!(no_id.contains("identifier is required"), "{no_id}");
}

// ── an argument the tool does not declare (#1689) ───────────────────────────────────────

/// The issue's own line, byte for byte, over stdio. It was answered exactly as
/// `{"query":"graph"}` is, so a caller who misspelt `k` got the default and no sign of it.
#[test]
fn an_undeclared_argument_is_refused_over_stdio() {
    let repo = make_fixture_repo();
    let mut client = McpClient::spawn(repo.path());
    client.initialize();

    let line = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"retrieve","arguments":{"query":"graph","kk":1}}}"#;
    writeln!(client.stdin, "{line}").unwrap();
    client.stdin.flush().unwrap();
    let mut answer = String::new();
    client.stdout.read_line(&mut answer).unwrap();
    let answer: Value = serde_json::from_str(&answer).expect("the answer is JSON");
    assert_eq!(answer["id"], 1, "{answer}");
    assert!(answer.get("error").is_none(), "a protocol error: {answer}");
    let result = &answer["result"];
    assert_eq!(result["isError"], true, "the call was answered: {result}");
    assert_eq!(
        result["content"][0]["text"],
        "invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where"
    );
    assert!(
        result.get("structuredContent").is_none(),
        "a tool error carries no structuredContent: {result}"
    );

    // The same call without the stray name is still an answer.
    let answered = client.tool_json("retrieve", json!({"query": "graph"}));
    assert!(answered["results"].is_array(), "{answered}");
}

/// Without transforms nothing reads an answer, so no candidate has a summary and the
/// response says why once rather than as a null on each.
#[cfg(not(feature = "source-transforms"))]
#[test]
fn without_transforms_search_sources_says_why_there_are_no_summaries() {
    let repo = stage_corpus("corpus-sourced");
    let mut client = McpClient::spawn(repo.path());
    client.initialize();
    let found = client.tool_json(
        "search_sources",
        json!({"pack": "scholarly", "query": "retinal imaging"}),
    );
    assert!(found["undescribed"].is_string(), "{found}");
    for c in found["candidates"].as_array().unwrap() {
        assert!(c["summary"].is_null(), "{c}");
    }
    let resolved = client.tool_json(
        "resolve_source",
        json!({"identifier": "doi:10.1167/tvst.8.5.14"}),
    );
    assert!(resolved["answered"].is_null(), "{resolved}");
    assert!(
        resolved["unfollowed"].to_string().contains("pmc"),
        "{resolved}"
    );
}

/// With transforms, each candidate carries what its describe filled, read from the same
/// fixtures, and a resolve follows `then` to the PMCID.
#[cfg(feature = "source-transforms")]
#[test]
fn with_transforms_the_source_tools_carry_the_describe() {
    let repo = stage_corpus("corpus-sourced");
    let mut client = McpClient::spawn(repo.path());
    client.initialize();
    let found = client.tool_json(
        "search_sources",
        json!({"pack": "scholarly", "query": "retinal imaging"}),
    );
    assert!(found["undescribed"].is_null(), "{found}");
    assert_eq!(found["candidates"][0]["summary"]["name"], "Retinal Imaging");
    // `doi:10.1000/abc` has no recorded answer, so it has no summary and is still a candidate.
    assert!(found["candidates"][2]["summary"].is_null(), "{found}");

    let resolved = client.tool_json(
        "resolve_source",
        json!({"identifier": "doi:10.1167/tvst.8.5.14"}),
    );
    assert_eq!(resolved["answered"], "fixture");
    assert_eq!(resolved["entry"], "retinal-imaging");
    assert_eq!(resolved["draft"]["name"], "Retinal Imaging");
    let ids: Vec<&str> = resolved["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["identifier"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["doi:10.1167/tvst.8.5.14", "pmc:PMC6762077"]);

    // Both answers also fit the `outputSchema` the server lists (#1852). Only this build fills
    // a describe, and the corpus cases run here only after a merge, so this is the pull
    // request's check that a 2025-06-18 client accepts a described candidate.
    let validators = output_validators();
    for (tool, answer) in [("search_sources", &found), ("resolve_source", &resolved)] {
        let errors: Vec<String> = validators[tool]
            .iter_errors(answer)
            .map(|e| format!("{} at {}", e, e.instance_path()))
            .collect();
        assert!(
            errors.is_empty(),
            "`{tool}` answered outside its outputSchema:\n{}",
            errors.join("\n")
        );
    }
}

/// `retrieve` does not call itself semantic search (#1853).
///
/// With a local index the tool answers a ranking fused from the vector and keyword rankings,
/// and without one a keyword ranking. The description said so in its second sentence and
/// opened by calling the whole thing semantic search. The opening sentence is the one a client
/// shows, so the server's listed description is held to the contract's wording here.
#[test]
fn retrieve_is_described_as_a_search_not_a_semantic_one() {
    let example = repo_root().join("examples/streamflow");
    let mut client = McpClient::spawn_root(&example);
    client.initialize();
    let tools = client.request("tools/list", json!({}));
    let retrieve = tools["tools"]
        .as_array()
        .expect("tools/list returns an array")
        .iter()
        .find(|t| t["name"] == "retrieve")
        .expect("the example corpus lists `retrieve`");
    let description = retrieve["description"].as_str().expect("a description");
    assert!(
        description.starts_with("Search over corpus nodes."),
        "`retrieve` opens {:?}",
        &description[..description.len().min(60)]
    );
    assert!(
        !description.starts_with("Semantic"),
        "`retrieve` opens by calling itself semantic search"
    );
}

/// `initialize` answers with the contract's `instructions` (contract 0.42.0, #1904).
///
/// The tool descriptions are read one at a time, so a client learns nineteen tools and not the
/// order to call them in. The string is the contract's own, verbatim, and every tool it names
/// in backticks is a tool `tools.json` lists: a string of its own would be a second freeze, and
/// the first rename would leave it sending a model to a tool that is not there.
#[test]
fn the_handshake_carries_the_contracts_instructions() {
    let contract = contract();
    let expected = contract["instructions"]
        .as_str()
        .expect("tools.json carries a top-level `instructions` string");
    let tools: Vec<&str> = contract["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();

    let example = repo_root().join("examples/streamflow");
    let mut client = McpClient::spawn_root(&example);
    let init = client.request("initialize", json!({"protocolVersion": "2024-11-05"}));
    assert_eq!(init["instructions"].as_str(), Some(expected));

    // Words the string may put in backticks that are not tools: the standings, the response
    // keys it points at, the refusal token and the capability block it tells a client to read.
    let not_tools = [
        "verified",
        "inference",
        "open",
        "absence",
        "degraded",
        "reason",
        "capability-not-supported",
        "capabilities.yidam",
        "capabilities.yidam.ontology",
        "capabilities.yidam.act",
        "capabilities.yidam.retrieve.vector",
        "corpus",
        "nodes: 0",
        "propose/<head>",
        "draft",
        "id",
        "waiting",
    ];
    // The allowance is only for words that are not tools. One that is, or becomes one by a
    // rename, would let a misnamed tool through as an allowed word.
    for word in not_tools {
        assert!(
            !tools.contains(&word),
            "`{word}` is a tool in tools.json and cannot also be an allowed non-tool word"
        );
    }
    for token in expected.split('`').skip(1).step_by(2) {
        assert!(
            tools.contains(&token) || not_tools.contains(&token),
            "`instructions` puts `{token}` in backticks and it is neither a tool in tools.json \
             nor a word this test allows"
        );
    }
    // A tool named outside backticks escapes the check above. Tool names are snake_case
    // identifiers, so no bare word may carry an underscore: every such name goes in backticks.
    for prose in expected.split('`').step_by(2) {
        for word in prose.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            assert!(
                !word.contains('_'),
                "`instructions` names `{word}` outside backticks, where the tool check cannot see it"
            );
        }
    }
    for must in ["retrieve", "estimate", "propose"] {
        assert!(
            tools.contains(&must),
            "`{must}` is no longer a tool in tools.json"
        );
        assert!(
            expected.contains(&format!("`{must}`")),
            "`{must}` is not named"
        );
    }
}

// ── a declaration's review over MCP (RFC-0078 §5) ────────────────────────────────────────

/// `licensed_edges` carries `review` from the class file's history: an edge a yidam tool
/// wrote reads `drafted` with that commit's full name, one an ordinary commit wrote reads
/// `unattested`, and one edited since `HEAD` carries no `review` key at all, never a null.
#[test]
fn licensed_edges_carries_the_review_history_reads_and_omits_it_where_history_cannot_say() {
    let repo = stage_corpus("corpus");
    let root = repo.path();
    let file = root.join(".yidam/corpus/concept.ont.yml");
    let genesis = common::git::out(root, &["rev-parse", "HEAD"]);

    // A tool-authored commit adds one edge.
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(
        "  - relationship: drafts\n    target: concept\n    direction: out\n    \
         description: Added by a tool.\n",
    );
    std::fs::write(&file, &text).unwrap();
    common::git::git(root, &["add", "-A"]);
    common::git::git(
        root,
        &[
            "commit",
            "-q",
            "--author",
            "propose <propose@yidam>",
            "-m",
            "propose: a drafted edge",
        ],
    );
    let drafted = common::git::out(root, &["rev-parse", "HEAD"]);

    // An edit nobody has committed.
    let edited = text.replace(
        "A bare association between two concepts.",
        "A bare association, reworded.",
    );
    assert_ne!(edited, text);
    std::fs::write(&file, edited).unwrap();

    let mut client = McpClient::spawn(root);
    client.initialize();
    let answer = client.tool_json("licensed_edges", json!({"class": "concept"}));
    let edge = |name: &str| {
        answer["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["relationship"] == name)
            .unwrap_or_else(|| panic!("no edge `{name}` in {answer}"))
            .clone()
    };

    assert_eq!(
        edge("drafts")["review"],
        json!({"state": "drafted", "commit": drafted})
    );
    assert_eq!(
        edge("enables")["review"],
        json!({"state": "unattested", "commit": genesis})
    );
    assert!(
        edge("relates-to").get("review").is_none(),
        "an uncommitted edit has no writer: {}",
        edge("relates-to")
    );
}

/// `review` names the agents the writer commit credits, beside a `state` they do not change, and
/// has no `agents` key where that commit credits none (RFC-0078 §8).
#[test]
fn licensed_edges_names_the_agents_a_declarations_commit_credits() {
    const CLAUDE: &str = "Claude Opus 5.6 <noreply@anthropic.com>";
    let repo = stage_corpus("corpus");
    let root = repo.path();
    let file = root.join(".yidam/corpus/concept.ont.yml");
    let genesis = common::git::out(root, &["rev-parse", "HEAD"]);
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("  - relationship: drafts\n    target: concept\n    direction: out\n");
    std::fs::write(&file, &text).unwrap();
    common::git::git(root, &["add", "-A"]);
    let message = format!(
        "implement: an edge\n\nCo-Authored-By: Ada <ada@example.com>\nCo-Authored-By: {CLAUDE}"
    );
    common::git::git(root, &["commit", "-q", "-m", &message]);
    let wrote = common::git::out(root, &["rev-parse", "HEAD"]);

    let mut client = McpClient::spawn(root);
    client.initialize();
    let answer = client.tool_json("licensed_edges", json!({"class": "concept"}));
    let review = |name: &str| {
        let edges = answer["edges"].as_array().unwrap();
        let edge = edges.iter().find(|e| e["relationship"] == name);
        edge.unwrap_or_else(|| panic!("no edge `{name}` in {answer}"))["review"].clone()
    };
    assert_eq!(
        review("drafts"),
        json!({"state": "unattested", "commit": wrote, "agents": [CLAUDE]})
    );
    assert_eq!(
        review("enables"),
        json!({"state": "unattested", "commit": genesis})
    );
}

/// An edge whose `target` is not a string still carries the review history gives it (#2100).
///
/// The answer's `target` is yidam-core's reading, which holds every such value as the empty
/// string and so answers `null`; the review is the CLI reader's, which keeps the value as
/// written. Two of these edges share a relationship and a direction: read as yidam-core reads
/// them they are one key, and each would cost the other its review.
#[test]
fn licensed_edges_reviews_an_edge_whose_target_is_not_a_string() {
    let repo = stage_corpus("corpus");
    let root = repo.path();
    let file = root.join(".yidam/corpus/concept.ont.yml");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(
        "  - relationship: counts\n    target: 42\n    direction: out\n\
         \x20 - relationship: counts\n    target: 0x10\n    direction: out\n\
         \x20 - relationship: affirms\n    target: true\n    direction: out\n",
    );
    std::fs::write(&file, &text).unwrap();
    common::git::git(root, &["add", "-A"]);
    common::git::git(
        root,
        &["commit", "-q", "-m", "implement: three odd targets"],
    );
    let wrote = common::git::out(root, &["rev-parse", "HEAD"]);

    let mut client = McpClient::spawn(root);
    client.initialize();
    let answer = client.tool_json("licensed_edges", json!({"class": "concept"}));
    let odd: Vec<&Value> = answer["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["relationship"] == "counts" || e["relationship"] == "affirms")
        .collect();
    assert_eq!(odd.len(), 3, "{answer}");
    for edge in odd {
        assert_eq!(edge["target"], Value::Null, "{edge}");
        assert_eq!(
            edge["review"],
            json!({"state": "unattested", "commit": wrote}),
            "{edge}"
        );
    }
}
