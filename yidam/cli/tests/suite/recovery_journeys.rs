//! Recovery journeys (#2142): something goes wrong partway, and the next step puts it right.
//!
//! Each journey here asserts two states and not only two exit codes: what the failure left
//! behind, and what the recovery leaves. A recovery that exits 0 over a cache still holding
//! the damaged bytes, or a rerun that lands but fetched everything twice, passes an
//! exit-code check and fails these.
//!
//! - a damaged vault cache, found by `vault verify` and cleared by `vault gc`, then refilled by
//!   `vault pull` with the bytes the corpus names;
//! - a gather whose asker is killed mid-fetch, rerun to one landing that fetches nothing twice;
//! - two landers racing to the same gather branch: one lands, the other is refused with a
//!   record, and lands when it retries the way its refusal says to;
//! - every command that commits, refused over a dirty tree, with the tree byte-for-byte as it
//!   was.
//!
//! The interruption in the second journey is a killed child: the asker is started, the test
//! waits (bounded) until the peer's server has received its request, and kills it while the
//! response is withheld. The leftovers in the first are planted, because a `file://` fetch
//! finishes before a test could kill it: a `.part` named for a process that has exited, which
//! is exactly what a killed fetch leaves, and bytes overwritten in place.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::journey::{Journey, Scratch};
use common::Run;
use serde_json::Value;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn edit(root: &Path, rel: &str, old: &str, new: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(old), "{rel} no longer holds {old:?}:\n{text}");
    std::fs::write(path, text.replacen(old, new, 1)).unwrap();
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// Where a content-addressed store files `digest`: a cache and a `file://` vault alike.
fn filed(store: &Path, digest: &str) -> PathBuf {
    store.join("sha256").join(&digest[..2]).join(digest)
}

