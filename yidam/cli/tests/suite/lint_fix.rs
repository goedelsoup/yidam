//! `yidam lint --fix` and the `fix` a finding carries (#2539).
//!
//! A repair is attached only where exactly one edit is correct, so each kind is tested against
//! the neighbouring case that has none. Every repaired text here has non-ASCII characters
//! before the edit on its line, because the edits are byte ranges.

use std::path::{Path, PathBuf};

use crate::common;
use common::git;

const CLASS: &str = "class: gauge\nlabel: Gauge\ndescription: A gauge.\noutgoing: optional\n\
properties:\n  - name: drainage\n    type: number\n  - name: code\n    type: string\n  \
- name: stage\n    type: string\n    values: [low, high]\n";

/// A corpus of one class and one clean node, committed.
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    put(root, ".yidam/corpus/gauge.ont.yml", CLASS);
    put(
        root,
        ".yidam/corpus/gauge/clean.yml",
        "class: gauge\nlabel: Clean\ndescription: Nothing wrong here.\n",
    );
    git::init(root, "fixture@yidam.test", "Fixture");
    commit(root, "genesis: gauges");
    tmp
}

pub(crate) fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub(crate) fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

pub(crate) fn commit(root: &Path, message: &str) {
    git::git_at(root, &["add", "-A"], git::FIXTURE_DATE);
    git::git_at(root, &["commit", "-q", "-m", message], git::FIXTURE_DATE);
}

/// Every file under the root but git's own, for asserting that a run wrote nothing.
pub(crate) fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).unwrap()))
        .collect();
    files.sort();
    files
}

