//! `yidam due` — the properties that are about the process rather than the arithmetic.
//!
//! Three of them, and each is a way the command could quietly become something else.
//!
//! **It writes nothing.** It reads the same `index_status_data` and catalog walk `status`
//! reads, and `status` is in `cmd::regen::GENERATORS` and rewrites a README block in whatever
//! repository it is pointed at. A command meant to be run from a cron job against a live
//! checkout must never acquire that.
//!
//! **Being owed does not fail a run.** The whole argument for a separate report is that a
//! corpus with three expired sources is doing what it is meant to do. A `due` that exits
//! nonzero teaches people to write `|| true`, and then the report is off.
//!
//! **The report says the same thing in both formats.** The prose and the JSON are read by
//! different consumers and must not be able to disagree about how much is owed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::common;
use crate::common::run;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic")
}

/// The reports fixture, committed, with every clock declared and every one of them due.
///
/// A phase branch that has not settled, a catalog entry retrieved long before the TTL it is
/// given, and an open question — so the run under test is the loud one. A fixture where
/// nothing is due would pass the "exits zero" assertion for the wrong reason.
fn stage() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_dir().join("repo");
    for entry in walkdir::WalkDir::new(&src)
        .into_iter()
        .filter_map(Result::ok)
    {
        let rel = entry.path().strip_prefix(&src).unwrap();
        let dest = tmp.path().join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
    let root = tmp.path();
    let git = |args: &[&str]| common::git::git_at(root, args, common::git::FIXTURE_DATE);

    std::fs::create_dir_all(root.join(".yidam/catalog")).unwrap();
    std::fs::write(
        root.join(".yidam/catalog/gauge.md"),
        "---\nid: gauge\nretrieved: \"2020-01-01\"\nttl_days: 30\n\
         location:\n  - kind: url\n    value: https://example.test/gauge\n---\n\nA gauge record.\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".yidam/corpus/concept")).unwrap();
    std::fs::write(
        root.join(".yidam/corpus/concept/datum.yml"),
        "class: concept\nlabel: Datum\ndescription: |\n  Which datum the gauge reads is `[open]`.\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[catalog]\nttl_days = 30\n\n[due]\nquestions_after = 1\nphases_after = 1\nindex_after = 1\n",
    )
    .unwrap();

    common::git::init(root, "fixture@yidam.test", "Fixture");
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "genesis: reports fixture"]);
    // A phase that has not settled, so the phases clock has something to be late about.
    git(&["checkout", "-q", "-b", "phase/survey"]);
    std::fs::write(
        root.join(".yidam/corpus/concept/inflight.yml"),
        "class: concept\nlabel: In flight\n",
    )
    .unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "scope: the survey"]);
    git(&["checkout", "-q", "main"]);
    tmp
}

/// Every file's content, keyed by relative path. `.git/` is excluded — any git command
/// churns it, and it is not what "writes nothing" is about.
fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(root).unwrap().to_path_buf(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

fn json(root: &Path) -> serde_json::Value {
    let r = run(root, &["due", "--format", "json"]);
    serde_json::from_str(&r.stdout).expect("valid JSON")
}

/// The property a command run on a schedule against a live checkout has to keep.
#[test]
fn due_changes_nothing_on_disk() {
    let tmp = stage();
    let before = contents(tmp.path());
    assert!(!before.is_empty(), "the fixture staged nothing");

    let r = run(tmp.path(), &["due"]);
    assert_eq!(
        contents(tmp.path()),
        before,
        "due wrote to the repository it was pointed at"
    );
    // And it did have something to say — otherwise this passes for the uninteresting reason
    // that nothing needed reporting.
    assert!(r.stdout.contains("due   "), "{}", r.stdout);
}

/// Every clock this binary can discharge is due, and it still exits zero. The reading this
/// report exists to prevent is that a number in it is a defect.
///
/// Three or four by build, and the difference is the whole of #1061: the index clock is
/// discharged by `yidam index build`, which is behind the `vector-read` feature, so in a binary
/// without it the row is [`unbuildable`] rather than due. The expected count is written as a
/// `cfg!` rather than loosened to `>= 3` because the point of the assertion is that the
/// fixture owes on *everything available*, and a floor would pass on a build that had
/// quietly stopped measuring one.
///
/// [`unbuildable`]: the_index_clock_in_a_build_that_cannot_make_one
#[test]
fn a_repository_that_owes_on_every_clock_still_exits_zero() {
    let tmp = stage();
    let v = json(tmp.path());
    assert_eq!(v["format_version"], "1");
    let expected = if cfg!(feature = "vector-read") { 4 } else { 3 };
    assert_eq!(
        v["due"],
        expected,
        "{}",
        serde_json::to_string_pretty(&v).unwrap()
    );
    assert_eq!(v["passed"], true);
    assert_eq!(run(tmp.path(), &["due"]).code, 0);

    // `--strict` is the only thing that changes that.
    assert_eq!(run(tmp.path(), &["due", "--strict"]).code, 1);
}

/// The row the released binary shows for a clock it cannot discharge (#1061).
///
/// Asserted end to end, and through the shipped `--format json`, because this is the surface
/// the two derived repositories that met the defect were reading. Both reached the same row by
/// following the report's own advice, and one silenced the clock over it.
#[test]
#[cfg_attr(feature = "vector-read", ignore = "this build can build an index")]
fn the_index_clock_in_a_build_that_cannot_make_one() {
    let tmp = stage();
    let v = json(tmp.path());
    let index = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "index")
        .expect("the clock is reported, not dropped");

    assert_eq!(index["state"], "unbuildable", "{index}");
    assert_eq!(index["overdue"], 0, "{index}");
    common::assert_prints("due", [&v], &["clocks[].state = unbuildable"]);
    let cycle = run(tmp.path(), &["cycle", "--format", "json"]).json();
    common::assert_prints("cycle", [&cycle], &["owed[].state = unbuildable"]);
    // The remedy is an install, and the report says which one rather than naming a feature and
    // leaving the reader to work out that it is missing.
    let remedy = index["remedy"].as_str().unwrap_or_default();
    assert!(remedy.contains("--features vector-read"), "{index}");

    // And the text rendering carries it to the reader who never asks for json.
    let out = run(tmp.path(), &["due"]).stdout;
    assert!(out.contains("--features vector-read"), "{out}");
}

