//! `ci (lint)` installs its tools through `scripts/mise-install-lint-tools.sh`, which tries
//! up to three times (#1941).
//!
//! Three runs on 2026-12-01 failed in `mise run py-lint` because the `ruff` archive arrived
//! with the wrong checksum, a different one each time. The three lint tasks declare their
//! tools on the task, so nothing the job restores holds them and each task downloaded its own,
//! once, with no retry.
//!
//! The script runs here with `mise` replaced by a stand-in first on `PATH`. The stand-in
//! answers `tasks info <task> --json` from a file and fails `install` a set number of times.
//! Nothing is downloaded and the real `mise` is not run, so these tests pin what the script
//! does with each exit status of `mise install`, and cannot show what mise does with a
//! corrupt archive.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common;

fn script() -> PathBuf {
    common::repo_root().join("scripts/mise-install-lint-tools.sh")
}

fn write_exe(path: &Path, body: &str) {
    std::fs::write(path, body).expect("a stand-in writes");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("a stand-in is made executable");
}

/// What the stand-in `mise install` does, call by call.
enum Install {
    /// Fails this many times, then succeeds.
    FailsFirst(u32),
    Fails,
}

struct Outcome {
    ok: bool,
    output: String,
    /// The stand-in's `install` invocations, one per line, arguments after `install`.
    calls: Vec<String>,
    /// One line per call that found the archive the first attempt left in `downloads`.
    stale_seen: usize,
}

