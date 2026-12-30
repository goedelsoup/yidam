//! What a command does when nobody can read its stderr: what it would have done, less the line
//! (#2796).
//!
//! The read end of the pipe is closed before the process starts, so every write to it fails.
//! `eprintln!` panics on that, and the panic's 101 took the place of the answer or of the exit
//! code. [`serve_http`] and [`serve_unread_stderr`] have the same for `serve --http`.
//!
//! [`serve_http`]: super::serve_http
//! [`serve_unread_stderr`]: super::serve_unread_stderr

use crate::common::{self, Example};

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

/// The longest a process may take to end. Generous, because the suite runs under load.
const WAIT: Duration = Duration::from_secs(60);

/// Killed when the test is done with it, however that is.
struct Ending(Child);

impl Drop for Ending {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Run `yidam` in `dir` with stderr closed and this on stdin, and return its exit code and stdout.
fn unheard(dir: &Path, args: &[&str], stdin: &str) -> (Option<i32>, String) {
    let (reader, stderr) = std::io::pipe().unwrap();
    drop(reader);
    let mut child = common::yidam()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()
        .expect("the binary starts");
    let mut stdout = child.stdout.take().unwrap();
    // A process that has already ended cannot be written to. What it did is asserted on below.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let mut child = Ending(child);
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = stdout.read_to_end(&mut said);
        let _ = tell.send(said);
    });
    let said = told
        .recv_timeout(WAIT)
        .unwrap_or_else(|_| panic!("yidam {args:?} never ended"));
    // Its stdout is at an end, so it is ending too.
    let code = child.0.wait().unwrap().code();
    (code, String::from_utf8_lossy(&said).into_owned())
}

/// Pin a binary that is not the one under test, which `main` warns of before any command.
fn shadow_the_pin(repo: &Path) {
    let bin = repo.join(".yidam/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let name = format!("yidam{}", std::env::consts::EXE_SUFFIX);
    std::fs::write(bin.join(name), "another binary").unwrap();
}

/// Each stdio server, with what it is asked and what is in its answer.
fn stdio_servers() -> [([&'static str; 2], String, &'static str); 2] {
    let ping = r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
    let framed = |body: &str| format!("Content-Length: {}\r\n\r\n{body}", body.len());
    let session = [
        r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":8,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ];
    [
        (["serve", "--mcp"], format!("{ping}\n"), r#""id":7"#),
        (
            ["serve", "--lsp"],
            session.map(framed).concat(),
            r#""id":7"#,
        ),
    ]
}

#[test]
fn a_stdio_server_answers() {
    let example = Example::materialize("incidents");
    for shadowed in [false, true] {
        if shadowed {
            shadow_the_pin(&example.path());
        }
        for (args, asked, answer) in stdio_servers() {
            let (code, said) = unheard(&example.path(), &args, &asked);
            let which = format!("{args:?}, a shadowed pin: {shadowed}, said {said:?}");
            assert_eq!(code, Some(0), "{which}");
            assert!(said.contains(answer), "{which}");
            assert!(!said.contains(r#""error""#), "{which}");
        }
    }
}

/// Exit 2 is the code for a command that could not run, and a caller may read it with stderr
/// closed.
#[test]
fn a_command_that_could_not_run_exits_2() {
    let nowhere = tempfile::tempdir().unwrap();
    for args in [
        &["lint"][..],
        &["serve", "--mcp"],
        &["serve", "--lsp", "--mcp"],
        &["definitely-not-a-subcommand"],
        &["status", "--definitely-not-a-flag"],
    ] {
        let (code, said) = unheard(nowhere.path(), args, "");
        assert_eq!(code, Some(2), "yidam {args:?}: {said}");
    }
}

/// A command with no server in it, where the only line is the warning `main` gives first.
#[test]
fn a_shadowed_pin_stops_no_command() {
    let example = Example::materialize("incidents");
    let (_, as_usual) = unheard(&example.path(), &["status"], "");
    shadow_the_pin(&example.path());
    let (code, said) = unheard(&example.path(), &["status"], "");
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(said, as_usual);
    assert!(!said.is_empty());
}

/// The gate's verdict is its exit code. `lint` also gives it on stderr, in lines of its own
/// (#2944).
#[test]
fn lint_exits_with_its_verdict() {
    let example = Example::materialize("incidents");
    let entry = example.path().join(".yidam/catalog/broken.md");
    std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
    std::fs::write(
        entry,
        "---\nname: broken\nsummary: A source.\n---\n\nSee [it](./gone.md).\n",
    )
    .unwrap();
    for (args, owed) in [(&["lint"][..], 1), (&["lint", "--warn"], 0)] {
        let heard = common::run(&example.path(), args);
        assert_eq!(heard.code, owed, "yidam {args:?}: {}", heard.said());
        assert!(
            !heard.stderr.is_empty(),
            "yidam {args:?} says nothing there"
        );
        let (code, said) = unheard(&example.path(), args, "");
        assert_eq!(code, Some(owed), "yidam {args:?}: {said}");
        assert_eq!(said, heard.stdout, "yidam {args:?}");
    }
}

/// With no `--out` the pack is on stdout, and only the summary of it is on stderr (#2984).
#[test]
fn export_llms_exits_0_once_the_pack_is_out() {
    let example = Example::materialize("incidents");
    let args = ["export", "--format", "llms"];
    let heard = common::run(&example.path(), &args);
    assert_eq!(heard.code, 0, "{}", heard.said());
    assert!(
        heard.stderr.contains("llms.txt written"),
        "{}",
        heard.said()
    );
    let (code, said) = unheard(&example.path(), &args, "");
    assert_eq!(code, Some(0), "{said}");
    assert!(!said.is_empty());
    assert_eq!(unstamped(&said), unstamped(&heard.stdout));
}

/// The pack less its `# Generated:` line, which is the clock to the second and so may differ
/// between two runs.
fn unstamped(pack: &str) -> String {
    let (stamp, rest): (Vec<&str>, Vec<&str>) = pack
        .split_inclusive('\n')
        .partition(|line| line.starts_with("# Generated: "));
    assert_eq!(stamp.len(), 1, "{pack}");
    rest.concat()
}
