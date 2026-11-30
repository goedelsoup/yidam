//! The arguments of `catalog-audit`, `catalog-extract`, `catalog-reconcile`, `diff` and
//! `check-diff` reach the command through the binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to the command's function. A parser test holds that a flag lands in its field; it
//! cannot see `run` drop one. These tests read each value back out of the report, or out of
//! what the command prints, with a value for every argument that differs from its default.
//!
//! Every command that takes `--root` is run from a directory that holds no repository, so that
//! a `--root` the struct dropped has nowhere to fall back to. `catalog-extract` and
//! `catalog-reconcile` take no `--root` and are run inside the fixture.
//!
//! `catalog-reconcile --dry-run` is parsed and read by nothing (RFC-0053 §2.4): the command
//! writes nothing either way, so no test here can tell it was dropped, and none tries.
//!
//! Nothing here reaches a network, a vault or a provider: the vault cache is an empty
//! directory of the test's own.

use crate::common;

use std::path::Path;

use common::git::git;
use serde_json::Value;

/// Run the binary in `dir`, returning stdout, stderr and the exit code.
fn yidam_in(dir: &Path, args: &[&str], cache: Option<&Path>) -> (String, String, i32) {
    let mut cmd = common::yidam();
    cmd.current_dir(dir).args(args);
    if let Some(cache) = cache {
        cmd.env("YIDAM_VAULT_CACHE", cache);
    }
    let o = cmd.output().unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

fn json(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"))
}

fn not_json(stdout: &str) {
    assert!(
        serde_json::from_str::<Value>(stdout).is_err(),
        "asked for text: {stdout}"
    );
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// A repository with an identity, so that a fixture can commit in it.
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q", "-b", "main"]);
    git(tmp.path(), &["config", "user.email", "t@t.co"]);
    git(tmp.path(), &["config", "user.name", "T"]);
    tmp
}

fn commit(dir: &Path, rel: &str, body: &str, subject: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", subject]);
}

const ALPHA_PDF: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const BETA_PDF: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// A catalog entry declaring `used-by:` and one PDF artifact, so that `catalog-extract` has a
/// reading to take from it and `catalog-reconcile` a list to note.
fn entry_with_a_pdf(name: &str, sha: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: The {name} source.\ntype: document\nobtained: true\n\
         used-by:\n  - concept/{name}\nartifacts:\n  - sha256: {sha}\n    bytes: 10\n    \
         media_type: application/pdf\n---\n\n# {name}\n"
    )
}

/// Three catalog entries — `alpha` and `beta` each with a PDF and a `used-by:` list, `gamma`
/// with neither — then a commit adding node `aardvark`, then one adding `bandicoot`.
fn catalogued() -> tempfile::TempDir {
    let r = repo();
    let dir = r.path().join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.md"), entry_with_a_pdf("alpha", ALPHA_PDF)).unwrap();
    std::fs::write(dir.join("beta.md"), entry_with_a_pdf("beta", BETA_PDF)).unwrap();
    commit(
        r.path(),
        ".yidam/catalog/gamma.md",
        "---\nname: gamma\ndescription: The gamma source.\ntype: document\nobtained: false\n\
         ---\n\n# gamma\n",
        "genesis: catalog",
    );
    commit(
        r.path(),
        ".yidam/corpus/concept/aardvark.yml",
        "class: concept\nlabel: Aardvark\n",
        "add aardvark",
    );
    commit(
        r.path(),
        ".yidam/corpus/concept/bandicoot.yml",
        "class: concept\nlabel: Bandicoot\n",
        "add bandicoot",
    );
    r
}

// ── catalog-audit ─────────────────────────────────────────────────────────────

/// `catalog-audit --root R --format json` lists `R`'s three entries.
///
/// A dropped `--root` resolves the empty directory the command ran in, which is no
/// repository; a dropped `--format` prints the table, which does not parse.
#[test]
fn catalog_audit_root_and_format_are_the_ones_the_report_states() {
    let r = catalogued();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "catalog-audit",
            "--root",
            path(r.path()),
            "--format",
            "json",
        ],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    let entries: Vec<&str> = v["sources"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(|s| s["entry"].as_str().unwrap())
        .collect();
    assert_eq!(entries, ["alpha.md", "beta.md", "gamma.md"], "{v}");
}