/// The set of clocks, keyed the way a consumer keys on them.
#[test]
fn the_json_report_carries_the_envelope_and_every_clock() {
    let tmp = stage();
    // The template clock reads `.yidam.toml`, and a repository without one has no pin to age.
    // An origin nobody can reach keeps the run offline and still reports the row.
    std::fs::write(
        tmp.path().join(".yidam.toml"),
        "[yidam]\norigin = \"unknown\"\ncommit = \"unknown\"\n",
    )
    .unwrap();
    let v = json(tmp.path());
    let mut got: Vec<&str> = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    got.sort_unstable();
    assert_eq!(
        got,
        [
            "asks",
            "catalog",
            "coverage",
            "dates",
            "index",
            "ontology",
            "phases",
            "questions",
            "superseded",
            "template"
        ],
        "the set of clocks changed"
    );
    for c in v["clocks"].as_array().unwrap() {
        assert!(c["question"].is_string(), "{c}");
        assert!(c["detail"].is_string(), "{c}");
        assert!(c["overdue"].is_u64(), "{c}");
    }
}

/// The catalog clock's expired rows, read through the binary (#2299). The fixture holds three
/// records under the staged TTL: `stage-discharge`, which two nodes cite, and `gauge` and
/// `gauge-record`, which none do. The cited one leads though `gauge` is years further past.
#[test]
fn an_expired_source_carries_the_nodes_citing_it() {
    let tmp = stage();
    let clock = |v: &serde_json::Value, list: &str| {
        v[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "catalog")
            .cloned()
            .expect("the catalog clock")
    };

    let c = clock(&json(tmp.path()), "clocks");
    let rows = c["expired"].as_array().expect("the expired rows");
    let got: Vec<(&str, &serde_json::Value)> = rows
        .iter()
        .map(|r| (r["entry"].as_str().unwrap(), &r["cited_by"]))
        .collect();
    assert_eq!(
        got,
        [
            (
                ".yidam/catalog/stage-discharge.md",
                &serde_json::json!([
                    ".yidam/corpus/concept/low-flow.yml",
                    ".yidam/corpus/concept/tailwater.yml"
                ])
            ),
            (".yidam/catalog/gauge.md", &serde_json::json!([])),
            (".yidam/catalog/gauge-record.md", &serde_json::json!([])),
        ],
        "{c}"
    );
    for row in rows {
        assert!(row["overdue_days"].as_i64().unwrap() > 0, "{row}");
    }
    assert_eq!(c["overdue"], 3, "one row per expired record: {c}");

    // The text report gives the count and leaves the names to JSON.
    let out = run(tmp.path(), &["due"]).stdout;
    assert!(
        out.contains(".yidam/catalog/stage-discharge.md — ") && out.contains("cited by 2 node(s)"),
        "{out}"
    );
    assert_eq!(out.matches("cited by nothing").count(), 2, "{out}");
    assert!(!out.contains("tailwater"), "{out}");

    // `cycle`'s owed half is the same clock through the same reader.
    let cycle = run(tmp.path(), &["cycle", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&cycle.stdout).expect("valid JSON");
    assert_eq!(clock(&v, "owed")["expired"], c["expired"], "{v}");
    common::assert_prints(
        "cycle",
        [&v],
        &[
            "in_flight[].commits",
            "in_flight[].name",
            "in_flight[].owner",
            "in_flight[].ref_name",
            "in_flight[].started",
            "next[].argv",
            "next[].kind = tool",
            "next[].source = in_flight",
            "next[].source = owed",
            "owed[].argv",
            "owed[].expired[].cited_by",
            "owed[].expired[].entry",
            "owed[].expired[].overdue_days",
            "owed[].expired",
            "owed[].kind = tool",
            "owed[].state = due",
        ],
    );
}

/// Two formats, one verdict. A report that gates differently depending on how it was asked
/// is the failure RFC-0016 states as absolute.
#[test]
fn text_and_json_agree_on_the_exit_code() {
    let tmp = stage();
    for args in [&["due"][..], &["due", "--strict"][..]] {
        let text = run(tmp.path(), args);
        let mut a = args.to_vec();
        a.extend_from_slice(&["--format", "json"]);
        let js = run(tmp.path(), &a);
        assert_eq!(
            text.code, js.code,
            "{args:?}: text exited {} and json exited {}",
            text.code, js.code
        );
    }
}

/// The questions clock counts what `open-questions` lists.
///
/// One predicate, two commands, and the remedy printed on an overdue questions clock sends
/// the reader to the other one. A clock counting a set that command does not list would send
/// somebody looking for a question that is not there.
#[test]
fn the_questions_clock_counts_what_open_questions_lists() {
    let tmp = stage();
    let listed = run(tmp.path(), &["open-questions", "--format", "json"]);
    let listed: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    let n = listed["open_questions"].as_array().unwrap().len();
    assert!(n > 0, "the fixture has no open question to compare against");

    let v = json(tmp.path());
    let clock = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "questions")
        .expect("a questions clock");
    // Stated before the count is read: on any other state the detail does not carry an
    // "of N", and `contains` would pass by finding nothing to disagree with.
    assert_eq!(clock["state"], "due", "{clock}");
    assert!(
        clock["detail"]
            .as_str()
            .unwrap()
            .contains(&format!("of {n} ")),
        "the clock counted a different set than open-questions listed: {clock}"
    );
}

