//! `yidam serve --mcp --http` with its stderr on a pipe that is open, full and not being read
//! (#2797). A write to it waits, where a write to the closed one in [`serve_http`] fails.
//!
//! No test here knows how much a pipe holds. [`Full`] writes to the server's own stderr until a
//! write waits, and goes on trying, so the pipe stays full until a test reads it. Every wait has
//! an end, because a server that stopped answers nothing and says nothing.
//!
//! [`serve_http`]: super::serve_http
#![cfg(feature = "serve-http")]

use crate::common;
use crate::serve_http::{fixture_repo, jwks_server, oauth_file, status_of};
use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// The longest any one wait here may be. A good server needs a small part of it.
const PATIENCE: Duration = Duration::from_secs(60);

/// A server that is killed when the test is done with it.
struct Serving(Child);

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Serving {
    fn start(repo: &Path, extra: &[&str], stderr: PipeWriter) -> Self {
        Self::start_with(repo, extra, None, stderr)
    }

    fn start_with(
        repo: &Path,
        extra: &[&str],
        env: Option<(&str, &str)>,
        stderr: PipeWriter,
    ) -> Self {
        let child = common::yidam()
            .env_remove(yidam::env::SERVE_TOKEN.name)
            .envs(env)
            .current_dir(repo)
            .args(["serve", "--mcp", "--http", "--port", "0"])
            .args(extra)
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .expect("the binary starts");
        Self(child)
    }

    /// How it ended, or a failed test if it is still running after [`PATIENCE`].
    fn ended(&mut self) -> ExitStatus {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the server never exited");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Keeps a pipe full, with blank lines, so that what the server says stays on lines of its own.
struct Full(Arc<AtomicBool>);

impl Full {
    /// Returns once a write has waited for half a second.
    fn keep(mut pipe: PipeWriter) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let written = Arc::new(AtomicU64::new(0));
        let (stopped, count) = (Arc::clone(&stop), Arc::clone(&written));
        std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) && pipe.write_all(b"\n").is_ok() {
                count.fetch_add(1, Ordering::Relaxed);
            }
        });
        let deadline = Instant::now() + PATIENCE;
        let mut before = 0;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = written.load(Ordering::Relaxed);
            if now == before && now > 0 {
                return Self(stop);
            }
            assert!(Instant::now() < deadline, "the pipe never filled");
            before = now;
        }
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Read lines until `last` says that one is the last, on a thread, so a line that never comes
/// fails the test. Blank lines are [`Full`]'s, and are left out.
fn read_until(
    mut stderr: BufReader<PipeReader>,
    mut last: impl FnMut(&str) -> bool + Send + 'static,
) -> (Vec<String>, BufReader<PipeReader>) {
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if stderr.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            lines.push(line.to_string());
            if last(line) {
                break;
            }
        }
        let _ = tell.send((lines, stderr));
    });
    told.recv_timeout(PATIENCE)
        .expect("the server never said the line this waits for")
}

/// Start a server and read its stderr to the end of what it says at startup.
fn announced(repo: &Path, extra: &[&str]) -> (Serving, String, BufReader<PipeReader>, PipeWriter) {
    announced_with(repo, extra, None)
}

fn announced_with(
    repo: &Path,
    extra: &[&str],
    env: Option<(&str, &str)>,
) -> (Serving, String, BufReader<PipeReader>, PipeWriter) {
    let (reader, writer) = std::io::pipe().unwrap();
    let server = Serving::start_with(repo, extra, env, writer.try_clone().unwrap());
    // The line after the address, and the last one before it is asked anything.
    let (said, stderr) = read_until(BufReader::new(reader), |line| {
        line.contains("no --allow-origin")
    });
    let address = said
        .iter()
        .find_map(|line| line.split_once(" on http://"))
        .and_then(|(_, rest)| rest.split('/').next())
        .unwrap_or_else(|| panic!("no address line: {said:?}"))
        .to_string();
    (server, address, stderr, writer)
}

