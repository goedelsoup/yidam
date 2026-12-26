//! `yidam source import`, end to end (#1675).
//!
//! The bibliographies are invented, under tests/fixtures/bibliography. `import` asks no
//! publisher, so nothing here makes a request.

use crate::common;
use crate::source_add::{corpus, git, GOOD};

use std::path::{Path, PathBuf};

fn yidam(root: &Path, args: &[&str]) -> common::Run {
    common::Run::of(
        crate::common::yidam()
            .args(["source", "--root"])
            .arg(root)
            .args(args)
            .env_remove("YIDAM_CONTACT")
            .env_remove("CROSSREF_TOKEN"),
    )
}

/// `import` with `--format json`: its exit code, and its report.
fn import(root: &Path, file: &Path, args: &[&str]) -> (i32, serde_json::Value) {
    let file = file.to_str().unwrap();
    let mut all = vec!["import", file];
    all.extend(args);
    all.extend(["--format", "json"]);
    let r = yidam(root, &all);
    let report =
        serde_json::from_str(&r.stdout).unwrap_or_else(|e| panic!("not JSON ({e}): {}", r.said()));
    (r.code, report)
}

fn fixture(name: &str) -> PathBuf {
    common::repo_root()
        .join("yidam/cli/tests/fixtures/bibliography")
        .join(name)
}

fn keys(report: &serde_json::Value, list: &str) -> Vec<String> {
    report["import"][list]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["key"].as_str().unwrap().to_string())
        .collect()
}

fn branch(report: &serde_json::Value) -> String {
    report["import"]["branch"].as_str().unwrap().to_string()
}

/// The proposal branches the corpus holds.
fn branches(root: &Path) -> String {
    git(
        root,
        &["branch", "--list", "propose/*", "--format=%(refname:short)"],
    )
}

fn show(root: &Path, branch: &str, path: &str) -> String {
    git(root, &["show", &format!("{branch}:{path}")])
}

const ENTRIES: [&str; 4] = ["okafor2019", "lind2021", "pereira2020", "field-notes"];

#[test]
fn import_drafts_each_record_on_a_proposal_branch_and_leaves_the_checkout_alone() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let head = git(root, &["rev-parse", "HEAD"]);
    let (code, r) = import(root, &fixture("references.bib"), &[]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["import"]["from"], "bibtex");
    assert_eq!(r["import"]["records"], 4);
    assert_eq!(keys(&r, "entries"), ENTRIES);
    assert!(keys(&r, "refused").is_empty(), "{r}");

    let branch = branch(&r);
    let short = git(root, &["rev-parse", "--short", "HEAD"]);
    assert_eq!(branch, format!("propose/import/references/{short}"));
    assert_eq!(branches(root), branch);
    // The checkout is where it was: the entries are only on the branch.
    assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
    assert!(!root.join(".yidam/catalog/okafor2019.md").exists());

    assert_eq!(git(root, &["rev-parse", &format!("{branch}^")]), head);
    assert_eq!(
        git(root, &["log", "-1", "--format=%s", &branch]),
        "catalog: 4 entries from references.bib"
    );
    assert_eq!(
        r["import"]["commit"]["subject"],
        "catalog: 4 entries from references.bib"
    );
    assert_eq!(
        git(root, &["log", "-1", "--format=%an <%ae>", &branch]),
        "yidam catalog <catalog@yidam>"
    );
    let mut touched: Vec<String> = git(root, &["show", "--name-only", "--format=", &branch])
        .lines()
        .map(String::from)
        .collect();
    touched.sort();
    let mut want: Vec<String> = ENTRIES
        .iter()
        .map(|e| format!(".yidam/catalog/{e}.md"))
        .collect();
    want.sort();
    assert_eq!(touched, want);

    for e in ENTRIES {
        let text = show(root, &branch, &format!(".yidam/catalog/{e}.md"));
        assert!(text.contains("obtained: false\n"), "{text}");
        let fm = text.split("---").nth(1).unwrap();
        let parsed: yidam_core::yaml::Value = yidam_core::yaml::from_str(fm).unwrap();
        assert_eq!(parsed["name"].as_str(), Some(e), "{text}");
    }
}

#[test]
fn bibtex_and_csl_json_draft_the_same_entries() {
    let bib = corpus(GOOD);
    let csl = corpus(GOOD);
    let (_, b) = import(bib.path(), &fixture("references.bib"), &[]);
    let (code, c) = import(csl.path(), &fixture("references.json"), &[]);
    assert_eq!(code, 0, "{c}");
    assert_eq!(c["import"]["from"], "csl-json");
    assert_eq!(keys(&b, "entries"), keys(&c, "entries"));
    for e in ENTRIES {
        let path = format!(".yidam/catalog/{e}.md");
        assert_eq!(
            show(bib.path(), &branch(&b), &path),
            show(csl.path(), &branch(&c), &path),
            "{e}"
        );
    }
}

