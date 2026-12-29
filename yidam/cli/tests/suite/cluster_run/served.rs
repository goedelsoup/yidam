//! `propose` on a server another machine reaches, from the call to the landed branch (#429).
//!
//! The server is the real binary on `0.0.0.0` with `--drafts`, called with an access token an
//! identity provider's key signed. It serves the bundle `cluster pin` made, as the pod does, or
//! a checkout. It and the sweep share a vault directory and nothing else.

use super::drafts::Server;
use super::*;
use crate::serve_http as http;

const ADA: &str = "Ada Lovelace <ada@example.org>";

/// A node of the corpus every server here serves.
const NODE: &str = "concept/low-flow";

/// What the token's subject, `00u1`, is mapped to here. `drafts.rs`'s corpus maps two others.
const MAPPED: &str = r#"
[serve]
act = "when-identity"

[serve.oauth.authors]
"00u1" = "Ada Lovelace <ada@example.org>"

[propose]
withdraw_uncited_after = 1
revise_class_after = 2
"#;

struct Served {
    s: Server,
    conf: tempfile::TempDir,
    oauth: String,
}

impl Served {
    fn new() -> Self {
        Self::with(MAPPED)
    }

    fn with(config: &str) -> Self {
        let s = Server::new();
        s.c.push_to_main("policy: who this corpus lets draft", |root| {
            std::fs::write(root.join(".yidam/config.toml"), config).unwrap();
        });
        let conf = tempfile::tempdir().unwrap();
        let oauth = http::oauth_file(conf.path(), &http::jwks_server())
            .display()
            .to_string();
        Self { s, conf, oauth }
    }

    /// The digest `cluster pin` gave the branch, which is what a landing calls `next.bundle`.
    fn pin(&self) -> String {
        s(&self.s.c.pin()["bundle"]).to_string()
    }

    /// A drafting server off loopback, over `source`. Whoever runs it has named themself in
    /// its environment, which no draft may carry.
    fn start(&self, source: &[&str]) -> Calls {
        let vault = self.s.c.vault_url();
        let mut args = vec![
            "--bind",
            "0.0.0.0",
            "--oauth",
            &self.oauth,
            "--drafts",
            "--vault-url",
            &vault,
        ];
        args.extend(source);
        let server = http::start_with_env(
            self.conf.path(),
            &args,
            None,
            &[
                ("GIT_COMMITTER_NAME", Path::new("The Pod")),
                ("GIT_COMMITTER_EMAIL", Path::new("pod@example.org")),
            ],
        );
        Calls(server)
    }

    fn start_pinned(&self) -> Calls {
        let digest = self.pin();
        self.start(&["--bundle", &digest])
    }

