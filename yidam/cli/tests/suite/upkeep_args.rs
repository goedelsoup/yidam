//! The arguments of `rename`, `schema`, `overlay`, `doctor` and `score` reach the command
//! through the binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to the command's function by position. A parser test holds that a flag lands in
//! its field; it cannot see `run` drop one, or hand `old` where `new` goes. These tests read
//! each value back out of the report, or out of what the command wrote, with a value for every
//! argument that differs from its default and from every other argument of the same type in
//! the same invocation.
//!
//! Every command that takes `--root` is run from a directory that holds no corpus, so that a
//! `--root` the struct dropped has nowhere to fall back to.
//!
//! Nothing here reaches a network, an index or a provider.

use crate::common;

use std::path::Path;

use common::git::{git, out};
use serde_json::Value;

fn canonical(p: &Path) -> std::path::PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Run the binary in `dir`, returning stdout, stderr and the exit code.
fn yidam_in(dir: &Path, args: &[&std::ffi::OsStr]) -> (String, String, i32) {
    let o = common::yidam()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

fn json(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"))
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

// ── rename ────────────────────────────────────────────────────────────────────

const OLD: &str = "concept/low-flow";
const NEW: &str = "concept/low-flow-statistics";

/// `rename OLD NEW --dry-run --format json` plans moving `OLD` to `NEW`, and moves nothing.
///
/// `old` and `new` are two strings of one type, so the report's `from` and `to` are read back
/// against each: swapped, `from` names a node that does not exist and the plan is blocked. A
/// dropped `--dry-run` applies the plan, which both `applied` and the file on disk show, and a
/// dropped `--format` prints prose that does not parse.
#[test]
fn rename_old_new_and_dry_run_are_the_ones_the_report_states() {
    let e = common::Example::materialize("streamflow");
    let corpus = e.path().join(".yidam/corpus");

    let (stdout, stderr, code) = e.run(&["rename", OLD, NEW, "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(v["from"], format!("{OLD}.yml"), "{v}");
    assert_eq!(v["to"], format!("{NEW}.yml"), "{v}");
    assert_eq!(v["blocked"].as_array().map(Vec::len), Some(0), "{v}");
    assert_eq!(v["applied"], false, "{v}");
    assert!(
        corpus.join(format!("{OLD}.yml")).is_file(),
        "a dry run moved the node"
    );
    assert!(
        !corpus.join(format!("{NEW}.yml")).exists(),
        "a dry run moved the node"
    );
}

/// Without `--dry-run` the move is made, and without `--format` the report is prose — the
/// other half of the test above, so a `dry_run` or a `format` that is always set shows.
#[test]
fn rename_without_dry_run_moves_the_node_and_reports_as_text() {
    let e = common::Example::materialize("streamflow");
    let corpus = e.path().join(".yidam/corpus");

    let (stdout, stderr, code) = e.run(&["rename", OLD, NEW]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        serde_json::from_str::<Value>(&stdout).is_err(),
        "asked for text: {stdout}"
    );
    assert!(stdout.contains("inbound link(s)"), "{stdout}");
    assert!(!corpus.join(format!("{OLD}.yml")).exists(), "{stdout}");
    assert!(corpus.join(format!("{NEW}.yml")).is_file(), "{stdout}");
}

/// The question set cites nodes by id and the goal set expects them by id, so a rename changes the
/// id in both (#2670, #2718): counted with the links in the plan and the subject, and with no other
/// byte of either changed.
#[test]
fn rename_follows_the_node_into_the_question_set_and_the_goal_set() {
    let e = common::Example::materialize("streamflow");
    let set = e.path().join(".yidam/bench/questions.yml");
    let before = std::fs::read_to_string(&set).unwrap();
    let cited = before.matches("- reach/tailwater\n").count();
    let goal_set = e.path().join(".yidam/bench/goals.yml");
    let goals = std::fs::read_to_string(&goal_set).unwrap();
    let expected = goals.matches("- reach/tailwater.yml\n").count();
    assert!(cited > 0 && expected > 0);
    let args = ["rename", "reach/tailwater", "reach/below-the-dam"];

    let (stdout, stderr, code) = e.run(&[&args[..], &["--dry-run", "--format", "json"]].concat());
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    let edits = v["edits"].as_array().unwrap();
    let own = |e: &&Value| e["file"] == ".yidam/bench/questions.yml";
    assert_eq!(edits.iter().filter(own).count(), cited, "{v}");
    assert_eq!(std::fs::read_to_string(&set).unwrap(), before);
    let moved = ".yidam/corpus/reach/below-the-dam.yml";
    let links = edits.iter().filter(|e| e["file"] != moved).count() - cited - expected;
    let counted = format!(
        "{links} inbound link(s), {cited} question citation(s) and {expected} expected answer(s) \
         rewritten"
    );

    let (stdout, stderr, code) = e.run(&args);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert_eq!(stdout.matches(&counted).count(), 2, "{counted} in {stdout}");
    assert_eq!(
        std::fs::read_to_string(&set).unwrap(),
        before.replace("- reach/tailwater\n", "- reach/below-the-dam\n")
    );
    assert_eq!(
        std::fs::read_to_string(&goal_set).unwrap(),
        goals.replace("- reach/tailwater.yml\n", "- reach/below-the-dam.yml\n")
    );
    let (stdout, _, code) = e.run(&["lint"]);
    assert_eq!(code, 0, "{stdout}");
}

// ── schema ────────────────────────────────────────────────────────────────────

/// A repository that holds a schema file `yidam schema` did not write, so that a run without
/// `--force` is refused and one with it is not.
fn holding_a_foreign_schema() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    let dir = tmp.path().join(".yidam/schemas");
    std::fs::create_dir_all(tmp.path().join(".yidam/corpus")).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("corpus-node.json"), FOREIGN).unwrap();
    tmp
}

const FOREIGN: &str = "{\n  \"$comment\": \"written by hand\",\n  \"type\": \"object\"\n}\n";

fn schema_files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(".yidam/schemas"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

/// `schema --root R --force` replaces the foreign file under `R`.
///
/// A dropped `--root` resolves the empty directory the command ran in and is refused as no
/// corpus; a dropped `--force` is refused over the foreign file; a `--force` handed to
/// `settings` prints a mapping and writes nothing.
#[test]
fn schema_root_and_force_are_the_ones_the_write_shows() {
    let repo = holding_a_foreign_schema();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "schema".as_ref(),
            "--root".as_ref(),
            repo.path().as_os_str(),
            "--force".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let replaced =
        std::fs::read_to_string(repo.path().join(".yidam/schemas/corpus-node.json")).unwrap();
    assert_ne!(replaced, FOREIGN, "--force left the foreign file: {stdout}");
    assert!(schema_files(repo.path()).len() > 1, "{stdout}");
    assert!(
        !elsewhere.path().join(".yidam").exists(),
        "wrote into the directory it ran in"
    );
}

/// `schema --root R --settings` prints the mapping and writes nothing under `R`.
///
/// A dropped `--settings` writes, or is refused over the foreign file; a `--settings` handed
/// to `force` replaces it. Either way the directory no longer holds exactly the one file.
#[test]
fn schema_settings_prints_the_mapping_and_writes_nothing() {
    let repo = holding_a_foreign_schema();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "schema".as_ref(),
            "--root".as_ref(),
            repo.path().as_os_str(),
            "--settings".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(stdout.contains("yaml.schemas"), "{stdout}");
    assert_eq!(schema_files(repo.path()), ["corpus-node.json"], "{stdout}");
    assert_eq!(
        std::fs::read_to_string(repo.path().join(".yidam/schemas/corpus-node.json")).unwrap(),
        FOREIGN
    );
}

// ── overlay ───────────────────────────────────────────────────────────────────

/// `overlay T --backfill --backfill-ref R` overlays `T` and scans only `R..HEAD`.
///
/// Run from this checkout, which is the template an overlay copies from. The target holds
/// three commits and the ref names the first, so the scan is of two: a dropped
/// `--backfill-ref` scans all three, and a dropped `--backfill` scans none.
#[test]
fn overlay_target_backfill_and_its_ref_are_the_ones_the_scan_shows() {
    let target = repo();
    let t = target.path();
    commit(t, "a.txt", "a\n", "decide: the first");
    let first = out(t, &["rev-parse", "HEAD"]);
    commit(t, "b.txt", "b\n", "establish: the second");
    commit(t, "c.txt", "c\n", "open: the third");

    let (stdout, stderr, code) = yidam_in(
        &common::repo_root(),
        &[
            "overlay".as_ref(),
            "--backfill".as_ref(),
            t.as_os_str(),
            "--backfill-ref".as_ref(),
            first.as_ref(),
            "--ref".as_ref(),
            "HEAD".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(t.join(".yidam.toml").is_file(), "{stdout}");
    assert!(
        stdout.contains(&format!("yidam infrastructure overlaid on {}", t.display())),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("Backfill: scanning 2 commit(s) ({first}..HEAD)")),
        "{stdout}"
    );
}

/// Without `--backfill` nothing is scanned, and without a ref the whole history is — the other
/// halves of the test above, so a `backfill` or a ref that is always set shows.
#[test]
fn overlay_scans_nothing_unless_asked_and_everything_without_a_ref() {
    let plain = repo();
    commit(plain.path(), "a.txt", "a\n", "decide: the first");
    let (stdout, stderr, code) = yidam_in(
        &common::repo_root(),
        &[
            "overlay".as_ref(),
            plain.path().as_os_str(),
            "--ref".as_ref(),
            "HEAD".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(!stdout.contains("Backfill:"), "{stdout}");

    let whole = repo();
    commit(whole.path(), "a.txt", "a\n", "decide: the first");
    commit(whole.path(), "b.txt", "b\n", "establish: the second");
    let (stdout, stderr, code) = yidam_in(
        &common::repo_root(),
        &[
            "overlay".as_ref(),
            whole.path().as_os_str(),
            "--backfill".as_ref(),
            "--ref".as_ref(),
            "HEAD".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("Backfill: scanning 2 commit(s) (HEAD)"),
        "{stdout}"
    );
}

// ── doctor ────────────────────────────────────────────────────────────────────

/// The checks this test narrows to: one that warns on a materialised example, so that
/// `--strict` changes the verdict, and one more, so that a repeated `--only` is seen to keep
/// both.
const ONLY: [&str; 2] = ["index", "contract"];

/// `doctor --root R --only index --only contract --strict --format json` asks exactly those
/// two checks of `R`, and fails on their warnings.
///
/// A dropped `--root` reads the empty directory it ran in; a dropped `--only` asks every
/// check; a dropped `--strict` passes over the warnings and exits zero.
#[test]
fn doctor_root_only_and_strict_are_the_ones_the_report_states() {
    let e = common::Example::materialize("streamflow");
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "doctor".as_ref(),
            "--only".as_ref(),
            ONLY[0].as_ref(),
            "--root".as_ref(),
            e.path().as_os_str(),
            "--strict".as_ref(),
            "--only".as_ref(),
            ONLY[1].as_ref(),
            "--format".as_ref(),
            "json".as_ref(),
        ],
    );
    let v = json(&stdout);
    assert_eq!(
        canonical(Path::new(v["root"].as_str().unwrap())),
        canonical(&e.path()),
        "{v}"
    );
    let mut ids: Vec<&str> = v["checks"]
        .as_array()
        .unwrap_or_else(|| panic!("no checks: {v}"))
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    ids.sort_unstable();
    let mut want = ONLY.to_vec();
    want.sort_unstable();
    assert_eq!(ids, want, "{v}");
    assert!(
        v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["verdict"] == "warn"),
        "neither check warns, so this cannot tell --strict from its absence: {v}"
    );
    assert_eq!(v["strict"], true, "{v}");
    assert_eq!(v["passed"], false, "{v}");
    assert_eq!(code, 1, "{stdout}{stderr}");
}

/// Without `--strict` the same warnings pass — the other half, so a `strict` that is always
/// set shows.
#[test]
fn doctor_passes_over_warnings_unless_strict() {
    let e = common::Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["doctor", "--only", ONLY[0], "--format", "json"]);
    let v = json(&stdout);
    assert_eq!(v["strict"], false, "{v}");
    assert_eq!(code, 0, "{stdout}{stderr}");
}

// ── score ─────────────────────────────────────────────────────────────────────

/// `score --root R HEAD~2..HEAD --brief --format json` reads two commits of `R` and asks the
/// judged questions.
///
/// `R` holds four commits, so the range is read back as its count: a range that did not reach
/// the function reads some other number. A dropped `--brief` asks no question, and a dropped
/// `--root` reads the empty directory it ran in.
#[test]
fn score_root_range_and_brief_are_the_ones_the_report_states() {
    let r = crate::score_range::adopting();
    let d = r.path();
    let elsewhere = tempfile::tempdir().unwrap();

    let (stdout, stderr, code) = yidam_in(
        elsewhere.path(),
        &[
            "score".as_ref(),
            "--root".as_ref(),
            d.as_os_str(),
            "HEAD~2..HEAD".as_ref(),
            "--brief".as_ref(),
            "--format".as_ref(),
            "json".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(
        canonical(Path::new(v["root"].as_str().unwrap())),
        canonical(d),
        "{v}"
    );
    assert_eq!(v["score"]["commits"], 2, "{v}");
    assert!(
        !v["score"]["questions"].as_array().unwrap().is_empty(),
        "--brief asked no question: {v}"
    );
}

/// Without `--brief` no question is asked, and the prose is the default — the other half, so
/// a `brief` or a `format` that is always set shows.
#[test]
fn score_asks_no_question_unless_brief() {
    let r = crate::score_range::adopting();
    let d = r.path();

    let (stdout, stderr, code) = yidam_in(
        d,
        &[
            "score".as_ref(),
            "HEAD~3..HEAD".as_ref(),
            "--format".as_ref(),
            "json".as_ref(),
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    let v = json(&stdout);
    assert_eq!(v["score"]["commits"], 3, "{v}");
    assert_eq!(
        v["score"]["questions"].as_array().map(Vec::len),
        Some(0),
        "{v}"
    );

    let (stdout, stderr, code) = yidam_in(d, &["score".as_ref(), "HEAD~3..HEAD".as_ref()]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        serde_json::from_str::<Value>(&stdout).is_err(),
        "asked for text: {stdout}"
    );
}
