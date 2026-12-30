//! The addresses `review` knows an agent by are the ones the docs print, and every example
//! co-author line an agent is shown is one of them (RFC-0078 §8, #2923).
//!
//! `AGENT_ADDRESSES` in `src/cmd/review.rs` is the one copy in the code. Two things can drift from
//! it without a compiler noticing. The table in `docs/configuration.md` is what a reader checks a
//! co-author against. A `Co-Authored-By:` line written as an example in the prelude, the scaffold
//! or the plugin is what an agent copies, and one with an address the list lacks would be followed
//! and then not read. The conduct guideline's own rule names the trailer and shows no address, so
//! today the example is the plugin's; one added to the rule is held from the day it is written.

use std::collections::BTreeSet;

use regex::Regex;

use crate::common::{repo_root, tracked_under};

const SOURCE: &str = "yidam/cli/src/cmd/review.rs";
const DOC: &str = "docs/configuration.md";

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()))
}

/// The addresses the constant holds.
fn known() -> BTreeSet<String> {
    let text = read(SOURCE);
    let list = text
        .split_once("const AGENT_ADDRESSES: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map(|(list, _)| list)
        .unwrap_or_else(|| panic!("{SOURCE} has no AGENT_ADDRESSES this gate can read"));
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// The address of every co-author line in `text`, in any case of the key.
fn co_author_addresses(text: &str) -> Vec<String> {
    let line = Regex::new(r"(?i)co-authored-by:[^<\n]*<([^>\n]+)>").expect("valid regex");
    line.captures_iter(text).map(|c| c[1].to_string()).collect()
}

#[test]
fn the_docs_print_the_addresses_the_code_matches() {
    let doc = read(DOC);
    let section = doc
        .split_once("\n### Which co-authors are agents\n")
        .map(|(_, rest)| rest)
        .unwrap_or_else(|| panic!("{DOC} has no `### Which co-authors are agents` section"));
    let section = section.split("\n## ").next().unwrap_or(section);
    let row = Regex::new(r"(?m)^\| `([^`]+@[^`]+)` \|").expect("valid regex");
    let printed: BTreeSet<String> = row
        .captures_iter(section)
        .map(|c| c[1].to_string())
        .collect();
    assert!(!printed.is_empty(), "no address row was read from {DOC}");
    assert_eq!(
        printed,
        known(),
        "{DOC}'s table and AGENT_ADDRESSES in {SOURCE} differ"
    );
}

#[test]
fn every_co_author_line_an_agent_is_shown_is_one_review_reads() {
    let known = known();
    let mut shown = 0;
    let mut unread = Vec::new();
    for dir in ["yidam/prelude", "yidam/plugin", "sadhana"] {
        for rel in tracked_under(&repo_root(), dir) {
            // A file that is not text holds no example.
            let Ok(text) = std::fs::read_to_string(repo_root().join(&rel)) else {
                continue;
            };
            for address in co_author_addresses(&text) {
                shown += 1;
                if !known.contains(&address.to_ascii_lowercase()) {
                    unread.push(format!("{rel}: {address}"));
                }
            }
        }
    }
    assert!(shown > 0, "the scan found no example co-author line at all");
    assert!(
        unread.is_empty(),
        "an agent is shown a co-author line `review` would not read as an agent's. Add the \
         address to AGENT_ADDRESSES in {SOURCE} and to {DOC}: {unread:#?}"
    );
}

#[test]
fn the_scan_reads_a_co_author_line_in_any_case() {
    assert_eq!(
        co_author_addresses("a `co-authored-by: X <x@y.z>` line\nCo-Authored-By: <a@b>\nby: <c@d>"),
        ["x@y.z", "a@b"]
    );
}
