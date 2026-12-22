//! RFC-0080 end to end: `yidam fit` over a repository the binary reads for itself.
//!
//! The readings are unit-tested in `src/cmd/fit.rs` against a corpus built in memory, and the
//! goldens pin one row of each over the staged fixture. What is held here is what neither can
//! say: that the command exits zero and writes nothing, that `--class` narrows the totals
//! with the list, that the commit under `since` is one git names, and that the report and
//! `lint` count the same links wherever `lint` is not silent. The last part is RFC-0095: a real
//! server records real calls, and `fit` says what they asked for and did not find.

use std::path::{Path, PathBuf};

use crate::common::{self, git};

fn basic() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic")
}

fn staged() -> tempfile::TempDir {
    common::stage(&basic().join("repo"), "genesis: fit fixture")
}

fn fit(root: &Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["fit", "--format", "json"];
    all.extend_from_slice(args);
    common::run(root, &all).ok().json()
}

fn class<'a>(doc: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    doc["classes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["class"] == name)
        .unwrap_or_else(|| panic!("no class `{name}`: {doc:#}"))
}

fn replace(root: &Path, rel: &str, from: &str, to: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{rel} does not hold {from:?}");
    std::fs::write(&path, text.replace(from, to)).unwrap();
}

#[test]
fn the_fixture_holds_one_row_of_each_reading() {
    let tmp = staged();
    let doc = fit(tmp.path(), &[]);

    let gauge = class(&doc, "gauge");
    assert_eq!(gauge["edge_policy"], "characteristic", "{gauge:#}");
    let row = &gauge["undeclared"][0];
    assert_eq!(row["relationship"], "calibrated-against", "{gauge:#}");
    assert_eq!(row["links"], 1);
    assert_eq!(row["nodes"], 1);
    assert_eq!(row["targets"], serde_json::json!(["concept"]));
    assert_eq!(gauge["uncarried"][0]["name"], "operator", "{gauge:#}");

    let concept = class(&doc, "concept");
    assert_eq!(concept["edge_policy"], "unstated", "{concept:#}");
    let entry = &concept["unauthored"][0];
    assert_eq!(entry["relationship"], "depends-on", "{concept:#}");
    assert_eq!(entry["target"], "concept");
    assert_eq!(entry["direction"], "out");

    assert_eq!(doc["totals"]["undeclared_relationships"], 1, "{doc:#}");
    assert_eq!(doc["totals"]["unauthored_edges"], 1);
    assert_eq!(doc["totals"]["uncarried_properties"], 1);
    assert_eq!(doc["totals"]["policy_unstated"], 1);
}

/// The golden redacts the commit, so this is where it is held to the one git names. The
/// count includes the commit the relationship is dated from, as every `Age` does.
#[test]
fn since_names_the_commit_git_does() {
    let tmp = staged();
    let head = git::out(tmp.path(), &["rev-parse", "HEAD"]);
    let doc = fit(tmp.path(), &[]);
    let since = &class(&doc, "gauge")["undeclared"][0]["since"];
    assert_eq!(since["commit"], head.as_str(), "{since:#}");
    assert_eq!(since["date"], "2026-01-01");
    assert_eq!(since["commits"], 1);

    // A commit that touches the corpus is one more the relationship has stood through, and
    // the commit it is dated from does not move.
    replace(
        tmp.path(),
        ".yidam/corpus/concept/tailwater.yml",
        "label: Tailwater",
        "label: Tail water",
    );
    git::git_at(
        tmp.path(),
        &["commit", "-qam", "revise: a label"],
        git::FIXTURE_DATE,
    );
    let doc = fit(tmp.path(), &[]);
    let since = &class(&doc, "gauge")["undeclared"][0]["since"];
    assert_eq!(since["commit"], head.as_str(), "{since:#}");
    assert_eq!(since["commits"], 2);
}

