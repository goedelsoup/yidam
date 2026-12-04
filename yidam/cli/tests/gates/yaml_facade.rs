//! YAML is read and written through `yidam_core::yaml`, and one file names the library (#991).
//!
//! The parser under every `.ont.yml`, corpus node, receipt and frontmatter block sits on an
//! archived scanner, and `deny.toml` ignores its advisory until a date. Replacing it meant
//! 616 mentions in 107 files, because every call site named the library. They name
//! `yidam_core::yaml` now, and the library is named in `src/yaml/backend.rs` of that crate.
//! This gate holds that, so the replacement stays a change to one file.
//!
//! **What is held:**
//!
//! - no `.rs` under `yidam/cli` or `yidam/sdks/rust` writes a path into a YAML library,
//!   outside `yidam/sdks/rust/src/yaml/`;
//! - inside that directory, only `backend.rs`, `backend_saphyr.rs` and `tests.rs` do — the
//!   tests compare the facade against the library, which is the reason they may, and
//!   `backend_saphyr.rs` is the second backend that only tests build (change 3 of #991);
//! - `yidam/cli/Cargo.toml` declares no YAML library in any dependency table.
//!
//! **What is counted as naming one:** a line holding `<crate>::`, `use <crate>` or
//! `extern crate <crate>` for a crate in [`LIBRARIES`]. A code path, and not the bare word:
//! twenty comments say what `serde_yaml` does with `00060`, and they are right to.
//!
//! **What this does not hold:** `yidam/tests/harness` still declares the library for three
//! typed reads and has no `yidam-core` dependency; it moves when the parser does. A library
//! that is not in [`LIBRARIES`] is not seen, which is why `backend.rs` is required to match:
//! a backend under a new name fails here until the list knows it.

use std::path::{Path, PathBuf};

use crate::common;
use crate::common::repo_root;

/// The YAML libraries a call site could reach for: the one in use, the one it forked from,
/// and the one #991 names as its replacement.
///
/// Spelled in halves so this file is not a finding of its own scan.
const LIBRARIES: &[&str] = &[
    concat!("serde_", "yaml"),
    concat!("serde_", "yaml_ng"),
    concat!("serde_", "saphyr"),
];

/// The facade, relative to the repository root.
const FACADE: &str = "yidam/sdks/rust/src/yaml";

/// The files of the facade that may name a library.
///
/// `backend_saphyr.rs` is `#[cfg(test)]` and its crate is a dev-dependency, so the shipped
/// build still has one parser. It is here, and not behind a looser rule, so that a third file
/// naming a library fails this gate the way a call site does.
const MAY_NAME_IT: &[&str] = &["backend.rs", "backend_saphyr.rs", "tests.rs"];

/// The two crates whose YAML goes through the facade.
const CRATES: &[&str] = &["yidam/cli", "yidam/sdks/rust"];

