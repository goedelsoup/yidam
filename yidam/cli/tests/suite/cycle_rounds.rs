//! `cycle --record`, `--since-last` and `--brief`, through the binary (#1443).
//!
//! The delta's own behaviour is held in `cmd/cycle/round/tests.rs`, against the library. What
//! only the CLI can get wrong is held here: the flags reach the functions, a record made by one
//! process is read by the next, and the two combinations that mean nothing are refused rather
//! than half-honoured.

use serde_json::Value;
use std::path::Path;
use std::process::Output;

use crate::common;

use common::git::{git, git_at, FIXTURE_DATE};

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let dir = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lonely.yml"), "class: concept\nlabel: Lonely\n").unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "t@t.co"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "establish: lonely"],
        FIXTURE_DATE,
    );
    tmp
}

fn cycle(root: &Path, args: &[&str]) -> Output {
    crate::common::yidam()
        .arg("cycle")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// One process records, the next compares, and the comparison is a delta — not the "no
/// record" sentence a lost write would produce.
#[test]
fn a_round_recorded_by_one_run_is_read_by_the_next() {
    let tmp = repo();
    let root = tmp.path();

    let first = json(&cycle(root, &["--since-last", "--format", "json"]));
    assert!(first.get("since_last").is_none());
    assert!(first["since_last_unread"]
        .as_str()
        .unwrap()
        .contains("no round is recorded"));

    json(&cycle(root, &["--record", "--format", "json"]));
    assert!(root.join(".yidam/loop/main.json").exists());

    std::fs::write(
        root.join(".yidam/corpus/concept/stray.yml"),
        "class: concept\nlabel: Stray\n",
    )
    .unwrap();
    let second = json(&cycle(root, &["--since-last", "--format", "json"]));
    assert!(second.get("since_last_unread").is_none(), "{second:#}");
    let arrived = second["since_last"]["findings"]["arrived"]
        .as_array()
        .unwrap();
    assert!(
        !arrived.is_empty()
            && arrived
                .iter()
                .all(|f| f["node"].as_str().unwrap().ends_with("stray.yml")),
        "{second:#}"
    );

    // And a plain run carries neither field: absent is "not asked".
    let plain = json(&cycle(root, &["--format", "json"]));
    assert!(plain.get("since_last").is_none() && plain.get("since_last_unread").is_none());
}

/// `--brief` is a text budget, and a JSON consumer asking for it would get the full report
/// while believing it was cut. Refused, saying so.
#[test]
fn a_brief_in_json_is_refused() {
    let tmp = repo();
    let out = cycle(tmp.path(), &["--brief", "--format", "json"]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--brief"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A budget with no brief to spend it on is a usage error, not silently ignored.
#[test]
fn a_budget_needs_a_brief() {
    let tmp = repo();
    let out = cycle(tmp.path(), &["--budget", "100"]);
    assert!(!out.status.success());

    let out = cycle(tmp.path(), &["--brief", "--budget", "100"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("yidam cycle --brief"), "{text}");
    assert!(text.len() / 4 <= 100, "{} tokens:\n{text}", text.len() / 4);
}

/// `--strict` reaches the exit code (#1629). The fixture's lone node is an orphan, so the
/// round is blocked: the same corpus exits zero without the flag and nonzero with it, which
/// is the only difference a dropped `--strict` would leave.
#[test]
fn strict_exits_nonzero_on_a_blocked_round_that_otherwise_exits_zero() {
    let tmp = repo();
    let plain = cycle(tmp.path(), &[]);
    assert!(
        plain.status.success(),
        "{}",
        String::from_utf8_lossy(&plain.stderr)
    );
    assert!(
        String::from_utf8_lossy(&plain.stdout).contains("blocked    yidam graph-check"),
        "the fixture has to be blocked for `--strict` to have anything to say:\n{}",
        String::from_utf8_lossy(&plain.stdout)
    );

    let strict = cycle(tmp.path(), &["--strict"]);
    assert_eq!(
        strict.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
}

/// `yidam hook --root` reads the corpus it names. `root_flag.rs` cannot hold this: a hook is
/// silent and exits zero on a directory holding no corpus, which is the one answer that test
/// tells a dropped flag by. So the proof is the write: run from a directory that is not a
/// corpus, the round record lands in the corpus named, and the brief is on stdout.
#[test]
fn a_hook_reads_the_corpus_its_root_names() {
    let tmp = repo();
    let root = tmp.path();
    let elsewhere = tempfile::TempDir::new().unwrap();

    let out = crate::common::yidam()
        .args(["hook", "session-start", "--root"])
        .arg(root)
        .current_dir(elsewhere.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("yidam cycle --brief"), "{text}");
    assert!(root.join(".yidam/loop/main.json").exists());
    assert!(!elsewhere.path().join(".yidam").exists());
}

/// `yidam hook <args>` from `dir` with `stdin` on its input; its stdout. Always exit 0.
fn hook(dir: &Path, args: &[&str], stdin: &str) -> String {
    use std::io::Write as _;
    let mut child = crate::common::yidam()
        .arg("hook")
        .args(args)
        .current_dir(dir)
        .env_remove("CLAUDE_PROJECT_DIR")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(stdin.as_bytes()).unwrap();
    drop(pipe);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "hook {args:?} on {stdin}");
    String::from_utf8(out.stdout).unwrap()
}

/// The command `--entry antigravity-hooks` writes, run as Antigravity runs it: `sh -c` in
/// `.agents/`. It reaches the corpus and the pinned binary from there, and answers `{}` when
/// that binary is missing or too old for `--harness` (#2554).
#[cfg(unix)]
#[test]
fn the_antigravity_hook_command_runs_from_inside_dot_agents() {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = repo();
    let root = tmp.path();
    let wrote = common::run(
        root,
        &["migrate", "scaffold", "--entry", "antigravity-hooks"],
    );
    assert_eq!(wrote.code, 0, "{}{}", wrote.stdout, wrote.stderr);
    let text = std::fs::read_to_string(root.join(".agents/hooks.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let command = file["yidam"]["SessionStart"][0]["command"]
        .as_str()
        .unwrap();

    // No `yidam` on `PATH`, so only the pin can answer.
    let run = || {
        let mut child = std::process::Command::new("sh")
            .args(["-c", command])
            .current_dir(root.join(".agents"))
            .env("PATH", "/usr/bin:/bin")
            .env_remove("YIDAM_ROOT")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let input = serde_json::json!({ "conversationId": "a", "cwd": "" }).to_string();
        // A command with no binary to run may exit before it reads.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{command}");
        String::from_utf8(out.stdout).unwrap()
    };

    assert_eq!(run(), "{}\n", "with no binary");

    let bin = root.join(".yidam/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let pin = bin.join("yidam");
    // What a release from before #2231 does with the flag: usage on stderr, exit 2.
    std::fs::write(&pin, "#!/bin/sh\necho 'unexpected argument' >&2\nexit 2\n").unwrap();
    std::fs::set_permissions(&pin, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(run(), "{}\n", "with an older binary");

    std::fs::remove_file(&pin).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_yidam"), &pin).unwrap();
    let out: Value = serde_json::from_str(&run()).unwrap();
    let brief = &out["injectSteps"][0]["systemMessage"]["systemMessage"];
    assert!(
        brief.as_str().unwrap().starts_with("yidam cycle --brief"),
        "{out}"
    );
}

/// Each harness gets its own format from the binary, malformed input included (#2231). An
/// Antigravity hook runs beside its `hooks.json`, so it is started somewhere else here.
#[test]
fn a_hook_answers_each_harness_in_its_own_format() {
    let tmp = repo();
    let root = tmp.path();
    let elsewhere = tempfile::TempDir::new().unwrap();
    let away = elsewhere.path();
    let input = |event: &str| {
        serde_json::json!({
            "conversationId": "a", "workspacePaths": [root], "cwd": "", "hookEventName": event,
        })
        .to_string()
    };
    let brief = |out: &str| {
        let v: Value = serde_json::from_str(out).unwrap();
        let step = &v["injectSteps"][0]["systemMessage"]["systemMessage"];
        step.as_str().unwrap_or_default().to_string()
    };
    let ag = ["--harness", "antigravity"];

    // Named by the flag, and recognised from the input without it.
    for flag in [&ag[..], &[]] {
        let args = [&["session-start"], flag].concat();
        let out = hook(away, &args, &input("SessionStart"));
        assert!(brief(&out).starts_with("yidam cycle --brief"), "{out}");
        let args = [&["stop"], flag].concat();
        assert_eq!(hook(away, &args, &input("Stop")), "{}\n");
    }

    for broken in ["", "{", "[]", "null", "\"x\"", "{\"cwd\":3}"] {
        // Outside a corpus, each harness gets its own silence.
        for event in ["session-start", "stop"] {
            assert_eq!(hook(away, &[event], broken), "", "{event} on {broken}");
            let args = [&[event], &ag[..]].concat();
            assert_eq!(hook(away, &args, broken), "{}\n", "{event} on {broken}");
        }
        // Inside one, the brief still arrives, in the format of the harness that was named.
        let out = hook(root, &["session-start"], broken);
        assert!(out.starts_with("yidam cycle --brief"), "{broken}: {out}");
        let out = hook(root, &["session-start", ag[0], ag[1]], broken);
        assert!(brief(&out).starts_with("yidam cycle --brief"), "{out}");
    }
}