/// A pid no process holds: one that ran and was waited for.
fn exited_pid() -> u32 {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

// ── 1. a damaged cache ────────────────────────────────────────────────────────────────────

/// A cache holding a damaged artifact and the leftover of an interrupted fetch: `verify` names
/// the damage, `gc` removes both, and `pull` fetches what the corpus names, byte for byte.
///
/// The damaged artifact is a draft the corpus no longer names, which is the case `gc` can
/// clear. A damaged artifact the corpus *does* name `gc` keeps and a plain `pull` serves as
/// already cached, and `materialize` refuses to place it (#2164). The remedy `verify` and
/// `materialize` print for that is `pull --verify`, which fetches a fresh copy (#2192);
/// `vault::pull_verify_replaces_a_damaged_copy_a_plain_pull_keeps` walks it.
#[test]
fn journey_smoke_a_damaged_cache_is_found_cleared_and_refilled() {
    let mut j = Journey::example("journalism");
    let holder = tempfile::tempdir().unwrap();
    let vault = holder.path().join("vault");
    let cache = holder.path().join("cache");
    let draft = holder.path().join("draft.txt");
    let filing = holder.path().join("filing.txt");
    let filing_text = "the filing as the corpus records it\n";
    let env = [("YIDAM_CACHE_DIR", cache.as_path())];

    j.act("write a draft and the filing", |_| {
        std::fs::write(&draft, "an earlier draft of the filing\n").unwrap();
        std::fs::write(&filing, filing_text).unwrap();
    });
    let root = j.root();
    let put_draft = j.yidam_env_in(&root, &env, &["vault", "put", draft.to_str().unwrap()]);
    let put_filing = j.yidam_env_in(&root, &env, &["vault", "put", filing.to_str().unwrap()]);
    j.expect(
        put_draft.code == 0 && put_filing.code == 0,
        "`vault put` caches both",
    );
    let d_draft = put_draft.stdout.trim().to_string();
    let d_filing = put_filing.stdout.trim().to_string();
    j.expect(
        d_filing == sha256_hex(filing_text.as_bytes()) && d_draft.len() == 64,
        "`vault put` prints each file's sha256",
    );

    j.act("record the filing, and only the filing", |root| {
        write(
            root,
            ".yidam/config.toml",
            &format!(
                "[vault.default]\nurl = \"{}\"\naudience = \"anyone reading this corpus\"\n",
                yidam::vault::file_url(&vault)
            ),
        );
        edit(
            root,
            ".yidam/catalog/edgar-filings.md",
            "sha256: b17f29831bbd464250b3ec64d22988bdd5f81461e653f09bb9ab9f6e96981d19\n    bytes: 249",
            &format!("sha256: {d_filing}\n    bytes: {}", filing_text.len()),
        );
        write(root, ".gitignore", ".yidam/vault/\n");
    });
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "claim: the filing is held in a vault"]);
    let push = j.yidam_env_in(&root, &env, &["vault", "push"]);
    j.expect(
        push.code == 0 && filed(&vault, &d_filing).is_file(),
        "the filing reaches the vault",
    );

    // ── the failure: a fetch killed partway, and a draft damaged in place ────────────────
    let part = cache
        .join("sha256")
        .join(&d_filing[..2])
        .join(format!(".{d_filing}.{}.part", exited_pid()));
    j.act(
        "lose the filing to a fetch that was killed partway, and damage the draft",
        |_| {
            std::fs::remove_file(filed(&cache, &d_filing)).unwrap();
            std::fs::write(&part, &filing_text[..12]).unwrap();
            std::fs::write(filed(&cache, &d_draft), "damaged\n").unwrap();
        },
    );
    let verify = j.yidam_env_in(&root, &env, &["vault", "verify"]);
    j.expect(
        verify.code != 0 && verify.said().contains("hashes to") && verify.said().contains(&d_draft),
        "verify fails and names the damaged artifact",
    );
    j.expect(
        !verify.said().contains(&format!("{d_filing} hashes")),
        "and nothing else as damaged",
    );
    let placed = j.yidam_env_in(&root, &env, &["vault", "materialize"]);
    j.expect(
        placed.said().contains("0 materialized")
            && !root.join(".yidam/vault/edgar-filings").exists(),
        "nothing is materialized from the interrupted fetch",
    );

    // ── gc: a dry run lists, `--yes` removes ─────────────────────────────────────────────
    let listed = j.yidam_env_in(&root, &env, &["vault", "gc"]);
    j.expect(
        listed.code == 0 && listed.said().contains(&d_draft),
        "a dry gc names the draft no committed file names",
    );
    j.expect(
        filed(&cache, &d_draft).is_file() && part.is_file(),
        "and removes nothing",
    );
    let gc = j.yidam_env_in(&root, &env, &["vault", "gc", "--yes"]);
    j.expect(
        gc.code == 0 && gc.said().contains("Removed 1 artifact(s)"),
        "gc --yes removes the one unreferenced artifact",
    );
    j.expect(
        !filed(&cache, &d_draft).exists(),
        "the damaged draft is gone from the cache",
    );
    // Windows has no cheap answer to whether that process still runs, so there a leftover is
    // kept until it is a day old, and `docs/installation.md` says so (#1673).
    j.expect(
        part.exists() == cfg!(windows),
        "the interrupted fetch's leftover is gone, its process having exited",
    );
    let clean = j.yidam_env_in(&root, &env, &["vault", "verify"]);
    j.expect(
        clean.code == 0 && !clean.said().contains("hashes to"),
        "verify passes over what is left",
    );

    // ── pull refills the cache with the bytes the corpus names ───────────────────────────
    let pull = j.yidam_env_in(&root, &env, &["vault", "pull"]);
    j.expect(
        pull.said().contains(&format!("fetched {d_filing}")) && pull.said().contains("1 fetched"),
        "pull fetches the filing again",
    );
    let again = j.yidam_env_in(&root, &env, &["vault", "verify"]);
    j.expect(
        again.code == 0 && again.said().contains("All intact"),
        "and what it fetched hashes to its name",
    );
    let placed = j.yidam_env_in(&root, &env, &["vault", "materialize"]);
    j.expect(
        placed.said().contains("1 materialized"),
        "the filing is materialized",
    );
    let text = j.act("read the materialized filing", |root| {
        std::fs::read_to_string(root.join(".yidam/vault/edgar-filings/edgar-filings.txt"))
            .unwrap_or_default()
    });
    j.expect(text == filing_text, "the bytes are the filing's, exactly");
    let leftovers = j.act("list the cache's temporaries", |_| {
        std::fs::read_dir(cache.join("sha256").join(&d_filing[..2]))
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with('.'))
            // The killed fetch's own, which Windows keeps for a day: see above.
            .filter(|n| !(cfg!(windows) && part.ends_with(n)))
            .collect::<Vec<_>>()
    });
    j.expect(
        leftovers.is_empty(),
        "and the pull left no temporary behind",
    );
}

// ── a gather on a cluster, driven pod by pod ─────────────────────────────────────────────

