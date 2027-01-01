//! What `lint` says of decision records (#3312, #3114, #3188).
//!
//! - A `source:` names a record that another record supersedes: `source-decision-superseded`.
//! - A `supersedes:` names no record: `supersedes-unresolved`.
//! - Records `yidam backfill` wrote are one `decision-uncited` finding with a count.
//! - A `yidam:` block in a record that does not read is `findings-malformed`, an error.
//!
//! A test names every finding its corpus has, because one fault has to be one finding.

use std::path::Path;

use serde_json::Value;

use crate::common::{self, git};

/// One finding: its check, its severity and what it is about.
type Row = (String, String, String);

fn write(root: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        // Joined part by part, so the path is native on Windows.
        let path = rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn corpus(files: &[(&str, &str)]) -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    write(src.path(), files);
    common::stage(src.path(), "genesis: what lint says of decisions")
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn report(root: &Path) -> Value {
    common::run(root, &["lint", "--root", ".", "--warn", "--format", "json"]).json()
}

/// Every finding with its detail and its line, less `decision-uncited` where `uncited` is false.
fn found(root: &Path, uncited: bool) -> Vec<(Row, String, Option<u64>)> {
    let doc = report(root);
    let mut out = Vec::new();
    for check in doc["checks"].as_array().unwrap() {
        if check["id"] == "decision-uncited" && !uncited {
            continue;
        }
        for v in check["violations"].as_array().unwrap() {
            let row = (text(&check["id"]), text(&v["severity"]), text(&v["node"]));
            out.push((row, text(&v["detail"]), v["span"]["line"].as_u64()));
        }
    }
    out
}

fn rows(root: &Path) -> Vec<Row> {
    found(root, false)
        .into_iter()
        .map(|(row, ..)| row)
        .collect()
}

fn row(check: &str, severity: &str, node: &str) -> Row {
    (check.into(), severity.into(), node.into())
}

const PLACE: &str = "\
class: place
label: Place
description: A place on the river.
properties:
  - name: readings
    type: list
    required: false
    fields:
      - name: text
        type: string
      - name: standing
        type: claim
      - name: source
        type: string
edges:
  - relationship: below
    target: place
    direction: out
    description: One place is downstream of another.
";

const CANYON: &str = ".yidam/corpus/place/canyon.yml";
const TAILWATER: &str = ".yidam/corpus/place/tailwater.yml";
const ENTRY: &str = "---\nname: Gauge\nobtained: true\n---\nA gauge record.\n";

/// The far end of every edge here, which cites the catalog entry so that nothing is uncited.
const FAR: &str = "\
class: place
label: Tailwater
description: Below the dam.
links:
  - target: canyon.yml
    relationship: below
    claim_tag: verified
    source: gauge
";

/// A place whose one edge rests on `source`.
fn resting_on(source: &str) -> String {
    format!(
        "class: place\nlabel: Canyon\ndescription: The canyon.\nlinks:\n  \
         - target: tailwater.yml\n    relationship: below\n    claim_tag: verified\n    \
         source: {source}\n"
    )
}

/// The corpus with the given records in `.yidam/decisions/`, its one edge resting on `source`.
fn with(source: &str, records: &[(&str, &str)]) -> tempfile::TempDir {
    let near = resting_on(source);
    let named: Vec<(String, &str)> = records
        .iter()
        .map(|(stem, yaml)| (format!(".yidam/decisions/{stem}.yml"), *yaml))
        .collect();
    let mut files = vec![
        (".yidam/corpus/place.ont.yml", PLACE),
        (".yidam/catalog/gauge.md", ENTRY),
        (TAILWATER, FAR),
        (CANYON, near.as_str()),
    ];
    files.extend(named.iter().map(|(rel, yaml)| (rel.as_str(), *yaml)));
    corpus(&files)
}

const SUPERSEDED: &str = "source-decision-superseded";
const UNRESOLVED: &str = "supersedes-unresolved";

// ── an edge on a record that was replaced ───────────────────────────────────

/// The case #3312 reports, both halves of it: one edge rests on a replaced record, and the record
/// that replaced it also names one that is not there.
#[test]
fn an_edge_on_a_superseded_record_and_a_supersedes_that_names_none_are_each_a_warning() {
    let root = with(
        "three-classes",
        &[
            ("three-classes", "id: three-classes\nsummary: Three.\n"),
            (
                "four-classes",
                "id: four-classes\nsummary: Four.\nsupersedes: [three-classes, no-such-record]\n",
            ),
        ],
    );
    let all = found(root.path(), false);
    let got: Vec<Row> = all.iter().map(|(r, ..)| r.clone()).collect();
    let four = ".yidam/decisions/four-classes.yml";
    assert_eq!(
        got,
        [
            row(SUPERSEDED, "warn", CANYON),
            row(UNRESOLVED, "warn", four)
        ]
    );
    // It names the edge and the later record, on the line that names the old one.
    let (_, detail, line) = &all[0];
    for part in ["`three-classes`", "`four-classes` supersedes", "`below`"] {
        assert!(detail.contains(part), "{part} is not in: {detail}");
    }
    assert_eq!(*line, Some(8));
    let (_, detail, line) = &all[1];
    assert!(detail.contains("`no-such-record`"), "{detail}");
    assert_eq!(*line, Some(3));

    // Warnings: the gate passes.
    common::run(root.path(), &["lint", "--root", "."]).ok();
}

/// A record is reached by its `id:` and by its file name, from either end.
#[test]
fn a_record_is_superseded_by_id_or_by_file_name() {
    let old = ("0001-old", "id: old\nsummary: Old.\n");
    for source in ["old", "0001-old"] {
        for name in ["old", "0001-old"] {
            let new = format!("id: new\nsummary: New.\nsupersedes: {name}\n");
            let root = with(source, &[old, ("0002-new", &new)]);
            let want = [row(SUPERSEDED, "warn", CANYON)];
            assert_eq!(rows(root.path()), want, "{source} by {name}");
        }
    }
}

#[test]
fn an_edge_on_a_record_that_stands_is_not_reported() {
    let records = [
        ("a", "id: a\nsummary: A.\n"),
        ("b", "id: b\nsummary: B.\nsupersedes: a\n"),
        ("c", "id: c\nsummary: C.\nsupersedes: c\n"),
    ];
    // The one that replaced another, and one that names itself.
    for source in ["b", "c"] {
        assert_eq!(rows(with(source, &records).path()), [], "{source}");
    }
}

/// A chain names the record that came next and the one that stands now. Two records that replace
/// each other are each reported, and neither is called the later.
#[test]
fn a_chain_and_a_loop_say_which_record_to_read() {
    let chain = [
        ("a", "id: a\nsummary: A.\n"),
        ("b", "id: b\nsummary: B.\nsupersedes: a\n"),
        ("c", "id: c\nsummary: C.\nsupersedes: b\n"),
    ];
    let root = with("a", &chain);
    let all = found(root.path(), false);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0]
        .1
        .contains("`b` supersedes. The latest in that line is `c`"));

    let pair = [
        ("a", "id: a\nsummary: A.\nsupersedes: b\n"),
        ("b", "id: b\nsummary: B.\nsupersedes: a\n"),
    ];
    for (source, other) in [("a", "b"), ("b", "a")] {
        let root = with(source, &pair);
        let all = found(root.path(), false);
        assert_eq!(all.len(), 1, "{all:?}");
        let want = format!("`{other}` supersedes. What replaced it was replaced in turn");
        assert!(all[0].1.contains(&want), "{}", all[0].1);
    }
}

