//! The process environment is read in one module, and snapshotted only at the edge.
//!
//! `src/env.rs` holds the registry of every variable the CLI reads and the one lookup over it
//! (#2240). A resolver takes that lookup as an argument (#2241), so a test hands it an
//! environment instead of setting the process's own, which every other test in the binary
//! shares. Three things keep that true, and each is checked here:
//!
//! - no `std::env::var`, `var_os`, `vars` or `vars_os` outside `env.rs`, since a read there
//!   is a variable the registry does not list and an empty-value rule of its own;
//! - `Env::process()` only under `src/cmd/` and in `main.rs`, where a command starts, since
//!   a snapshot taken in library code is a read no caller can replace;
//! - `env.named(…)`, the lookup by a name built at run time, only where a name is built:
//!   a credential family and a source pack's declared variables.
//!
//! Each exception is listed with its reason and its count, so one more read in a listed
//! file fails as a read anywhere else does. Comments are skipped, since several doc comments
//! name these functions to say what replaced them.

use std::path::{Path, PathBuf};

use crate::common;

/// Direct reads that stay. `(file, how many, why)`.
const DIRECT_READS: &[(&str, usize, &str)] = &[(
    "cmd/run/kit.rs",
    1,
    "a test reads `RUSTC`, cargo's own variable for the compiler it is running under",
)];

/// Snapshots outside `src/cmd/` and `main.rs` that stay. `(file, how many, why)`.
const LIBRARY_SNAPSHOTS: &[(&str, usize, &str)] = &[(
    "paths.rs",
    1,
    "`resolve_root` is a one-line shim over `resolve_root_in`, kept for its hundred callers",
)];

/// The files that look a variable up by a name built at run time.
const NAMED_LOOKUPS: &[&str] = &[
    "cmd/catalog/location.rs",
    "sources/draft.rs",
    "vault/creds.rs",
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
            out.push((rel.clone(), i + 1, code_of(line).to_string()));
        }
    }
    out
}

