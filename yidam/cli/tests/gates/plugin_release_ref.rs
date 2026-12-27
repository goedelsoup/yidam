//! The Claude Code marketplace entry and the release name the same branch (#2602), and so does
//! the README's clone line for Antigravity (#2733).
//!
//! The marketplace file is read from the default branch. Its entry fetches the plugin at a
//! branch that `release.yml` moves to each `cli/v*` commit, so an installed plugin is the one
//! the last release shipped. The branch's name is therefore written twice, in JSON and in a
//! shell line, and nothing else compares them. Renaming one leaves every install on the last
//! commit the old branch saw, with every check green.
//!
//! What is not checked here: that the branch exists, and that it is at the latest release.
//! Those are facts about the remote, and `install-channels.yml` asks after each release.

use serde_json::Value;

use crate::common::canonical_repo_root;

const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
const RELEASE: &str = ".github/workflows/release.yml";
const PLUGIN_README: &str = "yidam/plugin/README.md";

fn read(rel: &str) -> String {
    std::fs::read_to_string(canonical_repo_root().join(rel))
        .unwrap_or_else(|e| panic!("{rel} is unreadable ({e})"))
}

/// The branches a script's `git push` lines write, with comments and messages left out.
fn pushed_branches(script: &str) -> Vec<String> {
    script
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.starts_with("echo ") && l.contains("git push"))
        .filter_map(|l| l.split_once(":refs/heads/"))
        .map(|(_, rest)| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || "-_./".contains(*c))
                .collect()
        })
        .collect()
}

#[test]
fn the_marketplace_entry_installs_from_the_branch_a_release_moves() {
    let manifest: Value = serde_json::from_str(&read(MARKETPLACE)).expect("the manifest is JSON");
    let entries = manifest["plugins"].as_array().expect("plugins");
    assert_eq!(entries.len(), 1, "{MARKETPLACE} lists one plugin");
    let source = &entries[0]["source"];
    assert_eq!(
        source["source"], "git-subdir",
        "a relative path installs the plugin from the default branch, ahead of any binary"
    );
    assert_eq!(
        source["url"], "https://github.com/goedelsoup/yidam.git",
        "Claude Code may clone the `owner/repo` shorthand over SSH, and an install from `/plugin` \
         then fails for a person with no GitHub SSH key"
    );
    assert_eq!(source["path"], "yidam/plugin");
    assert!(
        source.get("sha").is_none(),
        "`sha` wins over `ref`, so an entry that sets it never moves"
    );
    let named = source["ref"]
        .as_str()
        .expect("the entry names a ref; without one it is the default branch");

    let release: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&read(RELEASE)).expect("release.yml parses");
    let job = &release["jobs"]["plugin"];
    let steps = job["steps"]
        .as_sequence()
        .expect("release.yml has a `plugin` job with steps");
    let script: String = steps
        .iter()
        .filter_map(|s| s["run"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        pushed_branches(&script),
        [named],
        "{MARKETPLACE} installs from `{named}`, and this is what {RELEASE}'s `plugin` job pushes"
    );

    assert!(
        !script.contains("--force") && !script.contains("push -f") && !script.contains("\"+"),
        "a forced push would let an old release's re-run move the plugin back"
    );
    assert_eq!(
        steps[0]["with"]["fetch-depth"].as_u64(),
        Some(0),
        "a shallow clone cannot show the move is a fast-forward, so git refuses every push"
    );
    assert_eq!(
        job["needs"].as_str(),
        Some("publish"),
        "the plugin must not name a binary nobody can download yet"
    );
    assert_eq!(
        job["if"].as_str(),
        Some("startsWith(github.ref, 'refs/tags/cli/v')"),
        "a dispatched rehearsal must not move the branch"
    );
}

/// Antigravity has no ref to set, so the branch is in the line a person clones with (#2733).
#[test]
fn the_antigravity_clone_line_names_the_branch_the_entry_names() {
    let manifest: Value = serde_json::from_str(&read(MARKETPLACE)).expect("the manifest is JSON");
    let named = manifest["plugins"][0]["source"]["ref"]
        .as_str()
        .expect("the entry names a ref");

    let readme = read(PLUGIN_README);
    let clones: Vec<&str> = readme
        .lines()
        .skip_while(|l| *l != "## Antigravity")
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| l.starts_with("git clone "))
        .collect();
    assert_eq!(
        clones,
        [format!(
            "git clone --branch {named} https://github.com/goedelsoup/yidam"
        )],
        "the Antigravity section of {PLUGIN_README} installs from a clone of `{named}`"
    );
}

/// After a release, the check reads the ref from the manifest, so there is no third copy.
#[test]
fn the_channel_check_compares_the_manifests_ref_with_the_release() {
    let channels: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&read(".github/workflows/install-channels.yml"))
            .expect("install-channels.yml parses");
    let job = &channels["jobs"]["plugin-ref"];
    let script = job["steps"][0]["run"]
        .as_str()
        .expect("install-channels.yml has a `plugin-ref` job");
    for part in [
        MARKETPLACE,
        ".source.ref",
        "needs.released.outputs.tag",
        "[ \"$got\" = \"$want\" ]",
    ] {
        assert!(script.contains(part), "`plugin-ref` no longer has `{part}`");
    }
}

#[test]
fn only_a_real_push_names_a_branch() {
    let script = "# git push origin x:refs/heads/comment\n\
                  if ! git push origin \"$released:refs/heads/plugin-release\"; then\n\
                  echo \"git push origin $released:refs/heads/message\"\n";
    assert_eq!(pushed_branches(script), ["plugin-release"]);
}
