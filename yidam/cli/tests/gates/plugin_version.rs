//! The plugin's version moves when what it installs does.
//!
//! A plugin host compares versions, not files. Measured with Claude Code 2.1.346: with 0.5.1
//! installed and a changed plugin still calling itself 0.5.1, `claude plugin update` answers
//! "already at the latest version" and the new skill never arrives. `cli/v0.32.0`
//! shipped a changed launcher under 0.5.1, the number `cli/v0.31.0` had already used, and the
//! next change that forgot was a whole new skill. The README's instruction to bump it was the
//! only thing asking.
//!
//! So: if an installed file differs from the last `cli/v*` release, the version must be higher
//! than it was there. One bump covers every change until the next release.
//!
//! The release is the comparison because the release is what a Claude Code install gets: the
//! marketplace entry names a branch that only a release moves (#2602, `plugin_release_ref.rs`).
//! So each move of that branch that changes the plugin carries a higher version. Codex still
//! installs from the default branch, where two merges between releases can share a number.
//!
//! The other manifests are not read here. `codex_plugin.rs` and `antigravity_plugin.rs` hold
//! them, and the path in `codex.mcp.json`, to Claude Code's.

use std::path::Path;

use serde_json::Value;
use yidam::git::Git;

use crate::common::canonical_repo_root;

const PLUGIN: &str = "yidam/plugin";
const MANIFEST: &str = "yidam/plugin/.claude-plugin/plugin.json";

/// Whether a change to this file changes what an installed plugin does. The README and the
/// hooks module's own tests are copied along and never read.
fn is_installed_behaviour(path: &str) -> bool {
    path != "yidam/plugin/README.md" && !path.contains(".test.")
}

fn version(manifest: &str) -> (u64, u64, u64) {
    let doc: Value = serde_json::from_str(manifest).expect("the manifest is JSON");
    let text = doc["version"].as_str().expect("the manifest has a version");
    let parts: Vec<u64> = text
        .split('.')
        .map(|p| {
            p.parse()
                .unwrap_or_else(|_| panic!("{text} is not major.minor.patch"))
        })
        .collect();
    let [major, minor, patch] = parts[..] else {
        panic!("{text} is not major.minor.patch");
    };
    (major, minor, patch)
}

/// The changed files that need a higher version than the release had, or none if it has one.
fn unannounced(changed: &[String], released: (u64, u64, u64), now: (u64, u64, u64)) -> Vec<&str> {
    if now > released {
        return Vec::new();
    }
    changed
        .iter()
        .map(String::as_str)
        .filter(|p| is_installed_behaviour(p))
        .collect()
}

/// The last release: the nearest `cli/v*` tag this checkout can reach, or `None` in a released
/// crate, a shallow clone, or a fork without the tags. `surface_roster` compares with it too.
pub(crate) fn last_release(root: &Path) -> Option<String> {
    Git::new(root)
        .args(["describe", "--tags", "--abbrev=0", "--match", "cli/v*"])
        .try_run()
}

/// Skipped where there is no release to compare with: a released crate, a shallow clone, or a
/// fork without the tags. `ci (cli)` checks out with `fetch-depth: 0`, which brings them.
#[test]
fn a_changed_plugin_has_a_higher_version_than_the_last_release() {
    let root = canonical_repo_root();
    let Some(tag) = last_release(&root) else {
        ci_report::skipped(
            "run `git fetch --tags --unshallow` first: the plugin is compared with the last \
             `cli/v*` release, and no such tag is reachable here",
        );
        return;
    };

    // The working tree rather than HEAD, so an uncommitted edit is asked about too.
    let changed = Git::new(&root)
        .args(["diff", "--name-only", "--no-renames"])
        .rev(&tag)
        .paths([PLUGIN])
        .lines()
        .expect("the diff since a reachable tag is readable");
    let released = Git::new(&root)
        .arg("show")
        .rev(format!("{tag}:{MANIFEST}"))
        .run()
        .expect("the release carries the plugin's manifest");
    let now = std::fs::read_to_string(root.join(MANIFEST)).expect("the manifest is readable");

    let files = unannounced(&changed, version(&released), version(&now));
    assert!(
        files.is_empty(),
        "the plugin changed since {tag} and its version is not higher than it was there, so \
         nobody who has it installed will be given the change:\n  {}\n\nRaise `version` in \
         {MANIFEST}, `.antigravity-plugin/plugin.json` and `.codex-plugin/plugin.json`, and the \
         path in `codex.mcp.json`.",
        files.join("\n  ")
    );
}

#[test]
fn only_a_higher_version_answers_a_change() {
    let changed = ["yidam/plugin/scripts/serve.sh".to_string()];
    let released = (0, 5, 1);
    assert_eq!(unannounced(&changed, released, released), changed);
    assert_eq!(unannounced(&changed, released, (0, 5, 0)), changed);
    assert!(unannounced(&changed, released, (0, 5, 2)).is_empty());
    assert!(
        unannounced(&changed, (0, 9, 0), (0, 10, 0)).is_empty(),
        "compared as numbers"
    );
}

#[test]
fn a_file_no_session_reads_needs_no_version() {
    let changed = [
        "yidam/plugin/README.md".to_string(),
        "yidam/plugin/hooks/review.test.tsx".to_string(),
    ];
    assert!(unannounced(&changed, (0, 5, 1), (0, 5, 1)).is_empty());
}