/// A peer's `.yiz`: a manifest pinned to `commit`, and one station publishing in `unit`.
fn peer_yiz(commit: &str, unit: &str) -> Vec<u8> {
    let files = [
        ("manifest.yml", format!("commit: \"{commit}\"\n")),
        (
            "corpus/station.ont.yml",
            "class: station\nproperties:\n  - name: code\n    type: string\n  - name: unit\n    \
             type: string\n"
                .to_string(),
        ),
        (
            "corpus/station/one.yml",
            format!("class: station\nlabel: one\nproperties:\n  code: \"00060\"\n  unit: {unit}\n"),
        ),
    ];
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(gz);
    for (path, body) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, path, body.as_bytes()).unwrap();
    }
    let mut gz = tar.into_inner().unwrap();
    gz.flush().unwrap();
    gz.finish().unwrap()
}

/// A peer a gather asks: its name, the url its lock names, and its bytes.
struct Peer {
    name: &'static str,
    commit: &'static str,
    url: String,
    bytes: Vec<u8>,
}

/// Streamflow on a bare remote, with a `file://` vault and a gather over `peers`, committed
/// and pushed to `main` — what `cluster_run` builds, narrowed to what a gather needs.
fn a_cluster_gathering_from(j: &mut Journey, work: &Path, peers: &[Peer]) {
    let root = j.root();
    j.git_in(work, &["init", "-q", "--bare", "remote.git"]);
    j.act("make the vault and write the gather and its lock", |root| {
        std::fs::create_dir_all(work.join("vault")).unwrap();
        let mut spec = "question = \"What units does each gage publish?\"\nquery = \"gage\"\n\
                        answer = \"units\"\nkey = \"parameter\"\nlands_as = \"concept\"\n"
            .to_string();
        let mut lock = String::new();
        for p in peers {
            let _ = write!(
                spec,
                "\n[peers.{}]\nclasses = {{ gage = \"station\" }}\nproperties = {{ parameter = \
                 \"code\", units = \"unit\" }}\n",
                p.name
            );
            let _ = write!(
                lock,
                "[[package]]\nname = \"{}\"\nurl = \"{}\"\nsha256 = \"{}\"\ncommit = \"{}\"\n\n",
                p.name,
                p.url,
                sha256_hex(&p.bytes),
                p.commit
            );
        }
        write(root, ".yidam/gathers/units.toml", &spec);
        write(root, ".yidam/tonpa/tonpa.lock", &lock);
    });
    j.git(&["add", "-f", ".yidam/gathers", ".yidam/tonpa/tonpa.lock"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "configure: gather units from the peers",
    ]);
    let remote = work.join("remote.git");
    j.git_in(
        &root,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    j.git_in(&root, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
}

fn vault_url(work: &Path) -> String {
    yidam::vault::file_url(&work.join("vault"))
}

/// The record a `cluster` command delivers under `--format json`; fails the journey if it
/// exited nonzero or printed something else.
#[track_caller]
fn cluster(j: &mut Journey, work: &Path, args: &[&str]) -> Value {
    let url = vault_url(work);
    let mut full = args.to_vec();
    full.extend(["--vault-url", &url, "--format", "json"]);
    let r = j.yidam_in(work, &full);
    record_of(j, &r, args[1])
}

#[track_caller]
fn record_of(j: &mut Journey, r: &Run, what: &str) -> Value {
    if r.code != 0 {
        j.fail(&format!("`cluster {what}` exited {}", r.code));
    }
    match serde_json::from_str::<Value>(&r.stdout) {
        Ok(v) => v["record"].clone(),
        Err(e) => j.fail(&format!("`cluster {what}` printed no JSON: {e}")),
    }
}

fn pin(j: &mut Journey, work: &Path) -> Value {
    let remote = work.join("remote.git");
    cluster(
        j,
        work,
        &["cluster", "pin", "--remote", remote.to_str().unwrap()],
    )
}

fn survey(j: &mut Journey, work: &Path, bundle: &str) -> Vec<Value> {
    let s = cluster(j, work, &["cluster", "survey", "units", "--bundle", bundle]);
    s["asks"].as_array().cloned().unwrap_or_default()
}

fn ask_args(work: &Path, ask: &Value) -> Vec<String> {
    [
        "cluster",
        "ask",
        "--ask",
        &ask.to_string(),
        "--vault-url",
        &vault_url(work),
        "--format",
        "json",
    ]
    .map(String::from)
    .to_vec()
}

fn ask(j: &mut Journey, work: &Path, ask: &Value) -> Value {
    let args = ask_args(work, ask);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = j.yidam_in(work, &args);
    record_of(j, &r, "ask")
}

fn peer_of(ask: &Value) -> String {
    ask["peer"].as_str().unwrap_or_default().to_string()
}

fn gather(j: &mut Journey, work: &Path, bundle: &str, asked: &[&Value]) -> Value {
    let asked: Vec<String> = asked.iter().map(|a| a.to_string()).collect();
    let asked = serde_json::to_string(&asked).unwrap();
    cluster(
        j,
        work,
        &[
            "cluster", "gather", "units", "--bundle", bundle, "--asked", &asked,
        ],
    )
}

/// `cluster land`'s arguments for the step record at `step`, leaving its record at `out`.
fn land_args(work: &Path, step: &Path, out: &Path) -> Vec<String> {
    vec![
        "cluster".into(),
        "land".into(),
        "--step-output".into(),
        format!("@{}", step.display()),
        "--remote".into(),
        work.join("remote.git").display().to_string(),
        "--vault-url".into(),
        vault_url(work),
        "--out".into(),
        out.display().to_string(),
        "--format".into(),
        "json".into(),
    ]
}

fn land(j: &mut Journey, work: &Path, step: &Value, name: &str) -> Run {
    let file = work.join(format!("{name}.json"));
    std::fs::write(&file, step.to_string()).unwrap();
    let args = land_args(work, &file, &work.join(format!("{name}-landed.json")));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    j.yidam_in(work, &args)
}

fn remote_ref(work: &Path, name: &str) -> Option<String> {
    let o = common::git::raw(
        &work.join("remote.git"),
        &["rev-parse", "--verify", "-q", name],
    );
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn proposal_branches(work: &Path) -> String {
    common::git::out(
        &work.join("remote.git"),
        &["for-each-ref", "--format=%(refname)", "refs/heads/propose"],
    )
}

/// A peer's url served over loopback, which counts the requests for each path and can hold
/// one unanswered: the interruption a killed asker meets is a server that has not replied.
struct PeerServer {
    port: u16,
    state: Arc<Mutex<Served>>,
}

#[derive(Default)]
struct Served {
    files: BTreeMap<String, Vec<u8>>,
    hold: BTreeSet<String>,
    hits: BTreeMap<String, usize>,
    held: Vec<TcpStream>,
}

impl PeerServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(Served::default()));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &shared);
            }
        });
        Self { port, state }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn serve(&self, path: &str, bytes: &[u8]) {
        let mut s = self.state.lock().unwrap();
        s.files.insert(path.to_string(), bytes.to_vec());
    }

    fn hold(&self, path: &str) {
        self.state.lock().unwrap().hold.insert(path.to_string());
    }

    /// Answer `path` from now on, and close what was held.
    fn release(&self, path: &str) {
        let mut s = self.state.lock().unwrap();
        s.hold.remove(path);
        s.held.clear();
    }

    fn hits(&self, path: &str) -> usize {
        self.state
            .lock()
            .unwrap()
            .hits
            .get(path)
            .copied()
            .unwrap_or(0)
    }
}

