//! `yidam index push`'s three arguments reach the push (#1629).
//!
//! There is no S3 Vectors emulator (`s3vectors_live.rs` says why), but an explicit endpoint in
//! `[index.remote]` keeps its scheme, so a loopback listener can stand in for the service at
//! the level these tests ask about: **which operations a push sends**. That is the whole of what
//! `--dry-run` and `--create` decide — whether `PutVectors` is sent, and whether `GetIndex` is
//! asked first — and `--root` decides which corpus's index is read at all.
//!
//! What this does not hold: the request bodies, the signature, or any answer the service gives
//! that is not empty. `s3vectors::ops`'s tests hold the requests against a recorded transport,
//! and `s3vectors_live.rs` holds the service.

use crate::common::yidam;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::common::Example;

/// A loopback stand-in for S3 Vectors that records each operation it is asked for.
///
/// Every answer is the empty one: no vectors listed, no witness stored, no index until
/// `CreateIndex` makes one, and an empty body for a write. The listener thread outlives the
/// test's interest in it and is never joined; a push that sent nothing leaves it in `accept`.
fn serve() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            let Ok(mut sock) = sock else { return };
            let Some(op) = read_request(&mut sock) else {
                continue;
            };
            let (status, body) = match op.as_str() {
                "ListVectors" | "GetVectors" => ("200 OK", r#"{"vectors":[]}"#),
                "GetIndex" => ("404 Not Found", r#"{"message":"no such index"}"#),
                _ => ("200 OK", ""),
            };
            log.lock().unwrap().push(op);
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(answer.as_bytes());
        }
    });
    (port, seen)
}

/// The operation a request names (its path, `/ListVectors` and so on), with its body read off
/// the socket so the client is not answered mid-write.
fn read_request(sock: &mut std::net::TcpStream) -> Option<String> {
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = sock.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        got.extend_from_slice(&buf[..n]);
    };
    let head = String::from_utf8_lossy(&got[..head_end]).to_string();
    let length = head
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    while got.len() - head_end < length {
        let n = sock.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
    }
    let path = head.lines().next()?.split_whitespace().nth(1)?;
    Some(path.trim_start_matches('/').to_string())
}

/// `examples/streamflow` with a one-row, four-dimension index and a remote declared at `port`.
fn corpus(port: u16) -> Example {
    use arrow_array::{ArrayRef, FixedSizeListArray, Float32Array, RecordBatch, StringArray};
    use arrow_schema::{DataType, Field, Schema};

    let e = Example::materialize("streamflow");
    let index_dir = e.path().join(".yidam").join("index");
    std::fs::create_dir_all(&index_dir).unwrap();

    let dim: i32 = 4;
    let item = Arc::new(Field::new("item", DataType::Float32, true));
    let schema = Arc::new(Schema::new(vec![
        Field::new("path", DataType::Utf8, false),
        Field::new("class", DataType::Utf8, false),
        Field::new("label", DataType::Utf8, false),
        Field::new("text", DataType::Utf8, false),
        Field::new("vector", DataType::FixedSizeList(item.clone(), dim), false),
    ]));
    let one = |s: &str| Arc::new(StringArray::from(vec![s])) as ArrayRef;
    let vector = FixedSizeListArray::new(
        item,
        dim,
        Arc::new(Float32Array::from(vec![0.5f32; dim as usize])),
        None,
    );
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            one(".yidam/corpus/reach/tailwater.yml"),
            one("reach"),
            one("Tailwater"),
            one("Tailwater reach"),
            Arc::new(vector),
        ],
    )
    .unwrap();
    let mut bytes = Vec::new();
    {
        let mut w = arrow_ipc::writer::FileWriter::try_new(&mut bytes, &schema).unwrap();
        w.write(&batch).unwrap();
        w.finish().unwrap();
    }
    std::fs::write(index_dir.join("corpus.arrow"), bytes).unwrap();
    std::fs::write(
        index_dir.join("meta.json"),
        r#"{"model_name":"Xenova/all-MiniLM-L6-v2","indexed_commit":"abc123","node_count":1}"#,
    )
    .unwrap();
    std::fs::write(
        index_dir.join("embed.config.json"),
        r#"{"format_version":"2","model_id":"Xenova/all-MiniLM-L6-v2","embedding_dim":4,
            "model_file":"onnx/model.onnx","pooling":"mean","normalize":true,
            "fastembed_model_enum":"AllMiniLML6V2"}"#,
    )
    .unwrap();

    let config = e.path().join(".yidam").join("config.toml");
    let declared = std::fs::read_to_string(&config).unwrap_or_default();
    let remote = format!(
        "\n[index.remote]\nkind = \"s3-vectors\"\nbucket = \"loopback\"\nindex = \"loopback\"\n\
         region = \"us-east-1\"\nendpoint = \"http://127.0.0.1:{port}\"\n"
    );
    std::fs::write(config, declared + &remote).unwrap();
    e
}

