//! An entry of `.yidam/lint-baseline.yml` follows the node it is on (#3462).
//!
//! `yidam rename` and each `migrate` operation that moves a node, over a baseline with an argument,
//! a limit and a note in it. What holds each one is the blessing after it. That writes every entry
//! as its finding reads now, so it changes nothing where the entry already followed.

use std::path::Path;

use crate::common::{self, git};
use crate::migrate::Corpus;
use crate::migrate_references as migration;
use crate::rename_references::{commit, corpus, entry, left, node, read, write, OLD};

const BASELINE: &str = ".yidam/lint-baseline.yml";
const LOW: &str = ".yidam/corpus/gage/low-flow.yml";
const NOTE: &str = "    note: \"Accepted: the survey isn't done.\" # by hand\n";

/// Bless what `lint` finds, and add what a person does: an argument, a limit with the record that
/// argues it, and a note on the first entry. Gives the text.
fn bless(root: &Path) -> String {
    if !git::out(root, &["status", "--porcelain"]).is_empty() {
        commit(root);
    }
    common::run(root, &["lint", "--bless"]).ok();
    write(
        root,
        ".yidam/decisions/clock.yml",
        "id: clock\nsummary: A limit.\nrationale: Enough.\nexpire_after: 90\n",
    );
    let text = read(root, BASELINE);
    let head =
        "\n# Argued here, and read by nobody else.\nexpire_after: 90\nexpire_record: clock\n\
                violations:";
    let text = text.replacen("\nviolations:", head, 1);
    let since = text.find("    since: ").unwrap();
    let end = since + text[since..].find('\n').unwrap() + 1;
    let text = format!("{}{NOTE}{}", &text[..end], &text[end..]);
    write(root, BASELINE, &text);
    commit(root);
    passes(root);
    text
}

#[track_caller]
fn passes(root: &Path) {
    let lint = common::run(root, &["lint"]);
    assert_eq!(lint.code, 0, "{}", lint.said());
}

/// The gate passes, no entry is stale, and each says what its finding does.
#[track_caller]
fn followed(root: &Path) {
    passes(root);
    let was = read(root, BASELINE);
    common::run(root, &["lint", "--bless"]).ok();
    let lines = |text: &str| {
        let mut lines: Vec<String> = text
            .lines()
            .map(|l| l.trim_end_matches(" # by hand").replace(['"', '\''], ""))
            .collect();
        lines.sort();
        lines
    };
    assert_eq!(lines(&read(root, BASELINE)), lines(&was), "{was}");
    write(root, BASELINE, &was);
}

/// [`corpus`] with `low-flow` at an edge, a link and a second link that go nowhere.
fn accepted() -> (tempfile::TempDir, String) {
    let tmp = corpus();
    let root = tmp.path();
    let links = "  - target: ../reach/none.yml\n    relationship: near\n";
    let prose = "See [a](./gone.yml).\n\n  And [b](../reach/gone.yml).";
    write(root, LOW, &node("gage", prose, links, ""));
    let text = bless(root);
    (tmp, text)
}

/// Each place `text` names `was`, naming `now`, and nothing else.
#[track_caller]
fn respelled(root: &Path, text: &str, pairs: &[(&str, &str)]) {
    let want = pairs
        .iter()
        .fold(text.to_string(), |t, (was, now)| t.replace(was, now));
    assert_ne!(want, text, "the fixture drifted");
    assert_eq!(read(root, BASELINE), want);
}

#[test]
fn journey_smoke_a_rename_takes_the_entry_along() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    assert!(text.contains(&format!("node: {LOW}:")), "{text}");

    let run = common::run(root, &["rename", OLD, "gage/summer", "--format", "json"]);
    let report = run.ok().json();
    respelled(root, &text, &[("gage/low-flow.yml", "gage/summer.yml")]);
    assert!(
        !left(&report).iter().any(|l| l.starts_with(BASELINE)),
        "{report:#}"
    );
    assert!(
        report["to_stage"].to_string().contains(BASELINE),
        "{report:#}"
    );
    followed(root);

    commit(root);
    let run = common::run(root, &["rename", "gage/summer", "gage/august"]);
    let said = run.ok().said();
    assert!(said.contains("name(s) in the lint baseline"), "{said}");
    respelled(root, &text, &[("gage/low-flow.yml", "gage/august.yml")]);
    followed(root);
}

/// A move to a directory below respells the node's own relative links, and a finding quotes one.
#[test]
fn the_words_follow_what_the_node_says_after_the_move() {
    let tmp = corpus();
    let root = tmp.path();
    let links = "  - target: ../../../README.md\n    relationship: near\n";
    write(root, LOW, &node("gage", "The minimum.", links, ""));
    let text = bless(root);
    assert!(text.contains("`../../../README.md` is outside"), "{text}");
    common::run(root, &["rename", OLD, "gage/dry/low-flow"]).ok();
    let pairs = [
        ("gage/low-flow.yml", "gage/dry/low-flow.yml"),
        ("../../../README.md", "../../../../README.md"),
    ];
    respelled(root, &text, &pairs);
    followed(root);
}