fn answer(mut stream: TcpStream, state: &Mutex<Served>) {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let path = String::from_utf8_lossy(&head)
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();
    let mut s = state.lock().unwrap();
    *s.hits.entry(path.clone()).or_default() += 1;
    if s.hold.contains(&path) {
        s.held.push(stream);
        return;
    }
    let response = match s.files.get(&path) {
        Some(body) => [
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes(),
            body.clone(),
        ]
        .concat(),
        None => {
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        }
    };
    drop(s);
    let _ = stream.write_all(&response);
}

// ── 2. a gather interrupted mid-ask, and rerun ───────────────────────────────────────────

/// The run is interrupted while beta's asker is fetching: its pod is killed with the peer's
/// response still withheld, and the run goes no further. What it leaves is alpha's bundle in
/// the vault and nothing on the remote. The rerun at the same pin takes alpha from the vault
/// instead of its url, fetches beta, and lands once; a third run lands nothing and fetches
/// nothing.
#[test]
fn journey_full_a_gather_killed_mid_ask_reruns_to_one_landing_fetching_nothing_twice() {
    let mut j = Journey::over(Scratch::example("streamflow"), "examples/streamflow");
    let work = tempfile::tempdir().unwrap();
    let w = work.path();
    let server = PeerServer::start();
    let peers = [
        Peer {
            name: "alpha",
            commit: "aaa1111",
            url: server.url("/alpha.yiz"),
            bytes: peer_yiz("aaa1111", "cfs"),
        },
        Peer {
            name: "beta",
            commit: "bbb2222",
            url: server.url("/beta.yiz"),
            bytes: peer_yiz("bbb2222", "cfs"),
        },
    ];
    for p in &peers {
        server.serve(&format!("/{}.yiz", p.name), &p.bytes);
    }
    server.hold("/beta.yiz");
    a_cluster_gathering_from(&mut j, w, &peers);
    let main = remote_ref(w, "refs/heads/main");
    let (sha_alpha, sha_beta) = (sha256_hex(&peers[0].bytes), sha256_hex(&peers[1].bytes));

    // ── run 1: alpha is fetched, beta's asker is killed mid-fetch ────────────────────────
    let first = pin(&mut j, w);
    let bundle = first["bundle"].as_str().unwrap_or_default().to_string();
    let asks = survey(&mut j, w, &bundle);
    j.expect(asks.len() == 2, "the survey plans one ask per peer");
    let (a_alpha, a_beta) = match (
        asks.iter().find(|a| peer_of(a) == "alpha"),
        asks.iter().find(|a| peer_of(a) == "beta"),
    ) {
        (Some(a), Some(b)) => (a.clone(), b.clone()),
        _ => j.fail("the survey plans an ask for alpha and one for beta"),
    };
    let alpha = ask(&mut j, w, &a_alpha);
    j.expect(
        alpha["source"] == "fetched" && server.hits("/alpha.yiz") == 1,
        "alpha's bundle is fetched from its url, once",
    );
    let args = ask_args(w, &a_beta);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut beta = j.start_in(w, &args);
    let asked_at = Instant::now();
    while server.hits("/beta.yiz") == 0
        && !beta.exited()
        && asked_at.elapsed() < Duration::from_secs(60)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let requested = server.hits("/beta.yiz") == 1;
    let killed = j.kill(beta, "beta's asker, while its peer withheld the response");
    j.expect(
        requested,
        "beta's asker reached its peer before it was killed",
    );
    j.expect(
        killed.code != 0 && killed.stdout.trim().is_empty(),
        "the killed asker exits nonzero and delivers no record",
    );

    // ── what the interruption left ───────────────────────────────────────────────────────
    j.expect(
        filed(&w.join("vault"), &sha_alpha).is_file(),
        "alpha's bundle is in the vault, put there by its asker",
    );
    j.expect(
        !filed(&w.join("vault"), &sha_beta).exists(),
        "beta's bundle is not: its asker never got the bytes",
    );
    j.expect(
        proposal_branches(w).is_empty() && remote_ref(w, "refs/heads/main") == main,
        "nothing landed and main did not move",
    );

    // ── run 2: the rerun at the same pin ─────────────────────────────────────────────────
    server.release("/beta.yiz");
    let second = pin(&mut j, w);
    j.expect(
        second["input"] == first["input"],
        "the rerun pins the same commit",
    );
    let bundle = second["bundle"].as_str().unwrap_or_default().to_string();
    let asks = survey(&mut j, w, &bundle);
    let mut asked = Vec::new();
    for a in &asks {
        asked.push(ask(&mut j, w, a));
    }
    let source = |peer: &str| {
        asked
            .iter()
            .find(|a| a["peer"] == peer)
            .map(|a| a["source"].clone())
    };
    j.expect(
        source("alpha") == Some("vault".into()),
        "alpha is taken from the vault this time",
    );
    j.expect(
        source("beta") == Some("fetched".into()),
        "beta is fetched now that its peer answers",
    );
    j.expect(
        server.hits("/alpha.yiz") == 1 && server.hits("/beta.yiz") == 2,
        "alpha's url was asked once in both runs; beta's once per asker",
    );
    j.expect(
        asked.iter().all(|a| a["outcome"] == "answered"),
        "both peers answer",
    );
    let refs: Vec<&Value> = asked.iter().collect();
    let step = gather(&mut j, w, &bundle, &refs);
    j.expect(step["outcome"] == "ran", "the gather commits an answer");
    let landed = land(&mut j, w, &step, "rerun");
    let landed = record_of(&mut j, &landed, "land");
    let target = landed["target"].as_str().unwrap_or_default().to_string();
    j.expect(
        target.starts_with("propose/gather/units/") && landed["landed"].is_string(),
        "the rerun lands on the gather's proposal branch",
    );
    let tip = remote_ref(w, &format!("refs/heads/{target}"));
    j.expect(
        tip.as_deref() == landed["landed"].as_str(),
        "the remote's branch is the landed commit",
    );
    for peer in ["alpha", "beta"] {
        let receipt = common::git::succeeded(
            &w.join("remote.git"),
            &[
                "cat-file",
                "-e",
                &format!("{target}:.yidam/runs/gather/units/{peer}.yml"),
            ],
        );
        j.expect(receipt, "the landing carries a receipt for each peer");
    }
    j.expect(
        proposal_branches(w).lines().count() == 1 && remote_ref(w, "refs/heads/main") == main,
        "one proposal branch, and main still where it was",
    );

    // ── run 3: nothing moved, so nothing is fetched and nothing lands ────────────────────
    let third = pin(&mut j, w);
    let bundle = third["bundle"].as_str().unwrap_or_default().to_string();
    let asks = survey(&mut j, w, &bundle);
    let mut asked = Vec::new();
    for a in &asks {
        asked.push(ask(&mut j, w, a));
    }
    j.expect(
        asked.iter().all(|a| a["source"] == "vault"),
        "every peer comes from the vault",
    );
    let refs: Vec<&Value> = asked.iter().collect();
    let step = gather(&mut j, w, &bundle, &refs);
    let again = land(&mut j, w, &step, "again");
    let again = record_of(&mut j, &again, "land");
    j.expect(
        again["landed"].is_null(),
        "the lander writes nothing over the same answer",
    );
    j.expect(
        remote_ref(w, &format!("refs/heads/{target}")) == tip
            && server.hits("/alpha.yiz") == 1
            && server.hits("/beta.yiz") == 2,
        "the branch is unchanged, and no url was asked again",
    );
}