/// `yidam index push --root <corpus> <args>`, run from a directory that holds no corpus, so a
/// push that ignored `--root` would find no remote declared and refuse.
fn push(root: &Path, args: &[&str]) -> (String, String, Option<i32>) {
    let elsewhere = tempfile::TempDir::new().unwrap();
    let out = yidam()
        .args(["index", "push"])
        .arg("--root")
        .arg(root)
        .args(args)
        .current_dir(elsewhere.path())
        .env_remove("YIDAM_ROOT")
        .env("YIDAM_INDEX_ACCESS_KEY_ID", "AKIDLOOPBACKTEST")
        .env("YIDAM_INDEX_SECRET_ACCESS_KEY", "loopback-test-secret")
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.code(),
    )
}

/// `--dry-run` alone: the plan is listed and nothing is written, and the index is not asked
/// after. A swap with `--create` would ask after it and write.
#[test]
fn a_dry_run_lists_and_writes_nothing_and_does_not_ask_after_the_index() {
    let (port, seen) = serve();
    let e = corpus(port);
    let (stdout, stderr, code) = push(&e.path(), &["--dry-run"]);
    assert_eq!(code, Some(0), "{stdout}\n{stderr}");
    assert!(stdout.contains("Nothing was written."), "{stdout}");

    let ops = seen.lock().unwrap().clone();
    assert!(ops.iter().any(|o| o == "ListVectors"), "{ops:?}");
    assert!(!ops.iter().any(|o| o == "PutVectors"), "{ops:?}");
    assert!(!ops.iter().any(|o| o == "GetIndex"), "{ops:?}");
}

/// `--create` alone: the index is asked after and made, and then the rows are written. A swap
/// with `--dry-run` would make it and write nothing.
#[test]
fn create_asks_after_the_index_makes_it_and_writes() {
    let (port, seen) = serve();
    let e = corpus(port);
    let (stdout, stderr, code) = push(&e.path(), &["--create"]);
    assert_eq!(code, Some(0), "{stdout}\n{stderr}");
    assert!(stdout.contains("created index loopback"), "{stdout}");
    assert!(stdout.contains("Pushed 1 row(s); deleted 0."), "{stdout}");

    let ops = seen.lock().unwrap().clone();
    let at = |name: &str| ops.iter().position(|o| o == name);
    assert!(at("GetIndex") < at("CreateIndex"), "{ops:?}");
    assert!(at("GetIndex").is_some(), "{ops:?}");
    assert!(at("CreateIndex") < at("PutVectors"), "{ops:?}");
}

/// A remote index holds this corpus's rows alone — the push above sends `corpus.arrow` and no
/// dependency's — so an anchored `query --across` against one is refused `anchor-across`,
/// naming the remote index and the dependency it could not enter, before anything is asked of
/// the service (#2348). Entering the dependency by keyword beside this corpus by meaning would
/// put two retrievals under one `degraded` flag.
///
/// Here rather than in a file of its own because this is where the loopback service lives:
/// the refusal is only worth pinning against a remote index that would otherwise answer.
#[test]
fn an_anchored_query_across_a_remote_index_is_refused_by_name() {
    let (port, seen) = serve();
    let e = corpus(port);
    let root = e.path();
    crate::common::lock_names(&root, &["upstream"]);
    let dep = root.join(".yidam/tonpa/upstream");
    std::fs::create_dir_all(dep.join("corpus/reach")).unwrap();
    std::fs::write(dep.join("manifest.yml"), "commit: \"abc1234\"\n").unwrap();
    // Its own ontology: a corpus with none narrows every step to no class, and so holds
    // nothing an anchor could enter.
    std::fs::write(dep.join("corpus/reach.ont.yml"), "class: reach\n").unwrap();
    std::fs::write(
        dep.join("corpus/reach/far.yml"),
        "class: reach\nlabel: Far reach\ndescription: A tailwater somewhere else.\n",
    )
    .unwrap();

    let query = |across: bool| {
        let mut cmd = yidam();
        cmd.args(["query", "--root"])
            .arg(&root)
            .args([r#"reach~"tailwater""#, "--format", "json"])
            .env_remove("YIDAM_ROOT")
            .env("YIDAM_INDEX_ACCESS_KEY_ID", "AKIDLOOPBACKTEST")
            .env("YIDAM_INDEX_SECRET_ACCESS_KEY", "loopback-test-secret");
        if across {
            cmd.arg("--across");
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        serde_json::from_str::<serde_json::Value>(&stdout)
            .unwrap_or_else(|e| panic!("{e}: {stdout}\n{}", String::from_utf8_lossy(&out.stderr)))
    };

    let refused = query(true);
    assert_eq!(refused["rejected"]["code"], "anchor-across", "{refused:#}");
    let message = refused["rejected"]["message"].as_str().unwrap();
    assert!(message.contains("[index.remote]"), "{message}");
    assert!(message.contains("`upstream`"), "{message}");
    assert!(
        seen.lock().unwrap().is_empty(),
        "the remote index was asked before the refusal: {:?}",
        seen.lock().unwrap()
    );

    // The same anchor, local, is not refused for spanning: the remote index holds this
    // corpus's rows. It goes on to the search, where this fixture's index records weights no
    // build carries — which is the search's own answer, and not this one.
    let local = query(false);
    assert_ne!(local["rejected"]["code"], "anchor-across", "{local:#}");
}