/// Outside a derived repository it says so, rather than reporting four clean clocks.
#[test]
fn outside_a_derived_repository_it_refuses_rather_than_reporting_zero() {
    let tmp = tempfile::tempdir().unwrap();
    common::git::git(tmp.path(), &["init", "-q", "-b", "main"]);
    let r = run(tmp.path(), &["due"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(
        !r.stdout.contains("Nothing is due"),
        "a directory that is not a corpus must not read as a corpus that owes nothing: {}",
        r.stdout
    );
}

/// A clock a corpus declined, end to end and through the binary.
///
/// Read here rather than only in the unit tests because the JSON is the contract: a consumer
/// switching on `state` must be handed `declined` and the record behind it, and a report that
/// carried the distinction internally and flattened it on the way out would be no distinction
/// at all.
#[test]
fn a_declined_clock_reaches_the_json_as_its_own_state_and_is_not_owed() {
    let tmp = stage();
    let root = tmp.path();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/due-clocks.yml"),
        "summary: no index; typed retrieval already answers these questions\n",
    )
    .unwrap();
    // The interval is dropped in the same breath. Declaring one and declining it is a
    // contradiction, and the interval would win.
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[catalog]\nttl_days = 30\n\n[due]\nquestions_after = 1\nphases_after = 1\n\
         superseded_after = 1\nasks_after = 1\n\n[due.declined]\nindex = \"due-clocks\"\n",
    )
    .unwrap();

    let v = json(root);
    let index = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "index")
        .expect("an index clock");
    assert_eq!(index["state"], "declined", "{index}");
    assert_eq!(
        index["record"], ".yidam/decisions/due-clocks.yml",
        "{index}"
    );
    assert_eq!(index["remedy"], serde_json::Value::Null, "{index}");

    // Three clocks remain due, and the declined one is neither owed nor counted as unset.
    assert_eq!(v["due"], 3, "{}", serde_json::to_string_pretty(&v).unwrap());
    assert_eq!(v["declined"], 1);
    // `coverage`, `dates` and `ontology` are the three left unset: this fixture declares no
    // universe, no window and no `ontology_after`.
    assert_eq!(v["undeclared"], 3);
    assert_eq!(v["unknown_declines"].as_array().unwrap().len(), 0);

    // And `--strict` still reads the decline as settled rather than as something owed.
    let text = run(root, &["due"]);
    assert!(
        text.stdout
            .contains("declined in .yidam/decisions/due-clocks.yml"),
        "{}",
        text.stdout
    );
    // Three clocks are unset — `coverage`, `dates` and `ontology` — and the declined `index`
    // must not be counted beside them.
    assert!(
        text.stdout.contains("3 clock(s) have no interval declared"),
        "{}",
        text.stdout
    );
    common::assert_prints(
        "due",
        [&v],
        &[
            "clocks[].argv",
            "clocks[].expired",
            "clocks[].expired[].cited_by",
            "clocks[].expired[].entry",
            "clocks[].expired[].overdue_days",
            "clocks[].kind = tool",
            "clocks[].state = declined",
            "clocks[].state = due",
            "clocks[].state = ok",
        ],
    );
    let cycle = run(root, &["cycle", "--format", "json"]).stdout;
    let cycle = serde_json::from_str(&cycle).unwrap();
    common::assert_prints("cycle", [&cycle], &["owed[].state = declined"]);
}

