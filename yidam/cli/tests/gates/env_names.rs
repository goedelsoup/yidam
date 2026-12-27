//! Every environment variable this repository owns is named `YIDAM_<AREA>_<NOUN>[_<UNIT>]`
//! (#2248, the naming rules of the #2236 epic).
//!
//! `env_reference` already finds every name the code reads, so the same scan is held to the
//! naming standard here instead of a second one being kept beside it:
//!
//! - a name starts with `YIDAM_`, unless a tool fixes it (the prefixes in [`THIRD_PARTY`]) or it
//!   is listed in [`FIXED_BY_A_TOOL`] or [`GRANDFATHERED`], each with its reason;
//! - a duration ends in `_SECS` or `_MS`, so a name made of a time word (`TIMEOUT`, `TTL`,
//!   `SECONDS`, …) without that ending is refused, and so is a registered variable whose type is
//!   seconds;
//! - a size ends in `_BYTES`.
//!
//! Names the shell scan finds are only checked when they start with `YIDAM_`: a shell script's
//! `$ROOT` is as likely a local as a variable, and the scan cannot tell them apart. Both lists
//! must stay true: an entry nothing reads fails, so the lists shrink as
//! names are renamed.

use std::collections::BTreeSet;

use yidam::env::Type;

use crate::env_reference::{all_reads, registered};

/// Prefixes a third-party tool fixes. `(prefix, whose)`.
const THIRD_PARTY: &[(&str, &str)] = &[
    ("AWS_", "the AWS SDK's credential and endpoint chain"),
    ("GIT_", "git's own configuration"),
    ("HF_", "hf-hub, under fastembed"),
    ("LC_", "the C library's locale categories"),
    ("MISE_", "mise's own configuration"),
    ("XDG_", "the XDG base directory specification"),
];

/// Exact names a tool fixes. `(name, whose)`.
const FIXED_BY_A_TOOL: &[(&str, &str)] = &[
    ("CARGO_MANIFEST_DIR", "cargo, for a build script and a test"),
    (
        "CLAUDE_PROJECT_DIR",
        "Claude Code, which names the project a hook runs for",
    ),
    ("CI", "the convention every CI service follows"),
    (
        "CODEX_HOME",
        "Codex, which keeps its installed plugins there",
    ),
    ("GITHUB_REF_NAME", "GitHub Actions"),
    ("HOME", "the shell and the C library"),
    ("LANG", "the C library's locale"),
    ("NODE_ENV", "Node and its tools"),
    ("NO_PROXY", "the proxy convention curl and reqwest read"),
    ("OUT_DIR", "cargo, for a build script"),
    ("PATH", "the shell"),
    ("PYTHONPATH", "Python's module search path"),
    ("RUSTC", "cargo, for the compiler it is running under"),
    (
        "LOCALAPPDATA",
        "Windows, for a program's machine-local data",
    ),
    ("TMPDIR", "the C library's temporary directory"),
    ("FASTEMBED_CACHE_DIR", "fastembed's model cache"),
    ("ORT_DYLIB_PATH", "the `ort` crate's runtime library"),
    ("ORT_LOG", "the `ort` crate's log level"),
    (
        "DATABASE",
        "the DuckDB agent's own variable, which a test sets",
    ),
    (
        "DUCKDB_AGENT_MODE",
        "DuckDB's own variable, which a test sets",
    ),
    (
        "HOST",
        "Node's http server convention, which `yidam-edit` sets for its own child",
    ),
    (
        "PORT",
        "Node's http server convention, which `yidam-edit` sets for its own child",
    ),
];

/// Names this repository owns that do not follow the standard, and are not renamed yet.
/// `(name, why it stays)`. Each is a test stub's input or a script's own override; a rename is
/// listed in the pull request that introduced this gate.
const GRANDFATHERED: &[(&str, &str)] = &[
    (
        "APT_MIRRORS_FILE",
        "`.github/scripts/apt-install.sh`'s override of the mirror list",
    ),
    (
        "APT_SOURCES_DIR",
        "`.github/scripts/apt-install.sh`'s override of the sources directory",
    ),
    (
        "YIDAM_BUDGET_MINUTES",
        "a duration in minutes (#2406); the standard says `_SECS`, and a rename is its own change",
    ),
    (
        "PROBE",
        "`phase_record` test's probe file, handed to a stub",
    ),
    ("STUB_CALLS", "`apt_install` test's stub log"),
    ("STUB_DIR", "`lint_install_retry` test's stub directory"),
];

/// Words that say a value is a time. A name holding one ends in `_SECS` or `_MS`.
const TIME_WORDS: &[&str] = &[
    "SECONDS", "SECOND", "TIMEOUT", "TTL", "MINUTES", "MILLIS", "DURATION", "DELAY", "INTERVAL",
];

