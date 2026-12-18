//! The arguments of `due`, `count`, `signal`, `graph`, `neighbors`, `decisions-log`,
//! `samudaya-audit` and `vocabulary` reach the command through the binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to the command's function. A parser test holds that a flag lands in its field; it
//! cannot see `run` drop one. These tests read each value back out of what the command prints
//! or writes, in a staged repository the command is pointed at with `--root` and run from an
//! empty directory that holds no repository. A `--root` the struct dropped falls back to that
//! directory, where every command either refuses or reads nothing, and no assertion below
//! holds of nothing.
//!
//! The five commands that take `--format` are run with `--format json`, read as a report, and
//! without it, read as the prose they have always printed. A `run` that forced either format
//! fails one of the two. A positional or a value is read back under two different values, so
//! that a `run` which passed a constant in its place fails one of them.
//!
//! The staged repository is `examples/streamflow`, committed, plus what the commands need to
//! say something particular to it: a `[due]` interval one open question is already past, a
//! signal table, two REGEN blocks in a note, a decisions README with its block, one samudaya
//! seed and a vendored `GRAPH.md` with one row. Nothing here reaches a network: there is no
//! `.yidam.toml`, so `due`'s template clock has no origin to ask.

use crate::common;

use std::path::Path;

use common::{repo_root, tracked_under};
use serde_json::{json, Value};

const EXAMPLE: &str = "examples/streamflow/";

const NOTES: &str = "\
Concepts: <!-- REGEN: yidam count concept -->0<!-- /REGEN -->.
Share: <!-- REGEN: yidam signal gage/valley-bridge share -->0<!-- /REGEN -->.
";

const FIGURES: &str = "\
format_version: 1
signals:
  - node: gage/valley-bridge
    share: 0.5
";

const DECISIONS: &str = "\
# Decisions

<!-- REGEN: yidam decisions-log -->
_nothing any generator would write_
<!-- /REGEN -->
";

/// `examples/streamflow` as its own repository, with the files the module comment names,
/// committed once.
fn staged() -> tempfile::TempDir {
    let root = repo_root();
    let dir = tempfile::tempdir().unwrap();
    for tracked in tracked_under(&root, EXAMPLE) {
        let to = dir.path().join(tracked.strip_prefix(EXAMPLE).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&tracked), &to).unwrap();
    }
    let files = [
        (".yidam/config.toml", "[due]\nquestions_after = 1\n"),
        (".yidam/computed/figures.yml", FIGURES),
        ("NOTES.md", NOTES),
        (".yidam/decisions/README.md", DECISIONS),
        (
            "samudaya/reach.md",
            "---\nkind: axiom\n---\n\n# Reach\n\nA reach is measured by a gage.\n",
        ),
        (
            ".yidam/.vendor/prelude/GRAPH.md",
            "| Verb | When |\n|---|---|\n| `establish` | the staged sense |\n",
        ),
    ];
    for (rel, text) in files {
        let to = dir.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    let git = |args: &[&str]| common::git::git_at(dir.path(), args, common::git::FIXTURE_DATE);
    common::git::init(dir.path(), "readers@yidam.test", "Readers");
    git(&["add", "-A"]);
    git(&[
        "commit",
        "-q",
        "-m",
        "genesis: streamflow and what the readers read",
    ]);
    dir
}