// ── 3. two landers race ──────────────────────────────────────────────────────────────────

/// Two runs of one gather at one pin, one of whose askers failed, so their answers differ:
/// the run missing beta and the run with it. Their landers start together. The branch is
/// written once, by whichever gets there first, and the other is refused and leaves its
/// refusal at `--out`. Retried as it stands it is refused again and moves nothing; retried
/// after the branch is deleted, as its refusal says to, it lands.
#[test]
fn journey_full_two_landers_race_one_lands_and_the_other_is_refused_then_lands() {
    let mut j = Journey::over(Scratch::example("streamflow"), "examples/streamflow");
    let work = tempfile::tempdir().unwrap();
    let w = work.path();
    // Nothing serves these: both bundles are put in the vault first.
    let peers = [
        Peer {
            name: "alpha",
            commit: "aaa1111",
            url: "http://127.0.0.1:9/alpha.yiz".into(),
            bytes: peer_yiz("aaa1111", "cfs"),
        },
        Peer {
            name: "beta",
            commit: "bbb2222",
            url: "http://127.0.0.1:9/beta.yiz".into(),
            bytes: peer_yiz("bbb2222", "cfs"),
        },
    ];
    a_cluster_gathering_from(&mut j, w, &peers);
    j.act("put both peers' bundles in the vault", |_| {
        for p in &peers {
            let at = filed(&w.join("vault"), &sha256_hex(&p.bytes));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, &p.bytes).unwrap();
        }
    });

    let pinned = pin(&mut j, w);
    let bundle = pinned["bundle"].as_str().unwrap_or_default().to_string();
    let asks = survey(&mut j, w, &bundle);
    let mut asked = Vec::new();
    for a in &asks {
        asked.push(ask(&mut j, w, a));
    }
    j.expect(
        asked.len() == 2 && asked.iter().all(|a| a["source"] == "vault"),
        "both peers are asked from the vault",
    );
    let alpha_only: Vec<&Value> = asked.iter().filter(|a| a["peer"] == "alpha").collect();
    let both: Vec<&Value> = asked.iter().collect();
    let partial = gather(&mut j, w, &bundle, &alpha_only);
    let whole = gather(&mut j, w, &bundle, &both);
    j.expect(
        partial["outcome"] == "ran" && whole["outcome"] == "ran" && partial["sha"] != whole["sha"],
        "the two runs commit different answers at the same pin",
    );

    // ── the race ─────────────────────────────────────────────────────────────────────────
    let mut started = Vec::new();
    for (name, step) in [("partial", &partial), ("whole", &whole)] {
        let file = w.join(format!("{name}.json"));
        std::fs::write(&file, step.to_string()).unwrap();
        let args = land_args(w, &file, &w.join(format!("{name}-landed.json")));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        started.push(j.start_in(w, &args));
    }
    let runs: Vec<Run> = started
        .into_iter()
        .map(|s| j.finish(s, Duration::from_secs(120)))
        .collect();
    let winners: Vec<usize> = (0..2).filter(|i| runs[*i].code == 0).collect();
    j.expect(winners.len() == 1, "exactly one lander lands");
    let (won, lost) = (winners[0], 1 - winners[0]);
    let names = ["partial", "whole"];
    let steps = [&partial, &whole];
    let landed = record_of(&mut j, &runs[won].clone(), "land");
    let target = landed["target"].as_str().unwrap_or_default().to_string();
    j.expect(
        landed["landed"] == steps[won]["sha"] && target.starts_with("propose/gather/units/"),
        "the winner lands its own commit on the gather's branch",
    );
    // Wherever the race is lost — its read of the remote after the winner's push, or its own push
    // in flight against the remote's ref lock — the loser reads the remote again and is refused
    // in the lander's words, with the instruction to delete the branch (#2163).
    j.expect(
        runs[lost].stdout.trim().is_empty()
            && runs[lost].stderr.contains(&target)
            && runs[lost].stderr.contains("holds a different answer"),
        "the loser is refused, delivers no record on stdout, and says the branch holds a different answer",
    );
    let refusal = j.act("read the loser's record", |_| {
        std::fs::read_to_string(w.join(format!("{}-landed.json", names[lost]))).unwrap_or_default()
    });
    let refusal: Value = serde_json::from_str(&refusal).unwrap_or_default();
    j.expect(
        refusal["refused"]
            .as_str()
            .is_some_and(|r| r.contains(&target) && r.contains("holds a different answer")),
        "and leaves its refusal as a record at --out",
    );
    let tip = remote_ref(w, &format!("refs/heads/{target}"));
    j.expect(
        tip.as_ref() == steps[won]["sha"].as_str().map(str::to_string).as_ref(),
        "the remote's branch holds the winner's commit",
    );
    j.expect(
        proposal_branches(w).lines().count() == 1,
        "and no other branch was written",
    );

    // ── the loser retries ────────────────────────────────────────────────────────────────
    let retried = land(&mut j, w, steps[lost], names[lost]);
    j.expect(
        retried.code != 0 && retried.stderr.contains("holds a different answer"),
        "retried as it stands, it is refused again",
    );
    j.expect(
        remote_ref(w, &format!("refs/heads/{target}")) == tip,
        "and the branch does not move",
    );
    j.git_in(
        &w.join("remote.git"),
        &["update-ref", "-d", &format!("refs/heads/{target}")],
    );
    let retried = land(&mut j, w, steps[lost], names[lost]);
    let retried = record_of(&mut j, &retried, "land");
    j.expect(
        retried["landed"] == steps[lost]["sha"],
        "once the branch is deleted, the loser lands",
    );
    j.expect(
        remote_ref(w, &format!("refs/heads/{target}")).as_deref() == steps[lost]["sha"].as_str(),
        "and the branch holds its commit",
    );
}