/// Words that say a value is a size. A name holding one ends in `_BYTES`.
const SIZE_WORDS: &[&str] = &["SIZE", "KB", "MB", "GB", "KIB", "MIB"];

fn is_third_party(name: &str) -> bool {
    THIRD_PARTY.iter().any(|(p, _)| name.starts_with(p))
        || FIXED_BY_A_TOOL.iter().any(|(n, _)| *n == name)
}

fn grandfathered(name: &str) -> bool {
    GRANDFATHERED.iter().any(|(n, _)| *n == name)
}

/// What is wrong with a name, if anything.
fn fault(name: &str) -> Option<String> {
    if !name.starts_with("YIDAM_") {
        return Some("does not start with `YIDAM_`".into());
    }
    let words: Vec<&str> = name.split('_').collect();
    let unit = name.ends_with("_SECS") || name.ends_with("_MS");
    if !unit && words.iter().any(|w| TIME_WORDS.contains(w)) {
        return Some("holds a duration and does not end in `_SECS` or `_MS`".into());
    }
    if !name.ends_with("_BYTES") && words.iter().any(|w| SIZE_WORDS.contains(w)) {
        return Some("holds a size and does not end in `_BYTES`".into());
    }
    None
}

/// `(name, first site)` for every name this gate holds to the standard.
fn names() -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for r in all_reads() {
        if r.language == "shell" && !r.name.starts_with("YIDAM_") {
            continue;
        }
        if seen.insert(r.name.clone()) {
            out.push((r.name, format!("{}:{}", r.file, r.line)));
        }
    }
    for name in registered().keys() {
        if seen.insert(name.to_string()) {
            out.push((name.to_string(), "yidam/cli/src/env.rs".into()));
        }
    }
    assert!(out.len() >= 60, "the scan found only {} names", out.len());
    out
}

#[test]
fn every_name_the_code_reads_follows_the_naming_standard() {
    let bad: Vec<String> = names()
        .into_iter()
        .filter(|(n, _)| !is_third_party(n) && !grandfathered(n))
        .filter_map(|(n, site)| fault(&n).map(|why| format!("{n} ({site}) {why}")))
        .collect();
    assert!(
        bad.is_empty(),
        "these names break the standard in the #2236 epic (`YIDAM_<AREA>_<NOUN>[_<UNIT>]`, \
         durations in `_SECS`, sizes in `_BYTES`):\n  {}\n\
         Rename the variable. If a tool fixes the name, list it in FIXED_BY_A_TOOL or \
         THIRD_PARTY in yidam/cli/tests/gates/env_names.rs with whose it is.",
        bad.join("\n  ")
    );
}

#[test]
fn a_registered_duration_ends_in_secs() {
    let bad: Vec<&str> = registered()
        .values()
        .filter(|v| v.ty == Type::Secs && !v.name.ends_with("_SECS"))
        .map(|v| v.name)
        .collect();
    assert!(
        bad.is_empty(),
        "yidam/cli/src/env.rs registers these as seconds, and the name does not say so: {bad:?}"
    );
}

#[test]
fn the_lists_name_only_what_is_still_read() {
    let names: BTreeSet<String> = names().into_iter().map(|(n, _)| n).collect();
    let mut stale = Vec::new();
    for (n, _) in FIXED_BY_A_TOOL.iter().chain(GRANDFATHERED) {
        if !names.contains(*n) {
            stale.push(format!("{n} (no longer read)"));
        }
    }
    for (p, _) in THIRD_PARTY {
        if !names.iter().any(|n| n.starts_with(p)) {
            stale.push(format!("{p}* (nothing reads it)"));
        }
    }
    for (n, _) in GRANDFATHERED {
        if fault(n).is_none() {
            stale.push(format!(
                "{n} (follows the standard; drop it from GRANDFATHERED)"
            ));
        }
    }
    assert!(
        stale.is_empty(),
        "yidam/cli/tests/gates/env_names.rs lists names that no longer need an exception:\n  {}\n\
         Drop the entry.",
        stale.join("\n  ")
    );
}

#[test]
fn the_rules_see_what_they_are_for() {
    for (name, bad) in [
        ("YIDAM_CACHE_DIR", false),
        ("YIDAM_FETCH_IDLE_SECS", false),
        ("YIDAM_MAX_BYTES", false),
        ("YIDAM_STEP_TIMEOUT", true),
        ("YIDAM_E2E_STALL_SECONDS", true),
        ("YIDAM_CACHE_SIZE", true),
        ("LINT_INSTALL_PAUSE", true),
        ("CNI", true),
    ] {
        assert_eq!(fault(name).is_some(), bad, "{name}");
    }
}
