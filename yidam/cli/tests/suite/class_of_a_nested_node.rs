//! A node's class is the first directory under the corpus, and `lint` refuses a `class:` field
//! that names another (#1958).
//!
//! The fixture is the issue's: two classes and four nodes, one of them below its class
//! directory and one filed under a class its own field does not name. Under the old rule the
//! nested node was the class `sub`, which no corpus declares, so no `query` anchor reached it
//! and `lint` held it to no class at all; and the misfiled node was a `gage` to `query` and a
//! `site` to `graph`, and nothing said so.

use crate::common;
use crate::common::run;

/// The fixture, committed. No node carries `river`, which `gage` requires.
fn fixture() -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    let corpus = src.path().join(".yidam/corpus");
    for (rel, text) in [
        (
            "gage.ont.yml",
            "class: gage\nlabel: Gage\ndescription: A stream gage.\nproperties:\n  - name: river\n    type: string\n    required: true\n    description: The river it measures.\n",
        ),
        (
            "site.ont.yml",
            "class: site\nlabel: Site\ndescription: A place on a river.\n",
        ),
        ("gage/mill-creek.yml", "class: gage\nlabel: Mill creek\n"),
        ("gage/sub/outlet.yml", "class: gage\nlabel: Outlet\n"),
        ("gage/misfiled.yml", "class: site\nlabel: Misfiled\n"),
        ("site/dam.yml", "class: site\nlabel: Dam\n"),
    ] {
        let path = corpus.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    common::stage(src.path(), "fixture")
}

#[test]
fn every_anchor_reaches_a_nested_node_through_its_top_directory() {
    let repo = fixture();

    let every = run(repo.path(), &["query", "*"]);
    every.ok();
    assert!(
        every.stdout.contains("4 of 4 node(s) read"),
        "`*` must read every node, the nested one included:\n{}",
        every.said()
    );

    let gage = run(repo.path(), &["query", "gage"]);
    gage.ok();
    for node in [
        "gage/mill-creek.yml",
        "gage/sub/outlet.yml",
        "gage/misfiled.yml",
    ] {
        assert!(
            gage.stdout.contains(&format!("({node})")),
            "`query gage` must list {node}:\n{}",
            gage.said()
        );
    }
    assert!(gage.stdout.starts_with("3 result(s)"), "{}", gage.said());

    let site = run(repo.path(), &["query", "site"]);
    site.ok();
    assert!(site.stdout.starts_with("1 result(s)"), "{}", site.said());
    assert!(site.stdout.contains("(site/dam.yml)"), "{}", site.said());
}

#[test]
fn lint_refuses_the_misfiled_node_and_holds_the_nested_one_to_its_class() {
    let repo = fixture();
    let lint = run(repo.path(), &["lint"]);
    lint.failed();
    let said = lint.said();

    assert!(
        said.contains(
            "  .yidam/corpus/gage/misfiled.yml: writes `class: site` but is filed under `gage/`"
        ),
        "the misfiled node is a `class-directory-mismatch`:\n{said}"
    );
    let block = |id: &str| -> Vec<&str> {
        let mut lines = said.lines().skip_while(|l| !l.contains(&format!("[{id}]")));
        let head = lines
            .next()
            .unwrap_or_else(|| panic!("no `{id}` block:\n{said}"));
        std::iter::once(head)
            .chain(lines.take_while(|l| l.starts_with("  ")))
            .collect()
    };
    let mismatch = block("class-directory-mismatch");
    assert_eq!(mismatch.len(), 2, "one finding, on one node: {mismatch:#?}");

    // `gage`'s `required: true` reaches the nested node now, and still the misfiled one,
    // which is held to the class of the directory it sits in.
    let missing = block("missing-property");
    for node in [
        ".yidam/corpus/gage/mill-creek.yml",
        ".yidam/corpus/gage/sub/outlet.yml",
        ".yidam/corpus/gage/misfiled.yml",
    ] {
        assert!(
            missing
                .iter()
                .any(|l| l.starts_with(&format!("  {node}: `river`"))),
            "`missing-property` must report {node}: {missing:#?}"
        );
    }
    assert_eq!(missing.len(), 4, "{missing:#?}");
}