    /// The names in `drafts/incoming`, or none where nothing was ever left.
    fn incoming(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(self.s.incoming()) else {
            return Vec::new();
        };
        dir.map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

struct Calls(http::Server);

impl Calls {
    fn rpc(&self, method: &str, params: Value) -> Value {
        let token = format!("Bearer {}", http::oauth_fixture("subject.jwt"));
        let r = http::request(
            &self.0.addr,
            "POST",
            "/mcp",
            &[
                ("content-type", "application/json"),
                ("accept", "application/json, text/event-stream"),
                ("authorization", &token),
            ],
            &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string(),
        );
        assert_eq!(http::status_of(&r), 200, "{r}");
        let v: Value = serde_json::from_str(http::body_of(&r)).unwrap();
        v["result"].clone()
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name": tool, "arguments": args}))
    }

    fn propose(&self, args: Value) -> Value {
        let result = self.call("propose", args);
        assert_ne!(result["isError"], true, "{result}");
        let answer = result["structuredContent"].clone();
        let outside: Vec<String> = crate::mcp_serve::output_validators()["propose"]
            .iter_errors(&answer)
            .map(|e| format!("{e} at {}", e.instance_path()))
            .collect();
        assert!(outside.is_empty(), "outside its outputSchema: {outside:?}");
        answer
    }

    fn refused(&self, tool: &str, args: Value) -> String {
        let result = self.call(tool, args);
        assert_eq!(result["isError"], true, "{result}");
        s(&result["content"][0]["text"]).to_string()
    }
}

/// An answer that says a proposal is drafted, and nothing that reads as a branch.
fn assert_waiting(answer: &Value) -> String {
    assert_eq!(answer["written"], Value::Null, "{answer}");
    let draft = &answer["draft"];
    assert_eq!(draft["state"], "waiting", "{draft}");
    for key in ["branch", "commit", "reason"] {
        assert_eq!(draft[key], Value::Null, "{draft}");
    }
    assert!(s(&draft["note"]).contains("No branch exists"), "{draft}");
    s(&draft["id"]).to_string()
}

/// The whole of it: drafted, asked about, landed, and asked about again.
#[test]
fn a_remote_caller_drafts_and_learns_that_it_landed_and_where() {
    let v = Served::new();
    let main = v.s.c.main_tip();
    let server = v.start_pinned();
    assert!(
        server.0.banner.contains("act: DECLARED"),
        "{}",
        server.0.banner
    );

    let hello = server.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(hello["capabilities"]["yidam"]["act"], true, "{hello}");
    assert_eq!(
        hello["capabilities"]["yidam"]["corpus"]["commit"],
        out(&v.s.c.remote(), &["rev-parse", "--short", "main"]),
        "a pin is served at the commit it pins"
    );

    let first = server.propose(json!({}));
    let verbs: Vec<&str> = first["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| s(&p["verb"]))
        .collect();
    for verb in ["withdraw", "open", "close", "revise"] {
        assert!(verbs.contains(&verb), "no `{verb}` was drafted: {verbs:?}");
    }
    let id = assert_waiting(&first);
    assert_eq!(v.s.proposals(), "", "the server reached the remote");
    assert_eq!(v.incoming().len(), 2, "one record and its bundle");

    // Asked again either way, and no second draft.
    assert_eq!(assert_waiting(&server.propose(json!({}))), id);
    assert_eq!(assert_waiting(&server.propose(json!({"draft": id}))), id);
    assert_eq!(v.incoming().len(), 2);

    let swept = v.s.sweep();
    assert_eq!(swept["settled"][0]["outcome"], "landed", "{swept}");

    for args in [json!({}), json!({"draft": id})] {
        let answer = server.propose(args);
        let draft = &answer["draft"];
        assert_eq!(draft["id"], id.as_str());
        assert_eq!(draft["state"], "landed", "{draft}");
        assert_eq!(draft["reason"], Value::Null);
        let branch = format!("refs/heads/{}", s(&draft["branch"]));
        assert_eq!(
            v.s.c.remote_ref(&branch).as_deref(),
            draft["commit"].as_str(),
            "the branch the answer names is not there: {draft}"
        );
        assert_eq!(answer["written"], Value::Null, "this call wrote nothing");
        let people = out(
            &v.s.c.remote(),
            &[
                "log",
                "--format=%an|%cn <%ce>",
                &format!("{main}..{branch}"),
            ],
        );
        assert_eq!(people.lines().count(), verbs.len());
        for line in people.lines() {
            assert_eq!(line, format!("yidam propose|{ADA}"));
        }
    }
    assert_eq!(v.incoming().len(), 2, "a landed draft was drafted again");

    // A server that was restarted has forgotten the draft, and still answers for its id.
    drop(server);
    let again = v.start_pinned();
    assert_eq!(
        again.propose(json!({"draft": id}))["draft"]["state"],
        "landed"
    );
}

/// The other end: refused by the lander, and the caller reads the lander's reason.
#[test]
fn a_remote_caller_learns_that_a_draft_was_refused_and_why() {
    let v = Served::new();
    let server = v.start_pinned();
    let id = assert_waiting(&server.propose(json!({})));
    // Somebody else's proposal at this commit lands first.
    let short = out(&v.s.c.remote(), &["rev-parse", "--short", "main"]);
    let taken = format!("propose/{short}");
    git(&v.s.c.remote(), &["branch", &taken, "main~1"]);
    v.s.sweep();

    let recorded = v.s.settled(&id).unwrap();
    for args in [json!({"draft": id}), json!({})] {
        let draft = server.propose(args)["draft"].clone();
        assert_eq!(draft["id"], id.as_str());
        assert_eq!(draft["state"], "refused", "{draft}");
        assert_eq!(draft["reason"], recorded["reason"]);
        assert!(s(&draft["reason"]).contains(&taken), "{draft}");
        assert_eq!(draft["branch"], Value::Null, "{draft}");
    }
}

/// The server and the sweep are deployed apart. An outcome a later release wrote is said to be
/// one, and not guessed at.
#[test]
fn an_outcome_this_release_cannot_read_is_said_to_be_one() {
    let v = Served::new();
    let server = v.start_pinned();
    let id = "0".repeat(64);
    let dir = v.s.c.work.path().join("vault/drafts/settled");
    std::fs::create_dir_all(&dir).unwrap();
    let outcome = json!({"format_version": 9, "id": id, "outcome": "landed"});
    std::fs::write(dir.join(format!("{id}.json")), outcome.to_string()).unwrap();
    let why = server.refused("propose", json!({"draft": id}));
    assert!(why.contains("format_version 9"), "{why}");
}

/// A served checkout is read and not written: no ref, no object, no file.
#[test]
fn drafting_writes_nothing_to_the_checkout_it_serves() {
    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let state = || {
        (
            out(&dir, &["for-each-ref"]),
            out(&dir, &["count-objects", "-v"]),
            out(&dir, &["status", "--porcelain", "--ignored"]),
        )
    };
    let before = state();
    let server = v.start(&["--root", dir.to_str().unwrap()]);
    assert_waiting(&server.propose(json!({})));
    assert_eq!(state(), before);
}

#[test]
fn a_caller_nobody_mapped_is_refused_and_nothing_is_left() {
    let v = Served::with(&MAPPED.replace("00u1", "somebody-else"));
    let server = v.start_pinned();
    for args in [
        json!({}),
        json!({"dry_run": true}),
        json!({"draft": "0".repeat(64)}),
    ] {
        let why = server.refused("propose", args);
        assert!(why.starts_with("propose-refused: "), "{why}");
        assert!(why.contains("maps your token's subject to nobody"), "{why}");
    }
    assert_eq!(v.incoming(), Vec::<String>::new());
}

/// `act` is declared, and the one tool of the tier that carries a reader's words is not served.
#[test]
fn doubt_stays_local() {
    let v = Served::new();
    let server = v.start_pinned();
    let listed = server.rpc("tools/list", json!({}));
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| s(&t["name"]))
        .collect();
    assert!(names.contains(&"propose") && names.contains(&"cycle"));
    assert!(!names.contains(&"doubt"), "{names:?}");
    let why = server.refused(
        "doubt",
        json!({"id": "concept/low-flow", "detail": "this does not hold"}),
    );
    assert!(why.starts_with("capability-not-supported: "), "{why}");
    assert!(why.contains("`--drafts`"), "{why}");
    assert_eq!(v.incoming(), Vec::<String>::new());
}

#[test]
fn a_dry_run_and_a_question_about_an_id_leave_no_draft() {
    let v = Served::new();
    let server = v.start_pinned();
    let dry = server.propose(json!({"dry_run": true}));
    assert!(!dry["proposals"].as_array().unwrap().is_empty());
    assert_eq!(dry["draft"], Value::Null, "{dry}");
    // It cannot tell a draft from a mistyped id, and says so.
    let unknown = server.propose(json!({"draft": "0".repeat(64)}));
    assert_waiting(&unknown);
    let note = s(&unknown["draft"]["note"]);
    assert!(note.contains("mistyped"), "{note}");
    // An id becomes part of an object's name.
    for bad in ["../../sha256/x", "ABC", ""] {
        let why = server.refused("propose", json!({"draft": bad}));
        assert!(why.starts_with("invalid-argument: "), "{why}");
    }
    assert_eq!(v.incoming(), Vec::<String>::new());
}

/// Findings about an uninstalled dependency are about this machine and not the corpus.
#[test]
fn a_dependency_that_is_not_installed_is_refused_rather_than_drafted_about() {
    let v = Served::new();
    v.s.c.push_to_main("policy: depend on a corpus", |root| {
        std::fs::write(
            root.join(".yidam/tonpa.toml"),
            "[dependencies.upstream]\ngithub = \"example/upstream\"\ntag = \"v1\"\n",
        )
        .unwrap();
    });
    let why = v.start_pinned().refused("propose", json!({}));
    assert!(
        why.starts_with("propose-refused: ") && why.contains("upstream"),
        "{why}"
    );
    assert_eq!(v.incoming(), Vec::<String>::new());
}

/// A vault it cannot write to is an answer, and the server serves on.
#[test]
fn a_vault_that_takes_no_draft_is_refused_and_tried_again() {
    let v = Served::new();
    let server = v.start_pinned();
    let area = v.s.c.work.path().join("vault/drafts");
    std::fs::write(&area, "in the way").unwrap();
    let why = server.refused("propose", json!({}));
    assert!(why.contains("leaving the draft in"), "{why}");
    std::fs::remove_file(&area).unwrap();
    assert_waiting(&server.propose(json!({})));
}

/// A branch bundle served without `--drafts` answers and writes nothing, and says why.
#[test]
fn a_pin_served_without_drafts_only_reads() {
    let v = Served::with(&MAPPED.replace("\"when-identity\"", "true"));
    let digest = v.pin();
    let vault = v.s.c.vault_url();
    let server = Calls(http::start_with_env(
        v.conf.path(),
        &[
            "--oauth",
            &v.oauth,
            "--bundle",
            &digest,
            "--vault-url",
            &vault,
        ],
        None,
        &[],
    ));
    let why = server.refused("propose", json!({}));
    assert!(why.starts_with("capability-not-supported: "), "{why}");
    assert!(why.contains("serves a bundle"), "{why}");
    let node = server.call("get_node", json!({"id": "concept/low-flow"}));
    assert_ne!(node["isError"], true, "{node}");
}

/// Each thing a drafting server cannot do without stops it at the command.
#[test]
fn a_server_that_could_not_draft_does_not_start() {
    let v = Served::with(&MAPPED.replace("act = \"when-identity\"", "act = false"));
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let vault = v.s.c.vault_url();
    let oauth = ["--oauth", v.oauth.as_str()];
    let to = ["--vault-url", vault.as_str()];
    let yiz = v.conf.path().join("x.yiz");
    std::fs::write(&yiz, "anything that is not a git bundle").unwrap();
    let yiz = yiz.to_str().unwrap();
    let cases: [(&str, Vec<&str>); 6] = [
        ("--oauth", [&["--drafts"][..], &to].concat()),
        ("--vault-url", [&["--drafts"][..], &oauth].concat()),
        (
            "cannot be used with",
            [&["--drafts", "--profile", "openai"][..], &oauth, &to].concat(),
        ),
        (
            "does not declare `[serve] act`",
            [&["--drafts"][..], &oauth, &to].concat(),
        ),
        (
            "carries no history",
            [&["--drafts", "--bundle", yiz][..], &oauth, &to].concat(),
        ),
        ("neither was passed", [&oauth[..], &to].concat()),
    ];
    for (words, args) in cases {
        let err = http::refuses_to_start(&dir, &args, None);
        assert!(
            err.contains(words),
            "{args:?} did not say `{words}`:\n{err}"
        );
    }

    // A corpus that declares the tier, and a url that names no store.
    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let args = ["--drafts", "--oauth", &v.oauth, "--vault-url", "ftp://x"];
    let err = http::refuses_to_start(&dir, &args, None);
    assert!(err.contains("ftp://x"), "{err}");
}

/// `draft` asks a question. A server that keeps no drafts does not answer it with a branch.
#[test]
fn a_server_that_writes_its_own_branch_refuses_a_question_about_a_draft() {
    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let server = Calls(http::start_with_env(
        &dir,
        &["--oauth", &v.oauth],
        None,
        &[],
    ));
    let why = server.refused("propose", json!({"draft": "0".repeat(64)}));
    assert!(why.starts_with("propose-refused: "), "{why}");
    let refs = || out(&dir, &["for-each-ref", "refs/heads/propose"]);
    assert_eq!(refs(), "");
    let answer = server.propose(json!({}));
    assert!(answer.get("draft").is_none(), "{answer}");
    assert_ne!(refs(), "");
}

/// A remote that accepts a connection and never answers does not stop the server (#2696).
///
/// `propose` here signs for an S3 vault with a role, so its first request is to STS, which is a
/// listener that says nothing. While the call waits on it, both probes answer. The call then
/// fails by itself: five seconds an attempt, four attempts and the pauses between them.
///
/// Every wait is bounded, so losing either half fails this and does not hang it. A request's
/// thread is left behind then, and ends when `server` is dropped and killed.
#[test]
fn a_stalled_upstream_stops_neither_probe_and_the_call_ends() {
    use std::sync::mpsc;
    use std::time::Duration;

    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let token = v.conf.path().join("token");
    std::fs::write(&token, "eyJ.projected.token").unwrap();

    let upstream = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = format!("http://{}", upstream.local_addr().unwrap());
    let (reached, was_reached) = mpsc::channel();
    std::thread::spawn(move || {
        // Held open: a closed connection is an answer.
        let mut held = Vec::new();
        for sock in upstream.incoming() {
            held.push(sock);
            let _ = reached.send(());
        }
    });

    let server = http::start_with_env(
        &dir,
        &[
            "--oauth",
            &v.oauth,
            "--drafts",
            "--vault-url",
            "s3://bucket",
            "--vault-endpoint",
            &silent,
        ],
        None,
        &[
            ("AWS_ROLE_ARN", Path::new("arn:aws:iam::1:role/r")),
            ("AWS_WEB_IDENTITY_TOKEN_FILE", &token),
            ("AWS_ENDPOINT_URL_STS", Path::new(&silent)),
        ],
    );
    let ask = |method: &'static str, path: &'static str, body: String| {
        let (tx, rx) = mpsc::channel();
        let addr = server.addr.clone();
        let auth = format!("Bearer {}", http::oauth_fixture("subject.jwt"));
        std::thread::spawn(move || {
            let headers = [
                ("content-type", "application/json"),
                ("accept", "application/json, text/event-stream"),
                ("authorization", auth.as_str()),
            ];
            let _ = tx.send(http::request(&addr, method, path, &headers, &body));
        });
        rx
    };

    let propose = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "propose", "arguments": {}}});
    let call = ask("POST", "/mcp", propose.to_string());
    was_reached
        .recv_timeout(Duration::from_secs(60))
        .expect("`propose` reaches the upstream");

    // Nor any call that reads (#2715).
    let read = ask("POST", "/mcp", a_read().to_string())
        .recv_timeout(Duration::from_secs(4))
        .expect("a read waited for a stalled tool call");
    assert_read(&read);
    assert!(
        matches!(call.try_recv(), Err(mpsc::TryRecvError::Empty)),
        "the call ended before the read was asked, so nothing was stalled"
    );

    for (path, says) in [("/healthz", "live\n"), ("/readyz", "ready\n")] {
        let probe = ask("GET", path, String::new())
            .recv_timeout(Duration::from_secs(4))
            .unwrap_or_else(|_| panic!("{path} waited for a stalled tool call"));
        assert_eq!(http::status_of(&probe), 200, "{probe}");
        assert_eq!(http::body_of(&probe), says);
        assert!(
            matches!(call.try_recv(), Err(mpsc::TryRecvError::Empty)),
            "the call ended before {path} was asked, so nothing was stalled"
        );
    }

    let answer = call
        .recv_timeout(Duration::from_secs(60))
        .expect("a call whose upstream never answers ends");
    let answer: Value = serde_json::from_str(http::body_of(&answer)).unwrap();
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    let why = s(&answer["result"]["content"][0]["text"]);
    assert!(why.contains("AssumeRoleWithWebIdentity"), "{why}");

    // And the calls behind it are answered.
    let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
    let listed = ask("POST", "/mcp", ping.to_string())
        .recv_timeout(Duration::from_secs(30))
        .expect("the server answers the next call");
    assert_eq!(http::status_of(&listed), 200, "{listed}");
}