/// The three tasks' tools tables as `mise tasks info <task> --json` prints them.
fn tasks(ts: &str, py: &str, sh: &str) -> [(&'static str, String); 3] {
    let task = |tools: &str| format!("{{\"name\": \"t\", \"tools\": {tools}}}");
    [
        ("ts-typecheck", task(ts)),
        ("py-lint", task(py)),
        ("sh-lint", task(sh)),
    ]
}

fn default_tasks() -> [(&'static str, String); 3] {
    tasks(
        r#"{"npm:typescript": "6.0.3"}"#,
        r#"{"aqua:astral-sh/ruff": "0.17.5", "npm:pyright": "1.1.414"}"#,
        r#"{"aqua:koalaman/shellcheck": "0.11.0", "aqua:rhysd/actionlint": "1.7.12"}"#,
    )
}

fn run(install: &Install, tasks: &[(&str, String); 3]) -> Outcome {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let root = dir.path();
    let bin = root.join("bin");
    let stub = root.join("stub");
    let data = root.join("data");
    let downloads = data.join("downloads/aqua-astral-sh-ruff/0.17.5");
    for d in [&bin, &stub, &downloads] {
        std::fs::create_dir_all(d).expect("a scratch subdirectory");
    }
    let archive = downloads.join("ruff-x86_64-unknown-linux-gnu.tar.gz");
    std::fs::write(&archive, "a truncated download").expect("the stale archive");
    for (name, json) in tasks {
        std::fs::write(stub.join(format!("{name}.json")), json).expect("a task's json");
    }
    let fail_first = match install {
        Install::FailsFirst(n) => *n,
        Install::Fails => u32::MAX,
    };
    // A failed install leaves its archive behind, as a corrupt download does; the stand-in
    // notes each time it finds one before it fails.
    write_exe(
        &bin.join("mise"),
        &format!(
            "#!/bin/sh\n\
             case \"$1\" in\n\
               tasks) cat \"$STUB_DIR/$3.json\"; exit 0 ;;\n\
               install)\n\
                 shift\n\
                 echo \"$*\" >> \"$STUB_DIR/calls.log\"\n\
                 [ -f \"{archive}\" ] && echo stale >> \"$STUB_DIR/stale.log\"\n\
                 n=$(wc -l < \"$STUB_DIR/calls.log\")\n\
                 if [ \"$n\" -le {fail_first} ]; then\n\
                   mkdir -p \"{downloads}\"; echo bad > \"{archive}\"\n\
                   echo 'mise ERROR Failed to install aqua:astral-sh/ruff@0.17.5: Checksum mismatch' >&2\n\
                   exit 1\n\
                 fi\n\
                 exit 0 ;;\n\
             esac\n\
             exit 2\n",
            archive = archive.display(),
            downloads = downloads.display(),
        ),
    );

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("bash")
        .arg(script())
        .current_dir(root)
        .env("PATH", path)
        .env("MISE_DATA_DIR", &data)
        .env("YIDAM_LINT_INSTALL_PAUSE_SECS", "0")
        .env("STUB_DIR", &stub)
        .output()
        .expect("bash runs mise-install-lint-tools.sh");
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    let lines = |name: &str| -> Vec<String> {
        std::fs::read_to_string(stub.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    };
    Outcome {
        ok: out.status.success(),
        output,
        calls: lines("calls.log"),
        stale_seen: lines("stale.log").len(),
    }
}

const ALL_FIVE: &str = "npm:typescript@6.0.3 aqua:astral-sh/ruff@0.17.5 npm:pyright@1.1.414 \
                        aqua:koalaman/shellcheck@0.11.0 aqua:rhysd/actionlint@1.7.12";

/// A tool list read out of the tasks, and installed in one call.
#[test]
fn an_install_that_succeeds_at_once_runs_once() {
    let r = run(&Install::FailsFirst(0), &default_tasks());
    assert!(r.ok, "the first install succeeded: {}", r.output);
    assert_eq!(
        r.calls,
        [ALL_FIVE],
        "one install, naming the five tools the three tasks declare"
    );
}

/// The corrupt download of 2026-12-01: two attempts fail, the third succeeds.
#[test]
fn an_install_that_fails_twice_and_then_succeeds_passes_on_the_third_attempt() {
    let r = run(&Install::FailsFirst(2), &default_tasks());
    assert!(
        r.ok,
        "the third attempt would have succeeded, but the step failed: {:?}\n{}",
        r.calls, r.output
    );
    assert_eq!(r.calls.len(), 3, "three installs: {:?}", r.calls);
    assert!(
        r.calls.iter().all(|c| c == ALL_FIVE),
        "every attempt installs the same five tools: {:?}",
        r.calls
    );
}

/// All three attempts fail: the step fails after exactly three, and says which tools.
#[test]
fn an_install_that_always_fails_fails_the_step_after_three_attempts() {
    let r = run(&Install::Fails, &default_tasks());
    assert!(
        !r.ok,
        "every install failed and the step reported success: {:?}\n{}",
        r.calls, r.output
    );
    assert_eq!(r.calls.len(), 3, "exactly three installs: {:?}", r.calls);
    for tool in ALL_FIVE.split(' ') {
        assert!(
            r.output.contains("failed 3 times for:") && r.output.contains(tool),
            "the failure must say how many attempts and name {tool}: {}",
            r.output
        );
    }
}

/// A retry that finds the first attempt's archive in `downloads` is not a second download, if
/// mise keeps it and checks it again. Each further attempt starts with the directory empty.
#[test]
fn a_further_attempt_starts_without_the_archive_the_last_one_left() {
    let r = run(&Install::FailsFirst(2), &default_tasks());
    assert!(r.ok, "{:?}\n{}", r.calls, r.output);
    assert_eq!(
        r.stale_seen, 1,
        "the archive is there for the first attempt, which the script does not touch, and \
         gone for the two that follow: {:?}\n{}",
        r.calls, r.output
    );
}

/// A tool in the object form is read by its `version`, and a tool another task adds to its
/// table is installed without an edit to the script or the workflow.
#[test]
fn the_versions_come_from_the_tasks_tables() {
    let t = tasks(
        r#"{"npm:typescript": "7.0.0"}"#,
        r#"{"aqua:astral-sh/ruff": {"version": "0.18.0", "bin_path": "x"}}"#,
        "{}",
    );
    let r = run(&Install::FailsFirst(0), &t);
    assert!(r.ok, "{}", r.output);
    assert_eq!(
        r.calls,
        ["npm:typescript@7.0.0 aqua:astral-sh/ruff@0.18.0"],
        "the pins are read from the tasks, not written in the script"
    );
}

/// Tasks that name no tools leave nothing to retry, and that is a failure, not a pass.
#[test]
fn tasks_that_name_no_tools_fail_without_installing() {
    let r = run(&Install::FailsFirst(0), &tasks("{}", "{}", "{}"));
    assert!(
        !r.ok,
        "nothing to install must not read as success: {}",
        r.output
    );
    assert!(
        r.calls.is_empty(),
        "no install was attempted: {:?}",
        r.calls
    );
    assert!(
        r.output.contains("no tools found"),
        "the failure must say why, not stop on an unbound array: {}",
        r.output
    );
}

/// The step is in the `lint` job, after the mise setup and before the first task, and it
/// runs the script this file tests.
#[test]
fn the_lint_job_installs_before_its_first_task() {
    let text = std::fs::read_to_string(common::repo_root().join(".github/workflows/ci.yml"))
        .expect("ci.yml reads");
    let doc: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text).expect("ci.yml parses");
    let steps = doc["jobs"]["lint"]["steps"]
        .as_sequence()
        .expect("the lint job has steps");
    let position = |pred: &dyn Fn(&yidam_core::yaml::Value) -> bool| steps.iter().position(pred);
    let uses_mise = position(&|s| {
        s["uses"]
            .as_str()
            .is_some_and(|u| u.starts_with("jdx/mise-action"))
    })
    .expect("the lint job sets up mise");
    let install = position(&|s| {
        s["run"]
            .as_str()
            .is_some_and(|r| r.trim() == "scripts/mise-install-lint-tools.sh")
    })
    .expect(
        "the lint job must run scripts/mise-install-lint-tools.sh: without it each lint task \
         downloads its own tools once, and a corrupt download fails the job (#1941)",
    );
    let first_task = position(&|s| {
        s["run"]
            .as_str()
            .is_some_and(|r| r.starts_with("mise run "))
    })
    .expect("the lint job runs its tasks");
    assert!(
        uses_mise < install && install < first_task,
        "the install step must come after the mise setup ({uses_mise}) and before the first \
         `mise run` ({first_task}); it is at {install}"
    );
}
