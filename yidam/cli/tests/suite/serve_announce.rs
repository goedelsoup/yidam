//! End-to-end test of RFC-0104: real `yidam serve --mcp --http` servers announce themselves,
//! and `yidam serve --list` finds them, tells a live one from a dead one, and says which.
//!
//! `announce.rs`'s unit tests cover the file and the probe against a listener of their own.
//! These start the binary, because the claims that matter are about it: that it writes the file
//! only once it answers, removes it when told to stop, leaves it when killed, and writes no
//! token. Every server here announces into a directory of the test's own, and the suite's
//! `YIDAM_SERVE_ANNOUNCE=0` is taken off the command first.
#![cfg(feature = "serve-http")]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::common;
use crate::serve_http::{
    body_of, fixture_repo, request, start_command, start_with_env, status_of, Server,
};

const ANNOUNCE: &str = yidam::env::SERVE_ANNOUNCE.name;
const DIR: &str = yidam::env::ANNOUNCE_DIR.name;
const TOKEN: &str = yidam::env::SERVE_TOKEN.name;

/// The binary as a person's shell would start it: nothing says whether to announce.
fn unasked(dir: &Path) -> Command {
    let mut command = common::yidam();
    command.env_remove(ANNOUNCE).env_remove(TOKEN).env(DIR, dir);
    command
}

fn start(repo: &Path, dir: &Path, extra: &[&str]) -> Server {
    start_command(unasked(dir), repo, extra)
}