/// Whether a line of Rust reaches into a YAML library.
fn names_a_library(line: &str) -> bool {
    LIBRARIES.iter().any(|library| {
        [
            format!("{library}::"),
            format!("use {library}"),
            format!("extern crate {library}"),
        ]
        .iter()
        .any(|path| {
            // One library's name begins another's, so each is matched as a whole
            // identifier and never as the front of a longer one.
            line.match_indices(path.as_str()).any(|(at, found)| {
                let end = at + found.len();
                let whole_before = !line[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
                let whole_after = path.ends_with("::")
                    || !line[end..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_');
                whole_before && whole_after
            })
        })
    })
}

/// `(repo-relative path, 1-based line)` of every line under `dir` that names a library, and
/// how many `.rs` files were read.
fn naming_lines(dir: &Path) -> (Vec<(PathBuf, usize)>, usize) {
    let root = repo_root();
    let mut found = Vec::new();
    let mut scanned = 0usize;
    for entry in common::repo_walk(dir) {
        let path = entry.path();
        if !entry.file_type().is_file() || path.extension() != Some("rs".as_ref()) {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(path).expect("source is readable");
        let rel = path.strip_prefix(&root).unwrap_or(path).to_path_buf();
        for (i, line) in text.lines().enumerate() {
            if names_a_library(line) {
                found.push((rel.clone(), i + 1));
            }
        }
    }
    (found, scanned)
}

fn listed(lines: &[(PathBuf, usize)]) -> String {
    lines
        .iter()
        .map(|(path, line)| format!("  {}:{line}", path.display()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn no_call_site_names_a_yaml_library() {
    let facade = Path::new(FACADE);
    let mut outside = Vec::new();
    let mut scanned = 0usize;
    for krate in CRATES {
        let (found, read) = naming_lines(&repo_root().join(krate));
        scanned += read;
        outside.extend(
            found
                .into_iter()
                .filter(|(path, _)| !path.starts_with(facade)),
        );
    }

    assert!(
        scanned > 300,
        "only {scanned} Rust files read under {CRATES:?}; the walk is looking at the wrong \
         tree and this assertion is vacuous"
    );
    assert!(
        outside.is_empty(),
        "these lines name a YAML library directly:\n{}\n\nRead and write YAML through \
         `yidam_core::yaml` (`crate::yaml` inside yidam-core). The library is named only in \
         `{FACADE}/backend.rs`, so that replacing it is a change to that file (#991).",
        listed(&outside)
    );
}

#[test]
fn inside_the_facade_only_the_backend_and_its_tests_name_the_library() {
    let (found, scanned) = naming_lines(&repo_root().join(FACADE));
    assert!(
        scanned >= MAY_NAME_IT.len(),
        "{FACADE} holds {scanned} Rust files"
    );

    let named_in = |file: &str| found.iter().any(|(path, _)| path.ends_with(file));
    for file in MAY_NAME_IT {
        assert!(
            named_in(file),
            "{FACADE}/{file} names no library in {LIBRARIES:?}. Either the backend is a crate \
             this gate has not been told about, and nothing above can see a call site that \
             uses it, or the file no longer needs its place in MAY_NAME_IT."
        );
    }

    let elsewhere: Vec<_> = found
        .iter()
        .filter(|(path, _)| !MAY_NAME_IT.iter().any(|file| path.ends_with(file)))
        .cloned()
        .collect();
    assert!(
        elsewhere.is_empty(),
        "these lines of the facade name the YAML library, and only {MAY_NAME_IT:?} may:\n{}",
        listed(&elsewhere)
    );
}

/// Every dependency a manifest declares, as `(table, key, package)`: the key it is written
/// under and the crate that key resolves to, which differ when `package =` renames it.
fn declared(manifest: &toml::Table) -> Vec<(String, String, String)> {
    fn of(table: &toml::Table, at: &str, into: &mut Vec<(String, String, String)>) {
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(deps) = table.get(kind).and_then(toml::Value::as_table) else {
                continue;
            };
            for (key, spec) in deps {
                let package = spec
                    .get("package")
                    .and_then(toml::Value::as_str)
                    .unwrap_or(key);
                into.push((format!("{at}{kind}"), key.clone(), package.to_string()));
            }
        }
    }

    let mut all = Vec::new();
    of(manifest, "", &mut all);
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for (target, table) in targets {
            if let Some(table) = table.as_table() {
                of(table, &format!("target.{target}."), &mut all);
            }
        }
    }
    all
}

/// The dependencies of a manifest that are a YAML library, by key or by `package =`.
fn yaml_libraries_in(manifest: &toml::Table) -> Vec<String> {
    let is_library = |name: &str| LIBRARIES.contains(&name.replace('-', "_").as_str());
    declared(manifest)
        .into_iter()
        .filter(|(_, key, package)| is_library(key) || is_library(package))
        .map(|(table, key, package)| format!("  [{table}] {key} (package {package})"))
        .collect()
}

fn manifest_of(krate: &str) -> toml::Table {
    let path = repo_root().join(krate).join("Cargo.toml");
    let text = std::fs::read_to_string(&path).expect("the manifest is readable");
    text.parse().expect("the manifest is TOML")
}

#[test]
fn the_cli_declares_no_yaml_library() {
    let cli = manifest_of("yidam/cli");
    assert!(
        declared(&cli).len() > 20,
        "the CLI manifest reads as {} dependencies; the tables are not where this looks",
        declared(&cli).len()
    );
    let found = yaml_libraries_in(&cli);
    assert!(
        found.is_empty(),
        "yidam/cli/Cargo.toml declares a YAML library:\n{}\n\nThe CLI reads and writes YAML \
         through `yidam_core::yaml`. A library declared here is one a call site can reach \
         without the facade (#991).",
        found.join("\n")
    );

    // The other half: the crate holding the facade does declare them, so the scan above is
    // looking for something that exists. One in `[dependencies]`, which is what ships, and
    // one in `[dev-dependencies]`, which only the tests of `backend_saphyr.rs` build. A
    // second under `[dependencies]` is a second parser in the shipped binary.
    let core = yaml_libraries_in(&manifest_of("yidam/sdks/rust"));
    let in_table = |table: &str| -> Vec<&String> {
        core.iter()
            .filter(|line| line.starts_with(&format!("  [{table}] ")))
            .collect()
    };
    assert_eq!(
        in_table("dependencies").len(),
        1,
        "yidam-core declares exactly the facade's backend, and declares it once: {core:?}"
    );
    assert_eq!(
        in_table("dev-dependencies").len(),
        1,
        "yidam-core declares exactly the test-only backend, and declares it once: {core:?}"
    );
    assert_eq!(core.len(), 2, "a YAML library in another table: {core:?}");
}

#[test]
fn a_code_path_is_a_finding_and_the_bare_word_is_not() {
    let old = LIBRARIES[0];
    let fork = LIBRARIES[1];

    for line in [
        format!("let v: {old}::Value = {old}::from_str(text)?;"),
        format!("use {old};"),
        format!("use {fork} as lib;"),
        format!("    use {old}::{{Mapping, Value}};"),
        format!("extern crate {fork};"),
        format!("/// See [`{fork}::Value`]."),
    ] {
        assert!(names_a_library(&line), "not seen: {line}");
    }

    for line in [
        format!("// `{old}` reads `00060` as text, so unquoting it would change the value."),
        format!("/// Hand-rolled rather than `{old}`, because the frontmatter is flat."),
        "let v: yidam_core::yaml::Value = yidam_core::yaml::from_str(text)?;".to_string(),
        "use crate::yaml::Value;".to_string(),
        format!("use my_{old}::Value;"),
        format!("let n = not_{old}::parse(text);"),
    ] {
        assert!(!names_a_library(&line), "wrongly seen: {line}");
    }
}

#[test]
fn a_renamed_dependency_is_found_under_either_name() {
    let fork = LIBRARIES[1].replace('_', "-");
    let renamed: toml::Table = format!(
        "[dependencies]\nserde = \"1\"\nyaml = {{ package = \"{fork}\", version = \"0.10\" }}\n\
         [dev-dependencies]\n{old} = \"0.9\"\n\
         [target.'cfg(unix)'.dependencies]\n{fork} = \"0.10\"\n",
        old = LIBRARIES[0],
    )
    .parse()
    .unwrap();
    assert_eq!(yaml_libraries_in(&renamed).len(), 3, "{renamed:?}");

    let clean: toml::Table = "[dependencies]\nserde = \"1\"\nserde_json = \"1\"\n"
        .parse()
        .unwrap();
    assert!(yaml_libraries_in(&clean).is_empty());
}