/// A loop is reported at the first of its nodes by path, which a rename can change.
#[test]
fn the_entry_of_a_loop_goes_where_lint_reports_it() {
    let tmp = corpus();
    let root = tmp.path();
    let class = ".yidam/corpus/gage.ont.yml";
    let acyclic = read(root, class) + "    acyclic: true\n";
    write(root, class, &acyclic);
    let back = "  - target: ../gage/upper.yml\n    relationship: near\n";
    write(root, LOW, &node("gage", "The minimum.", back, ""));
    let text = bless(root);
    assert!(
        text.contains(&format!("  edge-cycle:\n  - node: {LOW}\n")),
        "{text}"
    );
    common::run(root, &["rename", OLD, "gage/zenith"]).ok();
    let now = read(root, BASELINE);
    assert!(
        now.contains("- node: .yidam/corpus/gage/upper.yml\n"),
        "{now}"
    );
    passes(root);
}

/// An entry on another node whose words hold the name, beside one whose name only starts with it.
#[test]
fn another_nodes_words_follow_by_whole_name() {
    let tmp = corpus();
    let root = tmp.path();
    for (name, to) in [("a", "low-flow"), ("b", "low-flow-b")] {
        write(
            root,
            &format!(".yidam/corpus/gage/{to}.yml"),
            &node("gage", "The summer minimum.", "", ""),
        );
        let cites = format!(
            "cites:\n  - node: gage/{to}\n    span: words it does not hold\n    tag: verified\n"
        );
        let text = node("reach", "Of it.", "", &cites);
        write(root, &format!(".yidam/corpus/reach/{name}.yml"), &text);
    }
    let text = bless(root);
    assert!(text.contains("gage/low-flow-b"), "{text}");
    common::run(root, &["rename", OLD, "gage/summer"]).ok();
    let now = read(root, BASELINE);
    assert!(now.contains("gage/low-flow-b"), "{now}");
    assert!(now.contains("gage/summer"), "{now}");
    followed(root);
}

#[test]
fn a_dry_run_shows_the_edit_and_writes_nothing() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    let run = common::run(root, &["rename", OLD, "gage/summer", "--dry-run"]);
    let said = run.ok().said();
    let edit = format!("{LOW} → .yidam/corpus/gage/summer.yml");
    assert!(
        said.lines()
            .any(|l| l.contains(BASELINE) && l.contains(&edit)),
        "{said}"
    );
    assert_eq!(read(root, BASELINE), text);
    assert!(git::out(root, &["status", "--porcelain"]).is_empty());
}

/// It is named, as a question set is, and the rename goes on.
#[test]
fn a_baseline_that_cannot_be_read_is_named_and_stays() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    for broken in [
        format!("format: 99\n{text}"),
        format!("<<<<<<< ours\n{text}=======\n{text}>>>>>>> theirs\n"),
        text.replace("violations:", "violations: ["),
    ] {
        write(root, BASELINE, &broken);
        commit(root);
        let run = common::run(root, &["rename", OLD, "gage/summer"]);
        let said = run.ok().said();
        assert!(
            said.contains("lint baseline") && said.contains(BASELINE),
            "{said}"
        );
        assert_eq!(read(root, BASELINE), broken);
        git::git(root, &["add", "-A"]);
        git::git(root, &["reset", "-q", "--hard"]);
    }
}

/// An edit by text keeps what this release does not know, and a file's line endings.
#[test]
fn a_key_it_does_not_know_and_the_line_endings_stay() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    let text = text
        .replace(NOTE, &format!("{NOTE}    owner: someone\n"))
        .replace('\n', "\r\n");
    write(root, BASELINE, &text);
    commit(root);
    common::run(root, &["rename", OLD, "gage/summer"]).ok();
    respelled(root, &text, &[("gage/low-flow.yml", "gage/summer.yml")]);
}

/// A corpus can declare the file generated, since `lint --bless` writes it. It is still yidam's.
#[test]
fn a_baseline_declared_generated_follows_too() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    let declared = format!("generated:\n  - path: {BASELINE}\n    by: yidam lint --bless\n");
    write(root, ".yidam/authorship.yml", &declared);
    commit(root);
    common::run(root, &["rename", OLD, "gage/summer"]).ok();
    respelled(root, &text, &[("gage/low-flow.yml", "gage/summer.yml")]);
    followed(root);
}

/// A `node:` it cannot place refuses the rename, and nothing is written.
#[test]
fn an_entry_it_cannot_place_refuses_the_rename() {
    let (tmp, text) = accepted();
    let root = tmp.path();
    let split = text.replacen(
        &format!("- node: {LOW}\n"),
        &format!("- node: >-\n      {LOW}\n"),
        1,
    );
    assert_ne!(split, text);
    write(root, BASELINE, &split);
    commit(root);
    passes(root);
    let run = common::run(root, &["rename", OLD, "gage/summer"]);
    assert_ne!(run.code, 0, "{}", run.said());
    assert!(run.said().contains(BASELINE), "{}", run.said());
    assert_eq!(read(root, BASELINE), split);
    assert!(git::out(root, &["status", "--porcelain"]).is_empty());
}