/// The findings of one check, from the JSON report.
pub(crate) fn findings(root: &Path, check: &str) -> Vec<serde_json::Value> {
    let doc = common::run(root, &["lint", "--warn", "--format", "json"]).json();
    doc["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == check)
        .unwrap_or_else(|| panic!("no `{check}` in the report"))["violations"]
        .as_array()
        .unwrap()
        .clone()
}

/// The one finding of `check`, and whether it carries a repair.
#[track_caller]
pub(crate) fn only(root: &Path, check: &str) -> serde_json::Value {
    let mut found = findings(root, check);
    assert_eq!(found.len(), 1, "{check}: {found:#?}");
    found.remove(0)
}

/// `rel` reads `after` once `--fix` has run, `check` is then clean, and a second run writes
/// nothing.
#[track_caller]
fn repairs(root: &Path, check: &str, rel: &str, after: &str) {
    assert!(only(root, check).get("fix").is_some(), "{check}: no fix");
    let r = common::run(root, &["lint", "--fix", "--warn"]);
    r.ok();
    assert!(r.stdout.contains(&format!("  [{check}] ")), "{}", r.said());
    assert_eq!(read(root, rel), after);
    assert!(findings(root, check).is_empty());
    second_run_is_idle(root);
}

#[track_caller]
pub(crate) fn second_run_is_idle(root: &Path) {
    let before = tree(root);
    let again = common::run(root, &["lint", "--fix", "--warn"]);
    again.ok();
    assert!(again.stdout.contains("nothing to fix"), "{}", again.said());
    assert_eq!(tree(root), before);
}

/// The finding is there, it carries no repair, and `--fix` leaves the tree as it was.
#[track_caller]
fn refuses(root: &Path, check: &str) {
    let found = only(root, check);
    assert!(found.get("fix").is_none(), "{found:#}");
    let before = tree(root);
    common::run(root, &["lint", "--fix", "--warn"]).ok();
    assert_eq!(tree(root), before);
}

// ── property-type ────────────────────────────────────────────────────────────

const NODE: &str = ".yidam/corpus/gauge/riffle.yml";

fn node(properties: &str) -> String {
    format!(
        "class: gauge\nlabel: Café gauge\ndescription: At the riffle.\nproperties:\n{properties}"
    )
}

#[test]
fn a_quoted_number_loses_its_quotes_and_nothing_else_moves() {
    let tmp = repo();
    put(
        tmp.path(),
        NODE,
        &node("  drainage: \"24.5\"   # km², été\n  code: ok\n"),
    );
    repairs(
        tmp.path(),
        "property-type",
        NODE,
        &node("  drainage: 24.5   # km², été\n  code: ok\n"),
    );
}

#[test]
fn a_bare_number_gains_quotes_and_keeps_its_digits() {
    let tmp = repo();
    // `1.10` is the number 1.1, so writing the value back rather than the bytes loses a zero.
    put(tmp.path(), NODE, &node("  code: 1.10\n"));
    repairs(
        tmp.path(),
        "property-type",
        NODE,
        &node("  code: \"1.10\"\n"),
    );
}

#[test]
fn a_crlf_node_stays_crlf() {
    let tmp = repo();
    let crlf = |t: &str| node(t).replace('\n', "\r\n");
    put(tmp.path(), NODE, &crlf("  drainage: \"24\"\n"));
    let doc = common::run(tmp.path(), &["lint", "--warn", "--format", "json"]).json();
    common::assert_field_printed("lint", "checks[].violations[].fix", [&doc], &[]);
    repairs(tmp.path(), "property-type", NODE, &crlf("  drainage: 24\n"));
}

#[test]
fn a_value_quoting_cannot_repair_has_no_fix() {
    for properties in [
        "  drainage: about 24\n",
        // Unquoted, YAML reads this as 26.
        "  drainage: \"0x1A\"\n",
        // Quoted it is text, and outside the set the class declares.
        "  stage: 3\n",
        // The value is not on the key's line.
        "  drainage: >-\n    24\n",
        "  drainage: [24]\n",
    ] {
        let tmp = repo();
        put(tmp.path(), NODE, &node(properties));
        refuses(tmp.path(), "property-type");
    }
}

/// The line scan reads a flow mapping's key as no key at all, and a nested key of the same
/// name is not the property.
#[test]
fn a_value_the_line_scan_cannot_place_has_no_fix() {
    let tmp = repo();
    let text = "class: gauge\nlabel: Flow\ndescription: D.\nproperties: {drainage: \"24\"}\n";
    put(tmp.path(), NODE, text);
    refuses(tmp.path(), "property-type");
}

// ── broken-prose-link ────────────────────────────────────────────────────────

#[test]
fn a_link_spelled_from_the_root_is_respelled_from_its_file() {
    let tmp = repo();
    let root = tmp.path();
    put(root, "yidam/tool.md", "A tool.\n");
    put(
        root,
        "docs/guide/a.md",
        "Voilà — [é](yidam/tool.md#use \"title\") and [again](<yidam/tool.md>).\n",
    );
    let found = findings(root, "broken-prose-link");
    assert_eq!(found.len(), 2);
    let r = common::run(root, &["lint", "--fix"]);
    r.ok();
    assert!(
        r.stdout.contains("fixed 2 finding(s) in 1 file(s)"),
        "{}",
        r.said()
    );
    assert_eq!(
        read(root, "docs/guide/a.md"),
        "Voilà — [é](../../yidam/tool.md#use \"title\") and [again](<../../yidam/tool.md>).\n"
    );
    second_run_is_idle(root);
}

#[test]
fn a_link_that_may_have_meant_a_missing_neighbour_has_no_fix() {
    // The root has the file, and so might the citing directory have had.
    let bare = repo();
    put(bare.path(), "README.md", "Root.\n");
    put(bare.path(), "docs/guide/a.md", "[r](README.md)\n");
    refuses(bare.path(), "broken-prose-link");

    let beside = repo();
    put(beside.path(), "src/lib.md", "Root.\n");
    put(beside.path(), "docs/guide/src/other.md", "Here.\n");
    put(beside.path(), "docs/guide/a.md", "[r](src/lib.md)\n");
    refuses(beside.path(), "broken-prose-link");

    let relative = repo();
    put(relative.path(), "yidam/tool.md", "A tool.\n");
    put(relative.path(), "docs/guide/a.md", "[r](./yidam/tool.md)\n");
    refuses(relative.path(), "broken-prose-link");

    let nowhere = repo();
    put(nowhere.path(), "docs/guide/a.md", "[r](yidam/gone.md)\n");
    refuses(nowhere.path(), "broken-prose-link");
}

#[test]
fn text_this_repository_does_not_write_has_no_fix() {
    let link = "[t](yidam/tool.md)";
    // A REGEN block's body is its generator's.
    let regen = repo();
    put(regen.path(), "yidam/tool.md", "A tool.\n");
    put(
        regen.path(),
        "docs/guide/a.md",
        &format!("<!-- REGEN: yidam count nodes -->\n{link}\n<!-- /REGEN -->\n"),
    );
    refuses(regen.path(), "broken-prose-link");

    // A projected corpus is written by the next projection.
    let projected = repo();
    put(projected.path(), NODE, &node("  drainage: \"24\"\n"));
    put(
        projected.path(),
        ".yidam/config.toml",
        "[corpus]\nmode = \"projection\"\ngenerated_by = \"mirror\"\n",
    );
    refuses(projected.path(), "property-type");

    // A declared region belongs to whoever writes it.
    let region = repo();
    put(region.path(), NODE, &node("  drainage: \"24\"\n"));
    put(
        region.path(),
        ".yidam/authorship.yml",
        "generated:\n  - path: .yidam/corpus/gauge\n    by: a mirror\n",
    );
    refuses(region.path(), "property-type");

    // A domain article is sealed at genesis.
    let sealed = repo();
    put(sealed.path(), "yidam/tool.md", "A tool.\n");
    put(
        sealed.path(),
        ".yidam/constitution/a.md",
        &format!("{link}\n"),
    );
    refuses(sealed.path(), "broken-prose-link");
}

/// A resolution and a position are records, so nothing in either is respelled, whichever check
/// found it. The finding still stands. The same line in a document, and in a seat's own index
/// of its positions, is repaired.
#[test]
fn a_sangha_record_is_reported_and_never_edited() {
    let line =
        "é [t](yidam/target.md) and \"the river keeps its old bed\" ([l](RELtarget.md#L1))\n";
    let stage = |rel: &str, up: &str| {
        let tmp = repo();
        put(tmp.path(), "yidam/target.md", PASSAGE);
        put(
            tmp.path(),
            rel,
            &line.replace("REL", &format!("{up}yidam/")),
        );
        tmp
    };
    for rel in [
        ".yidam/sangha/resolutions/bed.md",
        ".yidam/sangha/positions/advocate-bed.md",
    ] {
        let tmp = stage(rel, "../../../");
        for check in ["broken-prose-link", "slid-line-citation"] {
            assert_eq!(only(tmp.path(), check)["node"], format!("{rel}:1"));
            refuses(tmp.path(), check);
        }
    }
    for (rel, up) in [
        ("docs/bed.md", "../"),
        (".yidam/sangha/commitments/advocate.md", "../../../"),
    ] {
        let tmp = stage(rel, up);
        common::run(tmp.path(), &["lint", "--fix", "--warn"]).ok();
        assert_eq!(
            read(tmp.path(), rel),
            line.replace("(yidam/", &format!("({up}yidam/"))
                .replace("REL", &format!("{up}yidam/"))
                .replace("#L1", "#L3")
        );
        second_run_is_idle(tmp.path());
    }
}

// ── the line citations ───────────────────────────────────────────────────────

const PASSAGE: &str = "one\n\nthe river keeps its old bed\nthree\n";

#[test]
fn a_slid_quote_moves_its_fragment_and_its_label() {
    let tmp = repo();
    put(tmp.path(), "docs/target.md", PASSAGE);
    let cites = |n: usize| {
        format!("Déjà vu: \"the river keeps its old bed\" ([`target.md:{n}`](target.md#L{n})).\n")
    };
    put(tmp.path(), "docs/a.md", &cites(1));
    let found = only(tmp.path(), "slid-line-citation");
    assert_eq!(found["fix"].as_array().unwrap().len(), 2, "{found:#}");
    repairs(tmp.path(), "slid-line-citation", "docs/a.md", &cites(3));
}

#[test]
fn a_dead_citation_and_a_label_are_repaired_by_what_they_name() {
    let dead = repo();
    put(dead.path(), "docs/target.md", PASSAGE);
    put(
        dead.path(),
        "docs/a.md",
        "é \"the river keeps its old bed\" ([t](target.md#L2))\n",
    );
    repairs(
        dead.path(),
        "dead-line-citation",
        "docs/a.md",
        "é \"the river keeps its old bed\" ([t](target.md#L3))\n",
    );

    let label = repo();
    put(
        label.path(),
        "src/lib.rs",
        "fn other() {}\nfn keeps_bed() {}\n",
    );
    put(
        label.path(),
        "docs/a.md",
        "é [`keeps_bed`](../src/lib.rs#L1)\n",
    );
    repairs(
        label.path(),
        "citation-label-not-cited",
        "docs/a.md",
        "é [`keeps_bed`](../src/lib.rs#L2)\n",
    );
}

#[test]
fn a_passage_that_is_gone_or_doubled_or_wider_has_no_fix() {
    for (target, cited) in [
        ("one\ntwo\n", "L1"),
        (
            "one\nthe river keeps its old bed\nthe river keeps its old bed\n",
            "L1",
        ),
        ("one\ntwo\nthe river keeps its old bed\n", "L1-L2"),
    ] {
        let tmp = repo();
        put(tmp.path(), "docs/target.md", target);
        put(
            tmp.path(),
            "docs/a.md",
            &format!("\"the river keeps its old bed\" ([t](target.md#{cited}))\n"),
        );
        refuses(tmp.path(), "slid-line-citation");
    }
}

/// A path nothing resolved hides the line range behind it. One run repairs both, and the
/// second has nothing to do.
#[test]
fn a_repair_that_uncovers_another_is_followed_in_one_run() {
    let tmp = repo();
    let root = tmp.path();
    put(root, "yidam/target.md", PASSAGE);
    put(
        root,
        "docs/a.md",
        "\"the river keeps its old bed\" ([t](yidam/target.md#L1))\n",
    );
    common::run(root, &["lint", "--fix"]).ok();
    assert_eq!(
        read(root, "docs/a.md"),
        "\"the river keeps its old bed\" ([t](../yidam/target.md#L3))\n"
    );
    second_run_is_idle(root);
}

// ── catalog-pin-abbreviated ──────────────────────────────────────────────────

const ENTRY: &str = ".yidam/catalog/read.md";

/// An entry pinning `clean.yml` at `first` and then at `second`, each as written.
fn entry(first: &str, second: &str) -> String {
    let at = |commit: &str| {
        format!(
            "  - kind: file\n    value: .yidam/corpus/gauge/clean.yml\n    commit: {commit}  \
             # lu à midi\n    description: Première\n"
        )
    };
    format!(
        "---\ntype: document\nlocation:\n{}{}---\n\nRead.\n",
        at(first),
        at(second)
    )
}

#[test]
fn an_abbreviated_pin_is_written_in_full_where_it_was_written() {
    let tmp = repo();
    let root = tmp.path();
    let full = git::out(root, &["rev-parse", "HEAD"]).trim().to_string();
    let short = &full[..9];
    // The same abbreviation twice, quoted once: each finding edits its own line.
    put(root, ENTRY, &entry(short, &format!("'{short}'")));
    let found = findings(root, "catalog-pin-abbreviated");
    assert_eq!(found.len(), 2);
    let lines: Vec<_> = found
        .iter()
        .map(|v| v["fix"][0]["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [6, 10]);
    common::run(root, &["lint", "--fix", "--warn"]).ok();
    assert_eq!(read(root, ENTRY), entry(&full, &format!("'{full}'")));
    second_run_is_idle(root);
}

#[test]
fn a_pin_that_names_no_commit_has_no_fix() {
    let tmp = repo();
    put(tmp.path(), ENTRY, &entry("abcdef012", "abcdef012"));
    assert!(findings(tmp.path(), "catalog-pin-abbreviated").is_empty());
    let before = tree(tmp.path());
    common::run(tmp.path(), &["lint", "--fix", "--warn"]).ok();
    assert_eq!(tree(tmp.path()), before);
}

// ── the command ──────────────────────────────────────────────────────────────

/// One repairable error, and the root it is in.
fn broken() -> tempfile::TempDir {
    let tmp = repo();
    put(tmp.path(), "docs/a.md", "é [t](yidam/tool.md)");
    put(tmp.path(), "yidam/tool.md", "A tool.\n");
    tmp
}

#[test]
fn a_dry_run_prints_the_diff_a_run_would_write() {
    let tmp = broken();
    let root = tmp.path();
    put(
        root,
        NODE,
        &node("  drainage: \"24\"\n  code: 7\n  stage: low\n"),
    );
    commit(root, "write: one of each");
    let before = tree(root);
    let dry = common::run(root, &["lint", "--fix", "--dry-run"]);
    dry.ok();
    assert_eq!(tree(root), before, "a dry run writes nothing");
    assert!(
        dry.stderr.contains("would fix 3 finding(s) in 2 file(s)"),
        "{}",
        dry.stderr
    );
    assert!(dry.stdout.starts_with("--- a/"), "{}", dry.stdout);

    // Applied by git, the diff is what `--fix` writes.
    put(root, "fix.diff", &dry.stdout);
    git::git(root, &["apply", "fix.diff"]);
    std::fs::remove_file(root.join("fix.diff")).unwrap();
    let applied = tree(root);
    git::git(root, &["checkout", "-q", "--", "."]);
    common::run(root, &["lint", "--fix"]).ok();
    assert_eq!(tree(root), applied);

    let idle = common::run(root, &["lint", "--fix", "--dry-run"]);
    idle.ok();
    assert_eq!(idle.stdout, "");
}

#[test]
fn the_baseline_is_left_alone_and_its_stale_entries_are_named() {
    let tmp = broken();
    let root = tmp.path();
    put(root, "docs/b.md", "[gone](yidam/gone.md)\n");
    common::run(root, &["lint", "--bless"]).ok();
    let baseline = read(root, ".yidam/lint-baseline.yml");

    let r = common::run(root, &["lint", "--fix"]);
    r.failed();
    assert_eq!(read(root, "docs/a.md"), "é [t](../yidam/tool.md)");
    assert_eq!(read(root, ".yidam/lint-baseline.yml"), baseline);
    assert!(
        r.stdout.contains(
            "1 baseline entry(ies) no longer occur and are now stale\n  \
             [broken-prose-link] docs/a.md:1\n"
        ),
        "{}",
        r.said()
    );

    // The entry was stale before the second run, so that run does not claim it.
    let again = common::run(root, &["lint", "--fix"]);
    again.failed();
    assert!(!again.stdout.contains("now stale"), "{}", again.said());
}

/// A baseline that does not load fails the run before anything is edited.
#[test]
fn an_unreadable_baseline_stops_the_run_first() {
    let tmp = broken();
    put(
        tmp.path(),
        ".yidam/lint-baseline.yml",
        "entries: [unclosed\n",
    );
    let before = tree(tmp.path());
    common::run(tmp.path(), &["lint", "--fix"]).failed();
    assert_eq!(tree(tmp.path()), before);
}

#[test]
fn what_no_edit_settles_is_named_with_its_command_and_still_gates() {
    let tmp = broken();
    let root = tmp.path();
    put(root, "docs/b.md", "[gone](yidam/gone.md)\n");
    put(
        root,
        ".yidam/corpus/gauge/Low Flow.yml",
        "class: gauge\nlabel: Low flow\ndescription: Misnamed.\n",
    );
    let r = common::run(root, &["lint", "--fix"]);
    r.failed();
    assert!(
        r.stdout
            .contains("[name-not-a-slug] 1 finding(s): `yidam rename` for a node"),
        "{}",
        r.said()
    );
    assert!(
        root.join(".yidam/corpus/gauge/Low Flow.yml").exists(),
        "the command was not run"
    );
    assert!(
        r.stderr.contains("[broken-prose-link] docs/b.md:1"),
        "{}",
        r.said()
    );
}

/// The report of the tree as it is now, with nothing else on stdout, and every path of `fix`
/// declared.
#[test]
fn the_json_report_carries_each_fix_and_validates() {
    let tmp = broken();
    let root = tmp.path();
    let doc = common::run(root, &["lint", "--warn", "--format", "json"]).json();
    assert_eq!(doc["format_version"], "1");
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(
        only(root, "broken-prose-link")["fix"],
        serde_json::json!([{
            "path": "docs/a.md",
            "range": { "start": { "line": 1, "byte": 7 }, "end": { "line": 1, "byte": 20 } },
            "found": "yidam/tool.md",
            "replacement": "../yidam/tool.md",
        }])
    );

    let fixed = common::run(root, &["lint", "--fix", "--format", "json"]);
    fixed.ok();
    assert_eq!(fixed.json()["gate"]["passed"], true);
    assert!(
        fixed.stderr.contains("fixed 1 finding(s)"),
        "{}",
        fixed.stderr
    );
}

/// `found` is the bytes the range holds, for every check that attaches a repair, after
/// characters of two and four bytes and in a file whose lines end in CRLF.
#[test]
fn each_fix_says_what_its_range_holds() {
    let quote = "é𝒜 \"the river keeps its old bed\"";
    for ending in ["\n", "\r\n"] {
        let tmp = repo();
        let root = tmp.path();
        let head = git::out(root, &["rev-parse", "HEAD"]).trim().to_string();
        put(root, "docs/target.md", PASSAGE);
        put(root, "yidam/𝒜.md", "A tool.\n");
        put(root, "src/lib.rs", "fn other() {}\nfn keeps_bed() {}\n");
        let cases = [
            ("property-type", NODE, node("  code: 1.10  # é𝒜\n")),
            (
                "broken-prose-link",
                "docs/a.md",
                "é𝒜 [𝒜](yidam/𝒜.md)\n".to_string(),
            ),
            (
                "slid-line-citation",
                "docs/b.md",
                format!("{quote} ([`target.md:1`](target.md#L1))\n"),
            ),
            (
                "dead-line-citation",
                "docs/c.md",
                format!("{quote} ([t](target.md#L2))\n"),
            ),
            (
                "citation-label-not-cited",
                "docs/d.md",
                "é𝒜 [`keeps_bed`](../src/lib.rs#L1)\n".to_string(),
            ),
            (
                "catalog-pin-abbreviated",
                ENTRY,
                entry(&head[..9], &format!("'{}'", &head[..9])),
            ),
        ];
        for (_, rel, text) in &cases {
            put(root, rel, &text.replace('\n', ending));
        }
        for (check, rel, _) in &cases {
            let edits: Vec<_> = findings(root, check)
                .iter()
                .flat_map(|v| v["fix"].as_array().cloned().unwrap_or_default())
                .collect();
            assert!(!edits.is_empty(), "{check}: no fix with {ending:?}");
            for e in edits {
                assert_eq!(e["path"], *rel, "{check}");
                let at = |end: &str, field: &str| e["range"][end][field].as_u64().unwrap() as usize;
                let text = read(root, rel);
                let line = text.split('\n').nth(at("start", "line") - 1).unwrap();
                assert_eq!(
                    line.get(at("start", "byte")..at("end", "byte")),
                    e["found"].as_str(),
                    "{check} with {ending:?}: {e:#}"
                );
                assert_ne!(e["found"], e["replacement"], "{check}");
            }
        }
    }
}

#[test]
fn the_flags_it_does_not_run_with_are_refused_and_write_nothing() {
    let tmp = broken();
    let before = tree(tmp.path());
    for args in [
        &["lint", "--fix", "--bless"][..],
        &["lint", "--fix", "--init-baseline"],
        &["lint", "--fix", "--staged"],
        &["lint", "--dry-run"],
        &["lint", "--fix", "--dry-run", "--format", "json"],
    ] {
        common::run(tmp.path(), args).failed();
        assert_eq!(tree(tmp.path()), before, "{args:?}");
    }
}
