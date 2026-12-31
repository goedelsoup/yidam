//! `harness run` end to end, against stub CLIs.
//!
//! No test ran the command until #2841, and no scenario had been able to run for four months.
//! The stub stands in for the model: it records that it was called and writes one corpus file.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory holding an executable `claude`, and the file it appends to when called.
struct Stub {
    dir: tempfile::TempDir,
}

impl Stub {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let claude = dir.path().join("claude");
        std::fs::write(
            &claude,
            "#!/bin/sh\n\
             cat > \"$STUB_CALLS.prompt\"\n\
             echo called >> \"$STUB_CALLS\"\n\
             mkdir -p .yidam/corpus\n\
             echo 'id: first' > .yidam/corpus/first.yml\n\
             echo '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        Stub { dir }
    }

    fn calls(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("calls"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    fn run(&self, output: &Path) -> Output {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut path = vec![self.dir.path().to_owned()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .current_dir(&here)
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("STUB_CALLS", self.dir.path().join("calls"))
            .args(["run", "--scenario"])
            .arg(here.join("../../scenarios/causal-inference.md"))
            .arg("--output")
            .arg(output)
            .output()
            .unwrap()
    }
}

#[test]
fn a_run_on_this_checkout_reaches_the_agent_and_captures_what_it_wrote() {
    let stub = Stub::new();
    let results = tempfile::TempDir::new().unwrap();
    let output = results.path().join("out");

    let run = stub.run(&output);

    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(stub.calls(), 1);
    assert!(output.join(".yidam/corpus/first.yml").is_file());
    assert!(output.join("structural.json").is_file());
}

/// An earlier result, a `quality.json` included, is neither scored again nor written over.
#[test]
fn a_run_into_a_directory_that_is_not_empty_is_refused_and_changes_nothing() {
    let stub = Stub::new();
    let results = tempfile::TempDir::new().unwrap();
    let output = results.path().join("out");
    std::fs::create_dir(&output).unwrap();
    std::fs::write(output.join("quality.json"), "an earlier score").unwrap();

    let run = stub.run(&output);

    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(stderr.contains(output.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains("not empty"), "{stderr}");
    assert_eq!(stub.calls(), 0);
    let left: Vec<_> = std::fs::read_dir(&output)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["quality.json"]);
    assert_eq!(
        std::fs::read_to_string(output.join("quality.json")).unwrap(),
        "an earlier score"
    );
}

/// The control: an empty directory that already exists is not a used one.
#[test]
fn a_run_into_an_empty_directory_is_accepted() {
    let stub = Stub::new();
    let output = tempfile::TempDir::new().unwrap();

    let run = stub.run(output.path());

    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(stub.calls(), 1);
}

const CODEX: &[&str] = &["--runner", "codex", "--model", "requested"];
const BASELINE: &str = "../../results/causal-inference/claude-sonnet-4-6/2026-08-21";

fn command(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_harness"));
    cmd.env("CODEX_HOME", dir)
        .env(
            "PATH",
            std::env::join_paths([dir, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
        )
        .env("STUB_CALLS", dir.join("calls"))
        .args([
            "run",
            "--scenario",
            "../../scenarios/causal-inference.md",
            "--output",
        ])
        .arg(dir.join("out"));
    cmd
}

fn fixture(name: &str) -> Stub {
    let stub = Stub::new();
    let dir = stub.dir.path();
    std::fs::write(dir.join("auth.json"), "").unwrap();
    std::fs::copy(format!("tests/fixtures/{name}.jsonl"), dir.join("events")).unwrap();
    let path = dir.join("codex");
    std::fs::write(
        &path,
        r#"#!/bin/sh
set -eu
test -z "${STUB_CALLS:-}"
test "$HOME" = "$CODEX_HOME"
if [ "$1" = --version ]; then echo 'codex-cli fixture'; exit; fi
dir=$(dirname "$0")
test "$HOME" != "$dir"
test -L "$HOME/auth.json"
grep -q 'default_permissions = "bootstrap"' "$HOME/config.toml"
if [ "$1" = sandbox ]; then
    test ! -e "$dir/exposed"
    grep -q '":slash_tmp" = "deny"' "$HOME/config.toml"
    grep -Fq "TMPDIR = \"$TMPDIR\"" "$HOME/config.toml"
    test ! -e "$dir/missing-tool" || exit 15
    echo blocked
    exit
fi
test "$1" = exec
test "$2" = --json
echo "$@" > "$dir/args"
cat > "$dir/prompt"
mkdir -p .yidam/corpus
echo 'id: first' > .yidam/corpus/first.yml
cat "$dir/events"
"#,
    )
    .unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    stub
}

#[test]
fn codex_and_default_claude_share_the_prompt_capture_and_checks() {
    let stub = fixture("success");
    let dir = stub.dir.path();
    let run = command(dir).args(CODEX).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = dir.join("out");
    assert!(out.join(".yidam/corpus/first.yml").is_file());
    assert!(std::fs::read_to_string(dir.join("args"))
        .unwrap()
        .contains("--model requested"));
    let snap = yidam_harness::snapshot::load(&out).unwrap();
    let record = snap.run.unwrap();
    assert_eq!(record.runner, yidam_harness::Runner::Codex);
    assert_eq!(record.runner_version.as_deref(), Some("codex-cli fixture"));
    assert_eq!(record.usage.unwrap().input_tokens, Some(17042));

    let claude = dir.join("claude-out");
    assert!(stub.run(&claude).status.success());
    assert_eq!(
        std::fs::read(dir.join("calls.prompt")).unwrap(),
        std::fs::read(dir.join("prompt")).unwrap()
    );
    let old = yidam_harness::snapshot::load(&claude).unwrap();
    let record = old.run.unwrap();
    assert_eq!(record.runner, yidam_harness::Runner::Claude);
    assert_eq!(record.model_requested, "claude-sonnet-4-6");
    assert_eq!(record.turns_before_first_write, Some(0));
    assert_eq!(
        serde_json::to_value(old.structural).unwrap(),
        serde_json::to_value(snap.structural).unwrap()
    );
    let diff = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["diff", "--baseline"])
        .arg(claude)
        .arg("--candidate")
        .arg(out)
        .output()
        .unwrap();
    assert!(
        diff.status.success(),
        "{}",
        String::from_utf8_lossy(&diff.stderr)
    );
    assert!(String::from_utf8_lossy(&diff.stdout).contains("different runners (claude vs codex)"));
}

#[test]
fn codex_denial_warns_reader_and_claude_judge() {
    let stub = fixture("denial");
    let dir = stub.dir.path();
    std::fs::write(dir.join("claude"),format!("#!/bin/sh\nset -e\ntest \"$3\" = claude-opus-5\ncat > \"$(dirname \"$0\")/brief\"\ncat {BASELINE}/quality.json\n")).unwrap();
    let run = command(dir).args(CODEX).arg("--judge").output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("prevented from acting"));
    let brief = std::fs::read_to_string(dir.join("brief")).unwrap();
    assert!(brief.contains("prevented from acting"));
    assert!(brief.contains("command_execution, apply_patch"));
    assert!(dir.join("out/quality.json").exists());
}

#[test]
fn interruption_preserves_the_capture_without_buying_a_verdict() {
    let stub = fixture("interrupted");
    let dir = stub.dir.path();
    let run = command(dir).args(CODEX).arg("--judge").output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("interrupted"));
    let snap = yidam_harness::snapshot::load(&dir.join("out")).unwrap();
    assert!(snap.run.unwrap().interrupted());
    assert!(snap.quality.is_none());
    assert!(dir.join("out/.yidam/corpus/first.yml").exists());
}

#[test]
fn codex_requires_a_model_and_an_installed_cli() {
    let stub = Stub::new();
    let dir = stub.dir.path();
    let run = command(dir).args(["--runner", "codex"]).output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("--model"));
    let run = command(dir).args(CODEX).output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("codex --version"));
}