/// A `get_node` of a node the served corpus holds.
fn a_read() -> Value {
    json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call",
        "params": {"name": "get_node", "arguments": {"id": NODE}}})
}

/// `response` is [`a_read`]'s answer, and holds the node.
fn assert_read(response: &str) {
    assert_eq!(http::status_of(response), 200, "{response}");
    let answer: Value = serde_json::from_str(http::body_of(response)).unwrap();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert_eq!(
        answer["result"]["structuredContent"]["id"], NODE,
        "{answer}"
    );
}

/// A vault that accepts a connection and never answers holds one call, and no read (#2715).
///
/// `propose` here holds its credentials already, so the request that stalls is to S3: up to
/// 122 s, where STS above is 22. While it waits, `get_node` is answered, three times over. A
/// second `propose` is not: a write takes its turn behind the one in progress.
///
/// Nothing here waits for the stalled call to end. `server` is dropped and killed with it open.
#[test]
fn a_stalled_vault_holds_the_write_behind_it_and_no_read() {
    use std::sync::mpsc;
    use std::time::Duration;

    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));

    let upstream = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = format!("http://{}", upstream.local_addr().unwrap());
    let (reached, was_reached) = mpsc::channel();
    std::thread::spawn(move || {
        // Held open: a closed connection is an answer.
        let mut held = Vec::new();
        for sock in upstream.incoming() {
            held.push(sock);
            let _ = reached.send(());
        }
    });

    let server = http::start_with_env(
        &dir,
        &[
            "--oauth",
            &v.oauth,
            "--drafts",
            "--vault-url",
            "s3://bucket",
            "--vault-endpoint",
            &silent,
        ],
        None,
        &[
            ("AWS_ACCESS_KEY_ID", Path::new("AKIAEXAMPLE")),
            ("AWS_SECRET_ACCESS_KEY", Path::new("example")),
            ("AWS_REGION", Path::new("us-east-1")),
        ],
    );
    let ask = |body: Value| {
        let (tx, rx) = mpsc::channel();
        let addr = server.addr.clone();
        let auth = format!("Bearer {}", http::oauth_fixture("subject.jwt"));
        std::thread::spawn(move || {
            let headers = [
                ("content-type", "application/json"),
                ("accept", "application/json, text/event-stream"),
                ("authorization", auth.as_str()),
            ];
            let body = body.to_string();
            let _ = tx.send(http::request(&addr, "POST", "/mcp", &headers, &body));
        });
        rx
    };
    let propose = |id: u64| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": "propose", "arguments": {}}})
    };
    let open = |call: &mpsc::Receiver<String>, when: &str| {
        let answered = call.try_recv();
        assert!(
            matches!(answered, Err(mpsc::TryRecvError::Empty)),
            "the stalled call ended {when}, so nothing was stalled: {answered:?}"
        );
    };

    let stalled = ask(propose(1));
    was_reached
        .recv_timeout(Duration::from_secs(60))
        .expect("`propose` reaches the vault");

    let second = ask(propose(2));
    for _ in 0..3 {
        let read = ask(a_read())
            .recv_timeout(Duration::from_secs(4))
            .expect("a read waited for a stalled write");
        assert_read(&read);
        open(&stalled, "before a read was answered");
    }
    let early = second.recv_timeout(Duration::from_secs(3));
    assert!(
        early.is_err(),
        "a second write ran beside the first: {early:?}"
    );
    open(&stalled, "before the second write was asked about");
}

