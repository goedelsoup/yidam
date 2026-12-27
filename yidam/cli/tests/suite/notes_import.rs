//! `yidam import notes`, end to end (#1675).
//!
//! The vault is invented, under tests/fixtures/notes/vault. The corpus each test imports into
//! is written here: two classes that declare their edges, `concept` and `gauge`, one existing
//! gauge node a note links to, and `term`, which declares none.

use crate::common;
use crate::source_add::git;

use std::path::{Path, PathBuf};

fn yidam(args: &[&str]) -> common::Run {
    common::Run::of(common::yidam().args(args))
}

/// `import notes <dir> --class <class>` with `--format json`: its exit code, and its report.
fn import(root: &Path, dir: &Path, class: &str, args: &[&str]) -> (i32, serde_json::Value) {
    let r = notes(root, dir, class, &[args, &["--format", "json"]].concat());
    let report = serde_json::from_str::<serde_json::Value>(&r.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}", r.said()));
    (r.code, report["notes"].clone())
}

fn notes(root: &Path, dir: &Path, class: &str, args: &[&str]) -> common::Run {
    let mut all = vec![
        "import",
        "--root",
        root.to_str().unwrap(),
        "notes",
        dir.to_str().unwrap(),
        "--class",
        class,
    ];
    all.extend(args);
    yidam(&all)
}

fn vault() -> PathBuf {
    common::repo_root().join("yidam/cli/tests/fixtures/notes/vault")
}

const CONCEPT: &str = "class: concept
label: Concept
description: A unit of understanding in this corpus.
edges:
  - relationship: relates-to
    target: concept
    direction: out
    description: A bare association between two concepts.
  - relationship: measured-by
    target: gauge
    direction: out
    description: The instrument that reads this concept.
";

const GAUGE: &str = "class: gauge
label: Gauge
description: An instrument reading a concept in the field.
edges:
  - relationship: measured-by
    target: concept
    direction: out
    description: The concept this gauge reads.
";

const TERM: &str = "class: term
label: Term
description: A word this corpus uses in one sense.
";

const RIFFLE: &str = "class: gauge
label: Riffle station
description: A stage gauge on the riffle above the outfall.
";

/// A committed corpus to import into.
fn corpus() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let c = root.join(".yidam/corpus");
    std::fs::create_dir_all(c.join("gauge")).unwrap();
    std::fs::write(c.join("concept.ont.yml"), CONCEPT).unwrap();
    std::fs::write(c.join("gauge.ont.yml"), GAUGE).unwrap();
    std::fs::write(c.join("term.ont.yml"), TERM).unwrap();
    std::fs::write(c.join("gauge/riffle-station.yml"), RIFFLE).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "runner@test"]);
    git(root, &["config", "user.name", "Runner"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);
    dir
}

/// A folder of notes, each `(relative path, text)`, in a fresh tempdir.
fn folder(name: &str, notes: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join(name);
    for (rel, text) in notes {
        let p = at.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    (dir, at)
}

fn branches(root: &Path) -> String {
    git(
        root,
        &["branch", "--list", "propose/*", "--format=%(refname:short)"],
    )
}

fn show(root: &Path, branch: &str, path: &str) -> String {
    git(root, &["show", &format!("{branch}:{path}")])
}

fn list<'a>(r: &'a serde_json::Value, key: &str, field: &str) -> Vec<&'a str> {
    r[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e[field].as_str().unwrap())
        .collect()
}