/// One fault is one finding. A name nothing has stays with `edge-source-unresolved`. A record
/// that does not parse stays with `malformed-yaml`, and the record it meant to replace stands.
#[test]
fn a_dead_name_and_a_record_that_does_not_parse_are_one_finding_each() {
    let old = ("old", "id: old\nsummary: Old.\n");
    let new = ("new", "id: new\nsummary: New.\nsupersedes: old\n");
    assert_eq!(
        rows(with("gone", &[old, new]).path()),
        [row("edge-source-unresolved", "error", CANYON)]
    );

    let broken = ("new", "id: new\nsupersedes: old\nsummary: \"unclosed\n");
    assert_eq!(
        rows(with("old", &[old, broken]).path()),
        [row("malformed-yaml", "error", ".yidam/decisions/new.yml")]
    );
    // The old record is the broken one. It still has its file name, so it is still replaced.
    let broken = ("old", "id: old\nsummary: \"unclosed\n");
    assert_eq!(
        rows(with("old", &[broken, new]).path()),
        [
            row("malformed-yaml", "error", ".yidam/decisions/old.yml"),
            row(SUPERSEDED, "warn", CANYON),
        ]
    );
}

/// A name both a record and a catalog entry have is the record, as `edge-source-unresolved` reads
/// it. A path names the entry, and no record.
#[test]
fn a_name_a_record_and_an_entry_share_is_the_record_and_a_path_is_the_entry() {
    let records = [
        ("gauge", "id: gauge\nsummary: Which gauge is read.\n"),
        ("new", "id: new\nsummary: New.\nsupersedes: gauge\n"),
    ];
    // The far edge writes `source: gauge` in every corpus here, so it is reported in both.
    let root = with("gauge", &records);
    assert_eq!(
        rows(root.path()),
        [
            row(SUPERSEDED, "warn", CANYON),
            row(SUPERSEDED, "warn", TAILWATER),
        ]
    );
    let root = with("../../catalog/gauge.md", &records);
    assert_eq!(rows(root.path()), [row(SUPERSEDED, "warn", TAILWATER)]);
}

