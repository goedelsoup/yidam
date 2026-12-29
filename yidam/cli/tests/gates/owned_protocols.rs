//! Each protocol this crate implements itself has a row in the threat model (#2700).
//!
//! The row names the file, its size, its fuzz target, the specification and what makes a person
//! read the code again. `docs/threat-model.md` holds the table, under
//! `## Protocols yidam implements`.
//!
//! A file is found by what its code uses: a cryptographic primitive, the HTTP server's types, or
//! the words of a wire format. Comments and tests are left out, because this crate's comments
//! name libraries and formats it decided against. [`SIGNALS`] is the list.
//!
//! What this cannot see is a protocol written with none of those. Whoever adds one adds a signal
//! here and a row there.

use std::collections::BTreeMap;

use crate::common::{repo_root, repo_walk};

const DOC: &str = "docs/threat-model.md";
const HEADING: &str = "Protocols yidam implements";
const SRC: &str = "yidam/cli/src";

/// What an implementation has in its code. One ending in `::` is a crate, and is matched only
/// where the path starts there: `rustls::crypto::ring::` is rustls's module and not `ring`.
const SIGNALS: &[&str] = &[
    "ring::",
    "hmac::",
    "ml_kem::",
    "aws_lc_rs::",
    "hyper::",
    "hyper_util::",
    "\"jsonrpc\"",
    "Content-Length:",
    "HTTP/1.1",
    "AWS4-HMAC-SHA256",
    "schema[\"type\"]",
];

/// Files that carry a signal and implement no protocol, with the reason.
const NOT_A_PROTOCOL: &[(&str, &str)] = &[
    (
        "cmd/record/key.rs",
        "keys a digest with HMAC for this repository's own record, and no other party reads it",
    ),
    (
        "cmd/serve/transport.rs",
        "lists the paths and statuses `cmd/serve/http.rs` answers with, and parses nothing",
    ),
    (
        "cmd/serve/announce.rs",
        "sends one fixed request to a server yidam announced, and looks for one header",
    ),
];

struct Row {
    file: String,
    lines: usize,
    target: String,
    specification: String,
    again: String,
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn rows() -> Vec<Row> {
    let text = read(DOC);
    let section = text
        .split("\n## ")
        .find(|s| s.starts_with(HEADING))
        .unwrap_or_else(|| panic!("{DOC} has no `## {HEADING}` section"));
    let table = section.lines().filter(|l| l.starts_with("| ")).skip(1);
    table
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [_, file, lines, target, specification, again] = cells[..] else {
                panic!("a row of {HEADING} has {} cells: {line}", cells.len());
            };
            let lines = lines.replace(',', "");
            Row {
                file: file.trim_matches('`').to_string(),
                lines: lines
                    .parse()
                    .unwrap_or_else(|e| panic!("`{lines}` is not a line count ({e}): {line}")),
                target: target.to_string(),
                specification: specification.to_string(),
                again: again.to_string(),
            }
        })
        .collect()
}

/// The lines above the file's first top-level test module.
fn above_the_tests(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let tests = lines.windows(2).position(|pair| {
        pair[0] == "#[cfg(test)]" && pair[1].contains("mod ") && pair[1].ends_with('{')
    });
    lines[..tests.unwrap_or(lines.len())].to_vec()
}

/// The signals in `text`'s code.
fn signals(text: &str) -> Vec<&'static str> {
    let starts_a_path = |line: &str, at: usize| {
        !line[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':')
    };
    let lines = above_the_tests(text);
    let code: Vec<&str> = lines
        .iter()
        .map(|line| line.split_once(" // ").map_or(*line, |(code, _)| code))
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect();
    let used = |signal: &str| {
        code.iter().any(|line| {
            line.match_indices(signal)
                .any(|(at, _)| !signal.ends_with("::") || starts_a_path(line, at))
        })
    };
    SIGNALS.iter().copied().filter(|s| used(s)).collect()
}

/// Every source file with a signal, by its path under [`SRC`].
fn implementing() -> BTreeMap<String, Vec<&'static str>> {
    let src = repo_root().join(SRC);
    let mut read = 0;
    let mut out = BTreeMap::new();
    for entry in repo_walk(&src) {
        let path = entry.path();
        let rel = path.strip_prefix(&src).unwrap().to_string_lossy();
        let rel = rel.replace('\\', "/");
        let is_test = rel.ends_with("/tests.rs") || rel.contains("/tests/");
        if !entry.file_type().is_file() || !rel.ends_with(".rs") || is_test {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{rel}: {e}"));
        read += 1;
        let found = signals(&text);
        if !found.is_empty() {
            out.insert(rel, found);
        }
    }
    assert!(read > 100, "the walk of {SRC} read {read} files");
    out
}