/// The dates clock end to end, on the real clock (RFC-0090, #2297).
///
/// The unit tests pin `today`; the binary reads it. So the two dates here are ones no run of
/// this test can move across a window: one lapsed in 2000, and one in a year the window will
/// not reach. Membership is asserted and no day count is, for the same reason.
#[test]
fn the_dates_clock_names_a_node_inside_its_window_and_not_one_outside() {
    let tmp = stage();
    let root = tmp.path();
    std::fs::write(
        root.join(".yidam/corpus/obligation.ont.yml"),
        "class: obligation\nlabel: Obligation\nproperties:\n  - name: renews\n    type: date\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".yidam/corpus/obligation")).unwrap();
    for (stem, renews) in [("lapsed", "2000-01-01"), ("far", "9999-01-01")] {
        std::fs::write(
            root.join(format!(".yidam/corpus/obligation/{stem}.yml")),
            format!("class: obligation\nlabel: {stem}\nproperties:\n  renews: {renews}\n"),
        )
        .unwrap();
    }
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\nwithin = 90\n",
    )
    .unwrap();

    let v = json(root);
    let dates = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "dates")
        .expect("a dates clock");
    assert_eq!(dates["state"], "due", "{dates}");
    assert_eq!(dates["overdue"], 1, "{dates}");
    assert_eq!(dates["kind"], "person", "{dates}");
    assert_eq!(dates["interval"], "[[due.dates]]", "{dates}");
    let subjects = dates["subjects"].as_array().unwrap();
    assert_eq!(subjects.len(), 1, "{dates}");
    let named = subjects[0].as_str().unwrap();
    assert!(
        named.starts_with("obligation/lapsed.yml — `renews` 2000-01-01, lapsed "),
        "{named}"
    );

    // The text report names the same node, and being owed a date is still not a failure.
    let text = run(root, &["due"]);
    assert_eq!(text.code, 0, "{}", text.stderr);
    assert!(
        text.stdout.contains("obligation/lapsed.yml"),
        "{}",
        text.stdout
    );
    assert!(
        !text.stdout.contains("obligation/far.yml"),
        "{}",
        text.stdout
    );
}

/// The template clock end to end: one `ls-remote` against the pin's origin, releases counted by
/// version past the one `release` names, and a person owed the re-vendor (#1511).
#[test]
fn the_template_clock_counts_releases_the_origin_cut_past_the_pin() {
    let origin = tempfile::tempdir().unwrap();
    let o = origin.path();
    let git = |args: &[&str]| common::git::git_at(o, args, common::git::FIXTURE_DATE);
    common::git::init(o, "fixture@yidam.test", "Fixture");
    for v in ["0.1.0", "0.2.0", "0.3.0"] {
        git(&["commit", "-q", "--allow-empty", "-m", "release"]);
        git(&["tag", &format!("cli/v{v}")]);
    }
    // A pre-release is not a release, and is not counted.
    git(&["tag", "cli/v0.4.0-rc.1"]);

    let tmp = stage();
    let root = tmp.path();
    std::fs::write(
        root.join(".yidam.toml"),
        format!(
            "[yidam]\norigin = \"{}\"\ncommit = \"unknown\"\nrelease = \"cli/v0.1.0+3\"\n",
            o.display()
        ),
    )
    .unwrap();
    let mut cfg = std::fs::read_to_string(root.join(".yidam/config.toml")).unwrap();
    cfg.push_str("template_after = 2\n");
    std::fs::write(root.join(".yidam/config.toml"), cfg).unwrap();

    let v = json(root);
    let c = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "template")
        .expect("a pinned repository reports the template clock")
        .clone();
    assert_eq!(c["state"], "due", "{c}");
    assert_eq!(c["overdue"], 2, "{c}");
    assert_eq!(
        c["detail"], "2 release(s) past cli/v0.1.0; newest cli/v0.3.0; due at 2",
        "{c}"
    );
    assert!(
        c["remedy"]
            .as_str()
            .unwrap_or_default()
            .contains("mise run yidam-vendor-update"),
        "{c}"
    );
}
