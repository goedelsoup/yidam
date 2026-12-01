//! One definition of what a run left behind, of a staged fixture, and of the repository root.
//!
//! #1638: twenty-four suite files each wrote their own `struct Run`, in seven shapes. Some
//! kept stderr and some dropped it; some called the two streams together `said`, one `both`,
//! and one kept only that; four kept `ok: bool` and no exit code. A test reading stderr from
//! a file whose copy had dropped it was a test that could not say why it failed. Three files
//! staged the same fixture with the same twenty lines, and seventeen copied `repo_root()`.
//! #1940: the gates binary kept twenty-six copies of `repo_root()`, and three suite files a
//! copy that canonicalizes; `common::canonical_repo_root` is the one that does.
//!
//! `common::Run`, `common::run`, `common::stage`, `common::repo_root` and
//! `common::canonical_repo_root` are each the one definition, and `common::git::init` is how
//! a fixture repository starts.
//!
//! ## The rule
//!
//! No `.rs` under `tests/suite/` or `tests/gates/` defines, in code (whole-line comments
//! removed), any of [`FORBIDDEN`] — `struct Run`, `fn stage(`, `fn repo_root(` or
//! `fn canonical_repo_root(` — unless [`EXEMPT`] names the file, the definition and the
//! reason. The list may only shrink: an entry whose file no longer defines what it is excused
//! for fails [`every_exemption_is_still_describing_its_file`].
//!
//! ## What it does not see
//!
//! - The same thing under another name. A wrapper that binds `common::stage`'s arguments
//!   (`fn fixture()`) is what the rule wants; a copy of its body under a new name is not seen.
//! - A tuple standing in for `Run`: `fn run(..) -> (String, String, i32)` defines no struct.
//!   `binary_pin` (whose code is an `Option`), `git_hygiene`, `vault_s3`, `receipt_compat`
//!   (another binary) and `crates_index` (which asserts and hands back stdout) still do.
//! - Any directory but those two. `tests/common/` is where the definitions live.

use std::path::PathBuf;

use crate::common;

/// The definitions only `tests/common/` may write, as they begin a line of code.
const FORBIDDEN: &[&str] = &[
    "struct Run",
    "fn stage(",
    "fn repo_root(",
    "fn canonical_repo_root(",
];

/// Files that still define one of [`FORBIDDEN`], which one, and why.
///
/// May only shrink. Each entry is re-checked by
/// [`every_exemption_is_still_describing_its_file`].
const EXEMPT: &[(&str, &str, &str)] = &[
    (
        "tests/suite/apt_install.rs",
        "struct Run",
        "runs an install script, not the binary, and keeps the stub's calls and the files it wrote",
    ),
    (
        "tests/suite/install_glibc.rs",
        "struct Run",
        "runs an install script, not the binary, and keeps every URL the stub `curl` was handed",
    ),
    (
        "tests/suite/catalog_fetch.rs",
        "struct Run",
        "keeps `ok: bool` and a consuming `ok()` that hands back stdout, read at thirty-odd sites",
    ),
    (
        "tests/suite/catalog_fetch.rs",
        "fn stage(",
        "a repository and a private vault cache together, committed as `Runner` at its own date",
    ),
    (
        "tests/suite/catalog_extract.rs",
        "fn stage(",
        "a repository holding a generated PDF, with a private cache, at its own date",
    ),
    (
        "tests/suite/catalog_extract_members.rs",
        "fn stage(",
        "a repository holding a generated zip, with a private cache, at its own date",
    ),
    (
        "tests/suite/asks.rs",
        "fn stage(",
        "writes its own corpus rather than copying a tree",
    ),
    (
        "tests/suite/unanswerable.rs",
        "fn stage(",
        "writes its own corpus rather than copying a tree",
    ),
    (
        "tests/suite/crates_index.rs",
        "fn stage(",
        "writes a crates index and a manifest rather than copying a tree",
    ),
    (
        "tests/suite/derive_check.rs",
        "fn stage(",
        "writes the artifacts it is handed, with or without a derive table",
    ),
    (
        "tests/suite/object_coupling.rs",
        "fn stage(",
        "writes its own corpus, with or without an `[object]` table",
    ),
    (
        "tests/suite/count.rs",
        "fn stage(",
        "copies the example corpus plus a note it is handed, as its own committer",
    ),
    (
        "tests/suite/signal.rs",
        "fn stage(",
        "copies the example corpus plus the files it is handed, as its own committer",
    ),
    (
        "tests/suite/cycle_acts.rs",
        "fn stage(",
        "copies the example corpus as its own committer, at no fixed date",
    ),
    (
        "tests/suite/due.rs",
        "fn stage(",
        "adds files to the reports fixture before the first commit, then commits a phase",
    ),
    (
        "tests/suite/kuten_cluster.rs",
        "fn stage(",
        "commits a history of revisions, not one commit",
    ),
    (
        "tests/suite/query_goldens.rs",
        "fn stage(",
        "two commits, ontology then instances, on git's default branch",
    ),
    (
        "tests/suite/reading_surface.rs",
        "fn stage(",
        "one commit on git's default branch at no fixed date",
    ),
    (
        "tests/suite/conformance_cases.rs",
        "fn stage(",
        "built from each case's recipe: its own branch, identity and commits",
    ),
    (
        "tests/suite/report_goldens.rs",
        "fn stage(",
        "built from the fixture's own `stage.toml` recipe",
    ),
    (
        "tests/suite/index_verify.rs",
        "fn stage(",
        "an index directory and a witness, not a repository",
    ),
];