/// An entry of an evidenced list names what it rests on as an edge does.
#[test]
fn an_evidenced_entry_on_a_superseded_record_is_reported() {
    let root = with(
        "gauge",
        &[
            ("old", "id: old\nsummary: Old.\n"),
            ("new", "id: new\nsummary: New.\nsupersedes: old\n"),
        ],
    );
    let node = format!(
        "{}properties:\n  readings:\n    - text: Low flow is the seven-day mean.\n      \
         standing: verified\n      source: old\n",
        resting_on("gauge")
    );
    write(root.path(), &[(CANYON, &node)]);
    let all = found(root.path(), false);
    assert_eq!(all.len(), 1, "{all:?}");
    let (got, detail, line) = &all[0];
    assert_eq!(*got, row(SUPERSEDED, "warn", CANYON));
    assert!(detail.contains("`readings` item 1"), "{detail}");
    assert_eq!(*line, Some(13));
}

/// Both halves hold where the corpus is below the top of its repository.
#[test]
fn a_corpus_in_a_subdirectory_reads_its_own_records() {
    let inner = with(
        "old",
        &[
            ("old", "id: old\nsummary: Old.\n"),
            ("new", "id: new\nsummary: New.\nsupersedes: [old, gone]\n"),
        ],
    );
    let outer = tempfile::tempdir().unwrap();
    let at = outer.path().join("research");
    std::fs::rename(inner.path().join(".yidam"), {
        std::fs::create_dir_all(&at).unwrap();
        at.join(".yidam")
    })
    .unwrap();
    git::init(outer.path(), "a@yidam.test", "A");
    git::git(outer.path(), &["add", "-A"]);
    git::git(outer.path(), &["commit", "-q", "-m", "genesis: below"]);
    assert_eq!(
        rows(&at),
        [
            row(SUPERSEDED, "warn", CANYON),
            row(UNRESOLVED, "warn", ".yidam/decisions/new.yml"),
        ]
    );
}

// ── records `backfill` wrote ────────────────────────────────────────────────

/// A corpus with `n` commits worth a record, one record a person wrote, and `backfill` run.
fn backfilled(n: usize) -> tempfile::TempDir {
    let root = with("gauge", &[("by-hand", "id: by-hand\nsummary: Ours.\n")]);
    more_commits(root.path(), 0..n);
    common::run(root.path(), &["backfill"]).ok();
    root
}

fn more_commits(root: &Path, range: std::ops::Range<usize>) {
    for i in range {
        let message = format!("establish: claim number {i}");
        git::git(root, &["commit", "-q", "--allow-empty", "-m", &message]);
    }
}

fn uncited(root: &Path) -> Vec<(String, String)> {
    found(root, true)
        .into_iter()
        .filter(|((check, ..), ..)| check == "decision-uncited")
        .map(|((_, _, node), detail, _)| (node, detail))
        .collect()
}

const BY_HAND: &str = ".yidam/decisions/by-hand.yml";
const DIRECTORY: &str = ".yidam/decisions";