fn connect(addr: &str) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&addr.parse().unwrap(), PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// Send these bytes on a connection of their own, and return what came back.
fn send(addr: &str, bytes: &str) -> std::io::Result<String> {
    let mut stream = connect(addr)?;
    stream.write_all(bytes.as_bytes())?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn healthy(addr: &str) {
    let ask = "GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
    let response = send(addr, ask).expect("/healthz answers while stderr is full");
    assert_eq!(status_of(&response), 200, "{response}");
}

/// The defect: a client that does not speak HTTP costs the server a line, and the line waited.
#[test]
fn a_full_stderr_stops_no_answer() {
    let repo = fixture_repo();
    let (_server, addr, stderr, writer) = announced(repo.path(), &[]);
    let full = Full::keep(writer);

    const NONSENSE: usize = 5;
    for _ in 0..NONSENSE {
        let _ = send(&addr, "nonsense\r\n\r\n");
        healthy(&addr);
    }
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let response = send(
        &addr,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{list}",
            list.len()
        ),
    )
    .expect("/mcp answers while stderr is full");
    assert_eq!(status_of(&response), 200, "{response}");

    // They were kept, since they fitted, and they arrive once somebody reads.
    drop(full);
    let mut heard = 0;
    let (said, _) = read_until(stderr, move |line| {
        heard += usize::from(line.starts_with("connection error: "));
        heard == NONSENSE
    });
    assert_eq!(said.len(), NONSENSE, "{said:?}");
}

/// How many lines a notice says were dropped, or `None` for any other line.
fn dropped(line: &str) -> Option<usize> {
    let (count, _) = line
        .strip_prefix("yidam: ")?
        .split_once(" line(s) were dropped here")?;
    count.parse().ok()
}

/// A caller with a bad token gets its 401 however many came before it, and once stderr is read
/// again every refusal is accounted for: said, or counted as dropped.
#[test]
fn a_flood_of_refused_tokens_is_answered_and_every_dropped_line_is_counted() {
    let repo = fixture_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = oauth_file(conf.path(), &jwks_server());
    let (_server, addr, stderr, writer) =
        announced(repo.path(), &["--oauth", file.to_str().unwrap()]);
    let full = Full::keep(writer);

    // Several times what the server holds for a reader. One connection, so that the flood costs
    // the machine no ports.
    const REFUSED: usize = 6000;
    let mut stream = connect(&addr).unwrap();
    let mut answers = BufReader::new(stream.try_clone().unwrap());
    let mut refuse = move || {
        stream
            .write_all(
                b"POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer not-a-jws\r\n\
                  Content-Length: 2\r\n\r\n{}",
            )
            .unwrap();
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            let read = answers.read_line(&mut head);
            assert!(read.expect("a refusal is answered") > 0, "{head}");
        }
        assert_eq!(status_of(&head), 401, "{head}");
        let length = head
            .lines()
            .find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            })
            .expect("a length");
        let mut body = vec![0; length];
        answers.read_exact(&mut body).unwrap();
    };
    for _ in 0..REFUSED {
        refuse();
    }
    healthy(&addr);

    drop(full);
    let mut accounted = 0;
    let (said, stderr) = read_until(stderr, move |line| {
        accounted += dropped(line).unwrap_or(1);
        accounted >= REFUSED
    });
    let notices: Vec<usize> = said.iter().filter_map(|l| dropped(l)).collect();
    let refusals = said
        .iter()
        .filter(|l| l.starts_with("oauth: refused"))
        .count();
    assert_eq!(
        refusals + notices.len(),
        said.len(),
        "something else was said"
    );
    assert_eq!(refusals + notices.iter().sum::<usize>(), REFUSED);
    assert_eq!(notices.len(), 1, "one gap, said once: {notices:?}");
    assert!(
        dropped(said.last().unwrap()).is_some(),
        "said where they are missing"
    );

    // And then it is an ordinary stderr again.
    refuse();
    let (said, _) = read_until(stderr, |_| true);
    assert!(said[0].starts_with("oauth: refused"), "{said:?}");
}

/// The fixture corpus, pinning a binary that is not the one these tests run.
fn shadowed_repo() -> tempfile::TempDir {
    let repo = fixture_repo();
    std::fs::create_dir_all(repo.path().join(".yidam/bin")).unwrap();
    let pin = format!(".yidam/bin/yidam{}", std::env::consts::EXE_SUFFIX);
    std::fs::write(repo.path().join(pin), "another binary").unwrap();
    repo
}

/// The status of a request that a tokenless server answers and one with a token may refuse, or
/// `None` if nobody answered it.
fn listed(addr: &str, token: &str) -> Option<u16> {
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let ask = format!(
        "POST /mcp HTTP/1.1\r\nHost: x\r\nConnection: close\r\nAuthorization: Bearer {token}\r\n\
         Content-Length: {}\r\n\r\n{list}",
        list.len()
    );
    let response = send(addr, &ask).ok()?;
    (!response.is_empty()).then(|| status_of(&response))
}