/// A server whose `propose` waits on an STS that accepts and never answers, the call open,
/// and the receiver its answer arrives on. STS ends the call by itself after about 22 s.
#[cfg(unix)]
fn a_server_with_a_call_in_progress(
    v: &Served,
    dir: &Path,
) -> (http::Server, std::sync::mpsc::Receiver<String>) {
    use std::sync::mpsc;

    let token = v.conf.path().join("token");
    std::fs::write(&token, "eyJ.projected.token").unwrap();
    let upstream = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = format!("http://{}", upstream.local_addr().unwrap());
    let (reached, was_reached) = mpsc::channel();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for sock in upstream.incoming() {
            held.push(sock);
            let _ = reached.send(());
        }
    });
    let server = http::start_with_env(
        dir,
        &[
            "--oauth",
            &v.oauth,
            "--drafts",
            "--vault-url",
            "s3://bucket",
            "--vault-endpoint",
            &silent,
        ],
        None,
        &[
            ("AWS_ROLE_ARN", Path::new("arn:aws:iam::1:role/r")),
            ("AWS_WEB_IDENTITY_TOKEN_FILE", &token),
            ("AWS_ENDPOINT_URL_STS", Path::new(&silent)),
        ],
    );
    let propose = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "propose", "arguments": {}}});
    let call = asked(&server.addr, "POST", "/mcp", propose.to_string());
    was_reached
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("`propose` reaches the upstream");
    (server, call)
}