/// A line up to its `//` comment, if it has one. A `//` inside a string literal is code.
fn code_of(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'/' if !in_str && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Whether code calls one of the four `std::env` readers, however the module was imported:
/// `std::env::var(…)` and `env::var_os(…)` after a `use std::env` are the same read.
fn reads_directly(code: &str) -> bool {
    ["env::var(", "env::var_os(", "env::vars(", "env::vars_os("]
        .iter()
        .any(|call| code.contains(call))
}

fn snapshots(code: &str) -> bool {
    code.contains("Env::process(")
}

fn looks_up_by_name(code: &str) -> bool {
    code.contains("env.named(")
}

fn at_the_edge(file: &str) -> bool {
    file.starts_with("cmd/") || file == "main.rs"
}

/// Every hit of `found` outside `env.rs` and outside `allowed`, and every listed file whose
/// count is not the one listed.
fn violations(
    lines: &[(String, usize, String)],
    found: fn(&str) -> bool,
    exempt: fn(&str) -> bool,
    allowed: &[(&str, usize, &str)],
) -> Vec<String> {
    let hits: Vec<&(String, usize, String)> = lines
        .iter()
        .filter(|(file, _, code)| file != "env.rs" && !exempt(file) && found(code))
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
fn no_source_reads_the_process_environment_outside_the_registry() {
    let found = violations(&code_lines(), reads_directly, |_| false, DIRECT_READS);
    assert!(
        found.is_empty(),
        "these read the process environment directly:\n  {}\n\
         Add the variable to the registry in `src/env.rs` and read it from an `&Env` the \
         caller passes: `env.string(&env::NAME)`, `env.path(…)`, `env.secs(…)` or \
         `env.flag(…)`. A blank value is unset there, by one rule.",
        found.join("\n  ")
    );
}

#[test]
fn the_environment_is_snapshotted_only_where_a_command_starts() {
    let found = violations(&code_lines(), snapshots, at_the_edge, LIBRARY_SNAPSHOTS);
    assert!(
        found.is_empty(),
        "these call `Env::process()` in library code:\n  {}\n\
         Take `env: &Env` as a parameter and let the command under `src/cmd/` pass \
         `&Env::process()`, so a test can hand in its own.",
        found.join("\n  ")
    );
}

#[test]
fn a_variable_is_looked_up_by_a_built_name_only_where_one_is_built() {
    let mut found: Vec<String> = code_lines()
        .iter()
        .filter(|(file, _, code)| {
            file != "env.rs" && looks_up_by_name(code) && !NAMED_LOOKUPS.contains(&file.as_str())
        })
        .map(|(file, line, _)| format!("src/{file}:{line}"))
        .collect();
    for file in NAMED_LOOKUPS {
        let text = std::fs::read_to_string(src().join(file)).unwrap_or_default();
        if !text.lines().any(|l| looks_up_by_name(code_of(l))) {
            found.push(format!("src/{file}: listed, and it no longer looks one up"));
        }
    }
    assert!(
        found.is_empty(),
        "these look a variable up by a name built at run time:\n  {}\n\
         A variable with a fixed name has a const in `src/env.rs`; read it with a typed \
         lookup. `named` is for a credential family or a pack's declared variables.",
        found.join("\n  ")
    );
}

/// Each scan matches the spellings it is for, and none matches a comment or a neighbour.
#[test]
fn the_scans_see_each_spelling_and_skip_comments() {
    for (line, direct, snapshot, named) in [
        ("let v = std::env::var(\"X\").ok();", true, false, false),
        ("let v = env::var_os(NAME);", true, false, false),
        ("for (k, v) in std::env::vars() {", true, false, false),
        ("    std::env::vars_os()", true, false, false),
        ("let e = Env::process();", false, true, false),
        ("f(&crate::env::Env::process())", false, true, false),
        ("let get = |k: &str| env.named(k);", false, false, true),
        ("ctx.env.named(var)", false, false, true),
        (
            "// was std::env::var(\"X\") and Env::process()",
            false,
            false,
            false,
        ),
        ("let a = std::env::args_os().skip(1);", false, false, false),
        ("let d = std::env::current_dir()?;", false, false, false),
        ("let n = env::VAULT_CACHE.name;", false, false, false),
        ("for (n, t) in universal.named() {", false, false, false),
        (
            "let u = \"https://x\"; let v = std::env::var(u);",
            true,
            false,
            false,
        ),
    ] {
        let code = code_of(line);
        assert_eq!(reads_directly(code), direct, "{line}");
        assert_eq!(snapshots(code), snapshot, "{line}");
        assert_eq!(looks_up_by_name(code), named, "{line}");
    }
    assert!(at_the_edge("cmd/due.rs") && at_the_edge("main.rs"));
    assert!(!at_the_edge("paths.rs") && !at_the_edge("vault/s3.rs"));
}

/// The scans read the crate, or the tests above pass by reading nothing.
#[test]
fn the_scans_read_the_source_they_name() {
    let lines = code_lines();
    let has = |file: &str, found: fn(&str) -> bool| {
        lines.iter().any(|(f, _, code)| f == file && found(code))
    };
    assert!(
        has("env.rs", reads_directly) && has("env.rs", |c| c.contains("pub fn process()")),
        "src/env.rs no longer defines `Env::process` over `std::env::vars_os` — the gate's \
         premise moved"
    );
    assert!(
        lines
            .iter()
            .any(|(f, _, code)| at_the_edge(f) && snapshots(code)),
        "no command snapshots the environment — the scan is not reading src/cmd/"
    );
    let files: std::collections::BTreeSet<&str> =
        lines.iter().map(|(f, _, _)| f.as_str()).collect();
    assert!(
        files.len() > 100,
        "the walk of src/ found {} files, too few to be reading the crate",
        files.len()
    );
    for (file, _, _) in DIRECT_READS.iter().chain(LIBRARY_SNAPSHOTS) {
        assert!(
            Path::new(&src()).join(file).is_file(),
            "{file} is listed and is not there"
        );
    }
}