/// Start a server where another binary is pinned, with this for its stderr, and ask if it is up.
///
/// `main` warns of the pin before the command runs. The port is chosen here, since nobody can
/// read which one the server chose. Another process can take it in between (#2914), and then the
/// server ends with 2 and is given another. The token is this server's own, so an answer that
/// depends on it came from no other.
fn starts_with_its_pin_shadowed(stderr: PipeWriter) {
    let repo = shadowed_repo();
    let conf = tempfile::TempDir::new().unwrap();
    let file = conf.path().join("token");
    const TRIES: usize = 5;
    for attempt in 1..=TRIES {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = free.local_addr().unwrap();
        drop(free);
        let token = format!("only-{}-{}", addr.port(), std::process::id());
        std::fs::write(&file, &token).unwrap();
        let mut server = Serving(
            common::yidam()
                .env_remove(yidam::env::SERVE_TOKEN.name)
                .current_dir(repo.path())
                .args(["serve", "--mcp", "--http", "--port"])
                .arg(addr.port().to_string())
                .arg("--token-file")
                .arg(&file)
                .stdout(Stdio::null())
                .stderr(stderr.try_clone().unwrap())
                .spawn()
                .expect("the binary starts"),
        );
        let addr = addr.to_string();
        let deadline = Instant::now() + PATIENCE;
        let ended = loop {
            if listed(&addr, &token) == Some(200) && listed(&addr, "another") == Some(401) {
                healthy(&addr);
                return;
            }
            if let Some(status) = server.0.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "the server never started");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(ended.code(), Some(2), "the server ended");
        eprintln!("attempt {attempt} of {TRIES}: port {addr} was taken");
    }
    panic!("the server ended with 2 on each of {TRIES} ports");
}

/// The pipe the last server filled, which a supervisor hands to the next one (#2859).
#[test]
fn a_shadowed_pin_keeps_no_server_from_starting_while_stderr_is_full() {
    let (reader, writer) = std::io::pipe().unwrap();
    let _full = Full::keep(writer.try_clone().unwrap());
    starts_with_its_pin_shadowed(writer);
    drop(reader);
}

/// The queue drops the warning that cannot be written. [`closed_stderr`] has the other commands,
/// which have no queue.
///
/// [`closed_stderr`]: super::closed_stderr
#[test]
fn a_shadowed_pin_keeps_no_server_from_starting_when_nobody_can_read() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    starts_with_its_pin_shadowed(writer);
}

/// A start that is refused is over in the 2 seconds the last line waits, with the warning and the
/// reason both unread (#2859). The limit leaves the rest for a machine that is busy.
#[test]
fn a_shadowed_pin_keeps_no_refusal_from_ending_while_stderr_is_full() {
    let repo = shadowed_repo();
    let (reader, writer) = std::io::pipe().unwrap();
    let _full = Full::keep(writer.try_clone().unwrap());
    let started = Instant::now();
    let mut server = Serving::start(repo.path(), &["--bind", "nope"], writer);
    assert_eq!(server.ended().code(), Some(2));
    let took = started.elapsed();
    assert!(took < Duration::from_secs(20), "it took {took:?} to end");
    drop(reader);
}

/// And where somebody reads, the warning is heard, before anything the server says itself.
#[test]
fn a_shadowed_pin_is_the_first_thing_a_server_says() {
    let repo = shadowed_repo();
    let (reader, writer) = std::io::pipe().unwrap();
    let _server = Serving::start(repo.path(), &[], writer);
    let (said, _) = read_until(BufReader::new(reader), |l| l.starts_with("yidam: bound "));
    assert!(said[0].contains("a different one is answering"), "{said:?}");
}