// ── 4. a dirty tree at every step that commits ───────────────────────────────────────────

/// Everything a refusal could have touched: every file outside `.git`, the index, and every
/// ref.
fn snapshot(root: &Path) -> (BTreeMap<String, Vec<u8>>, String, String) {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path.strip_prefix(base).unwrap().display().to_string();
                out.insert(rel, std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    let index = common::git::out(root, &["ls-files", "-s"]);
    let refs = common::git::out(root, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let head = common::git::out(root, &["rev-parse", "HEAD"]);
    (files, index, format!("HEAD {head}\n{refs}"))
}

/// One step that commits, and the edit that makes its tree dirty where it would write.
struct Writer {
    args: Vec<String>,
    dirty: &'static str,
    by: fn(&Path),
    names: &'static str,
}

/// Each command that commits, run over a tree with an uncommitted edit where it would write:
/// each refuses, says why, and leaves every file, the index and every ref as they were. Once
/// the last edit is undone, `regen --commit` commits, so the refusals were the edits' doing.
///
/// Covered: `regen --commit`, `regen --fold`, `propose`, `gather`, `import notes`, `record
/// --fold`, `vault push --index --commit` and `catalog-fetch`. Left out: `run`, which by
/// contract runs mid-edit and commits from `HEAD` without touching the tree; `source` and
/// `catalog-extract`, whose check is the same `require_clean` per entry but which need a pack
/// or a PDF to reach it; and the writers that rewrite the tree and commit nothing (`regen`
/// alone, the index builders), for which a dirty tree is the expected input.
#[test]
fn journey_smoke_every_commit_refuses_a_dirty_tree_and_leaves_it_as_it_was() {
    let mut j = Journey::example("streamflow");
    let notes = tempfile::tempdir().unwrap();
    j.act(
        "add a stale REGEN block, a fetchable catalog entry and a gather",
        |root| {
            let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
            write(
                root,
                "README.md",
                &format!(
                    "{readme}\n<!-- REGEN: yidam status\n-->\n_placeholder_\n<!-- /REGEN -->\n"
                ),
            );
            write(root, "sources/gauges.csv", "site,cfs\ncanyon-outlet,412\n");
            write(
                root,
                ".yidam/catalog/gauge-table.md",
                "---\nname: gauge-table\ndescription: A table of gauges.\ntype: dataset\n\
                 obtained: true\nlocation:\n  - kind: file\n    value: sources/gauges.csv\n---\n\n\
                 # Gauge table\n",
            );
            write(
                &notes.path().join("notes"),
                "a-new-gage.md",
                "A gage nobody has recorded yet.\n",
            );
        },
    );
    j.git(&["add", "-A"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "configure: what the writers below write to",
    ]);

    fn readme(root: &Path) {
        let text = std::fs::read_to_string(root.join("README.md")).unwrap();
        std::fs::write(
            root.join("README.md"),
            format!("{text}\nA note nobody committed.\n"),
        )
        .unwrap();
    }
    fn corpus(root: &Path) {
        let dir = root.join(".yidam/corpus/gage");
        let node = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "yml"))
            .unwrap();
        let text = std::fs::read_to_string(&node).unwrap();
        std::fs::write(node, format!("{text}# an edit nobody committed\n")).unwrap();
    }
    fn consumption(root: &Path) {
        write(root, ".yidam/consumption.json", "{\"by hand\": true}\n");
    }
    fn index_lock(root: &Path) {
        write(root, ".yidam/index.lock", "# by hand\n");
    }
    fn catalog(root: &Path) {
        let path = root.join(".yidam/catalog/gauge-table.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, format!("{text}\nA note nobody committed.\n")).unwrap();
    }
    let notes_dir = notes.path().join("notes").display().to_string();
    let writers = [
        Writer {
            args: vec!["regen".into(), "--commit".into()],
            dirty: "README.md",
            by: readme,
            names: "README.md",
        },
        Writer {
            args: vec!["regen".into(), "--fold".into()],
            dirty: "README.md",
            by: readme,
            names: "README.md",
        },
        Writer {
            args: vec!["propose".into()],
            dirty: "a corpus node",
            by: corpus,
            names: ".yidam",
        },
        Writer {
            args: vec!["gather".into(), "units".into()],
            dirty: "a corpus node",
            by: corpus,
            names: ".yidam",
        },
        Writer {
            args: vec![
                "import".into(),
                "notes".into(),
                "--class".into(),
                "gage".into(),
                notes_dir,
            ],
            dirty: "a corpus node",
            by: corpus,
            names: ".yidam",
        },
        Writer {
            args: vec!["record".into(), "--fold".into()],
            dirty: ".yidam/consumption.json",
            by: consumption,
            names: ".yidam/consumption.json",
        },
        Writer {
            args: vec![
                "vault".into(),
                "push".into(),
                "--index".into(),
                "--commit".into(),
            ],
            dirty: ".yidam/index.lock",
            by: index_lock,
            names: ".yidam/index.lock",
        },
        Writer {
            args: vec!["catalog".into(), "fetch".into(), "gauge-table".into()],
            dirty: ".yidam/catalog/gauge-table.md",
            by: catalog,
            names: "gauge-table.md",
        },
    ];

    for w in &writers {
        let args: Vec<&str> = w.args.iter().map(String::as_str).collect();
        let command = args.join(" ");
        j.act(&format!("edit {} by hand", w.dirty), w.by);
        let before = snapshot(&j.root());
        let r = j.yidam(&args);
        j.expect(r.code != 0, &format!("`{command}` refuses a dirty tree"));
        j.expect(
            r.stderr.contains("uncommitted changes") && r.stderr.contains(w.names),
            &format!("`{command}` says the tree is dirty, and where"),
        );
        let after = snapshot(&j.root());
        j.expect(
            before.0 == after.0,
            &format!("`{command}` left every file byte-for-byte as it was"),
        );
        j.expect(
            before.1 == after.1,
            &format!("`{command}` left the index as it was"),
        );
        j.expect(before.2 == after.2, &format!("`{command}` moved no ref"));
        // Undo the edit, so the next writer meets only its own.
        j.git(&["checkout", "-q", "--", "."]);
        j.git(&["clean", "-q", "-f", "--", ".yidam"]);
        let clean = common::git::out(&j.root(), &["status", "--porcelain"]);
        j.expect(clean.is_empty(), "the edit is undone");
    }

    // The refusal was the dirty tree's: with it gone, the first writer commits.
    let head = common::git::out(&j.root(), &["rev-parse", "HEAD"]);
    j.ok(&["regen", "--commit"]);
    let moved = common::git::out(&j.root(), &["rev-parse", "HEAD"]);
    j.expect(moved != head, "over a clean tree, `regen --commit` commits");
}