#[test]
fn a_doi_is_keyed_through_the_scholarly_packs_doi_scheme() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let (_, r) = import(root, &fixture("references.bib"), &[]);
    let b = branch(&r);
    let entry = |e: &str| show(root, &b, &format!(".yidam/catalog/{e}.md"));

    let okafor = &r["import"]["entries"][0];
    assert_eq!(okafor["identifier"], "doi:10.5555/inv.2019.014");
    assert_eq!(okafor["pack"], "scholarly");
    assert_eq!(okafor["type"], "paper");
    let text = entry("okafor2019");
    assert!(text.contains("type: paper\n"), "{text}");
    assert!(text.contains("ttl_days: 365\n"), "{text}");
    assert!(text.contains("date: 2019-07\n"), "{text}");
    assert!(
        text.contains("  - kind: identifier\n    value: doi:10.5555/inv.2019.014\n"),
        "{text}"
    );
    assert!(
        text.contains("# Retinal Signals in Östersund Fish\n"),
        "{text}"
    );
    assert!(
        text.contains("Okafor and Lind. Journal of Invented Results, 2019."),
        "{text}"
    );
    assert!(text.contains("## What was read"), "{text}");

    // A DOI given as its resolver's address is the DOI, and that address is not a second
    // location.
    let text = entry("pereira2020");
    assert!(text.contains("value: doi:10.5555/DATA.7\n"), "{text}");
    assert!(!text.contains("kind: url"), "{text}");
    assert!(text.contains("type: dataset\n"), "{text}");

    // No DOI: the URL is the location, and no pack's ttl applies.
    let lind = &r["import"]["entries"][1];
    assert_eq!(lind["identifier"], serde_json::Value::Null);
    assert_eq!(lind["pack"], serde_json::Value::Null);
    let text = entry("lind2021");
    assert!(
        text.contains("  - kind: url\n    value: https://example.org/reports/lind-2021\n"),
        "{text}"
    );
    assert!(!text.contains("ttl_days"), "{text}");
    assert!(text.contains("type: report\n"), "{text}");

    // Neither: nowhere to find it yet, and no empty `location:` for lint to trip on.
    let text = entry("field-notes");
    assert!(!text.contains("location"), "{text}");
    assert!(text.contains("type: other\n"), "{text}");
}

#[test]
fn a_doi_no_enabled_pack_declares_is_written_as_it_is() {
    let dir = corpus(GOOD);
    let root = dir.path();
    std::fs::remove_dir_all(root.join(".yidam/sources")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "no packs"]);
    let (code, r) = import(root, &fixture("references.bib"), &[]);
    assert_eq!(code, 0, "{r}");
    let okafor = &r["import"]["entries"][0];
    assert_eq!(okafor["identifier"], "doi:10.5555/inv.2019.014");
    assert_eq!(okafor["pack"], serde_json::Value::Null);
    let text = show(root, &branch(&r), ".yidam/catalog/okafor2019.md");
    assert!(text.contains("value: doi:10.5555/inv.2019.014\n"), "{text}");
    assert!(!text.contains("ttl_days"), "{text}");
}

