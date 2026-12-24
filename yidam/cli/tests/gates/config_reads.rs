//! `.yidam/config.toml` is resolved in one type, and built only where a command starts.
//!
//! `config::Config` is the one reader of the file and the one place a key's precedence is
//! decided (#2251). Each command builds one at its entry and passes it to its own helpers, so
//! a run sees one configuration and parses it once. Two things keep that true, and each is
//! checked here:
//!
//! - `Config::at(…)` only under `src/cmd/` and in `config.rs`. A library helper that builds
//!   its own is a second parse no caller can share, and a second place a later precedence
//!   layer has to reach. The helpers that still do are listed below, with why.
//! - `toml::from_str::<…YidamConfig>` only in `config.rs` and the listed files. A parse of
//!   the type anywhere else is a reader that skips `Config`, and so skips whatever precedence
//!   it applies.
//!
//! Each exception carries its count, so one more in a listed file fails as one anywhere else
//! does. Comments are skipped: several doc comments name these calls.

use std::path::PathBuf;

use crate::common;

/// Library helpers that build their own `Config`. `(file, how many, why)`.
const LIBRARY_BUILDS: &[(&str, usize, &str)] = &[
    (
        "kuten.rs",
        1,
        "`Registers::of_repo`, read leniently from about ten places across coupling, \
         capabilities, vocabulary and cohort, none of which holds a `Config`",
    ),
    (
        "projection.rs",
        1,
        "`projection::mode`, asked by authorship, model, status, lint and doctor before any \
         of them has a reason to hold a `Config`",
    ),
    (
        "public_base.rs",
        1,
        "`public_base::of_corpus`, asked where a `DomainModel` is loaded from a path, which is \
         where `projection::mode` is asked too",
    ),
];

/// Files that parse the config type from text themselves. `(file, how many, why)`.
const OWN_PARSES: &[(&str, usize, &str)] = &[
    (
        "cmd/doctor/config.rs",
        1,
        "the `config` check re-parses the text so its finding can name the line and the key",
    ),
    (
        "cmd/practice.rs",
        1,
        "a test: a historical config with a since-removed key fails today's type",
    ),
    (
        "projection.rs",
        1,
        "a test: today's type refuses the stray `[cluster]` key a fixture carries",
    ),
];

fn src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// `(file relative to src/, line number, the line's code)` for every Rust line under `src/`.
fn code_lines() -> Vec<(String, usize, String)> {
    let src = src();
    let mut out = Vec::new();
    for entry in common::repo_walk(&src) {
        let path = entry.path();
        if !entry.file_type().is_file() || path.extension() != Some("rs".as_ref()) {
            continue;
        }
        let rel = path
            .strip_prefix(&src)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(path).expect("source is readable");
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            out.push((rel.clone(), i + 1, code.to_string()));
        }
    }
    out
}

/// Every hit of `found` outside `config.rs`, `exempt` and `allowed`, and every listed file
/// whose count is not the one listed.
fn violations(
    found: fn(&str) -> bool,
    exempt: fn(&str) -> bool,
    allowed: &[(&str, usize, &str)],
) -> Vec<String> {
    let lines = code_lines();
    let hits: Vec<&(String, usize, String)> = lines
        .iter()
        .filter(|(file, _, code)| file != "config.rs" && !exempt(file) && found(code))
        .collect();
    let mut out: Vec<String> = hits
        .iter()
        .filter(|(file, _, _)| !allowed.iter().any(|(f, _, _)| f == file))
        .map(|(file, line, _)| format!("src/{file}:{line}"))
        .collect();
    for (file, count, why) in allowed {
        let seen = hits.iter().filter(|(f, _, _)| f == file).count();
        if seen != *count {
            out.push(format!(
                "src/{file}: {seen} where the exception lists {count} ({why})"
            ));
        }
    }
    out
}

#[test]
fn a_config_is_built_only_where_a_command_starts() {
    let found = violations(
        |code| code.contains("Config::at("),
        |file| file.starts_with("cmd/"),
        LIBRARY_BUILDS,
    );
    assert!(
        found.is_empty(),
        "these build a `config::Config` outside `src/cmd/`:\n  {}\n\
         Take a `&Config` from the caller instead, so the run parses the file once. If the \
         helper cannot reach one, list it in LIBRARY_BUILDS with the reason.",
        found.join("\n  ")
    );
}

#[test]
fn nothing_parses_the_config_type_around_config() {
    let found = violations(
        |code| code.contains("toml::from_str::<") && code.contains("YidamConfig>"),
        |_| false,
        OWN_PARSES,
    );
    assert!(
        found.is_empty(),
        "these parse `YidamConfig` from text without `config::Config`:\n  {}\n\
         Read it through `Config::at(root)`, which applies precedence; list a deliberate \
         exception in OWN_PARSES with the reason.",
        found.join("\n  ")
    );
}
