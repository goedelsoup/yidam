//! `.yidam/embeddings/` holds a record for exactly the nodes and sources the corpus has now.
//!
//! `index-build` turns every `.json` under that directory into an index row. So a record left
//! behind by a node that was deleted, renamed or moved to another class is a row for a node
//! the corpus no longer has, and `retrieve` returns it. Before #1625 `embed` only ever wrote
//! records and never removed one, and every rename left one behind.
//!
//! Run over a real example rather than a hand-made tree, because the population that matters
//! is what `embed` writes for a corpus, by the same path rules the corpus is read with.

use crate::common;

use std::collections::BTreeSet;
use std::path::Path;

#[derive(serde::Deserialize)]
struct Record {
    path: String,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    origin_pin: Option<String>,
}

/// Every record under `.yidam/embeddings/`, by the `path` it names.
fn recorded(root: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![root.join(".yidam/embeddings")];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "json") {
                let text = std::fs::read_to_string(&p).unwrap();
                let r: Record = serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("{} is not a record: {e}", p.display()));
                found.insert(r.path);
            }
        }
    }
    found
}

/// Every file with extension `ext` under `dir`, as a path relative to `root`.
fn files_under(root: &Path, dir: &str, ext: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![root.join(dir)];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == ext) {
                let rel = p.strip_prefix(root).unwrap();
                found.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found
}

/// Every corpus node: a `.yml` inside a class directory. The `<class>.ont.yml` definitions sit
/// at the top of `.yidam/corpus/` and are not nodes.
fn nodes(root: &Path) -> BTreeSet<String> {
    files_under(root, ".yidam/corpus", "yml")
        .into_iter()
        .filter(|p| p.matches('/').count() > 2)
        .collect()
}

/// The path each of `property`'s nodes is recorded under. `journalism` declares it as a path
/// dependency, and `Example::materialize` lays it out beside the example, so its corpus is read
/// from the sibling and named as an installed copy would be.
fn dependency_nodes(root: &Path) -> BTreeSet<String> {
    let sibling = root.parent().unwrap().join("property");
    let found = nodes(&sibling);
    assert!(!found.is_empty(), "the `property` example has no nodes");
    found
        .into_iter()
        .map(|p| p.replacen(".yidam/corpus/", ".yidam/tonpa/property/corpus/", 1))
        .collect()
}

/// Every record under `.yidam/embeddings/_tonpa/`, parsed.
fn dependency_records(root: &Path) -> Vec<Record> {
    files_under(root, ".yidam/embeddings/_tonpa", "json")
        .into_iter()
        .map(|rel| serde_json::from_str(&std::fs::read_to_string(root.join(rel)).unwrap()).unwrap())
        .collect()
}

fn embed(example: &common::Example, args: &[&str]) -> String {
    let mut all = vec!["embed"];
    all.extend_from_slice(args);
    let (out, err, code) = example.run(&all);
    assert_eq!(code, 0, "`yidam {}` failed:\n{err}", all.join(" "));
    out
}

#[test]
fn a_deleted_renamed_or_moved_node_leaves_no_record_behind() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    embed(&example, &[]);

    let corpus = root.join(".yidam/corpus");
    std::fs::rename(
        corpus.join("entity/lorne-vasquez.yml"),
        corpus.join("entity/l-vasquez.yml"),
    )
    .unwrap();
    std::fs::rename(
        corpus.join("thread/terminal-conditions.yml"),
        corpus.join("finding/terminal-conditions.yml"),
    )
    .unwrap();
    std::fs::remove_file(corpus.join("document/maintenance-memo.yml")).unwrap();
    let catalog = root.join(".yidam/catalog");
    std::fs::rename(
        catalog.join("edgar-filings.md"),
        catalog.join("sec-edgar.md"),
    )
    .unwrap();

    let out = embed(&example, &[]);
    assert!(
        out.contains("removed 4 record(s)"),
        "the second run should say what it removed:\n{out}"
    );

    let mut expected = nodes(&root);
    expected.extend(files_under(&root, ".yidam/catalog", "md"));
    expected.extend(dependency_nodes(&root));
    assert_eq!(
        recorded(&root),
        expected,
        "`.yidam/embeddings/` should hold one record per node and source on disk"
    );
    assert!(
        !root
            .join(".yidam/embeddings/thread/terminal-conditions.json")
            .exists()
            && !root
                .join(".yidam/embeddings/entity/lorne-vasquez.json")
                .exists()
    );
}

