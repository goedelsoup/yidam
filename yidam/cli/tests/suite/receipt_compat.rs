//! The released CLI and this one, each reading the other's receipts (#475, #991).
//!
//! `receipt::FORMAT_VERSION` 3 is not additive. It hashes the input state over JSON where format 2
//! hashed it over the YAML emitter's bytes, and the YAML library changed (#991), so no format-2
//! input state can be recomputed. The claims are about two binaries, and only one of them is this
//! crate, so this runs the other: the last release that wrote format 2.
//!
//! - **Upgrading.** A corpus the released CLI ran is read by this build as recorded under the old
//!   format: stale, and saying why, not "what it reads moved". One `run` re-records every receipt
//!   in format 3, even where the outputs are byte-identical, and after it every step is fresh and
//!   a second `run` commits nothing.
//! - **Downgrading.** The released CLI reads a format-3 receipt as stale and exits 0. It runs the
//!   step again and writes the receipt back in format 2, without what format 3 added.
//!
//! **Since #3281 this build does not do that to a later receipt.** The second bullet records what
//! releases up to 0.38.0 do, and cannot be taught not to. Rerunning was called the conservative
//! direction here, and the decision of 2026-12-30 reversed it: `run` stops, names the release to
//! install where the pin does, and leaves the receipt as it is. `capability_run.rs` holds that.
//!
//! `mise run receipt-compat` downloads the release for the host, checks it against the release's
//! `SHA256SUMS`, and hands it here as `YIDAM_PREVIOUS_BIN`; CI runs that task as its own job. The
//! test is `#[ignore]` so that `cargo test` on a laptop does not reach the network, and it
//! **fails** rather than skips when run without the binary: an ignored test that passed with
//! nothing to run would be the job going green having compared nothing.

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::git::out as git;
use common::Example;

fn previous() -> PathBuf {
    let bin = std::env::var_os("YIDAM_PREVIOUS_BIN").unwrap_or_else(|| {
        panic!(
            "YIDAM_PREVIOUS_BIN is not set. Run `mise run receipt-compat`, which downloads the \
             last released CLI and sets it; this test does not skip, because a compatibility \
             check that compared nothing would pass"
        )
    });
    let bin = PathBuf::from(bin);
    assert!(bin.is_file(), "{} is not a file", bin.display());
    bin
}

fn run(bin: &Path, root: &Path, args: &[&str]) -> (String, String, i32) {
    output(Command::new(bin), root, args)
}

fn output(mut command: Command, root: &Path, args: &[&str]) -> (String, String, i32) {
    let o = command.current_dir(root).args(args).output().unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

/// Every step's freshness, and the reasons, as `command` reports them on a dry run.
fn reasons(command: Command, root: &Path) -> Vec<(String, String, String)> {
    let (out, err, code) = output(command, root, &["run", "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
    v["steps"]
        .as_array()
        .expect("a plan")
        .iter()
        .map(|s| {
            (
                s["step"].as_str().unwrap().to_string(),
                s["freshness"].as_str().unwrap_or_default().to_string(),
                serde_json::to_string(s).unwrap(),
            )
        })
        .collect()
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"]).trim().to_string()
}

#[test]
#[ignore = "runs the released CLI: `mise run receipt-compat` downloads it"]
fn a_format_2_receipt_is_re_recorded_once_and_the_released_cli_reruns_a_format_3_one() {
    let prev = previous();
    let (version, _, code) = run(&prev, Path::new("."), &["--version"]);
    assert_eq!(code, 0);
    if let Ok(want) = std::env::var("YIDAM_PREVIOUS_VERSION") {
        // A tag or a bare version, as `scripts/receipt-compat.sh` takes it.
        let want = want.trim();
        let want = want.strip_prefix("cli/").unwrap_or(want);
        let want = want.strip_prefix('v').unwrap_or(want);
        assert!(
            version.contains(want),
            "YIDAM_PREVIOUS_BIN is {version:?}, not {want}"
        );
    }

    // The released CLI runs the corpus, and commits format-2 receipts.
    // Argv steps only: the released CLI may have no typed arm, whatever this build has (#2834).
    let e = Example::materialize_argv_only("streamflow");
    let root = e.path();
    let (out, err, code) = run(&prev, &root, &["run"]);
    assert_eq!(code, 0, "the released run failed:\n{out}{err}");
    let receipts: Vec<String> = git(
        &root,
        &["ls-tree", "-r", "--name-only", "HEAD", ".yidam/runs/"],
    )
    .lines()
    .map(str::to_string)
    .collect();
    assert!(
        !receipts.is_empty(),
        "the released run committed no receipt"
    );
    for path in &receipts {
        let text = git(&root, &["show", &format!("HEAD:{path}")]);
        assert!(
            text.starts_with("format_version: 2\n"),
            "{path} is not a format-2 receipt:\n{text}"
        );
    }

    // This build: stale, for the format, and not for moved inputs. A step that waits on another
    // is `unknown` on a dry run, since its input state does not exist until the first runs.
    let seen = reasons(common::yidam(), &root);
    assert!(!seen.is_empty());
    let mut stale = 0;
    for (step, freshness, row) in &seen {
        assert_ne!(freshness, "fresh", "`{step}`: {row}");
        if freshness == "stale" {
            stale += 1;
            assert!(
                row.contains("receipt format 2"),
                "`{step}` does not say why: {row}"
            );
        }
    }
    assert!(
        stale > 0,
        "no step was read as recorded under format 2: {seen:?}"
    );

    // One run re-records every receipt, and then the corpus is fresh and stays put.
    let before = head(&root);
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "this build's run failed:\n{out}{err}");
    assert_ne!(
        head(&root),
        before,
        "the re-recording run committed nothing"
    );
    for path in &receipts {
        let text = git(&root, &["show", &format!("HEAD:{path}")]);
        assert!(
            text.starts_with("format_version: 3\n"),
            "{path} was not re-recorded:\n{text}"
        );
    }
    for (step, freshness, row) in reasons(common::yidam(), &root) {
        assert_eq!(freshness, "fresh", "`{step}` after re-recording: {row}");
    }
    let settled = head(&root);
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        head(&root),
        settled,
        "a second run committed again:\n{out}{err}"
    );

    // The released CLI: a format-3 receipt is stale to it, and it says so with exit 0.
    git(
        &root,
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".yidam/",
        ],
    );
    let theirs = reasons(Command::new(&prev), &root);
    assert!(theirs.iter().any(|(_, f, _)| f == "stale"), "{theirs:?}");
    for (step, freshness, row) in &theirs {
        assert_ne!(freshness, "fresh", "the released CLI on `{step}`: {row}");
    }
}