/// One request sent from its own thread, and where its response arrives.
#[cfg(unix)]
fn asked(
    addr: &str,
    method: &'static str,
    path: &'static str,
    body: String,
) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let addr = addr.to_string();
    let auth = format!("Bearer {}", http::oauth_fixture("subject.jwt"));
    std::thread::spawn(move || {
        let headers = [
            ("content-type", "application/json"),
            ("accept", "application/json, text/event-stream"),
            ("authorization", auth.as_str()),
        ];
        let _ = tx.send(http::request(&addr, method, path, &headers, &body));
    });
    rx
}

/// `SIGTERM` with a call in progress: the call is answered, and the process then exits 0
/// (#2780). Between the two, `/readyz` and a new call are refused `stopping`, and `/healthz`
/// still says live.
#[cfg(unix)]
#[test]
fn a_call_in_progress_at_sigterm_is_answered_and_the_server_then_exits_0() {
    use std::sync::mpsc;
    use std::time::Duration;

    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let (mut server, call) = a_server_with_a_call_in_progress(&v, &dir);

    server.signal("TERM");
    let soon = Duration::from_secs(4);
    let stopping = |path: &'static str, method: &'static str, body: String| {
        // The signal is handled a moment after it is sent. A request sent before that is
        // answered as usual, and one whose connection was made just before it and had sent
        // nothing is closed unanswered. Either is asked again.
        for _ in 0..50 {
            match asked(&server.addr, method, path, body.clone()).recv_timeout(soon) {
                Ok(answer) if http::status_of(&answer) == 503 => return answer,
                Ok(_) | Err(mpsc::RecvTimeoutError::Disconnected) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    panic!("{path} waited for the call in progress")
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{path} never said the server was stopping");
    };
    let ready = stopping("/readyz", "GET", String::new());
    assert!(http::body_of(&ready).starts_with("stopping: "), "{ready}");
    let refused = stopping("/mcp", "POST", a_read().to_string());
    assert!(
        http::body_of(&refused).starts_with("stopping: "),
        "{refused}"
    );
    let live = asked(&server.addr, "GET", "/healthz", String::new())
        .recv_timeout(soon)
        .expect("/healthz answers a server that is stopping");
    assert_eq!(
        (http::status_of(&live), http::body_of(&live)),
        (200, "live\n")
    );
    assert!(
        matches!(call.try_recv(), Err(mpsc::TryRecvError::Empty)),
        "the call ended before the server was asked anything, so nothing was in progress"
    );
    assert_eq!(
        server.exit_code(Duration::ZERO),
        None,
        "it left before its call was answered"
    );

    let answer = call
        .recv_timeout(Duration::from_secs(60))
        .expect("the call in progress is answered");
    assert_eq!(http::status_of(&answer), 200, "{answer}");
    let answer: Value = serde_json::from_str(http::body_of(&answer)).unwrap();
    let why = s(&answer["result"]["content"][0]["text"]);
    assert!(why.contains("AssumeRoleWithWebIdentity"), "{why}");

    let code = server.exit_code(Duration::from_secs(20));
    let said = server.said();
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("SIGTERM: taking no new call. 1 in progress")
            && said.contains("stopped, with every call in progress answered"),
        "{said}"
    );
}

/// A second signal ends the wait at once: the call in progress is cut off, the server says
/// how many were, and the exit code is still 0.
#[cfg(unix)]
#[test]
fn a_second_signal_cuts_the_call_in_progress_off_and_the_server_exits_0() {
    use std::time::Duration;

    let v = Served::new();
    let dir = v.s.clone_as(("Whoever", "whoever@example.org"));
    let (mut server, call) = a_server_with_a_call_in_progress(&v, &dir);

    server.signal("TERM");
    let told = std::time::Instant::now();
    while !server
        .said()
        .contains("SIGTERM: taking no new call. 1 in progress")
    {
        assert!(
            told.elapsed() < Duration::from_secs(10),
            "{}",
            server.said()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        server.exit_code(Duration::from_secs(1)),
        None,
        "it did not wait for its call"
    );
    server.signal("TERM");
    let code = server.exit_code(Duration::from_secs(10));
    let said = server.said();
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("stopped, with 1 call(s) in progress cut off unanswered"),
        "{said}"
    );
    // The caller is not left waiting: its connection ends with the process.
    let ended = call.recv_timeout(Duration::from_secs(10));
    assert!(
        ended.is_err() || !ended.as_ref().unwrap().contains("200 OK"),
        "{ended:?}"
    );
}