#[test]
fn a_vault_is_drafted_on_a_branch_and_lint_names_every_edge_to_type() {
    let dir = corpus();
    let root = dir.path();
    let head = git(root, &["rev-parse", "HEAD"]);
    let (code, r) = import(root, &vault(), "concept", &[]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["found"], 3);
    assert_eq!(r["relationship"], "untyped-wikilink");
    assert_eq!(
        list(&r, "nodes", "note"),
        ["Low flow.md", "Mixing zone.md", "field/Baseflow index.md"]
    );
    assert_eq!(
        list(&r, "nodes", "node"),
        ["low-flow", "mixing-zone", "baseflow-index"]
    );
    assert_eq!(
        r["nodes"][0]["edges"],
        serde_json::json!(["../concept/mixing-zone.yml", "../gauge/riffle-station.yml"])
    );
    assert_eq!(
        r["nodes"][0]["frontmatter"],
        serde_json::json!(["tags", "aliases"])
    );
    assert_eq!(r["skipped"], serde_json::json!(["gauge-readings.csv"]));
    assert!(r["refused"].as_array().unwrap().is_empty(), "{r}");

    let short = git(root, &["rev-parse", "--short", "HEAD"]);
    let branch = format!("propose/import/vault/{short}");
    assert_eq!(r["branch"], branch.as_str());
    assert_eq!(branches(root), branch);
    // The checkout is where it was: the nodes are only on the branch.
    assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
    assert!(!root.join(".yidam/corpus/concept").exists());
    assert_eq!(git(root, &["rev-parse", &format!("{branch}^")]), head);
    assert_eq!(
        git(root, &["log", "-1", "--format=%s", &branch]),
        "migrate: 3 notes from vault as draft concept nodes"
    );
    assert_eq!(
        git(root, &["log", "-1", "--format=%an <%ae>", &branch]),
        "yidam import <import@yidam>"
    );

    let low = show(root, &branch, ".yidam/corpus/concept/low-flow.yml");
    let node: yidam_core::yaml::Value = yidam_core::yaml::from_str(&low).unwrap();
    assert_eq!(node["class"], "concept");
    assert_eq!(node["label"], "Low flow");
    let text = node["description"].as_str().unwrap();
    // Every link is left as its text, and code is left as it was.
    assert!(text.starts_with("# Low flow\n"), "{text}");
    assert!(
        text.contains("narrows Mixing zone, and the plume reaches"),
        "{text}"
    );
    assert!(text.contains("from Riffle station#Siting."), "{text}");
    assert!(text.contains("A Spate resets"), "{text}");
    assert!(text.contains("`[[not a link]]`"), "{text}");
    assert!(text.contains("[[also not a link]]"), "{text}");
    assert!(!low.contains("tags"), "frontmatter is not carried:\n{low}");
    assert!(!low.contains("claim_tag"), "{low}");
    let links: Vec<(&str, &str)> = node["links"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["target"].as_str().unwrap(),
                l["relationship"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        links,
        [
            ("../concept/mixing-zone.yml", "untyped-wikilink"),
            ("../gauge/riffle-station.yml", "untyped-wikilink")
        ]
    );

    git(root, &["merge", "-q", "--ff-only", &branch]);
    let lint = yidam(&["lint", "--root", root.to_str().unwrap()]);
    // Text lint prints one header per check, then one indented line per
    // finding, up to a blank line.
    let said = lint.said();
    let named: Vec<&str> = said
        .lines()
        .skip_while(|l| !l.contains("[unlicensed-edge]"))
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .filter(|l| l.contains("`untyped-wikilink`"))
        .collect();
    assert_eq!(named.len(), 4, "one finding per edge:\n{said}");
    for node in ["low-flow", "mixing-zone", "baseflow-index"] {
        assert!(
            named
                .iter()
                .any(|l| l.contains(&format!("concept/{node}.yml"))),
            "lint did not name {node}'s edge:\n{}",
            lint.said()
        );
    }
}

#[test]
fn a_dry_run_reports_the_nodes_and_writes_nothing() {
    let dir = corpus();
    let root = dir.path();
    let (code, r) = import(root, &vault(), "concept", &["--dry-run"]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(list(&r, "nodes", "node").len(), 3);
    assert!(r["branch"]
        .as_str()
        .unwrap()
        .starts_with("propose/import/vault/"));
    assert!(r["commit"].is_null(), "{r}");
    assert_eq!(branches(root), "");
    assert_eq!(git(root, &["status", "--porcelain"]), "");
    let said = notes(root, &vault(), "concept", &["--dry-run"]).said();
    assert!(said.contains("Nothing was written."), "{said}");
}

#[test]
fn a_rerun_is_unchanged_and_a_changed_note_needs_force() {
    let dir = corpus();
    let root = dir.path();
    let (_held, at) = folder("notes", &[("A.md", "Links [[B]].\n"), ("B.md", "Plain.\n")]);
    let (code, first) = import(root, &at, "concept", &[]);
    assert_eq!(code, 0, "{first}");
    assert_eq!(first["unchanged"], false);
    let branch = first["branch"].as_str().unwrap().to_string();
    let tip = git(root, &["rev-parse", &branch]);

    let (code, again) = import(root, &at, "concept", &[]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["unchanged"], true, "{again}");
    assert!(again["commit"].is_null());
    assert_eq!(git(root, &["rev-parse", &branch]), tip);

    std::fs::write(at.join("B.md"), "Edited.\n").unwrap();
    let r = notes(root, &at, "concept", &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("--force"), "{}", r.said());
    assert_eq!(git(root, &["rev-parse", &branch]), tip);

    let (code, forced) = import(root, &at, "concept", &["--force"]);
    assert_eq!(code, 0, "{forced}");
    assert_ne!(git(root, &["rev-parse", &branch]), tip);
    assert!(show(root, &branch, ".yidam/corpus/concept/b.yml").contains("Edited."));
}

#[test]
fn a_dangling_link_is_reported_with_its_line_and_the_note_still_lands() {
    let dir = corpus();
    let root = dir.path();
    let (code, r) = import(root, &vault(), "concept", &["--dry-run"]);
    assert_eq!(code, 0, "{r}");
    let d = r["dangling"].as_array().unwrap();
    assert_eq!(d.len(), 1, "{r}");
    assert_eq!(d[0]["note"], "Low flow.md");
    assert_eq!(d[0]["line"], 11);
    assert_eq!(d[0]["link"], "Spate");
    assert!(list(&r, "nodes", "node").contains(&"low-flow"));
}

#[test]
fn a_name_that_would_be_a_guess_is_refused_by_note() {
    let dir = corpus();
    let root = dir.path();
    let (_held, at) = folder(
        "notes",
        &[
            // Collides with the gauge node of the same name, once imported as a gauge.
            ("Riffle station.md", "Above the outfall.\n"),
            ("Two/Same.md", "One.\n"),
            ("Same.md", "Two.\n"),
            ("---.md", "No name.\n"),
            ("Tagged.md", "first line\nThis is settled. [verified]\n"),
            ("Embeds.md", "intro\n![[plot.png]]\n"),
            ("Fine.md", "Fine.\n"),
        ],
    );
    let (code, r) = import(root, &at, "gauge", &["--dry-run"]);
    assert_ne!(code, 0, "{r}");
    assert_eq!(list(&r, "nodes", "note"), ["Fine.md"]);
    let refused = r["refused"].as_array().unwrap();
    let by = |note: &str| {
        refused
            .iter()
            .find(|f| f["note"] == note)
            .unwrap_or_else(|| panic!("{note} was not refused: {r}"))
    };
    assert!(
        by("Riffle station.md")["reason"]
            .as_str()
            .unwrap()
            .contains(".yidam/corpus/gauge/riffle-station.yml"),
        "{r}"
    );
    assert!(by("Same.md")["reason"]
        .as_str()
        .unwrap()
        .contains("Two/Same.md"));
    assert!(by("Two/Same.md")["reason"]
        .as_str()
        .unwrap()
        .contains("Same.md"));
    assert!(by("---.md")["reason"]
        .as_str()
        .unwrap()
        .contains("no letter or digit"));
    assert_eq!(by("Tagged.md")["line"], 2);
    assert_eq!(by("Embeds.md")["line"], 2);
}

#[test]
fn an_unknown_class_refuses_the_run_by_name() {
    let dir = corpus();
    let root = dir.path();
    let r = notes(root, &vault(), "concpet", &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        r.said().contains("`concpet` is not a class"),
        "{}",
        r.said()
    );
    assert!(r.said().contains("concept, gauge, term"), "{}", r.said());
    assert!(r.said().contains("Nothing was written."), "{}", r.said());
    assert_eq!(branches(root), "");
}

#[test]
fn a_class_lint_would_not_name_the_edges_on_is_refused() {
    let dir = corpus();
    let root = dir.path();
    let r = notes(root, &vault(), "term", &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        r.said().contains("`term` declares no `edges:`"),
        "{}",
        r.said()
    );
    assert_eq!(branches(root), "");
    // Notes with no link between them write no edge, so the class is fine for them.
    let (_held, at) = folder("glossary", &[("Riffle.md", "Shallow, fast water.\n")]);
    let (code, r) = import(root, &at, "term", &["--dry-run"]);
    assert_eq!(code, 0, "{r}");
}

/// `report_goldens.rs` lists `import notes` on NO_REPORT, because it commits. Every path it
/// emits is held to report.schema.json here, both ways.
#[test]
fn every_emitted_field_is_declared_in_the_schema() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let envelope = |root: &Path, dir: &Path| -> serde_json::Value {
        let r = notes(root, dir, "concept", &["--format", "json"]);
        serde_json::from_str(&r.stdout).unwrap_or_else(|e| panic!("not JSON ({e}): {}", r.said()))
    };
    let clean_dir = corpus();
    let clean = envelope(clean_dir.path(), &vault());
    let refused_dir = corpus();
    let (_held, at) = folder("notes", &[("---.md", "No name.\n"), ("Ok.md", "Fine.\n")]);
    let refused = envelope(refused_dir.path(), &at);
    common::assert_emits("import notes", [&clean, &refused], &[]);
    common::assert_shape(
        "import notes",
        [&clean, &refused],
        &["notes.refused[].line"],
    );
    let mut emitted = std::collections::BTreeSet::new();
    for report in [&clean, &refused] {
        common::paths_of(report, "", &mut emitted);
    }
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`import notes` emits `{path}`, which report.schema.json does not declare"
        );
    }
    let declared = &schema["properties"]["notes"]["properties"];
    for field in declared.as_object().unwrap().keys() {
        let path = format!("notes.{field}");
        assert!(
            emitted.contains(&path),
            "the schema declares `{path}` and nothing emits it"
        );
    }
    for list in ["nodes", "refused", "dangling"] {
        for field in declared[list]["items"]["properties"]
            .as_object()
            .unwrap()
            .keys()
        {
            let path = format!("notes.{list}[].{field}");
            assert!(
                emitted.contains(&path),
                "the schema declares `{path}` and nothing emits it"
            );
        }
    }
}