/// Run the binary from a directory that holds no repository.
fn run(args: &[&str]) -> (String, String, i32) {
    let elsewhere = tempfile::tempdir().unwrap();
    let o = common::yidam()
        .current_dir(elsewhere.path())
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `command [before] --root <root> [after]`; stdout, stderr and the exit code.
fn run_at(command: &str, before: &[&str], root: &Path, after: &[&str]) -> (String, String, i32) {
    let mut argv = vec![command];
    argv.extend_from_slice(before);
    argv.extend_from_slice(&["--root", path(root)]);
    argv.extend_from_slice(after);
    run(&argv)
}

/// `run_at`, which must exit 0; stdout.
fn ok_at(command: &str, before: &[&str], root: &Path, after: &[&str]) -> String {
    let (stdout, stderr, code) = run_at(command, before, root, after);
    assert_eq!(code, 0, "{command}: {stdout}{stderr}");
    stdout
}

fn report(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"))
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

// ── due ───────────────────────────────────────────────────────────────────────

/// Without `--strict`, a clock that is due is reported and the run still exits 0; the prose
/// names the staged root.
#[test]
fn due_without_strict_reports_the_due_clock_and_exits_zero() {
    let r = staged();
    let stdout = ok_at("due", &[], r.path(), &[]);
    assert!(
        stdout.starts_with(&format!("yidam due — {}\n", path(r.path()))),
        "{stdout}"
    );
    assert!(
        stdout.contains("  due   questions  4 of 4 open question(s) past 1 commit(s)"),
        "{stdout}"
    );
}

/// `--strict` turns the same due clock into a nonzero exit.
#[test]
fn due_strict_exits_nonzero_on_the_due_clock() {
    let r = staged();
    let (stdout, stderr, code) = run_at("due", &[], r.path(), &["--strict"]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    assert!(stdout.contains("  due   questions  "), "{stdout}");
}

/// `--format json` is the report of the staged root, and it carries `--strict` as given.
#[test]
fn due_json_is_the_report_of_the_staged_root_and_carries_strict() {
    let r = staged();
    let v = report(&ok_at("due", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(v["strict"], json!(false));
    let questions = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "questions")
        .unwrap();
    assert_eq!(questions["state"], json!("due"));

    let (stdout, stderr, code) = run_at("due", &[], r.path(), &["--format", "json", "--strict"]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    assert_eq!(report(&stdout)["strict"], json!(true));
}

// ── count ─────────────────────────────────────────────────────────────────────

/// The query word is the one counted: two words, two answers.
#[test]
fn count_counts_the_query_it_is_given() {
    let r = staged();
    assert_eq!(ok_at("count", &["concept"], r.path(), &[]), "4\n");
    assert_eq!(ok_at("count", &["reach"], r.path(), &[]), "2\n");
}

#[test]
fn count_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let mut v = report(&ok_at("count", &["reach"], r.path(), &["--format", "json"]));
    v.as_object_mut().unwrap().remove("yidam");
    assert_eq!(
        v,
        json!({
            "format_version": "1",
            "root": path(r.path()),
            "query": "reach",
            "matched": 2,
            "rejected": null,
        })
    );
}

/// `regen count` refreshes the staged root's `count` blocks, and only those. Bare `count` reads
/// them and writes nothing (#2445).
#[test]
fn count_without_a_query_refreshes_the_blocks_of_the_staged_root() {
    let r = staged();
    let before = read(r.path(), "NOTES.md");
    ok_at("count", &[], r.path(), &[]);
    assert_eq!(read(r.path(), "NOTES.md"), before, "bare `count` wrote");
    ok_at("regen", &["count"], r.path(), &[]);
    assert_eq!(
        read(r.path(), "NOTES.md"),
        "Concepts: <!-- REGEN: yidam count concept -->4<!-- /REGEN -->.\n\
         Share: <!-- REGEN: yidam signal gage/valley-bridge share -->0<!-- /REGEN -->.\n"
    );
}

// ── signal ────────────────────────────────────────────────────────────────────

/// The words reach the command in order, wherever `--root` sits among them; a modifier is
/// one of them.
#[test]
fn signal_reads_the_row_its_words_name() {
    let r = staged();
    assert_eq!(
        ok_at("signal", &["gage/valley-bridge", "share"], r.path(), &[]),
        "0.5\n"
    );
    assert_eq!(
        ok_at(
            "signal",
            &["gage/valley-bridge"],
            r.path(),
            &["share", "percent"]
        ),
        "50.0%\n"
    );
}

/// No words refreshes the staged root's `signal` blocks, and only those.
#[test]
fn signal_without_words_refreshes_the_blocks_of_the_staged_root() {
    let r = staged();
    let before = read(r.path(), "NOTES.md");
    ok_at("signal", &[], r.path(), &[]);
    assert_eq!(read(r.path(), "NOTES.md"), before, "bare `signal` wrote");
    ok_at("regen", &["signal"], r.path(), &[]);
    assert_eq!(
        read(r.path(), "NOTES.md"),
        "Concepts: <!-- REGEN: yidam count concept -->0<!-- /REGEN -->.\n\
         Share: <!-- REGEN: yidam signal gage/valley-bridge share -->0.5<!-- /REGEN -->.\n"
    );
}

// ── graph ─────────────────────────────────────────────────────────────────────

#[test]
fn graph_without_a_format_is_the_edge_list_of_the_staged_root() {
    let r = staged();
    let stdout = ok_at("graph", &[], r.path(), &[]);
    assert!(
        stdout.starts_with(
            "8 node(s), 3 class(es), 21 edge(s)\n  \
             concept/base-flow-separation.yml -[instance-of]-> concept.ont.yml\n"
        ),
        "{stdout}"
    );
}

#[test]
fn graph_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at("graph", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(v["nodes"].as_array().unwrap().len(), 8);
}

// ── neighbors ─────────────────────────────────────────────────────────────────

/// The node named is the node read, one hop out by default.
#[test]
fn neighbors_of_two_nodes_are_their_own() {
    let r = staged();
    assert_eq!(
        ok_at("neighbors", &["reach/tailwater"], r.path(), &[]),
        "Tailwater reach — reach/tailwater.yml\n\
         4 neighbour(s) within 1 hop(s)\n  \
         -→ instance-of reach.ont.yml  (reach.ont.yml)\n  \
         -→ measured-by Canyon Outlet gage  (gage/canyon-outlet.yml)\n  \
         -→ exhibits Hydropeaking  (concept/hydropeaking.yml)\n  \
         ←- downstream-of Lower canyon reach  (reach/lower-canyon.yml)\n"
    );
    assert_eq!(
        ok_at("neighbors", &["gage/valley-bridge"], r.path(), &[]),
        "Valley Bridge gage — gage/valley-bridge.yml\n\
         3 neighbour(s) within 1 hop(s)\n  \
         -→ instance-of gage.ont.yml  (gage.ont.yml)\n  \
         -→ sources-from Base-flow separation  (concept/base-flow-separation.yml)\n  \
         ←- measured-by Lower canyon reach  (reach/lower-canyon.yml)\n"
    );
}

#[test]
fn neighbors_depth_is_the_number_of_hops_walked() {
    let r = staged();
    let stdout = ok_at(
        "neighbors",
        &["reach/tailwater"],
        r.path(),
        &["--depth", "2"],
    );
    assert!(
        stdout
            .starts_with("Tailwater reach — reach/tailwater.yml\n9 neighbour(s) within 2 hop(s)\n"),
        "{stdout}"
    );
}

#[test]
fn neighbors_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at(
        "neighbors",
        &["gage/valley-bridge"],
        r.path(),
        &["--depth", "2", "--format", "json"],
    ));
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(
        (&v["node"], &v["depth"], &v["label"]),
        (
            &json!("gage/valley-bridge.yml"),
            &json!(2),
            &json!("Valley Bridge gage")
        )
    );
    assert_eq!(v["neighbors"].as_array().unwrap().len(), 9);
}

// ── decisions-log ─────────────────────────────────────────────────────────────

const DECISIONS_TABLE: &str = "\
| Decision | Summary |
|---|---|
| [base-flow-index-carries-its-method](base-flow-index-carries-its-method.yml) | A base-flow index is a derived quantity carrying its method, never a reach property. |
| [three-classes](three-classes.yml) | The ontology is reach, gage, and concept — measurement is not a class. |
";

/// The log of the staged root's decisions is printed by `decisions-log`, and written into its
/// README's block by `regen decisions-log`.
#[test]
fn decisions_log_writes_the_decisions_of_the_staged_root() {
    let r = staged();
    let readme = r.path().join(".yidam/decisions/README.md");
    assert_eq!(ok_at("decisions-log", &[], r.path(), &[]), DECISIONS_TABLE);
    assert!(ok_at("regen", &["decisions-log"], r.path(), &[])
        .ends_with(&format!("  updated {}\n", readme.display())));
    assert_eq!(
        read(r.path(), ".yidam/decisions/README.md"),
        format!(
            "# Decisions\n\n<!-- REGEN: yidam decisions-log -->\n{DECISIONS_TABLE}<!-- /REGEN -->\n"
        )
    );
}

// ── samudaya-audit ────────────────────────────────────────────────────────────

#[test]
fn samudaya_audit_counts_the_seeds_of_the_staged_root() {
    let r = staged();
    assert_eq!(
        ok_at("samudaya-audit", &[], r.path(), &[]),
        "\nSeeds found: 1 (across 1 kind(s))\n  axiom: 1\n\n\
         A derived repo will inherit 1 seeds covering 1 kind(s).\n"
    );
}

// ── vocabulary ────────────────────────────────────────────────────────────────

/// Without `--check` or a format, the list carries the staged root's `GRAPH.md` row.
#[test]
fn vocabulary_without_a_format_lists_the_staged_root_s_sense() {
    let r = staged();
    let stdout = ok_at("vocabulary", &[], r.path(), &[]);
    assert!(
        stdout.starts_with(
            "Epistemic — understanding was added, revised, or retracted\n  \
             establish    the staged sense\n  revise\n"
        ),
        "{stdout}"
    );
}

#[test]
fn vocabulary_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let v = report(&ok_at("vocabulary", &[], r.path(), &["--format", "json"]));
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(v["source"], json!(".yidam/.vendor/prelude/GRAPH.md"));
    assert_eq!(
        v["verbs"][0],
        json!({"verb": "establish", "kind": "epistemic", "when": "the staged sense"})
    );
    assert_eq!(v["subject"], Value::Null);
}

/// `--check` judges the subject it is given: one in the vocabulary passes, one without a verb
/// fails, and the report carries the subject's text.
#[test]
fn vocabulary_check_judges_the_subject_it_is_given() {
    let r = staged();
    let good = "establish: a gage measures the tailwater reach";
    assert_eq!(
        ok_at("vocabulary", &[], r.path(), &["--check", good]),
        format!("\"{good}\"\n  verb `establish` · epistemic · in the vocabulary\n")
    );

    let bad = "a subject with no verb";
    let (stdout, stderr, code) = run_at("vocabulary", &[], r.path(), &["--check", bad]);
    assert_eq!(code, 1, "{stdout}{stderr}");
    assert!(
        stdout.starts_with(&format!("\"{bad}\"\n  verb (none)")),
        "{stdout}"
    );
    assert!(stdout.contains("[no-verb]"), "{stdout}");

    let (stdout, stderr, code) = run_at(
        "vocabulary",
        &[],
        r.path(),
        &["--check", bad, "--format", "json"],
    );
    assert_eq!(code, 1, "{stdout}{stderr}");
    assert_eq!(report(&stdout)["subject"]["text"], json!(bad));
}