/// `serve --list --format json`, parsed.
fn list(dir: &Path) -> Value {
    let out = unasked(dir)
        .args(["serve", "--list", "--format", "json"])
        .output()
        .expect("the binary starts");
    assert!(
        out.status.success(),
        "`serve --list` failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("`--format json` prints JSON")
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// The address in an announced `endpoint`.
fn addr_of(server: &Value) -> String {
    let endpoint = server["endpoint"].as_str().expect("an endpoint");
    endpoint
        .strip_prefix("http://")
        .and_then(|rest| rest.strip_suffix("/mcp"))
        .unwrap_or_else(|| panic!("not an MCP endpoint: {endpoint}"))
        .to_string()
}

/// The first of "done looks like": two servers started by hand on two corpora, both listed,
/// each with an endpoint that answers.
#[test]
fn two_servers_started_by_hand_are_both_listed_with_endpoints_that_answer() {
    let (one, two) = (fixture_repo(), fixture_repo());
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");
    let first = start(one.path(), &dir, &[]);
    let second = start(two.path(), &dir, &[]);

    let listing = list(&dir);
    assert_eq!(listing["format_version"], "1", "the report envelope");
    assert_eq!(listing["directory"], dir.display().to_string());
    let servers = listing["servers"].as_array().expect("a list of servers");
    assert_eq!(servers.len(), 2, "{listing:#}");
    assert_eq!(listing["not_running"], serde_json::json!([]));

    let mut roots = Vec::new();
    for (server, started) in [(&first, &one), (&second, &two)] {
        let entry = servers
            .iter()
            .find(|s| addr_of(s) == server.addr)
            .unwrap_or_else(|| panic!("{} is not listed: {listing:#}", server.addr));
        assert_eq!(entry["state"], "running");
        assert_eq!(entry["pid"], server.pid());
        assert_eq!(entry["auth"], "none");
        assert_eq!(entry["bind"], "127.0.0.1");
        assert_eq!(entry["version"], env!("CARGO_PKG_VERSION"));
        assert!(entry["contract"].as_str().is_some_and(|c| !c.is_empty()));
        assert!(entry["started"].as_str().is_some_and(|t| t.ends_with('Z')));
        let corpus = &entry["corpora"][0];
        assert!(corpus["domain"].as_str().is_some_and(|d| !d.is_empty()));
        assert_eq!(corpus["bundle"], Value::Null);
        // The same directory, whatever links the temporary directory sits behind.
        let root = PathBuf::from(corpus["root"].as_str().expect("a root"));
        assert_eq!(
            root.canonicalize().unwrap(),
            started.path().canonicalize().unwrap()
        );
        roots.push(root);

        // The endpoint answers, and it is the server the entry says it is.
        let live = request(&addr_of(entry), "GET", "/healthz", &[], "");
        assert_eq!(status_of(&live), 200, "{live}");
        assert_eq!(body_of(&live), "live\n", "the probe's body is unchanged");
        let instance = entry["instance"].as_str().unwrap();
        assert!(
            live.to_lowercase()
                .contains(&format!("yidam-instance: {instance}")),
            "/healthz does not name the instance: {live}"
        );
        let call = request(
            &addr_of(entry),
            "POST",
            "/mcp",
            &[
                ("content-type", "application/json"),
                ("accept", "application/json, text/event-stream"),
            ],
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        );
        assert_eq!(status_of(&call), 200, "{call}");
        assert!(
            server.banner.contains("announced to this user"),
            "the server did not say it announced: {}",
            server.banner
        );
    }
    assert_ne!(roots[0], roots[1], "two corpora");

    let text = unasked(&dir).args(["serve", "--list"]).output().unwrap();
    let text = String::from_utf8_lossy(&text.stdout).to_string();
    assert!(text.contains(&first.addr), "{text}");
    assert!(text.contains(&second.addr), "{text}");
}

/// The second: a server killed with `SIGKILL` cannot withdraw, and is not reported as running.
/// The reader says what it found and what it did about it.
#[test]
fn a_killed_server_is_reported_stale_and_not_running() {
    let (one, two) = (fixture_repo(), fixture_repo());
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");
    let alive = start(one.path(), &dir, &[]);
    let mut killed = start(two.path(), &dir, &[]);
    let pid = killed.pid();

    killed.kill();
    assert_eq!(files(&dir).len(), 2, "a killed server removes nothing");

    let listing = list(&dir);
    let servers = listing["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 1, "{listing:#}");
    assert_eq!(addr_of(&servers[0]), alive.addr);
    let gone = &listing["not_running"][0];
    assert_eq!(gone["state"], "stale", "{listing:#}");
    assert_eq!(gone["removed"], true);
    assert_eq!(gone["pid"], pid);
    assert_eq!(files(&dir).len(), 1, "the dead entry's file is removed");

    // Asked again, it is not mentioned at all.
    let again = list(&dir);
    assert_eq!(again["servers"].as_array().unwrap().len(), 1);
    assert_eq!(again["not_running"], serde_json::json!([]));
}

/// A server told to stop withdraws before it drains, and leaves no file behind.
#[cfg(unix)]
#[test]
fn a_server_told_to_stop_withdraws_its_announcement() {
    let repo = fixture_repo();
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");
    let mut server = start(repo.path(), &dir, &[]);
    assert_eq!(files(&dir).len(), 1);

    server.signal("TERM");
    let code = server.exit_code(std::time::Duration::from_secs(30));
    assert_eq!(code, Some(0), "{}", server.said());
    assert!(files(&dir).is_empty(), "{:?}", files(&dir));
    assert_eq!(list(&dir)["servers"], serde_json::json!([]));
}

/// The third: each way of turning announcing off, and the server never appears. One that does
/// not announce also answers `/healthz` exactly as it did before this existed.
#[test]
fn a_server_with_announcing_turned_off_never_appears() {
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");

    let by_flag = fixture_repo();
    let flagged = start(by_flag.path(), &dir, &["--no-announce"]);

    let by_key = fixture_repo();
    let config = by_key.path().join(".yidam/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    text.push_str("\n[serve]\nannounce = false\n");
    std::fs::write(&config, text).unwrap();
    let keyed = start(by_key.path(), &dir, &[]);

    let by_variable = fixture_repo();
    let mut command = unasked(&dir);
    command.env(ANNOUNCE, "0");
    let told = start_command(command, by_variable.path(), &[]);

    assert!(files(&dir).is_empty(), "{:?}", files(&dir));
    let listing = list(&dir);
    assert_eq!(listing["servers"], serde_json::json!([]));
    assert_eq!(listing["not_running"], serde_json::json!([]));
    for server in [&flagged, &keyed, &told] {
        let live = request(&server.addr, "GET", "/healthz", &[], "");
        assert_eq!(status_of(&live), 200);
        assert!(
            !live.to_lowercase().contains("yidam-instance"),
            "a server that does not announce names no instance: {live}"
        );
        assert!(
            !server.banner.contains("announce"),
            "a server that does not announce says nothing about it: {}",
            server.banner
        );
    }

    // The flag outranks the key, in the other direction too.
    let forced = start(by_key.path(), &dir, &["--announce"]);
    let listing = list(&dir);
    assert_eq!(addr_of(&listing["servers"][0]), forced.addr, "{listing:#}");
}

/// No token, and nothing a token can be derived from, in any file the feature writes.
///
/// Both ways of giving a token, read back as bytes: the token, the digest the server keeps of
/// it in each spelling, and the path of the file it came from.
#[test]
fn no_token_reaches_any_file_an_announcing_server_writes() {
    const SECRET: &str = "s3cret-announce-token-7f1b";
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");

    let from_env = fixture_repo();
    let mut command = unasked(&dir);
    command.env(TOKEN, SECRET);
    let _one = start_command(command, from_env.path(), &[]);

    let from_file = fixture_repo();
    let token_file = tmp.path().join("the-token-file");
    std::fs::write(&token_file, SECRET).unwrap();
    let _two = start(
        from_file.path(),
        &dir,
        &["--token-file", token_file.to_str().unwrap()],
    );

    let written = files(&dir);
    assert_eq!(written.len(), 2, "{written:?}");
    let digest = Sha256::digest(SECRET.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let forbidden = [
        SECRET.to_string(),
        hex.clone(),
        hex.to_uppercase(),
        "the-token-file".to_string(),
        "Bearer".to_string(),
    ];
    for path in &written {
        let text = std::fs::read_to_string(path).unwrap();
        for secret in &forbidden {
            assert!(
                !text.contains(secret.as_str()),
                "{} holds {secret:?}:\n{text}",
                path.display()
            );
        }
        let announcement: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(announcement["auth"], "token", "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(std::fs::metadata(path).unwrap().mode() & 0o777, 0o600);
        }
    }

    // The reader says a token is required, repeats none, and still proves the server is up:
    // `/healthz` asks for no token.
    let out = unasked(&dir)
        .args(["serve", "--list", "--format", "json"])
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout).to_string();
    for secret in &forbidden {
        assert!(!printed.contains(secret.as_str()), "{printed}");
    }
    let listing: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(listing["servers"].as_array().unwrap().len(), 2, "{printed}");
}

/// `--format json` is the report contract: every field the list prints is declared for `serve`
/// in `report.schema.json`, and every field and state declared there is printed here. One
/// listing holds a running server and a killed one for a checkout and for a bundle, a file
/// this reader cannot read, and an address that accepts a connection and never answers.
#[test]
fn the_list_is_the_report_the_contract_declares() {
    let (one, two) = (fixture_repo(), fixture_repo());
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");
    let _alive = start(one.path(), &dir, &[]);
    let mut killed = start(two.path(), &dir, &[]);
    killed.kill();

    // A bundle is served from scratch, so its entry names the bundle and no root.
    let made = common::yidam()
        .current_dir(one.path())
        .arg("bundle")
        .output()
        .unwrap();
    assert!(made.status.success(), "`yidam bundle` failed");
    let bundle = one.path().join(".yidam/bundle.yiz");
    let elsewhere = tempfile::TempDir::new().unwrap();
    let bundled = &["--bundle", bundle.to_str().unwrap()];
    let from_bundle = start(elsewhere.path(), &dir, bundled);
    let mut killed_bundle = start(elsewhere.path(), &dir, bundled);
    killed_bundle.kill();

    std::fs::write(dir.join("newer.json"), r#"{"format": 2}"#).unwrap();
    // A copy of a real announcement, at an address that is held and silent.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let real = files(&dir)
        .into_iter()
        .find_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            let parsed: Value = serde_json::from_str(&text).ok()?;
            parsed["endpoint"].is_string().then_some(parsed)
        })
        .expect("an announcement");
    let mut held = real.clone();
    held["instance"] = "0".repeat(32).into();
    held["endpoint"] = format!("http://{}/mcp", silent.local_addr().unwrap()).into();
    std::fs::write(dir.join("silent.json"), held.to_string()).unwrap();

    let listing = list(&dir);
    let states: Vec<&str> = listing["not_running"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["state"].as_str())
        .collect();
    assert_eq!(states.len(), 4, "{listing:#}");
    let served = listing["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| addr_of(entry) == from_bundle.addr)
        .expect("the bundle's server is listed");
    assert_eq!(served["corpora"][0]["root"], Value::Null, "{served:#}");
    assert_eq!(
        served["corpora"][0]["bundle"],
        bundle.to_str().unwrap(),
        "{served:#}"
    );
    assert!(dir.join("newer.json").exists(), "an unread file is left");
    assert!(dir.join("silent.json").exists(), "an unanswered one too");

    common::assert_emits("serve", [&listing], &[]);
    common::assert_shape("serve", [&listing], &[]);
    common::assert_prints(
        "serve",
        [&listing],
        &[
            "directory",
            "servers",
            "servers[].state",
            "servers[].state = running",
            "servers[].format",
            "servers[].instance",
            "servers[].pid",
            "servers[].started",
            "servers[].endpoint",
            "servers[].bind",
            "servers[].port",
            "servers[].auth",
            "servers[].version",
            "servers[].contract",
            "servers[].corpora",
            "servers[].corpora[].root",
            "servers[].corpora[].domain",
            "servers[].corpora[].bundle",
            "not_running",
            "not_running[].state",
            "not_running[].state = stale",
            "not_running[].state = unanswered",
            "not_running[].state = unread",
            "not_running[].removed",
            "not_running[].path",
            "not_running[].format",
            "not_running[].instance",
            "not_running[].pid",
            "not_running[].started",
            "not_running[].endpoint",
            "not_running[].bind",
            "not_running[].port",
            "not_running[].auth",
            "not_running[].version",
            "not_running[].contract",
            "not_running[].corpora",
            "not_running[].corpora[].root",
            "not_running[].corpora[].domain",
            "not_running[].corpora[].bundle",
        ],
    );
}

/// The suite's own servers: with `YIDAM_SERVE_ANNOUNCE=0` pinned, none of them announces.
#[test]
fn the_suite_s_own_servers_do_not_announce() {
    let repo = fixture_repo();
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path().join("serve");
    let _server = start_with_env(repo.path(), &[], None, &[(DIR, dir.as_path())]);
    assert!(files(&dir).is_empty(), "{:?}", files(&dir));
}

/// `--list` is a mode of its own: it takes no transport, and the announce flags need `--http`.
#[test]
fn list_takes_no_transport_and_the_announce_flags_need_http() {
    for (argv, word) in [
        (&["serve", "--list", "--mcp"][..], "--list"),
        (&["serve", "--mcp", "--format", "json"][..], "serve --list"),
        (&["serve", "--mcp", "--no-announce"][..], "--http"),
        (
            &["serve", "--mcp", "--http", "--announce", "--no-announce"][..],
            "--no-announce",
        ),
    ] {
        let out = common::yidam().args(argv).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(!out.status.success(), "{argv:?} was accepted");
        assert!(said.contains(word), "{argv:?}: {said}");
    }
}