/// Declaring the relationship ends the run, and undeclaring it starts a new one: `since` is
/// how long the state has held, and not when the link was first written.
#[test]
fn since_restarts_when_the_class_declares_and_then_undeclares() {
    let tmp = staged();
    let entry = "  - relationship: calibrated-against\n    target: concept\n    direction: out\n";
    let ont = ".yidam/corpus/gauge.ont.yml";
    let mut text = std::fs::read_to_string(tmp.path().join(ont)).unwrap();
    text.push_str(entry);
    std::fs::write(tmp.path().join(ont), &text).unwrap();
    git::git_at(
        tmp.path(),
        &["commit", "-qam", "revise: declare it"],
        git::FIXTURE_DATE,
    );
    let doc = fit(tmp.path(), &[]);
    assert_eq!(
        class(&doc, "gauge")["undeclared"],
        serde_json::json!([]),
        "{doc:#}"
    );

    replace(tmp.path(), ont, entry, "");
    git::git_at(
        tmp.path(),
        &["commit", "-qam", "revise: undeclare it"],
        git::FIXTURE_DATE,
    );
    let head = git::out(tmp.path(), &["rev-parse", "HEAD"]);
    let doc = fit(tmp.path(), &[]);
    let since = &class(&doc, "gauge")["undeclared"][0]["since"];
    assert_eq!(since["commit"], head.as_str(), "{since:#}");
    assert_eq!(since["commits"], 1);
}

/// A relationship only the working tree authors has no commit to be dated from. The row is
/// there, and `since` is absent: the key is left out, and never written as null.
#[test]
fn an_uncommitted_relationship_carries_no_since() {
    let tmp = staged();
    let node = ".yidam/corpus/gauge/riffle-station.yml";
    let mut text = std::fs::read_to_string(tmp.path().join(node)).unwrap();
    text.push_str("  - target: ../concept/mixing-zone.yml\n    relationship: sited-above\n");
    std::fs::write(tmp.path().join(node), text).unwrap();

    let run = common::run(tmp.path(), &["fit", "--format", "json"]);
    let doc = run.ok().json();
    let rows = class(&doc, "gauge")["undeclared"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|r| r["relationship"] == "sited-above")
        .unwrap_or_else(|| panic!("{doc:#}"));
    assert!(row.get("since").is_none(), "{row:#}");
    assert!(!run.stdout.contains("null"), "{}", run.stdout);
}

