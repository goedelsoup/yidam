//! Two modules of `yidam-core` are outside its version promise, and only two (#2706).
//!
//! `yidam-core` is the parity reference and also the CLI's YAML library. The second half has no
//! TypeScript or Python counterpart, and every change to it went through the crate's public
//! semver gate. The owner's decision of 2026-12-29 kept one crate and took `yaml` and
//! `frontmatter` out of the promise: both are `#[doc(hidden)]` in `src/lib.rs`, which is what
//! `cargo semver-checks` reads as "not public API", and `VERSIONING.md` says so.
//!
//! One attribute on one line is a cheap way to leave a promise, and that is the risk this file
//! is for. Hiding `uri` the same way would pass `ci (semver · yidam-core)` on every later
//! change to it, with nothing red anywhere.
//!
//! **What is held:**
//!
//! - the hidden modules in `src/lib.rs` are exactly [`OUTSIDE`];
//! - no item outside those modules is hidden, and the crate is not hidden as a whole;
//! - neither module defines a parity function, and neither has a file of its name in the
//!   TypeScript or Python SDK, which is what made it Rust-only;
//! - the manifest carries no `cargo-semver-checks` table and the task passes no flag that
//!   narrows or moves the comparison;
//! - both versioning documents and the crate's own docs name each module.
//!
//! **What this does not hold:** that the tool still treats a hidden module as outside the
//! API. That was measured for v0.50.0, the version `mise.toml` pins, and the measurement is in
//! the pull request for #2706. A new pin wants it measured again.

use std::collections::BTreeSet;
use std::path::Path;

use crate::common;
use crate::common::repo_root;

/// The modules outside the promise. Adding one is an owner decision recorded in
/// `VERSIONING.md`, Layer 2, before it is a line here.
const OUTSIDE: [&str; 2] = ["frontmatter", "yaml"];

const CRATE: &str = "yidam/sdks/rust";

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Whether a line is an attribute that hides what follows it, or the file it opens.
///
/// Anchored at the start of the line, so the module docs that spell the attribute in prose
/// are not attributes. `#[doc(hidden, alias = "x")]` and `#![doc(hidden)]` both count.
fn hides(line: &str) -> bool {
    let t = line.trim_start();
    (t.starts_with("#[doc(") || t.starts_with("#![doc(")) && t.contains("hidden")
}

/// `(public modules, hidden ones)` of the crate root, in declaration order.
fn modules(lib: &str) -> (Vec<String>, Vec<String>) {
    let (mut public, mut hidden) = (Vec::new(), Vec::new());
    let mut pending = false;
    for line in lib.lines() {
        let t = line.trim();
        if hides(line) {
            pending = true;
        } else if let Some(name) = t.strip_prefix("pub mod ").and_then(|r| r.strip_suffix(';')) {
            public.push(name.to_string());
            if pending {
                hidden.push(name.to_string());
            }
            pending = false;
        } else if !t.starts_with("#[") && !t.starts_with("//") && !t.is_empty() {
            pending = false;
        }
    }
    (public, hidden)
}

/// The parity functions, from `parity-check`'s `functions=` line, read the way
/// `parity_implementations.rs` reads it.
fn parity_functions() -> Vec<String> {
    let mise = read("mise.toml");
    let names: Vec<String> = mise
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("functions="))
        .expect("mise.toml has a `functions=` line")
        .trim()
        .trim_matches('"')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    assert!(
        names.len() >= 8,
        "only {} parity function(s) read from mise.toml; this would assert almost nothing",
        names.len()
    );
    names
}

/// Repo-relative path and text of every `.rs` file under the crate's `src`.
fn sources() -> Vec<(String, String)> {
    let root = repo_root();
    let found: Vec<(String, String)> = common::repo_walk(&root.join(CRATE).join("src"))
        .filter(|e| e.file_type().is_file() && e.path().extension() == Some("rs".as_ref()))
        .map(|e| {
            let rel = e.path().strip_prefix(&root).unwrap_or(e.path());
            (
                rel.to_string_lossy().replace('\\', "/"),
                std::fs::read_to_string(e.path()).expect("source is readable"),
            )
        })
        .collect();
    assert!(
        found.len() >= 15,
        "only {} Rust file(s) under {CRATE}/src; the walk is looking at the wrong tree",
        found.len()
    );
    found
}

/// Whether a source file belongs to one of the modules outside the promise.
fn in_outside_module(rel: &str) -> bool {
    OUTSIDE.iter().any(|m| {
        rel == format!("{CRATE}/src/{m}.rs") || rel.starts_with(&format!("{CRATE}/src/{m}/"))
    })
}

#[test]
fn the_hidden_modules_are_exactly_the_two_named() {
    let (public, hidden) = modules(&read(&format!("{CRATE}/src/lib.rs")));
    assert!(
        public.len() >= 10,
        "only {} `pub mod` line(s) read from lib.rs; the parse has gone wrong",
        public.len()
    );
    let want: Vec<String> = OUTSIDE.iter().map(|m| m.to_string()).collect();
    assert_eq!(
        hidden, want,
        "the `#[doc(hidden)]` modules of `yidam-core` are not the two #2706 named.\n\nA hidden \
         module is outside the crate's version promise: `cargo semver-checks` stops reading \
         it, and docs.rs stops listing it. Hiding another one is an owner decision. Record it \
         in VERSIONING.md, Layer 2, and then in `OUTSIDE` here. Showing one of these two again \
         puts it back under the promise, and wants the same."
    );
}