#[test]
fn each_refused_record_is_named_with_its_reason_and_the_rest_are_drafted() {
    for (file, lines) in [("refused.bib", true), ("refused.json", false)] {
        let dir = corpus(GOOD);
        let root = dir.path();
        let (code, r) = import(root, &fixture(file), &[]);
        assert_ne!(
            code, 0,
            "{file}: some were refused, and the exit says so: {r}"
        );
        assert_eq!(keys(&r, "entries"), ["kept"], "{file}");
        assert_eq!(
            keys(&r, "refused"),
            ["dup", "dup", "device", "empty", "badoi", "twin-a", "twin-b"],
            "{file}"
        );
        let refused = r["import"]["refused"].as_array().unwrap();
        let reason = |n: usize| refused[n]["reason"].as_str().unwrap();
        for n in [0, 1] {
            assert!(
                reason(n).contains("names the entry `dup`, as 2 records' keys do"),
                "{file}: {}",
                reason(n)
            );
        }
        assert!(
            reason(2).contains("`patent` is not a type the importer maps"),
            "{file}: {}",
            reason(2)
        );
        assert!(
            reason(3).contains("no title, no DOI and no URL"),
            "{file}: {}",
            reason(3)
        );
        assert!(
            reason(4).contains("`doi:not-a-doi`: `not-a-doi` does not match"),
            "{file}: {}",
            reason(4)
        );
        for n in [5, 6] {
            assert!(
                reason(n).contains("is on 2 records"),
                "{file}: {}",
                reason(n)
            );
        }
        if lines {
            assert_eq!(refused[0]["line"], 10, "{file}");
            assert_eq!(refused[1]["line"], 14, "{file}");
            assert!(
                reason(0).contains("`dup` (line 10), `dup` (line 14)"),
                "{}",
                reason(0)
            );
        } else {
            assert_eq!(refused[0]["line"], serde_json::Value::Null, "{file}");
        }
        // What was drafted is on the branch, and the commit says what was not.
        let b = branch(&r);
        assert!(show(root, &b, ".yidam/catalog/kept.md").contains("value: doi:10.5555/kept.1"));
        let body = git(root, &["log", "-1", "--format=%b", &b]);
        assert!(body.contains("Refused, and not written:"), "{body}");
        assert!(body.contains("- device: `patent`"), "{body}");
    }

    // The text report names each refusal too.
    let dir = corpus(GOOD);
    let r = yidam(
        dir.path(),
        &["import", fixture("refused.bib").to_str().unwrap()],
    );
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        r.said().contains("8 records, 1 drafted, 7 refused."),
        "{}",
        r.said()
    );
    assert!(
        r.said().contains("  empty (line 22): it has no title"),
        "{}",
        r.said()
    );
}

#[test]
fn a_record_already_catalogued_by_its_doi_is_refused() {
    let dir = corpus(GOOD);
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/catalog/an-earlier-entry.md"),
        "---\nname: an-earlier-entry\ntype: paper\nobtained: false\nlocation:\n  - kind: \
         identifier\n    value: doi:10.5555/KEPT.1\n---\n\n# Kept\n",
    )
    .unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "catalog: an earlier entry"]);
    let (code, r) = import(root, &fixture("refused.bib"), &[]);
    assert_eq!(code, 1, "{r}");
    assert!(keys(&r, "entries").is_empty(), "{r}");
    let kept = &r["import"]["refused"][0];
    assert_eq!(kept["key"], "kept");
    assert!(
        kept["reason"].as_str().unwrap().contains(
            "`doi:10.5555/kept.1` is already catalogued in .yidam/catalog/an-earlier-entry.md"
        ),
        "{kept}"
    );
    // Nothing was drafted, so there is no branch.
    assert_eq!(r["import"]["branch"], serde_json::Value::Null);
    assert_eq!(branches(root), "");
}

#[test]
fn a_rerun_changes_nothing_and_after_the_merge_every_record_is_refused() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let (_, first) = import(root, &fixture("references.bib"), &[]);
    let b = branch(&first);
    let tip = git(root, &["rev-parse", &b]);

    let (code, again) = import(root, &fixture("references.bib"), &[]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["import"]["unchanged"], true);
    assert_eq!(again["import"]["commit"], serde_json::Value::Null);
    assert_eq!(branch(&again), b);
    assert_eq!(git(root, &["rev-parse", &b]), tip, "the branch moved");
    let said = yidam(
        root,
        &["import", fixture("references.bib").to_str().unwrap()],
    )
    .said();
    assert!(said.contains("already holds these entries"), "{said}");

    git(root, &["merge", "-q", "--ff-only", &b]);
    let (code, merged) = import(root, &fixture("references.bib"), &[]);
    assert_eq!(code, 1, "{merged}");
    assert!(keys(&merged, "entries").is_empty(), "{merged}");
    for f in merged["import"]["refused"].as_array().unwrap() {
        assert!(
            f["reason"]
                .as_str()
                .unwrap()
                .contains("is already in the catalog"),
            "{f}"
        );
    }
    assert_eq!(branches(root), b, "a second branch was made");
}

#[test]
fn a_changed_file_is_refused_against_its_earlier_branch_unless_forced() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let (_, first) = import(root, &fixture("references.bib"), &[]);
    let b = branch(&first);
    let tip = git(root, &["rev-parse", &b]);

    // The same file name, one record fewer: the same branch, holding something else.
    let elsewhere = tempfile::tempdir().unwrap();
    let changed = elsewhere.path().join("references.bib");
    let text = std::fs::read_to_string(fixture("references.bib")).unwrap();
    let cut = text.find("@misc{field-notes").unwrap();
    std::fs::write(&changed, &text[..cut]).unwrap();

    let r = yidam(root, &["import", changed.to_str().unwrap()]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        r.said()
            .contains(&format!("{b} already exists and holds a different import")),
        "{}",
        r.said()
    );
    assert_eq!(git(root, &["rev-parse", &b]), tip);

    let (code, forced) = import(root, &changed, &["--force"]);
    assert_eq!(code, 0, "{forced}");
    assert_eq!(forced["import"]["unchanged"], false);
    assert_ne!(git(root, &["rev-parse", &b]), tip);
    assert_eq!(
        git(root, &["log", "-1", "--format=%s", &b]),
        "catalog: 3 entries from references.bib"
    );
}

