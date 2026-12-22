//! `docs/threat-model.md` and the fuzz targets name the same parsers (#2544).
//!
//! The document says which parsers read bytes another party wrote, and that each is fuzzed.
//! Nothing makes that true but five lists agreeing: the document's table, the functions in
//! `src/cmd/fuzz.rs`, the `[[bin]]` entries and target files `cargo fuzz` builds, and the seed
//! directories. A parser added to one and not the others is either a claim of testing that
//! does not happen or a target nobody runs.
//!
//! What this cannot see is a parser that is in none of them. A new surface that reads another
//! party's bytes has to be added to the document by whoever adds the surface.

use std::collections::BTreeSet;

use crate::common::repo_root;

const DOC: &str = "docs/threat-model.md";

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The last cell of each row of the table under `## Parsers`, which names the row's target.
fn documented() -> BTreeSet<String> {
    let text = read(DOC);
    let section = text
        .split("\n## ")
        .find(|s| s.starts_with("Parsers"))
        .unwrap_or_else(|| panic!("{DOC} has no `## Parsers` section"));
    section
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Parser "))
        .map(|l| {
            let cell = l.trim_end_matches('|').rsplit('|').next().unwrap().trim();
            cell.trim_matches('`').to_string()
        })
        .collect()
}

/// The names in `src/cmd/fuzz.rs`'s `TARGETS`, read from the source because the module is
/// compiled only for the fuzzers and the crate's own unit tests.
fn functions() -> BTreeSet<String> {
    let text = read("yidam/cli/src/cmd/fuzz.rs");
    let list = text
        .split_once("TARGETS: &[Target] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("src/cmd/fuzz.rs declares no `TARGETS`")
        .0;
    list.lines()
        .filter_map(|l| l.trim().strip_prefix("(\"")?.split_once('"'))
        .map(|(name, _)| name.to_string())
        .collect()
}

fn bins() -> BTreeSet<String> {
    let manifest: toml::Table = read("yidam/cli/fuzz/Cargo.toml").parse().unwrap();
    manifest["bin"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            let name = b["name"].as_str().unwrap();
            assert_eq!(
                b["path"].as_str(),
                Some(format!("fuzz_targets/{name}.rs").as_str())
            );
            name.to_string()
        })
        .collect()
}

fn entries(dir: &str) -> BTreeSet<String> {
    std::fs::read_dir(repo_root().join(dir))
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .map(|n| n.trim_end_matches(".rs").to_string())
        .collect()
}

#[test]
fn every_parser_the_threat_model_names_is_fuzzed() {
    let documented = documented();
    assert!(!documented.is_empty(), "{DOC}'s parser table is empty");
    assert_eq!(documented, functions(), "{DOC} against src/cmd/fuzz.rs");
    assert_eq!(documented, bins(), "{DOC} against fuzz/Cargo.toml");
    for dir in ["fuzz_targets", "seeds"] {
        let found = entries(&format!("yidam/cli/fuzz/{dir}"));
        assert_eq!(documented, found, "{DOC} against fuzz/{dir}/");
    }
}

/// Each target file calls the function of its own name, and not a neighbour's.
#[test]
fn each_target_calls_its_own_function() {
    for name in bins() {
        let text = read(&format!("yidam/cli/fuzz/fuzz_targets/{name}.rs"));
        assert!(
            text.contains(&format!("yidam::fuzz::{name}(data)")),
            "fuzz_targets/{name}.rs does not call `yidam::fuzz::{name}`"
        );
    }
}

#[test]
fn the_security_policy_links_the_threat_model() {
    assert!(read(".github/SECURITY.md").contains("(../docs/threat-model.md)"));
}