/// A corpus that is served as far as the bind, and then does not load.
fn broken_repo() -> tempfile::TempDir {
    let repo = fixture_repo();
    let dir = repo.path().join(".yidam/tonpa");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tonpa.lock"), "[[package]\nname = \n").unwrap();
    repo
}

/// The line that says why the server ended is the last thing it does, so it has to be waited
/// for, with everything said before it.
#[test]
fn why_the_server_ended_is_heard_by_whoever_reads() {
    let repo = broken_repo();
    let (reader, writer) = std::io::pipe().unwrap();
    let mut server = Serving::start(repo.path(), &[], writer);
    // To the end of the pipe, which is when the server has exited.
    let (said, _) = read_until(BufReader::new(reader), |_| false);
    assert_eq!(server.ended().code(), Some(2), "{said:?}");
    let at = |what: &str| said.iter().position(|l| l.contains(what));
    let bound = at("yidam: bound ").unwrap_or_else(|| panic!("{said:?}"));
    let why = at("Error: ").unwrap_or_else(|| panic!("{said:?}"));
    assert!(bound < why, "{said:?}");
    assert!(
        said[why..].iter().any(|l| l.contains("tonpa.lock")),
        "{said:?}"
    );
}

/// The same end with nobody reading, on a pipe that was full before the server started. It
/// waits for a reader, twice and for 2 seconds each time: once with its port, and once with why
/// it ended. The limit leaves the rest for a machine that is busy.
#[test]
fn a_server_nobody_reads_still_ends() {
    let repo = broken_repo();
    let (reader, writer) = std::io::pipe().unwrap();
    let full = Full::keep(writer.try_clone().unwrap());
    let started = Instant::now();
    let mut server = Serving::start(repo.path(), &[], writer);
    assert_eq!(server.ended().code(), Some(2));
    let took = started.elapsed();
    assert!(took < Duration::from_secs(20), "it took {took:?} to end");
    drop(full);
    drop(reader);
}

/// And with nobody left to read, when every write fails.
#[test]
fn a_server_nobody_can_read_still_ends() {
    let repo = broken_repo();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut server = Serving::start(repo.path(), &[], writer);
    assert_eq!(server.ended().code(), Some(2));
}

/// ONNX Runtime is native code with a logger of its own, which wrote to stderr on the thread that
/// embeds a query (#2871). These serve a real index, built and searched with a real session.
#[cfg(feature = "vector-read")]
mod onnx_runtime {
    use super::*;

    /// Ask for one search, and check that the vector arm answered it.
    fn retrieve(addr: &str) {
        let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"retrieve","arguments":{"query":"a claim"}}}"#;
        let response = send(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{call}",
                call.len()
            ),
        )
        .expect("`retrieve` answers while stderr is full");
        assert_eq!(status_of(&response), 200, "{response}");
        assert!(response.contains(r#""degraded":false"#), "{response}");
    }

    #[test]
    fn what_it_logs_stops_no_answer() {
        let repo = indexed_repo();
        let verbose = Some(("ORT_LOG", "verbose"));
        let (_server, addr, stderr, writer) = announced_with(repo.path(), &[], verbose);
        let full = Full::keep(writer);
        retrieve(&addr);
        healthy(&addr);

        // It did log, and what it said comes out as lines of the server's own. Which comes first
        // is the platform's.
        drop(full);
        let (said, _) = read_until(stderr, |l| l.starts_with("onnxruntime: Verbose: "));
        assert!(said[0].starts_with("onnxruntime: "), "{said:?}");
    }

    /// Given a logger, `ort` asks ONNX Runtime for every line it has. The server still says only
    /// what `ORT_LOG` asks for.
    #[test]
    fn it_logs_nothing_unless_asked() {
        let repo = indexed_repo();
        let (_server, addr, stderr, _writer) = announced(repo.path(), &[]);
        retrieve(&addr);
        let _ = send(&addr, "nonsense\r\n\r\n");
        let (said, _) = read_until(stderr, |line| line.starts_with("connection error: "));
        assert_eq!(said.len(), 1, "{said:?}");
    }

    /// `ort` compares `ORT_LOG` exactly as it is set, so a space makes `verbose` a word it does
    /// not know. `yidam retrieve` leaves the variable to `ort`, and the server reads it itself
    /// (#2911): neither says a word more than the other does.
    #[test]
    fn it_reads_the_level_as_ort_does() {
        let repo = indexed_repo();
        let spaced = Some(("ORT_LOG", " verbose"));
        let ran = common::yidam()
            .envs(spaced)
            .current_dir(repo.path())
            .args(["retrieve", "a claim"])
            .output()
            .unwrap();
        let by_ort = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{by_ort}");
        assert!(!by_ort.contains("onnxruntime"), "{by_ort}");

        let (_server, addr, stderr, _writer) = announced_with(repo.path(), &[], spaced);
        retrieve(&addr);
        let _ = send(&addr, "nonsense\r\n\r\n");
        let (said, _) = read_until(stderr, |line| line.starts_with("connection error: "));
        assert_eq!(said.len(), 1, "{said:?}");
    }

    /// The fixture corpus with a vector index, made by [`tiny_model`] where the real model would
    /// be cached, so nothing is downloaded.
    fn indexed_repo() -> tempfile::TempDir {
        let repo = fixture_repo();
        let cached = repo
            .path()
            .join(".fastembed_cache/models--Xenova--all-MiniLM-L6-v2");
        let write = |file: &str, bytes: &[u8]| {
            let path = cached.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        write("refs/main", b"tiny");
        // The name is listed with two weights files, and which one it means is not this test's.
        for weights in ["model.onnx", "model_quantized.onnx"] {
            write(&format!("snapshots/tiny/onnx/{weights}"), &tiny_model());
        }
        write("snapshots/tiny/config.json", br#"{"pad_token_id":0}"#);
        write("snapshots/tiny/special_tokens_map.json", b"{}");
        write(
            "snapshots/tiny/tokenizer_config.json",
            br#"{"model_max_length":512,"pad_token":"[PAD]"}"#,
        );
        write(
            "snapshots/tiny/tokenizer.json",
            br#"{"version":"1.0","truncation":null,"padding":null,"added_tokens":[],
                "normalizer":null,"pre_tokenizer":{"type":"Whitespace"},"post_processor":null,
                "decoder":null,"model":{"type":"WordLevel","vocab":{"[PAD]":0,"[UNK]":1},
                "unk_token":"[UNK]"}}"#,
        );
        for args in [&["embed"][..], &["index", "build"]] {
            let ran = common::yidam()
                .current_dir(repo.path())
                .args(args)
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&ran.stderr);
            assert!(ran.status.success(), "yidam {args:?}: {stderr}");
        }
        repo
    }

    /// An ONNX model with the inputs and the output of the default one, in protobuf by hand. Each
    /// token's vector is its id, 384 times over.
    fn tiny_model() -> Vec<u8> {
        const FLOAT: u8 = 1;
        const INT64: u8 = 7;
        const WIDTH: u16 = 384;

        /// A field that holds a small number.
        fn number(field: u8, n: u8) -> Vec<u8> {
            tagged(field, 0, &[n])
        }
        /// A field that holds bytes: a string, or a message made of other fields.
        fn bytes(field: u8, content: &[u8]) -> Vec<u8> {
            tagged(
                field,
                2,
                &[varint(content.len()), content.to_vec()].concat(),
            )
        }
        fn tagged(field: u8, wire: usize, rest: &[u8]) -> Vec<u8> {
            [varint(usize::from(field) << 3 | wire), rest.to_vec()].concat()
        }
        fn varint(mut n: usize) -> Vec<u8> {
            let mut out = Vec::new();
            while n >= 0x80 {
                out.push(n as u8 | 0x80);
                n >>= 7;
            }
            out.push(n as u8);
            out
        }
        fn node(op: &str, inputs: &[&str], output: &str, attribute: &[u8]) -> Vec<u8> {
            let mut node: Vec<u8> = inputs.iter().flat_map(|i| bytes(1, i.as_bytes())).collect();
            node.extend(bytes(2, output.as_bytes()));
            node.extend(bytes(4, op.as_bytes()));
            if !attribute.is_empty() {
                node.extend(bytes(5, attribute));
            }
            bytes(1, &node)
        }
        /// A value of the graph, whose dimensions have names and no sizes.
        fn value(field: u8, name: &str, of: u8, dims: &[&str]) -> Vec<u8> {
            let shape: Vec<u8> = dims
                .iter()
                .flat_map(|d| bytes(1, &bytes(2, d.as_bytes())))
                .collect();
            let tensor = [number(1, of), bytes(2, &shape)].concat();
            let value = [bytes(1, name.as_bytes()), bytes(2, &bytes(1, &tensor))].concat();
            bytes(field, &value)
        }

        let to_float = [bytes(1, b"to"), number(3, FLOAT), number(20, 2)].concat();
        let last_axis = [bytes(1, b"axes"), number(8, 2), number(20, 7)].concat();
        let ones = [
            number(1, 1),
            tagged(1, 0, &varint(WIDTH.into())),
            number(2, FLOAT),
            bytes(8, b"ones"),
            bytes(9, &1f32.to_le_bytes().repeat(WIDTH.into())),
        ]
        .concat();
        let graph = [
            node("Cast", &["input_ids"], "ids", &to_float),
            node("Unsqueeze", &["ids"], "column", &last_axis),
            node("MatMul", &["column", "ones"], "last_hidden_state", &[]),
            bytes(2, b"tiny"),
            bytes(5, &ones),
            value(11, "input_ids", INT64, &["batch", "tokens"]),
            value(11, "attention_mask", INT64, &["batch", "tokens"]),
            value(
                12,
                "last_hidden_state",
                FLOAT,
                &["batch", "tokens", "width"],
            ),
        ]
        .concat();
        // IR version 6 and operator set 11, where `Unsqueeze` takes its axes as an attribute.
        [number(1, 6), bytes(7, &graph), bytes(8, &number(2, 11))].concat()
    }
}
