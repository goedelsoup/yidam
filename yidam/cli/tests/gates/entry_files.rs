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
//! The test the block states is the CLI's own: `paths::is_unbootstrapped_clone` asks for the
//! pin (`provenance::MANIFEST`) present and `.yidam/` absent, and `yidam doctor` reports that
//! state in its `repository` row. Those two sources are read here too, so the block cannot keep
//! naming a file or a phrase the CLI has stopped using.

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
    assert!(
        paths.contains("crate::provenance::MANIFEST).is_file() || root.join(\".yidam\").is_dir()"),
        "`is_unbootstrapped_clone` no longer asks for the pin and no `.yidam/`; the \
         bootstrap-detection block states a test the CLI does not"
    );
    let quoted = text
        .split("says the same: \"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .expect("the block quotes `yidam doctor`'s repository row");
    assert!(
        read("yidam/cli/src/cmd/doctor/mod.rs").contains(quoted),
        "`yidam doctor` no longer says {quoted:?} for an unbootstrapped clone"
    );
}