/// Without `--format`, the same `--root` prints the table naming each entry — the other half
/// of the test above, so a `format` that is always JSON shows.
#[test]
fn catalog_audit_without_format_prints_the_table_of_the_root() {
    let r = catalogued();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &["catalog-audit", "--root", path(r.path())],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    not_json(&stdout);
    assert!(stdout.contains("| Entry | Type |"), "{stdout}");
    for row in [
        "[alpha.md](alpha.md)",
        "[beta.md](beta.md)",
        "[gamma.md](gamma.md)",
    ] {
        assert!(stdout.contains(row), "{row} missing:\n{stdout}");
    }
}

// ── catalog-extract ───────────────────────────────────────────────────────────

/// `catalog-extract beta --dry-run --format json` plans one reading, of `beta`'s PDF, and
/// takes none.
///
/// A dropped `entry` plans `alpha`'s too; a dropped `--dry-run` looks in the cache, which is
/// empty, and skips the PDF rather than planning it; a dropped `--format` prints prose.
#[cfg(feature = "pdf-text")]
#[test]
fn catalog_extract_entry_dry_run_and_format_are_the_ones_the_report_states() {
    let r = catalogued();
    let cache = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        r.path(),
        &["catalog-extract", "beta", "--dry-run", "--format", "json"],
        Some(cache.path()),
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    let extracted = v["extracted"].as_array().unwrap_or_else(|| panic!("{v}"));
    assert_eq!(extracted.len(), 1, "{v}");
    assert_eq!(extracted[0]["entry"], "beta", "{v}");
    let read = extracted[0]["read"].as_array().unwrap();
    assert_eq!(read.len(), 1, "{v}");
    assert_eq!(read[0]["artifact"], BETA_PDF, "{v}");
    assert_eq!(
        read[0]["sha256"],
        Value::Null,
        "a dry run took a reading: {v}"
    );
    assert_eq!(
        extracted[0]["skipped"].as_array().map(Vec::len),
        Some(0),
        "{v}"
    );
}

/// `catalog-extract alpha` with no flags looks for `alpha`'s PDF, does not find it in the
/// empty cache, and says so in prose — the other half of the test above, so a `dry_run` or a
/// `format` that is always set, or an `entry` handed on as another, shows.
#[cfg(feature = "pdf-text")]
#[test]
fn catalog_extract_without_dry_run_looks_in_the_cache_and_reports_as_text() {
    let r = catalogued();
    let cache = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) =
        yidam_in(r.path(), &["catalog-extract", "alpha"], Some(cache.path()));
    assert_eq!(code, 0, "{stdout}{stderr}");
    not_json(&stdout);
    assert!(
        stdout.contains(&format!("sha256:{ALPHA_PDF} not read")),
        "{stdout}"
    );
    assert!(
        stdout.contains("not in this machine's vault cache"),
        "{stdout}"
    );
    assert!(!stdout.contains("would read"), "a dry run: {stdout}");
    assert!(
        !stdout.contains(BETA_PDF),
        "not restricted to alpha: {stdout}"
    );
}

// ── catalog-reconcile ─────────────────────────────────────────────────────────