/// What keeps the shared predicate shared (RFC-0080 §7). Under `exhaustive` `lint` reports
/// every undeclared link, so the two reports count the same links on the same nodes.
#[test]
fn fit_and_lint_count_the_same_links_where_the_class_is_exhaustive() {
    let tmp = staged();
    replace(
        tmp.path(),
        ".yidam/corpus/gauge.ont.yml",
        "edge_policy: characteristic",
        "edge_policy: exhaustive",
    );
    let doc = fit(tmp.path(), &[]);
    let lint = common::run(tmp.path(), &["lint", "--format", "json"]).json();
    let check = lint["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "unlicensed-edge")
        .unwrap();
    let found: Vec<&str> = check["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["node"].as_str().unwrap())
        .collect();
    assert_eq!(
        found,
        [".yidam/corpus/gauge/riffle-station.yml"],
        "{check:#}"
    );
    assert_eq!(doc["totals"]["undeclared_links"], found.len(), "{doc:#}");
}

#[test]
fn class_narrows_the_list_and_the_totals_with_it() {
    let tmp = staged();
    let doc = fit(tmp.path(), &["--class", "concept"]);
    let names: Vec<&str> = doc["classes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["class"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["concept"]);
    assert_eq!(doc["totals"]["classes"], 1, "{doc:#}");
    assert_eq!(doc["totals"]["instances"], 3);
    assert_eq!(doc["totals"]["undeclared_relationships"], 0);
    assert_eq!(doc["totals"]["uncarried_properties"], 0);
}

/// The one refusal. Every other outcome exits zero, so a class nothing declares must not
/// read as a class that fits.
#[test]
fn a_class_the_corpus_does_not_declare_is_refused_by_name() {
    let tmp = staged();
    let run = common::run(tmp.path(), &["fit", "--class", "gage"]);
    run.failed();
    assert!(run.stderr.contains("gage"), "{}", run.stderr);
    assert!(
        run.stderr.contains("concept") && run.stderr.contains("gauge"),
        "the refusal names the classes there are: {}",
        run.stderr
    );
}

#[test]
fn it_exits_zero_and_writes_nothing() {
    let tmp = staged();
    common::run(tmp.path(), &["fit"]).ok();
    common::run(tmp.path(), &["fit", "--format", "json"]).ok();
    assert_eq!(git::out(tmp.path(), &["status", "--porcelain"]), "");
}

/// A coinage stays licensed under `characteristic`, and the report does not call one wrong
/// (RFC-0080 §"What this does not touch").
#[test]
fn the_text_names_no_fault() {
    let tmp = staged();
    let text = common::run(tmp.path(), &["fit"]).ok().stdout.to_lowercase();
    for word in ["wrong", "violation", "error", "warn", "invalid", "missing"] {
        assert!(!text.contains(word), "`{word}` in:\n{text}");
    }
}

/// Outside git there is no history to date a relationship from. The readings over the
/// working tree are whole, and `since` and `review` are left out.
#[test]
fn outside_git_the_readings_stand_and_the_history_is_absent() {
    let tmp = tempfile::tempdir().unwrap();
    common::copy_tree(&basic().join("repo"), tmp.path());
    let run = common::run(tmp.path(), &["fit", "--root", ".", "--format", "json"]);
    let doc = run.ok().json();
    let row = &class(&doc, "gauge")["undeclared"][0];
    assert_eq!(row["relationship"], "calibrated-against", "{doc:#}");
    assert!(row.get("since").is_none(), "{row:#}");
    assert!(
        class(&doc, "concept")["unauthored"][0]
            .get("review")
            .is_none(),
        "{doc:#}"
    );
}

// ── what was asked for (RFC-0095) ─────────────────────────────────────────────

/// The MCP conformance corpus, asked for things it does not have, twice each.
///
/// `config` is the `[serve]` table under test. The calls go through a real server, because the
/// reason on a line is read from the answer the server gave and from nothing a test could type.
fn asked_corpus(config: &str) -> tempfile::TempDir {
    let repo = super::mcp_serve::stage_corpus("corpus");
    let root = repo.path();
    std::fs::write(root.join(".yidam/config.toml"), config).unwrap();
    std::fs::write(root.join(".gitignore"), ".yidam/record/\n").unwrap();
    let mut client = super::mcp_serve::McpClient::spawn(root);
    client.initialize();
    for _ in 0..2 {
        for query in [
            "note",
            "concept -supersedes-> concept",
            "concept -sponsors-> concept",
            "concept -enables-> note",
            "hospital",
        ] {
            client.tool_json("query", serde_json::json!({"query": query}));
        }
        client.tool_json(
            "covers",
            serde_json::json!({"question": "Which knowledge graph enables zzqqxxwv hospitals?"}),
        );
    }
    repo
}

fn rows<'a>(doc: &'a serde_json::Value, list: &str) -> Vec<&'a serde_json::Value> {
    doc["asked"]["read"][list]
        .as_array()
        .unwrap_or_else(|| panic!("no `{list}`: {doc:#}"))
        .iter()
        .collect()
}

#[test]
fn a_recorded_corpus_says_what_was_asked_for_and_has_no_declaration() {
    let repo = asked_corpus("[serve]\nrecord = true\nrecord_words = true\n");
    let doc = fit(repo.path(), &[]);

    let words: Vec<_> = rows(&doc, "words")
        .iter()
        .map(|w| w["word"].clone())
        .collect();
    assert_eq!(words, ["hospitals", "zzqqxxwv"], "{doc:#}");
    let names: Vec<_> = rows(&doc, "undeclared")
        .iter()
        .map(|n| (n["kind"].clone(), n["name"].clone()))
        .collect();
    assert_eq!(
        names,
        [
            ("class".into(), "hospital".into()),
            ("relationship".into(), "sponsors".into())
        ],
        "{doc:#}"
    );
    let gaps = rows(&doc, "gaps");
    let has = |code: &str, class: &str, relationship: Option<&str>| {
        gaps.iter().any(|g| {
            g["code"] == code && g["class"] == class && g["relationship"].as_str() == relationship
        })
    };
    assert!(has("class-unpopulated", "note", None), "{doc:#}");
    assert!(
        has("relationship-unauthored", "concept", Some("supersedes")),
        "{doc:#}"
    );
    // `enables` is declared, toward `concept`. Asked for toward `note` it was refused, and the
    // declaration that refused it is no sign that anything has been modeled since.
    assert!(has("unlicensed-hop", "concept", Some("enables")), "{doc:#}");
    assert_eq!(doc["asked"]["read"]["modeled_since"], 0, "{doc:#}");

    // Every row names the question it came from, by the digest the record holds.
    let record = std::fs::read_to_string(repo.path().join(".yidam/record/calls.jsonl")).unwrap();
    for list in ["words", "undeclared", "gaps", "empty"] {
        for row in rows(&doc, list) {
            assert_eq!(row["calls"], 2, "{row:#}");
            let q = &row["questions"][0];
            assert!(record.contains(q["digest"].as_str().unwrap()), "{row:#}");
        }
    }

    // Every path a populated report emits is declared. The golden fixture serves nothing.
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(basic().join("../report.schema.json")).unwrap(),
    )
    .unwrap();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`fit` emits `{path}`, which report.schema.json does not declare"
        );
    }
    assert!(
        emitted.contains("asked.read.gaps[].questions[].digest"),
        "{emitted:?}"
    );

    // A class is one part of the corpus and a word nothing declares is in none of them.
    let one = fit(repo.path(), &["--class", "concept"]);
    assert!(one.get("asked").is_none(), "{one:#}");
}