#[test]
fn nothing_else_in_the_crate_is_hidden() {
    let lib = format!("{CRATE}/src/lib.rs");
    let mut stray = Vec::new();
    for (rel, text) in sources() {
        if in_outside_module(&rel) {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            let on_the_root = rel == lib && !line.trim_start().starts_with("#![");
            if hides(line) && !on_the_root {
                stray.push(format!("  {rel}:{}", i + 1));
            }
        }
    }
    assert!(
        stray.is_empty(),
        "these lines hide an item of `yidam-core` outside `yaml` and `frontmatter`:\n{}\n\nA \
         hidden item is one `cargo semver-checks` does not read, so this takes it out of the \
         crate's version promise without saying so. The crate root may hide the two modules \
         #2706 named and nothing else.",
        stray.join("\n")
    );
    let root_attributes = read(&lib).lines().filter(|l| hides(l)).count();
    assert_eq!(
        root_attributes,
        OUTSIDE.len(),
        "{lib} carries {root_attributes} hiding attribute(s) for {} module(s)",
        OUTSIDE.len()
    );
}

#[test]
fn neither_module_is_on_the_parity_surface() {
    let functions = parity_functions();
    let sources = sources();
    let mut defined = Vec::new();
    let mut read_files = BTreeSet::new();
    for (rel, text) in sources.iter().filter(|(rel, _)| in_outside_module(rel)) {
        read_files.insert(rel.clone());
        for (i, line) in text.lines().enumerate() {
            let t = line.trim_start();
            let t = t.strip_prefix("pub ").unwrap_or(t);
            let Some(rest) = t.strip_prefix("fn ") else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if functions.contains(&name) {
                defined.push(format!("  {rel}:{} defines `{name}`", i + 1));
            }
        }
    }
    assert!(
        read_files.len() >= 5,
        "only {} file(s) read for {OUTSIDE:?}; a module has moved and this is vacuous",
        read_files.len()
    );
    assert!(
        defined.is_empty(),
        "a parity function is defined in a module outside the crate's version promise:\n{}\n\n\
         The parity surface is what the promise is for. Define it in a module that \
         `cargo semver-checks` reads.",
        defined.join("\n")
    );

    let root = repo_root();
    for module in OUTSIDE {
        for counterpart in [
            format!("yidam/sdks/typescript/src/{module}.ts"),
            format!("yidam/sdks/python/yidam_core/{module}.py"),
        ] {
            assert!(
                !root.join(&counterpart).exists(),
                "`{counterpart}` exists, so `{module}` is no longer a Rust-only module. It was \
                 taken out of `yidam-core`'s version promise because no other SDK had it \
                 (#2706). Put it back under the promise, or say in VERSIONING.md why not."
            );
        }
    }
    for sibling in ["yidam/sdks/typescript/src", "yidam/sdks/python/yidam_core"] {
        assert!(
            Path::new(&root.join(sibling)).is_dir(),
            "`{sibling}` is gone, so the counterpart check above looked at nothing"
        );
    }
}

#[test]
fn nothing_else_narrows_the_semver_check() {
    let manifest: toml::Table = read(&format!("{CRATE}/Cargo.toml"))
        .parse()
        .expect("the crate's manifest parses");
    let overrides = manifest
        .get("package")
        .and_then(|p| p.get("metadata"))
        .and_then(|m| m.get("cargo-semver-checks"));
    assert!(
        overrides.is_none(),
        "{CRATE}/Cargo.toml has a `[package.metadata.cargo-semver-checks]` table. That is a \
         second way to switch a lint off, beside the two hidden modules, and it would apply to \
         the parity modules too."
    );

    let mise: toml::Table = read("mise.toml").parse().expect("mise.toml parses");
    let run = mise["tasks"]["semver-check"]["run"]
        .as_str()
        .expect("[tasks.semver-check] has a string `run`");
    assert!(
        run.contains("semver-checks check-release") && run.contains(&format!("{CRATE}/Cargo.toml")),
        "`mise run semver-check` no longer checks {CRATE}: `{run}`"
    );
    for flag in [
        "--exclude",
        "--baseline",
        "--release-type",
        "--only-explicit",
        "--config",
    ] {
        assert!(
            !run.contains(flag),
            "`mise run semver-check` passes `{flag}`: `{run}`\n\nThe comparison is the whole \
             crate against the last version on crates.io, at the bump the manifest declares. \
             A flag that narrows or moves it changes what the crate promises (#2706)."
        );
    }
}

#[test]
fn the_documents_name_each_module() {
    let documents = [
        "VERSIONING.md",
        "docs/versioning.md",
        "yidam/sdks/rust/src/lib.rs",
    ];
    for doc in documents {
        let text = read(doc);
        for module in OUTSIDE {
            let name = format!("`yidam_core::{module}`");
            assert!(
                text.contains(&name),
                "{doc} does not name {name}. It is outside `yidam-core`'s version promise \
                 (#2706), and a reader of that document has no other way to know."
            );
        }
    }
    for module in OUTSIDE {
        let path = if Path::new(&repo_root().join(format!("{CRATE}/src/{module}.rs"))).is_file() {
            format!("{CRATE}/src/{module}.rs")
        } else {
            format!("{CRATE}/src/{module}/mod.rs")
        };
        let said = read(&path)
            .lines()
            .take_while(|l| l.starts_with("//!"))
            .any(|l| l.contains("Outside the crate's compatibility promise"));
        assert!(
            said,
            "{path} does not say in its module docs that it is outside the crate's \
             compatibility promise. Someone reading the source is the only reader a hidden \
             module has."
        );
    }
}