#[test]
fn every_file_that_implements_a_protocol_has_a_row() {
    let rows = rows();
    let mut found = implementing();
    let listed = rows.iter().map(|r| r.file.as_str());
    for file in listed.chain(NOT_A_PROTOCOL.iter().map(|(file, _)| *file)) {
        assert!(
            found.remove(file).is_some(),
            "{file} is listed twice, is gone, or no longer carries a signal. Remove it from \
             `## {HEADING}` in {DOC}, or from `NOT_A_PROTOCOL` here."
        );
    }
    assert!(
        found.is_empty(),
        "these files implement a protocol and have no row under `## {HEADING}` in {DOC}: \
         {found:#?}\n\nAdd a row that names the specification and what makes a person read the \
         code again. If it implements none, say why in `NOT_A_PROTOCOL`."
    );
}

/// A count is not held exactly, or every edit to these files would edit the page.
#[test]
fn a_row_is_written_again_when_its_file_moves_by_a_quarter() {
    for row in rows() {
        let now = above_the_tests(&read(&format!("{SRC}/{}", row.file))).len();
        assert!(
            now.abs_diff(row.lines) * 4 <= row.lines,
            "{} has {now} lines above its tests and {DOC} says {}. Read what changed against \
             the specification its row names, then write the new count.",
            row.file,
            row.lines
        );
    }
}

#[test]
fn a_row_names_a_target_or_an_issue_and_what_forces_a_reading() {
    let manifest: toml::Table = read("yidam/cli/Cargo.toml").parse().unwrap();
    for row in rows() {
        let file = &row.file;
        assert!(
            !row.specification.is_empty(),
            "{file} names no specification"
        );
        assert!(
            !row.again.is_empty(),
            "{file} names nothing that forces a reading"
        );
        // `split` on a backtick leaves what was quoted at the odd places.
        for name in row.again.split('`').skip(1).step_by(2) {
            assert!(
                name == "inputSchema" || manifest["dependencies"].get(name).is_some(),
                "{file} is read again after a bump of `{name}`, which the CLI does not depend on"
            );
        }
        match row.target.strip_prefix('`').and_then(|t| t.split_once('`')) {
            Some((target, _)) => {
                let path = format!("yidam/cli/fuzz/fuzz_targets/{target}.rs");
                assert!(repo_root().join(&path).is_file(), "{file} names {path}");
            }
            None => assert!(
                row.target.starts_with("none, [#") && row.target.contains("/issues/"),
                "{file} has no fuzz target and names no issue for one: {}",
                row.target
            ),
        }
    }
}

/// Code is a signal. A comment, a test and another crate's module of the same name are not.
#[test]
fn a_signal_is_read_from_code_and_not_from_prose() {
    for code in [
        "use ring::signature;",
        "    let x = ring::rand::SystemRandom::new();",
        "type H = Hmac<Sha256>; use hmac::Mac;",
        "json!({\"jsonrpc\": \"2.0\"})",
        "format!(\"Content-Length: {}\\r\\n\", n)",
    ] {
        assert_eq!(signals(code).len(), 1, "{code}");
    }
    for spared in [
        "//! `ring::signature` signed this until #412.",
        "    // hyper::Server was removed in 1.0.",
        "let a = 1; // was hmac::Mac",
        "rustls::crypto::ring::default_provider()",
        "use crate::spring::Coil;",
        "#[cfg(test)]\nmod tests {\n    use ring::rand;\n}",
        "#[cfg(test)]\npub(crate) mod tests {\n    use ring::rand;\n}",
    ] {
        assert!(signals(spared).is_empty(), "{spared}");
    }
}

/// The check exists, runs on a schedule and asks about the crate the manifest pins.
#[test]
fn the_exact_pin_of_ml_kem_is_compared_weekly() {
    let manifest: toml::Table = read("yidam/cli/Cargo.toml").parse().unwrap();
    let pin = manifest["dependencies"]["ml-kem"]["version"].as_str();
    assert!(pin.is_some_and(|v| v.starts_with('=')), "{pin:?}");

    let workflow = ".github/workflows/crate-pins.yml";
    let doc: yidam_core::yaml::Value = yidam_core::yaml::from_str(&read(workflow)).unwrap();
    let schedule = doc.get("on").and_then(|on| on.get("schedule"));
    assert!(schedule.is_some(), "{workflow} runs on no schedule");
    let steps = doc["jobs"]["ml-kem"]["steps"].as_sequence().unwrap();
    assert!(
        steps
            .iter()
            .filter_map(|s| s.get("run")?.as_str())
            .any(|run| run.contains("| scripts/crate-pin.sh ml-kem")),
        "{workflow} does not run scripts/crate-pin.sh over the index"
    );
}
