//! The template's two entry files state one bootstrap test (#2276).
//!
//! A fresh `yidam clone` is opened by an agent in some harness, and the harness decides which
//! file it reads first: Claude Code loads `.claude/CLAUDE.md`, every other harness reads
//! `AGENTS.md`. Only the first used to detect bootstrap mode, and it detected it with
//! `git log --oneline`, which in a fresh clone (unborn `HEAD`) prints a fatal error and exits
//! 128 rather than "returning no output".
//!
//! Both files now carry one block, word for word, between `BOOTSTRAP-DETECTION` markers. It is
//! repeated rather than imported because `@AGENTS.md` would load the template's whole
//! `AGENTS.md` (its prelude reading route included) onto the bootstrap path, where
//! `BOOTSTRAP.md` says to read nothing before the skill.
//!
//! The block keys on the pin (`provenance::MANIFEST`) alone, not on `.yidam/` too: bootstrap
//! writes `.yidam/decisions/` in step 2 and replaces both entry files only in step 3, so a
//! session that stops between them leaves `.yidam/` beside this block, and it must still route
//! to bootstrap. The skill's pre-flight tells that resume from a fresh start, and it counts
//! commits without `git log` for the same reason the block does.
//!
//! The block also quotes `yidam doctor`'s `repository` row, which is narrower: "not bootstrapped
//! yet" is `paths::is_unbootstrapped_clone` (the pin, no `.yidam/`, at most one commit), and
//! "bootstrapped but never committed" needs decision records and an unborn `HEAD`. The block
//! states those conditions, and both sources are read here, so it cannot keep quoting a phrase
//! or a condition the CLI has dropped. Phrases are matched in production code only, since
//! `doctor`'s own tests assert the same strings.

use std::path::PathBuf;

const FILES: [&str; 2] = ["AGENTS.md", ".claude/CLAUDE.md"];
const OPEN: &str = "<!-- BOOTSTRAP-DETECTION";
const CLOSE: &str = "<!-- /BOOTSTRAP-DETECTION -->";

fn read(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()))
}

fn block(file: &str) -> String {
    let text = read(file);
    assert_eq!(
        text.matches(OPEN).count(),
        1,
        "{file} must hold exactly one bootstrap-detection block"
    );
    let start = text.find(OPEN).unwrap_or_default();
    let end = text[start..]
        .find(CLOSE)
        .unwrap_or_else(|| panic!("{file}'s bootstrap-detection block is never closed"));
    text[start..start + end + CLOSE.len()].to_string()
}

#[test]
fn both_entry_files_state_the_same_bootstrap_test() {
    let [agents, claude] = FILES.map(block);
    assert_eq!(
        agents, claude,
        "AGENTS.md and .claude/CLAUDE.md state different bootstrap tests; an agent's harness \
         decides which one it reads, so they must hold the same block word for word"
    );
}

#[test]
fn the_bootstrap_test_is_the_clis_own() {
    let text = block(FILES[0]);
    for must in [
        "`.yidam.toml`",
        "`.yidam/`",
        "`BOOTSTRAP.md`",
        "`yidam/prelude/skills/bootstrap.md`",
        "seed material for the ontology dialogue",
        "until the genesis commit is written",
    ] {
        assert!(
            text.contains(must),
            "the bootstrap-detection block no longer names {must}"
        );
    }
    assert!(
        !text.contains("```"),
        "the bootstrap-detection block runs a command; the test is two paths at the root, \
         because `git log` exits 128 in the fresh clone it is meant to detect"
    );
    assert!(
        read("yidam/cli/src/provenance.rs")
            .contains(r#"pub const MANIFEST: &str = ".yidam.toml";"#),
        "the pin is no longer `.yidam.toml`; the bootstrap-detection block names the old file"
    );
    let paths = read("yidam/cli/src/paths.rs");
    for (must, what) in [
        (
            "crate::provenance::MANIFEST).is_file() || root.join(\".yidam\").is_dir()",
            "the pin and no `.yidam/`",
        ),
        ("is_ok_and(|n| n <= 1)", "at most one commit"),
    ] {
        assert!(
            paths.contains(must),
            "`is_unbootstrapped_clone` no longer asks for {what}; the bootstrap-detection block \
             states a condition the CLI does not"
        );
    }
    assert!(
        text.contains("at most one commit"),
        "the bootstrap-detection block no longer states doctor's commit-count condition"
    );
    let doctor_src = read("yidam/cli/src/cmd/doctor/mod.rs");
    let doctor = production(&doctor_src);
    let quoted: Vec<String> = text
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|q| q.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        quoted,
        ["not bootstrapped yet", "bootstrapped but never committed"],
        "the bootstrap-detection block quotes `yidam doctor`'s two repository states"
    );
    for phrase in &quoted {
        assert!(
            doctor.contains(phrase.as_str()),
            "`yidam doctor` no longer says {phrase:?} outside its tests"
        );
    }
}

#[test]
fn the_bootstrap_skill_counts_commits_without_git_log() {
    let skill = read("yidam/prelude/skills/bootstrap.md");
    let preflight = skill
        .split("## Pre-flight")
        .nth(1)
        .and_then(|s| s.split("\n## ").next())
        .expect("bootstrap.md has a Pre-flight section");
    assert!(
        !preflight.contains("git log"),
        "the bootstrap skill's pre-flight runs `git log`, which exits 128 in the fresh clone the \
         entry files route to it"
    );
    assert!(
        preflight.contains("git rev-list --count --all"),
        "the bootstrap skill's pre-flight no longer counts commits"
    );
    assert!(
        preflight.contains("No commits, `.yidam/` present"),
        "the bootstrap skill's pre-flight no longer resumes a session that stopped after step 2"
    );
}

/// `text` up to its first top-level `#[cfg(test)] mod`, so a phrase asserted only by a test is
/// not found. Test-only functions above it stay in, which errs toward finding the phrase.
fn production(text: &str) -> &str {
    text.find("\n#[cfg(test)]\nmod ")
        .map_or(text, |end| &text[..end])
}
