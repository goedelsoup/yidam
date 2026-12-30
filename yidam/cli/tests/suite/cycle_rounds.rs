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

/// #3280: a session ledger a later yidam wrote is not counted into, and the round is still
/// recorded.
#[test]
fn a_later_session_ledger_is_told_and_left_as_it_is() {
    let tmp = repo();
    let root = tmp.path();
    crate::intersect::pin_release(root, crate::intersect::LATER);
    let ledger = root.join(".yidam/loop/session.ledger");
    std::fs::create_dir_all(ledger.parent().unwrap()).unwrap();
    let later = r#"{"format":2,"started_at":0,"rounds":2,"budget":{"rounds":3}}"#;
    std::fs::write(&ledger, later).unwrap();

    let out = cycle(root, &["--record"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("this round was not counted"), "{text}");
    assert!(
        text.contains("in format 2, and this yidam reads format 1"),
        "{text}"
    );
    let install = format!("install {}", crate::intersect::LATER);
    assert!(text.contains(&install), "{text}");
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), later);
    assert!(root.join(".yidam/loop/main.json").exists());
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

    // A finding the last round had and this one does not has left.
    json(&cycle(root, &["--record", "--format", "json"]));
    std::fs::remove_file(root.join(".yidam/corpus/concept/stray.yml")).unwrap();
    let third = json(&cycle(root, &["--since-last", "--format", "json"]));
    assert_eq!(
        third["since_last"]["findings"]["left"],
        second["since_last"]["findings"]["arrived"]
    );

    common::assert_emits("cycle", [&first, &second, &third], &[]);
    common::assert_declared("cycle", [&first, &second, &third]);
    common::assert_field_printed("cycle", "since_last", [&second, &third], &[]);
    common::assert_field_printed("cycle", "since_last_unread", [&first], &[]);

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
        let mut child = common::cleared("sh")
            .args(["-c", command])
            .current_dir(root.join(".agents"))
            .env("PATH", "/usr/bin:/bin")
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
    common::install_pin(root);
    let out: Value = serde_json::from_str(&run()).unwrap();
    let brief = &out["injectSteps"][0]["systemMessage"]["systemMessage"];
    assert!(
        brief.as_str().unwrap().starts_with("yidam cycle --brief"),
        "{out}"
    );
}

/// The commands `--entry codex-hooks` writes, run as Codex runs them: in the session's working
/// directory, with the event on stdin and no `$CLAUDE_PROJECT_DIR`. The events are Codex's
/// documented ones, so this holds the Claude Code format to serving them (#2561).
#[cfg(unix)]
#[test]
fn the_codex_hook_commands_serve_a_codex_session() {
    use std::io::Write as _;

    let tmp = repo();
    let root = tmp.path();
    let wrote = common::run(root, &["migrate", "scaffold", "--entry", "codex-hooks"]);
    assert_eq!(wrote.code, 0, "{}{}", wrote.stdout, wrote.stderr);
    let text = std::fs::read_to_string(root.join(".codex/hooks.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let nested = root.join(".yidam/corpus/concept");

    // No `yidam` on `PATH`, so only the pin can answer.
    let run = |dir: &Path, event: &str, source: &str, rounds: Option<&str>| {
        let command = file["hooks"][event][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        let mut sh = common::cleared("sh");
        sh.args(["-c", command])
            .current_dir(dir)
            .env("PATH", "/usr/bin:/bin")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        if let Some(rounds) = rounds {
            sh.env("YIDAM_BUDGET_ROUNDS", rounds);
        }
        let mut child = sh.spawn().unwrap();
        let input = serde_json::json!({
            "session_id": "s", "transcript_path": null, "cwd": dir, "model": "m",
            "hook_event_name": event, "source": source, "stop_hook_active": source == "active",
        })
        .to_string();
        // A command with no binary to run may exit before it reads.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{command}");
        String::from_utf8(out.stdout).unwrap()
    };

    assert_eq!(run(root, "SessionStart", "startup", None), "", "no binary");
    assert_eq!(run(root, "Stop", "", None), "", "no binary");

    common::install_pin(root);
    let started = run(&nested, "SessionStart", "startup", Some("7"));
    assert!(started.starts_with("yidam cycle --brief"), "{started}");
    assert!(started.contains("7 round"), "{started}");
    // The session goes on after these, so its budget does too.
    for source in ["resume", "compact"] {
        let out = run(&nested, "SessionStart", source, None);
        assert!(out.contains("7 round"), "{source}: {out}");
    }

    assert_eq!(run(&nested, "Stop", "", None), "", "nothing moved");
    std::fs::write(nested.join("other.yml"), "class: concept\nlabel: Other\n").unwrap();
    git(root, &["add", ".yidam/corpus"]);
    git(root, &["commit", "-q", "-m", "establish: other"]);
    // Codex is already continuing from a stop hook: left for the next stop to tell.
    assert_eq!(run(&nested, "Stop", "active", None), "");
    let out: Value = serde_json::from_str(&run(&nested, "Stop", "", None)).unwrap();
    let message = out["systemMessage"].as_str().unwrap_or_default();
    assert!(message.starts_with("yidam: since the round"), "{out}");
    assert_eq!(out.as_object().unwrap().len(), 1, "{out}");

    // A release with no `hook` command: usage on stderr, exit 2, and the session hears nothing.
    let pin = root.join(".yidam/bin/yidam");
    std::fs::write(
        &pin,
        "#!/bin/sh\necho 'unrecognized subcommand' >&2\nexit 2\n",
    )
    .unwrap();
    for (event, source) in [("SessionStart", "startup"), ("Stop", "")] {
        assert_eq!(run(&nested, event, source, None), "", "older binary");
    }

    // A linked worktree on a detached HEAD, which is how Codex makes its own. It has its own
    // root and, untracked, no pin: silence, not a failure.
    let linked = tempfile::TempDir::new().unwrap();
    let other = linked.path().join("linked");
    let path = other.to_str().unwrap();
    git(root, &["worktree", "add", "-q", "--detach", path]);
    assert_eq!(run(&other, "SessionStart", "startup", None), "", "no pin");
    common::install_pin(&other);
    let deep = other.join(".yidam/corpus/concept");
    let out = run(&deep, "SessionStart", "startup", None);
    assert!(out.starts_with("yidam cycle --brief"), "{out}");
    assert!(other.join(".yidam/loop/HEAD.json").exists());
    std::fs::write(deep.join("third.yml"), "class: concept\nlabel: Third\n").unwrap();
    git(&other, &["add", ".yidam/corpus"]);
    git(&other, &["commit", "-q", "-m", "establish: third"]);
    let out: Value = serde_json::from_str(&run(&deep, "Stop", "", None)).unwrap();
    let message = out["systemMessage"].as_str().unwrap_or_default();
    assert!(message.starts_with("yidam: since the round"), "{out}");
    assert_eq!(run(&deep, "Stop", "", None), "", "told once");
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
