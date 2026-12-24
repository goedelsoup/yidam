//! A report command reads, and `yidam regen` is the one writer (#2445).
//!
//! Every REGEN generator is also a command of its own: `yidam status`, `yidam corpus-index`,
//! `yidam gates` and the rest. Until #2445 each one rewrote its block wherever it was run, so
//! a person running `yidam status` to look at a repository changed it. Now a direct run prints
//! the report, writes nothing, and names each block it found stale on stderr with the `yidam
//! regen <block>` that refreshes it.
//!
//! **The roster is the library's**, not a list here: [`yidam::regen_generator_names`] is held
//! to the crate's own `update_file_regen` call sites, so a generator added later is run by
//! this gate without an edit to it. A generator whose entry point forgets to enter read mode
//! writes its block, and the first test fails naming it.

use crate::common::{self, run};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A block every whole-name generator answers for, with a placeholder no generator writes.
fn placeholders() -> String {
    let mut text = String::from("# fixture\n");
    for name in yidam::regen_generator_names() {
        // `count` and `signal` blocks carry an argument; the one below is `count`'s, and the
        // fixture has no computed signal to quote.
        if name == "count" || name == "signal" {
            continue;
        }
        let _ = write!(
            text,
            "\n<!-- REGEN: yidam {name}\n-->\n_placeholder_\n<!-- /REGEN -->\n"
        );
    }
    text
}

/// Every file a generator writes, relative to the repository.
///
/// Each one carries every block, because a generator finds its own tag and leaves the others:
/// that is cheaper than keeping a second table of which generator writes where, and a table
/// here would be the list `regen.rs` exists not to have twice.
const TARGETS: &[&str] = &[
    "README.md",
    "AGENTS.md",
    "PRACTICE.md",
    ".yidam/corpus/README.md",
    ".yidam/catalog/README.md",
    ".yidam/skills/README.md",
    ".yidam/decisions/README.md",
    ".agents/skills/README.md",
    "agents/README.md",
    "crates/README.md",
    "packages/README.md",
    "web/README.md",
];

/// The reports fixture, with a stale block for every generator at every target.
fn fixture() -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    common::copy_tree(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../sdks/parity/fixtures/reports/basic/repo"),
        src.path(),
    );
    let blocks = placeholders();
    for rel in TARGETS {
        let path = src.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &blocks).unwrap();
    }
    // A `count` block, mid-sentence, as RFC-0043 writes them.
    let readme = src.path().join("README.md");
    let mut text = std::fs::read_to_string(&readme).unwrap();
    text.push_str("\nThere are <!-- REGEN: yidam count concept -->0<!-- /REGEN --> concepts.\n");
    std::fs::write(&readme, text).unwrap();
    common::stage(src.path(), "genesis: every block stale")
}

/// The command line that runs a generator as itself: `index-status` is `index status` since #2453.
fn command_of(name: &str) -> Vec<&str> {
    match name.split_once('-') {
        Some((group @ ("index" | "catalog"), sub)) => vec![group, sub],
        _ => vec![name],
    }
}

fn snapshot(root: &Path) -> BTreeMap<&'static str, String> {
    TARGETS
        .iter()
        .map(|rel| (*rel, std::fs::read_to_string(root.join(rel)).unwrap()))
        .collect()
}

/// Every generator, run as itself, leaves every file as it found it.
#[test]
fn no_generator_writes_when_run_directly() {
    let tmp = fixture();
    let before = snapshot(tmp.path());
    let mut wrote = Vec::new();
    for name in yidam::regen_generator_names() {
        let r = run(tmp.path(), &command_of(name));
        assert_eq!(r.code, 0, "`yidam {name}` failed:\n{}", r.stderr);
        let after = snapshot(tmp.path());
        for (rel, text) in &after {
            if before[rel] != *text {
                wrote.push(format!("`yidam {name}` rewrote {rel}"));
            }
        }
        if after != before {
            // Put the fixture back so the next generator is judged on its own.
            for (rel, text) in &before {
                std::fs::write(tmp.path().join(rel), text).unwrap();
            }
        }
    }
    assert!(
        wrote.is_empty(),
        "a report command wrote a REGEN block; only `yidam regen` may:\n  {}",
        wrote.join("\n  ")
    );
}

/// A direct run says which block is stale and what refreshes it, on stderr.
///
/// Every generator but `signal` has a stale block in the fixture, so every one but `signal`
/// owes the line. stdout is the report's, so the line is not there.
#[test]
fn a_direct_run_names_its_stale_block_and_the_regen_that_refreshes_it() {
    let tmp = fixture();
    for name in yidam::regen_generator_names() {
        if name == "signal" {
            continue;
        }
        let r = run(tmp.path(), &command_of(name));
        let remedy = format!("`yidam regen {name}` refreshes it.");
        assert!(
            r.stderr.contains(&remedy),
            "`yidam {name}` did not name its stale block on stderr:\n{}",
            r.stderr
        );
        assert!(
            !r.stdout.contains(&remedy),
            "`yidam {name}` put the stale note on stdout"
        );
    }
}

/// `--format json` stays one document: the note goes to stderr, never into the report.
#[test]
fn a_json_report_stays_one_document() {
    let tmp = fixture();
    let r = run(tmp.path(), &["status", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    serde_json::from_str::<serde_json::Value>(&r.stdout).expect("`status --format json`");
}

/// `yidam regen <block>` writes that generator's blocks and no other's.
#[test]
fn regen_names_one_block_and_writes_only_it() {
    let tmp = fixture();
    let r = run(tmp.path(), &["regen", "status"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    let check = run(tmp.path(), &["regen", "status", "--check"]);
    assert_eq!(check.code, 0, "`status` is still stale:\n{}", check.stdout);

    let all = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(all.code, 1, "every other block was stale and still is");
    assert!(!all.stdout.contains("(status)"), "{}", all.stdout);
    assert!(all.stdout.contains("(corpus-index)"), "{}", all.stdout);
}

/// A name that is no generator is refused, with the list of the ones that are.
#[test]
fn regen_refuses_a_name_no_generator_has() {
    let tmp = fixture();
    let before = snapshot(tmp.path());
    let r = run(tmp.path(), &["regen", "statsu"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("`statsu` is not a REGEN generator"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("corpus-index"), "{}", r.stderr);
    assert_eq!(snapshot(tmp.path()), before, "a refused regen wrote");
}