/// `--no-catalog` says the catalog is not to be retrievable. A source record an earlier run
/// wrote would still be indexed, so it goes too.
#[test]
fn no_catalog_removes_the_catalog_records_an_earlier_run_wrote() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    embed(&example, &[]);
    assert!(root.join(".yidam/embeddings/_catalog").is_dir());

    embed(&example, &["--no-catalog"]);
    assert!(!root.join(".yidam/embeddings/_catalog").exists());
    let mut expected = nodes(&root);
    expected.extend(dependency_nodes(&root));
    assert_eq!(recorded(&root), expected);
}

/// A dry run writes nothing, and removes nothing either.
#[test]
fn a_dry_run_removes_nothing() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    embed(&example, &[]);
    let before = recorded(&root);
    std::fs::remove_file(root.join(".yidam/corpus/document/maintenance-memo.yml")).unwrap();

    embed(&example, &["--dry-run"]);
    assert_eq!(recorded(&root), before);
}

/// An installed dependency's nodes are embedded too, each under its package and named as the
/// keyword arm names it (#2333). Before this `embed` read `.yidam/corpus/` alone, so a corpus
/// that built an index searched less of what it had installed than one that never did.
#[test]
fn a_dependencys_nodes_are_recorded_under_their_package() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    let out = embed(&example, &[]);

    let records = dependency_records(&root);
    let expected = dependency_nodes(&root);
    assert_eq!(
        records
            .iter()
            .map(|r| r.path.clone())
            .collect::<BTreeSet<_>>(),
        expected,
        "one record per node of the dependency, at the path its keyword row reports"
    );
    assert!(
        records
            .iter()
            .all(|r| r.origin.as_deref() == Some("property")),
        "every dependency record names its package"
    );
    // A live path dependency has no lock entry to pin it, and is measured by mtime (#2349).
    assert!(
        records.iter().all(|r| r.origin_pin.is_none()),
        "a live path dependency's records carry no pin"
    );
    for path in &expected {
        let stem = path
            .strip_prefix(".yidam/tonpa/property/corpus/")
            .and_then(|p| p.strip_suffix(".yml"))
            .unwrap();
        let file = root.join(format!(
            ".yidam/embeddings/_tonpa/property/corpus/{stem}.json"
        ));
        assert!(file.is_file(), "{} is missing", file.display());
    }
    assert!(
        out.contains(&format!(
            "{} node(s) from 1 dependency: property",
            expected.len()
        )),
        "the run should say what it read from the dependency:\n{out}"
    );

    // A local record carries no `origin` key at all, so a record written before this change
    // and one written after it are the same bytes.
    let local =
        std::fs::read_to_string(root.join(".yidam/embeddings/document/maintenance-memo.json"))
            .unwrap();
    let local: serde_json::Value = serde_json::from_str(&local).unwrap();
    assert!(local.get("origin").is_none(), "{local}");
    assert!(local.get("origin_pin").is_none(), "{local}");
}

/// `merge_imported_index = false` is the switch. It writes no dependency record and removes
/// the ones an earlier run wrote, as `--no-catalog` does for the catalog's.
#[test]
fn merge_imported_index_off_removes_the_dependency_records_an_earlier_run_wrote() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    embed(&example, &[]);
    assert!(root.join(".yidam/embeddings/_tonpa/property").is_dir());

    let manifest = root.join(".yidam/tonpa.toml");
    let declared = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!("{declared}\n[index]\nmerge_imported_index = false\n"),
    )
    .unwrap();

    let out = embed(&example, &[]);
    assert!(!root.join(".yidam/embeddings/_tonpa").exists());
    let mut expected = nodes(&root);
    expected.extend(files_under(&root, ".yidam/catalog", "md"));
    assert_eq!(recorded(&root), expected);
    assert!(!out.contains("dependency"), "{out}");
}

/// A dependency this repository no longer declares leaves no record behind, by the rule that
/// removes a deleted node's.
#[test]
fn a_dependency_no_longer_declared_leaves_no_record_behind() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    embed(&example, &[]);
    assert!(!dependency_records(&root).is_empty());

    std::fs::write(root.join(".yidam/tonpa.toml"), "").unwrap();
    embed(&example, &[]);
    assert!(!root.join(".yidam/embeddings/_tonpa").exists());
    assert!(recorded(&root).iter().all(|p| !p.contains("tonpa")));
}