/// `catalog-reconcile beta --dry-run --format json` reports nothing reconciled, and notes the
/// one entry it was restricted to that still declares `used-by:`.
///
/// A dropped `entry` counts `alpha` too; a dropped `--format` prints prose.
#[test]
fn catalog_reconcile_entry_and_format_are_the_ones_the_report_states() {
    let r = catalogued();

    let (stdout, stderr, code) = yidam_in(
        r.path(),
        &["catalog-reconcile", "beta", "--dry-run", "--format", "json"],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(v["reconciled"].as_array().map(Vec::len), Some(0), "{v}");
    assert!(
        stderr.contains("note: 1 catalog entr(ies) still declare `used-by:`"),
        "{stderr}"
    );
}

/// `catalog-reconcile gamma` is prose and notes nothing, since `gamma` declares no list, and an
/// entry naming nothing is refused by that name — so an `entry` that is dropped (which notes
/// two) or handed on as another shows, and so does a `format` that is always JSON.
#[test]
fn catalog_reconcile_names_the_entry_it_was_given_and_reports_as_text() {
    let r = catalogued();

    let (stdout, stderr, code) = yidam_in(r.path(), &["catalog-reconcile", "gamma"], None);
    assert_eq!(code, 0, "{stdout}{stderr}");
    not_json(&stdout);
    assert!(stdout.contains("Nothing to reconcile"), "{stdout}");
    assert!(
        !stderr.contains("note:"),
        "gamma declares no list: {stderr}"
    );

    let (stdout, stderr, code) = yidam_in(r.path(), &["catalog-reconcile", "no-such-entry"], None);
    assert_ne!(code, 0, "{stdout}{stderr}");
    assert!(
        stderr.contains("no catalog entry named `no-such-entry`"),
        "{stderr}"
    );
}

// ── diff ──────────────────────────────────────────────────────────────────────

/// `diff --root R HEAD~2..HEAD~1 --format json` reports `aardvark` added, and only it.
///
/// A dropped `--root` resolves the empty directory the command ran in; a range handed on as
/// another reports `bandicoot` or both, and the report's `range` states the one it was given;
/// a dropped `--format` prints prose.
#[test]
fn diff_root_range_and_format_are_the_ones_the_report_states() {
    let r = catalogued();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "diff",
            "--root",
            path(r.path()),
            "HEAD~2..HEAD~1",
            "--format",
            "json",
        ],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(v["range"], "HEAD~2..HEAD~1", "{v}");
    let nodes: Vec<(&str, &str)> = v["nodes"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(|n| (n["node"].as_str().unwrap(), n["status"].as_str().unwrap()))
        .collect();
    assert_eq!(nodes, [("corpus/concept/aardvark.yml", "added")], "{v}");
}

/// `diff HEAD~1..HEAD --root R`, with no `--format`, prints `bandicoot` added in prose — the
/// other half of the test above, so a `format` that is always JSON shows.
#[test]
fn diff_without_format_prints_the_range_it_was_given() {
    let r = catalogued();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &["diff", "HEAD~1..HEAD", "--root", path(r.path())],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    not_json(&stdout);
    assert!(
        stdout.contains("+ node  corpus/concept/bandicoot.yml"),
        "{stdout}"
    );
    assert!(!stdout.contains("aardvark"), "{stdout}");
}

// ── check-diff ────────────────────────────────────────────────────────────────

/// A yidam repository whose `main` adds type `Gauge` under `crates/`, then `Spillway`, and
/// whose branch `work` adds `Reservoir`. Left on `work`.
fn crates_on_a_branch() -> tempfile::TempDir {
    let r = repo();
    commit(r.path(), ".yidam/corpus/.keep", "", "genesis: corpus");
    commit(
        r.path(),
        "crates/a/src/lib.rs",
        "pub struct Gauge;\n",
        "gauge",
    );
    commit(
        r.path(),
        "crates/a/src/lib.rs",
        "pub struct Gauge;\npub struct Spillway;\n",
        "spillway",
    );
    git(r.path(), &["checkout", "-qb", "work"]);
    commit(
        r.path(),
        "crates/a/src/lib.rs",
        "pub struct Gauge;\npub struct Spillway;\npub struct Reservoir;\n",
        "reservoir",
    );
    r
}

fn concepts(v: &Value) -> Vec<&str> {
    v["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(|f| f["concept"].as_str().unwrap())
        .collect()
}

/// `check-diff --root R HEAD~3..HEAD~2 --format json` asks about `Gauge`, and only it.
///
/// A dropped `--root` resolves the empty directory the command ran in, which is no
/// repository; a dropped range takes `main..HEAD` and asks about `Reservoir`; a dropped
/// `--format` prints prose.
#[test]
fn check_diff_root_range_and_format_are_the_ones_the_report_states() {
    let r = crates_on_a_branch();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "check-diff",
            "--root",
            path(r.path()),
            "HEAD~3..HEAD~2",
            "--format",
            "json",
        ],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(v["range"], "HEAD~3..HEAD~2", "{v}");
    assert_eq!(v["introduced"], 1, "{v}");
    assert_eq!(concepts(&v), ["Gauge"], "{v}");
}

/// A bare `check-diff --root R` takes the branch's work, `main..HEAD`, and asks about
/// `Reservoir` in prose — the other half of the test above, so a range that is always set, or
/// a `format` that is always JSON, shows.
#[test]
fn check_diff_without_a_range_asks_about_the_branch_as_text() {
    let r = crates_on_a_branch();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &["check-diff", "--root", path(r.path())],
        None,
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    not_json(&stdout);
    assert!(stdout.contains("by main..HEAD"), "{stdout}");
    assert!(stdout.contains("Reservoir"), "{stdout}");
    assert!(!stdout.contains("Spillway"), "{stdout}");
    assert!(!stdout.contains("Gauge"), "{stdout}");
}