#[test]
fn an_unverified_sandbox_stops_before_exec() {
    let stub = fixture("success");
    let dir = stub.dir.path();
    std::fs::write(dir.join("exposed"), "").unwrap();
    let run = command(dir).args(CODEX).output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("sign-in isolation"));
    assert!(!dir.join("prompt").exists());
}

#[test]
fn a_missing_sandbox_tool_stops_before_exec() {
    let stub = fixture("success");
    let dir = stub.dir.path();
    std::fs::write(dir.join("missing-tool"), "").unwrap();
    let run = command(dir).args(CODEX).output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("yidam --version"));
    assert!(!dir.join("prompt").exists());
}

#[test]
fn judge_recognizes_an_interrupted_codex_stream_without_a_snapshot() {
    let stub = fixture("interrupted");
    let dir = stub.dir.path();
    std::fs::copy(dir.join("events"), dir.join("transcript.jsonl")).unwrap();
    for corrupt in [false, true] {
        if corrupt {
            std::fs::write(dir.join("structural.json"), "{").unwrap();
        }
        let run = Command::new(env!("CARGO_BIN_EXE_harness"))
            .env("PATH", dir)
            .args([
                "judge",
                "--scenario",
                "../../scenarios/causal-inference.md",
                "--result",
            ])
            .arg(dir)
            .output()
            .unwrap();
        assert!(!run.status.success());
        assert!(String::from_utf8_lossy(&run.stderr).contains("interrupted"));
    }
}