/// The first key alone keeps the reason and the declared names, and none of the caller's text.
/// A fold commits none of it under either key.
#[test]
fn the_callers_words_need_the_second_key_and_never_reach_a_commit() {
    let repo = asked_corpus("[serve]\nrecord = true\n");
    let doc = fit(repo.path(), &[]);
    let text = doc.to_string();
    for word in ["hospital", "sponsors", "zzqqxxwv"] {
        assert!(!text.contains(word), "`{word}` in {doc:#}");
    }
    assert_eq!(doc["asked"]["read"]["words_not_kept"], 3, "{doc:#}");
    assert!(!rows(&doc, "gaps").is_empty(), "{doc:#}");
    let text = common::run(repo.path(), &["fit"]).ok().stdout.clone();
    assert!(text.contains("record_words = true"), "{text}");

    let kept = asked_corpus("[serve]\nrecord = true\nrecord_words = true\n");
    let before = fit(kept.path(), &[]);
    common::run(kept.path(), &["record", "--fold"]).ok();
    let committed = git::out(kept.path(), &["show", "HEAD"]);
    assert!(committed.contains("class-unpopulated"), "{committed}");
    for word in ["hospital", "sponsors", "zzqqxxwv"] {
        assert!(!committed.contains(word), "`{word}` in {committed}");
    }
    // The fold moved where the calls are counted and changed nothing the report says.
    assert_eq!(fit(kept.path(), &[])["asked"], before["asked"]);

    // Another clone has the fold and not the file: the gaps, and no word.
    std::fs::remove_dir_all(kept.path().join(".yidam/record")).unwrap();
    let clone = fit(kept.path(), &[]);
    assert_eq!(clone["asked"]["read"]["calls_here"], 0, "{clone:#}");
    assert!(rows(&clone, "words").is_empty(), "{clone:#}");
    assert!(!rows(&clone, "gaps").is_empty(), "{clone:#}");
}

/// Declaring what was asked for takes it off the list.
#[test]
fn a_word_declared_since_is_not_listed() {
    let repo = asked_corpus("[serve]\nrecord = true\nrecord_words = true\n");
    std::fs::write(
        repo.path().join(".yidam/corpus/hospital.ont.yml"),
        "class: hospital\nlabel: Hospital\ndescription: Where beds are.\n",
    )
    .unwrap();
    let doc = fit(repo.path(), &[]);
    let words: Vec<_> = rows(&doc, "words")
        .iter()
        .map(|w| w["word"].clone())
        .collect();
    assert_eq!(words, ["zzqqxxwv"], "{doc:#}");
    let names: Vec<_> = rows(&doc, "undeclared")
        .iter()
        .map(|n| n["name"].clone())
        .collect();
    assert_eq!(names, ["sponsors"], "{doc:#}");
    assert!(doc["asked"]["read"]["modeled_since"].as_u64().unwrap() >= 2);
}

/// A server that is not recording is not a corpus nobody asked.
#[test]
fn a_corpus_that_records_nothing_says_so() {
    let tmp = staged();
    let doc = fit(tmp.path(), &[]);
    assert_eq!(
        doc["asked"],
        serde_json::json!({"recording": false, "recording_words": false})
    );
    let text = common::run(tmp.path(), &["fit"]).ok().stdout.clone();
    assert!(
        text.contains("not known, because this corpus records no calls"),
        "{text}"
    );
}

#[test]
fn keeping_words_without_a_record_refuses_the_server() {
    let repo = super::mcp_serve::stage_corpus("corpus");
    std::fs::write(
        repo.path().join(".yidam/config.toml"),
        "[serve]\nrecord_words = true\n",
    )
    .unwrap();
    let out = common::yidam()
        .args(["serve", "--mcp"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("without `record = true`"), "{err}");
}