#[test]
fn a_catalog_rename_takes_the_entry_along() {
    let tmp = corpus();
    let root = tmp.path();
    let text = entry("name: usgs\n") + "\nSee [it](./gone.md).\n";
    write(root, ".yidam/catalog/usgs.md", &text);
    let text = bless(root);
    assert!(text.contains(".yidam/catalog/usgs.md"), "{text}");
    common::run(root, &["rename", "catalog/usgs", "nwis"]).ok();
    respelled(root, &text, &[("catalog/usgs.md", "catalog/nwis.md")]);
    followed(root);
}

/// What one migration does to a baseline on a node, on a link at a line of it, and on the class.
fn migrates((args, class): (&[&str], &str)) {
    let c = migration::corpus(args);
    let root = c.path();
    let outlet = ".yidam/corpus/gage/canyon-outlet.yml";
    let was = c.read(outlet);
    let broken = was.replacen(
        "description: |\n",
        "description: |\n  See [a](./gone.yml).\n",
        1,
    );
    assert_ne!(was, broken, "the fixture drifted");
    migration::put(&c, outlet, &broken);
    let text = bless(root);
    let held = text.matches("canyon-outlet.yml").count();
    assert!(held > 0, "{text}");

    migration::migrate(&c, args);
    let now = c.read(BASELINE);
    assert!(!now.contains("gage/canyon-outlet.yml"), "{now}");
    let there = now.matches(&format!("{class}/canyon-outlet.yml")).count();
    assert_eq!(there, held, "{now}");
    assert!(now.contains(NOTE), "{now}");
    followed(root);
}

#[test]
fn journey_smoke_migrate_class_takes_the_entries_along() {
    migrates(migration::COMMANDS[0]);
}

#[test]
fn journey_smoke_migrate_split_takes_the_entries_along() {
    migrates(migration::COMMANDS[1]);
}

#[test]
fn journey_smoke_migrate_merge_takes_the_entries_along() {
    migrates(migration::COMMANDS[2]);
}

/// A class file has findings too, at a line of it, and `migrate class` moves it.
#[test]
fn an_entry_on_a_class_file_follows_it() {
    let c = migration::corpus(&["class"]);
    let file = ".yidam/corpus/gage.ont.yml";
    let text = c.read(file).replacen(
        "description: |\n",
        "description: |\n  See [a](./gone.yml).\n",
        1,
    );
    migration::put(&c, file, &text);
    let text = bless(c.path());
    assert!(text.contains(&format!("node: {file}:")), "{text}");
    migration::migrate(&c, &["class", "gage", "station"]);
    let now = c.read(BASELINE);
    assert!(now.contains("corpus/station.ont.yml:"), "{now}");
    followed(c.path());
}

/// A split takes an alias out of the class that stays, above a line with an accepted finding on it
/// (#3182). The entry goes up with its line.
#[test]
fn an_entry_below_an_alias_that_a_split_drops_follows_its_line() {
    let c = migration::corpus(&["split"]);
    let file = ".yidam/corpus/gage.ont.yml";
    let see = "  See [a](./gone.yml).\n";
    let head = "aliases:\n  # from the old list\n  - outlet\n  - meter\ndescription: |\n";
    let text = c
        .read(file)
        .replacen("description: |\n", &format!("{head}{see}"), 1);
    migration::put(&c, file, &text);
    let at = |text: &str| 1 + text.lines().position(|l| l == see.trim_end()).unwrap();
    let text = bless(c.path());
    let was = at(&c.read(file));
    assert!(text.contains(&format!("node: {file}:{was}\n")), "{text}");

    migration::migrate(&c, &["split", "gage", "outlet", "canyon-outlet"]);
    let now = at(&c.read(file));
    assert_eq!(now, was - 2);
    let text = c.read(BASELINE);
    assert!(text.contains(&format!("node: {file}:{now}\n")), "{text}");
    // The new class copies the link, which no entry accepts. It is the author's to write.
    let new = ".yidam/corpus/outlet.ont.yml";
    migration::put(&c, new, &c.read(new).replacen(see, "", 1));
    followed(c.path());
}

/// Two nodes that end in one class keep an entry each.
#[test]
fn a_merge_keeps_the_entries_of_both_classes() {
    let args = ["merge", "gage", "station"];
    let c: Corpus = migration::corpus(&args);
    for node in ["gage/canyon-outlet", "station/upper-bridge"] {
        let file = format!(".yidam/corpus/{node}.yml");
        let was = c.read(&file);
        let text = was.replacen(
            "description: |\n",
            "description: |\n  See [a](./gone.yml).\n",
            1,
        );
        assert_ne!(was, text, "the fixture drifted");
        migration::put(&c, &file, &text);
    }
    let text = bless(c.path());
    let held = text.matches("  - node: ").count();
    migration::migrate(&c, &args);
    let now = c.read(BASELINE);
    assert_eq!(now.matches("  - node: ").count(), held, "{now}");
    for node in ["station/canyon-outlet.yml:", "station/upper-bridge.yml:"] {
        assert!(now.contains(node), "{now}");
    }
    followed(c.path());
}