/// This file, which spells every shape it forbids inside string literals.
const THIS_FILE: &str = "tests/suite/one_definitions.rs";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` under `tests/suite/` and `tests/gates/`, as a path relative to `yidam/cli/`,
/// with its text.
fn test_sources() -> Vec<(String, String)> {
    let dir = crate_dir();
    let mut out: Vec<(String, String)> = ["tests/suite", "tests/gates"]
        .into_iter()
        .flat_map(|sub| common::repo_walk(&dir.join(sub)))
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .map(|e| {
            let rel = e
                .path()
                .strip_prefix(&dir)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/");
            (
                rel,
                std::fs::read_to_string(e.path()).expect("source is readable"),
            )
        })
        .collect();
    out.sort();
    out
}

/// Which of [`FORBIDDEN`] `text` defines, read from code: a line that, past its indentation
/// and any visibility, begins with the definition, and for `struct Run` is not a longer name.
fn defines(text: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with("//") {
            continue;
        }
        let l = ["pub(crate) ", "pub(super) ", "pub "]
            .iter()
            .find_map(|v| l.strip_prefix(v))
            .unwrap_or(l);
        for f in FORBIDDEN {
            let Some(rest) = l.strip_prefix(f) else {
                continue;
            };
            let whole =
                f.ends_with('(') || !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_');
            if whole && !found.contains(f) {
                found.push(*f);
            }
        }
    }
    found
}

/// The scan finds each shape it forbids and nothing that only resembles one.
#[test]
fn the_gate_sees_what_it_is_looking_for() {
    for (planted, want) in [
        ("struct Run {\n    code: i32,\n}\n", "struct Run"),
        ("pub struct Run {\n}\n", "struct Run"),
        ("pub(crate) struct Run;\n", "struct Run"),
        ("struct Run<'a> {\n}\n", "struct Run"),
        ("fn stage() -> TempDir {\n}\n", "fn stage("),
        ("    fn stage(case: &str) -> TempDir {\n", "fn stage("),
        ("fn repo_root() -> PathBuf {\n}\n", "fn repo_root("),
        (
            "fn canonical_repo_root() -> PathBuf {\n}\n",
            "fn canonical_repo_root(",
        ),
    ] {
        assert_eq!(defines(planted), vec![want], "missed in {planted:?}");
    }
    for quiet in [
        "struct Runner {\n}\n",
        "struct RunStamp;\n",
        "fn staged() {}\n",
        "fn stage_two() {}\n",
        "fn repo_root_of() {}\n",
        "// struct Run {\n",
        "/// fn stage() makes one\n",
        "let r: common::Run = run(dir, &[]);\n",
        "common::stage(&src, \"genesis\");\n",
        "use crate::common::repo_root;\n",
        "use crate::common::canonical_repo_root;\n",
    ] {
        assert!(defines(quiet).is_empty(), "false alarm in {quiet:?}");
    }
}

/// A suite or gates file uses the one definition of each, or says why it cannot.
#[test]
fn no_test_file_defines_its_own_run_stage_or_root() {
    let mut offenders = Vec::new();
    for (path, text) in test_sources() {
        if path == THIS_FILE {
            continue;
        }
        for d in defines(&text) {
            let excused = EXEMPT.iter().any(|(f, what, _)| *f == path && *what == d);
            if !excused {
                offenders.push(format!("{path}: {d}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these define their own copy of a shared helper:\n  {}\n\nUse `common::Run` and \
         `common::run` (or `Run::of` for a command built here), `common::stage` with a fixture \
         directory and message, and `common::repo_root` or `common::canonical_repo_root` (#1638, \
         #1940). If the file genuinely needs something different, add it to EXEMPT with the \
         reason.",
        offenders.join("\n  ")
    );
}

/// An exemption that has stopped describing its file is a hole, not an exemption.
#[test]
fn every_exemption_is_still_describing_its_file() {
    for (file, what, why) in EXEMPT {
        assert!(
            FORBIDDEN.contains(what),
            "{file} is exempted for `{what}`, which is not a forbidden definition. Fix the entry."
        );
        let text = std::fs::read_to_string(crate_dir().join(file))
            .unwrap_or_else(|e| panic!("{file} is exempted and unreadable: {e} ({why})"));
        assert!(
            defines(&text).contains(what),
            "{file} is exempted for defining `{what}` ({why}) and no longer does. Delete the \
             entry."
        );
    }
}