#[test]
fn dry_run_names_the_branch_and_writes_nothing() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let (code, r) = import(root, &fixture("references.json"), &["--dry-run"]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(keys(&r, "entries"), ENTRIES);
    assert!(branch(&r).starts_with("propose/import/references/"), "{r}");
    assert_eq!(r["import"]["commit"], serde_json::Value::Null);
    assert_eq!(branches(root), "");
    assert_eq!(git(root, &["status", "--porcelain"]), "");
}

#[test]
fn a_file_that_does_not_parse_names_its_line_and_writes_nothing() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let elsewhere = tempfile::tempdir().unwrap();
    let open = elsewhere.path().join("open.bib");
    std::fs::write(
        &open,
        "% one record, never closed\n\n@article{x,\n  title = {T},\n",
    )
    .unwrap();
    let r = yidam(root, &["import", open.to_str().unwrap()]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("line 3"), "{}", r.said());
    assert!(r.said().contains("Nothing was written."), "{}", r.said());

    let csl = elsewhere.path().join("open.json");
    std::fs::write(&csl, "[{\"id\": \"x\",").unwrap();
    let r = yidam(root, &["import", csl.to_str().unwrap()]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("not CSL-JSON"), "{}", r.said());
    assert_eq!(branches(root), "");
}

// ── the report contract ──────────────────────────────────────────────────────────────────

/// `report_goldens` does not reach `import`: its fixture holds no bibliography. So what it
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
    let dir = corpus(GOOD);
    let (_, refused) = import(dir.path(), &fixture("refused.bib"), &[]);
    let other = corpus(GOOD);
    let (_, clean) = import(other.path(), &fixture("references.bib"), &[]);
    let third = corpus(GOOD);
    let (_, csl) = import(third.path(), &fixture("refused.json"), &[]);
    let docs = [&refused, &clean, &csl];
    common::assert_emits("source import", docs, &[]);
    common::assert_shape("source import", docs, &[]);
    let mut emitted = std::collections::BTreeSet::new();
    for report in [&refused, &clean] {
        common::paths_of(report, "", &mut emitted);
    }
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`source import` emits `{path}`, which report.schema.json does not declare"
        );
    }
    let import = &schema["properties"]["import"]["properties"];
    for field in import.as_object().unwrap().keys() {
        let path = format!("import.{field}");
        assert!(
            emitted.contains(&path),
            "the schema declares `{path}` and nothing emits it"
        );
    }
    for (list, item) in [("entries", "entries[]"), ("refused", "refused[]")] {
        for field in import[list]["items"]["properties"]
            .as_object()
            .unwrap()
            .keys()
        {
            let path = format!("import.{item}.{field}");
            assert!(
                emitted.contains(&path),
                "the schema declares `{path}` and nothing emits it"
            );
        }
    }
}

/// `examples/property` ships the sources it has named and not read as a bibliography (#2141).
///
/// The fixtures above are bibliographies of nothing. This one belongs to a worked example, so
/// what is asserted is that a reader running the README's command gets one catalog entry per
/// record, each marked as not yet obtained, and that the corpus still lints clean once they are
/// merged: an unread source is a catalog entry, not a finding.
#[test]
fn the_property_examples_bibliography_drafts_its_unread_sources() {
    let e = common::Example::materialize("property");
    let root = &e.path();
    let (code, r) = import(root, &root.join("sources-to-read.bib"), &[]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["import"]["from"], "bibtex");
    let want = [
        "vantry-microfilm-inventory",
        "vantry-probate-index",
        "brightwater-addition-plat",
    ];
    assert_eq!(keys(&r, "entries"), want);
    assert!(keys(&r, "refused").is_empty(), "{r}");

    let branch = branch(&r);
    let short = git(root, &["rev-parse", "--short", "HEAD"]);
    assert_eq!(branch, format!("propose/import/sources-to-read/{short}"));
    assert_eq!(
        git(root, &["log", "-1", "--format=%s", &branch]),
        "catalog: 3 entries from sources-to-read.bib"
    );
    for key in want {
        let text = show(root, &branch, &format!(".yidam/catalog/{key}.md"));
        assert!(text.contains("obtained: false\n"), "{key}:\n{text}");
    }

    git(root, &["merge", "-q", "--ff-only", &branch]);
    let (out, err, code) = e.run(&["lint"]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("0 finding(s)"), "{out}");
}