/// The number of lines does not grow with the history, and the record a person wrote is named.
#[test]
fn a_backfilled_corpus_has_one_line_for_its_records_and_one_for_each_of_ours() {
    let root = backfilled(12);
    let first = uncited(root.path());
    let nodes: Vec<&str> = first.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(nodes, [BY_HAND, DIRECTORY]);
    assert!(first[1].1.starts_with("12 records"), "{}", first[1].1);

    // One more record changes the count and nothing else.
    more_commits(root.path(), 12..13);
    common::run(root.path(), &["backfill"]).ok();
    let second = uncited(root.path());
    assert_eq!(second[0], first[0]);
    assert_eq!(second[1].0, DIRECTORY);
    assert_eq!(second[1].1, first[1].1.replacen("12", "13", 1));
}

/// A record something refers to leaves the count. One a person added to is named as theirs.
#[test]
fn a_cited_or_curated_record_is_not_in_the_count() {
    let root = backfilled(3);
    let dir = root.path().join(".yidam").join("decisions");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != "by-hand.yml")
        .collect();
    names.sort();
    assert_eq!(names.len(), 3);

    let cites = format!("The gauge is why: decisions/{}\n", names[0]);
    write(root.path(), &[("README.md", &cites)]);
    let curated = dir.join(&names[1]);
    let text = std::fs::read_to_string(&curated).unwrap();
    std::fs::write(&curated, format!("{text}rationale: The gauge moved.\n")).unwrap();
    git::git(root.path(), &["add", "-A"]);
    git::git(root.path(), &["commit", "-q", "-m", "revise: curate one"]);

    let got = uncited(root.path());
    let mut nodes: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(nodes.pop(), Some(DIRECTORY));
    let named = format!(".yidam/decisions/{}", names[1]);
    nodes.sort_unstable();
    let mut want = [named.as_str(), BY_HAND];
    want.sort_unstable();
    assert_eq!(nodes, want);
    assert!(got[2].1.starts_with("1 record that"), "{}", got[2].1);
}

/// The directory is no file, and each format has a place for a finding that is on none.
#[test]
fn the_count_is_in_every_format() {
    let root = backfilled(4);
    let run = |format: &str| {
        let args = ["lint", "--root", ".", "--warn", "--format", format];
        let run = common::run(root.path(), &args);
        run.ok();
        run.stdout
    };
    let says = "4 records that `yidam backfill` wrote";
    for format in ["text", "github"] {
        let out = run(format);
        let lines = out.lines().filter(|l| l.contains(says));
        // `github` prints a finding in the log and again as an annotation.
        assert_eq!(lines.count(), if format == "text" { 1 } else { 2 }, "{out}");
    }
    let log = run("github");
    let at = format!("notice [decision-uncited] {DIRECTORY}: {says}");
    assert!(log.contains(&at), "{log}");

    let sarif: Value = serde_json::from_str(&run("sarif")).unwrap();
    let notes = &sarif["runs"][0]["invocations"][0]["toolExecutionNotifications"];
    let said: Vec<&Value> = notes
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["associatedRule"]["id"] == "decision-uncited")
        .collect();
    assert_eq!(said.len(), 1, "{notes}");
    assert!(text(&said[0]["message"]["text"]).starts_with(&format!("{DIRECTORY}: {says}")));
}

// ── the `yidam:` block of a record ──────────────────────────────────────────

/// A block that does not read is an error, and one that reads or is not there is nothing.
#[test]
fn a_record_whose_yidam_block_does_not_read_fails_the_gate() {
    const READS: &str = "id: asked\nsummary: Asked.\nyidam:\n  findings:\n    \
                         - id: 7f3a1c94b2e1\n      check: orphan-in\n      \
                         opened_at: 4f2a1c9\n      detail: 'nothing links here'\n      \
                         standing: open\n";
    let plain = ("plain", "id: plain\nsummary: What yidam keeps.\n");
    let root = with("gauge", &[plain, ("asked", READS)]);
    assert_eq!(rows(root.path()), []);

    let words = (
        ".yidam/decisions/words.yml",
        "id: words\nsummary: Words.\nyidam: {findings: words}\n",
    );
    write(root.path(), &[words]);
    assert_eq!(
        rows(root.path()),
        [row("findings-malformed", "error", words.0)]
    );
    let gate = common::run(root.path(), &["lint", "--root", "."]);
    assert_eq!(gate.code, 1, "{}{}", gate.stdout, gate.stderr);

    // A file that is not YAML has one finding, and it is not about the block.
    write(
        root.path(),
        &[(words.0, "id: \"words\nyidam: {findings: words}\n")],
    );
    assert_eq!(rows(root.path()), [row("malformed-yaml", "error", words.0)]);
}