#[test]
fn owner_acceptance_preserves_evidence_and_diff_warns_on_either_side() {
    use yidam_harness::snapshot;
    let stub = fixture("success");
    let dir = stub.dir.path();
    let out = dir.join("out");
    let run = command(dir).args(CODEX).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let before = snapshot::load(&out).unwrap();
    assert!(before.validate_baseline_provenance().is_err());
    let accept = |owner: &str, reason: &str| {
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["accept-requested-model", "--result"])
            .arg(&out)
            .args(["--owner", owner, "--reason", reason])
            .output()
            .unwrap()
    };
    let file = out.join("structural.json");
    let original = std::fs::read(&file).unwrap();
    for (owner, reason) in [(" ", "sample"), ("owner", "   ")] {
        assert!(!accept(owner, reason).status.success());
        assert_eq!(std::fs::read(&file).unwrap(), original);
    }
    let accepted = accept("owner", "sample only");
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let after = snapshot::load(&out).unwrap();
    after.validate_baseline_provenance().unwrap();
    assert_eq!(after.run, before.run);
    assert!(after.run.unwrap().model_resolved.is_none());
    let decision = after.requested_model_acceptance.unwrap();
    assert_eq!(decision.owner, "owner");
    assert_eq!(decision.reason, "sample only");
    assert_eq!(decision.model_requested, "requested");
    assert_eq!(decision.runner_version, "codex-cli fixture");

    // A resolved control with the same verdicts keeps this a provenance-only diff.
    let control = dir.join("control");
    std::fs::create_dir(&control).unwrap();
    let mut resolved = before;
    resolved.run.as_mut().unwrap().model_resolved = Some("actual".into());
    snapshot::save(&control, &resolved).unwrap();
    for (base, candidate, side) in [(&out, &control, "baseline"), (&control, &out, "candidate")] {
        let diff = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["diff", "--baseline"])
            .arg(base)
            .arg("--candidate")
            .arg(candidate)
            .output()
            .unwrap();
        assert!(diff.status.success());
        let stdout = String::from_utf8_lossy(&diff.stdout);
        assert!(
            stdout.contains(&format!("{side} has an unverified model identity")),
            "{stdout}"
        );
        assert_eq!(stdout.matches("unverified model identity").count(), 1);
    }

    // Re-scoring updates the bands without dropping the owner's decision.
    std::fs::write(
        dir.join("claude"),
        format!("#!/bin/sh\ncat >/dev/null\ncat {BASELINE}/quality.json\n"),
    )
    .unwrap();
    let judge = Command::new(env!("CARGO_BIN_EXE_harness"))
        .env(
            "PATH",
            std::env::join_paths([dir, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
        )
        .args([
            "judge",
            "--scenario",
            "../../scenarios/causal-inference.md",
            "--result",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        judge.status.success(),
        "{}",
        String::from_utf8_lossy(&judge.stderr)
    );
    let scored = snapshot::load(&out).unwrap();
    assert!(scored.quality.is_some());
    assert_eq!(scored.requested_model_acceptance, Some(decision));
}