/// `examples/property` ships a folder of reading-room notes, and they import as it ships (#2141).
///
/// Every test above writes its corpus here. This one imports into a worked example, so the notes
/// link nodes somebody wrote for their own reasons: two parties, the parcel and the unlocated 1961
/// instrument, found by file name across classes. One link names a lender the corpus has no node
/// for, and stays text.
///
/// After the merge, `lint` names every edge the import wrote, because `untyped-wikilink` is a
/// relationship no class declares. That is the work the import leaves, and the example says so.
#[test]
fn the_property_examples_reading_room_imports_as_draft_instruments() {
    let e = common::Example::materialize("property");
    let root = &e.path();
    let head = git(root, &["rev-parse", "HEAD"]);
    let (out, err, code) = e.run(&[
        "import",
        "notes",
        "reading-room",
        "--class",
        "instrument",
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let r = &report["notes"];
    assert_eq!(list(r, "nodes", "node"), ["1952-mortgage", "1960-release"]);
    assert_eq!(
        r["nodes"][0]["edges"],
        serde_json::json!([
            "../party/thomas-calloway.yml",
            "../parcel/lot-14-brightwater.yml",
            "../instrument/1960-release.yml"
        ])
    );
    assert_eq!(
        r["nodes"][1]["edges"],
        serde_json::json!([
            "../instrument/1952-mortgage.yml",
            "../party/thomas-calloway.yml",
            "../instrument/1961-indexed-conveyance.yml"
        ])
    );
    assert_eq!(list(r, "dangling", "link"), ["Vantry Savings and Loan"]);
    assert!(r["refused"].as_array().unwrap().is_empty(), "{r}");

    let short = git(root, &["rev-parse", "--short", "HEAD"]);
    let branch = format!("propose/import/reading-room/{short}");
    assert_eq!(r["branch"], branch.as_str());
    assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
    assert_eq!(
        git(root, &["log", "-1", "--format=%s", &branch]),
        "migrate: 2 notes from reading-room as draft instrument nodes"
    );

    git(root, &["merge", "-q", "--ff-only", &branch]);
    let (said, _, _) = e.run(&["lint"]);
    let named = said
        .lines()
        .filter(|l| l.starts_with("  ") && l.contains("`untyped-wikilink`"))
        .count();
    assert_eq!(named, 6, "one finding per edge the import wrote:\n{said}");
}

/// The nodes land in the corpus `--root` names, not in the one at the top of its repository
/// (#2951).
#[test]
fn a_corpus_in_a_subdirectory_takes_the_nodes_itself() {
    let dir = corpus();
    let top = dir.path();
    let made = corpus();
    std::fs::create_dir(top.join("sub")).unwrap();
    std::fs::rename(made.path().join(".yidam"), top.join("sub/.yidam")).unwrap();
    git(top, &["add", "."]);
    git(top, &["commit", "-q", "-m", "a second corpus"]);

    let (_keep, at) = folder("notes", &[("Eddy.md", "A turn in the current.\n")]);
    let (code, r) = import(&top.join("sub"), &at, "concept", &[]);
    assert_eq!(code, 0, "{r}");
    let branch = branches(top);
    assert_eq!(
        git(top, &["diff", "--name-status", "main", &branch]).trim(),
        "A\tsub/.yidam/corpus/concept/eddy.yml"
    );
}
