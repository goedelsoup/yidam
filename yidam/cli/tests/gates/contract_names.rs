//! The names a step and an elector are handed are the names the kits read (#2244).
//!
//! The CLI sets the contract on a child's process, and `yidam_kit.rs` and `yidam_kit.py` read
//! it back by name. The two sides share no code, so a rename on one would leave a kit reading
//! a variable nobody sets, and a step would fail with "no input tree" on the author's machine.
//!
//! The Rust side has one source: `yidam/cli/src/env.rs` registers each contract name as a
//! `Kind::ChildContract` const, and `exec.rs` and `dispatch/mod.rs` set them through those
//! consts. This gate holds the rest to it:
//!
//! - every contract const is set by `exec.rs` or `dispatch/mod.rs`, and every contract const
//!   either file sets is a registered one;
//! - every name a kit reads is a registered contract name;
//! - every contract name has a row in `docs/configuration.md`'s "Step and elector contract"
//!   table;
//! - the copy of the Python kit vendored into the streamflow example is the prelude's, byte for
//!   byte, so it reads the same names.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use yidam::env::{Kind, REGISTRY};

use crate::common::repo_root;
use crate::env_reference::documented;

const SETTERS: [&str; 2] = [
    "yidam/cli/src/cmd/run/exec.rs",
    "yidam/cli/src/cmd/dispatch/mod.rs",
];
const KITS: [&str; 2] = [
    "yidam/prelude/kit/yidam_kit.rs",
    "yidam/prelude/kit/yidam_kit.py",
];
const PRELUDE_PY: &str = "yidam/prelude/kit/yidam_kit.py";
const VENDORED_PY: &str = "examples/streamflow/.yidam/capabilities/yidam_kit.py";
const CONTRACT_SECTION: &str = "Step and elector contract";

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()))
}

/// The lines of a file that are not comments.
fn code(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter_map(|(i, l)| {
        let t = l.trim_start();
        let comment = t.starts_with("//") || t.starts_with('#') || t.starts_with('*');
        (!comment).then_some((i + 1, l))
    })
}

/// Contract name by const identifier, from `env.rs`.
fn contract_consts() -> BTreeMap<String, String> {
    let env = read("yidam/cli/src/env.rs");
    let re = Regex::new(r#"(?s)pub const ([A-Z][A-Z0-9_]*): Var =\s*(?:renamed_from\(\s*)?var\(\s*"([A-Z0-9_]+)",\s*Kind::ChildContract"#)
        .expect("valid regex");
    let out: BTreeMap<String, String> = re
        .captures_iter(&env)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .collect();
    let registered: BTreeSet<&str> = REGISTRY
        .iter()
        .filter(|v| v.kind == Kind::ChildContract)
        .map(|v| v.name)
        .collect();
    let parsed: BTreeSet<&str> = out.values().map(String::as_str).collect();
    assert_eq!(
        parsed, registered,
        "yidam/cli/src/env.rs: the contract consts this gate parses are not the registry's \
         `Kind::ChildContract` rows; the parse is out of step with how env.rs declares them"
    );
    assert!(out.len() >= 10, "only {} contract consts parsed", out.len());
    out
}

/// The consts a setter file refers to as `env::NAME`, with where.
fn used_in(rel: &str) -> BTreeMap<String, usize> {
    let text = read(rel);
    let re = Regex::new(r"\benv::([A-Z][A-Z0-9_]*)\b").expect("valid regex");
    let mut out = BTreeMap::new();
    for (line, l) in code(&text) {
        for c in re.captures_iter(l) {
            out.entry(c[1].to_string()).or_insert(line);
        }
    }
    out
}

#[test]
fn every_contract_name_is_set_by_exec_or_dispatch() {
    let consts = contract_consts();
    let mut set = BTreeSet::new();
    for f in SETTERS {
        set.extend(used_in(f).into_keys());
    }
    let unset: Vec<String> = consts
        .iter()
        .filter(|(ident, _)| !set.contains(*ident))
        .map(|(ident, name)| format!("{name} (env::{ident})"))
        .collect();
    assert!(
        unset.is_empty(),
        "yidam/cli/src/env.rs registers these as contract names, and neither {} nor {} sets \
         them: {unset:?}",
        SETTERS[0],
        SETTERS[1]
    );
}

#[test]
fn a_name_set_as_a_contract_literal_is_not_unregistered() {
    // A literal contract name in a setter bypasses the registry: the kits would read it and
    // the gate above would not see it set.
    let consts = contract_consts();
    let re = Regex::new(r#""(YIDAM_[A-Z0-9_]+)""#).expect("valid regex");
    let mut bad = Vec::new();
    for f in SETTERS {
        let text = read(f);
        let body = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for (line, l) in code(body) {
            for c in re.captures_iter(l) {
                if consts.values().any(|n| n == &c[1]) {
                    bad.push(format!("{f}:{line} spells {} as a literal", &c[1]));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "set a contract name through its `env::` const, so the registry stays the one source:\n  {}",
        bad.join("\n  ")
    );
}

#[test]
fn every_name_a_kit_reads_is_a_registered_contract_name() {
    let names: BTreeSet<String> = contract_consts().into_values().collect();
    let re = Regex::new(r#"["'](YIDAM_[A-Z0-9_]+)["']"#).expect("valid regex");
    let mut seen = 0;
    let mut bad = Vec::new();
    for f in KITS {
        for (line, l) in code(&read(f)) {
            for c in re.captures_iter(l) {
                seen += 1;
                if !names.contains(&c[1]) {
                    bad.push(format!("{f}:{line} reads {}, which nothing sets", &c[1]));
                }
            }
        }
    }
    assert!(
        seen >= 8,
        "the scan saw only {seen} quoted names in the kits"
    );
    assert!(
        bad.is_empty(),
        "a kit reads a name `yidam/cli/src/env.rs` does not register as a contract name:\n  {}\n\
         A rename on the CLI's side leaves the kit reading a variable nobody sets.",
        bad.join("\n  ")
    );
}

#[test]
fn every_contract_name_has_a_row_in_the_contract_table() {
    let docs = documented();
    let missing: Vec<String> = contract_consts()
        .into_values()
        .filter(|n| docs.get(n).map(String::as_str) != Some(CONTRACT_SECTION))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/configuration.md's `{CONTRACT_SECTION}` table has no row for: {missing:?}"
    );
}

#[test]
fn the_vendored_python_kit_is_the_preludes() {
    assert_eq!(
        read(VENDORED_PY),
        read(PRELUDE_PY),
        "{VENDORED_PY} differs from {PRELUDE_PY}. It is the same file, vendored; copy the \
         prelude's over it, so the example reads the names the CLI sets."
    );
}
