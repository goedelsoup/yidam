//! What `lint` says of a declaration, a link or a reference whose other end is not there
//! (#3165, #3169, #3255).
//!
//! - A class declares an edge to a class nothing declares: `edge-target-unknown-class`.
//! - A link's target exists and is outside the corpus, its catalog and its decision records:
//!   `edge-leaves-the-corpus`, and `graph-check` fails on it too.
//! - A `references:` entry names a node that is not here: `reference-unresolved`, a warning.
//! - An edge declared from the receiving end alone is declared. Every check that reads the
//!   ontology says so.
//!
//! Each fault is one finding, so a test names the whole set of findings its corpus has. Each
//! corpus is written here and staged twice where the place matters: at the top of its repository,
//! and in a directory below it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::common::{self, git};

/// One finding: its check, its severity and the file it is about.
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
    common::stage(src.path(), "genesis: edges that point nowhere")
}

fn findings(root: &Path) -> Vec<(Row, String)> {
    let doc = common::run(root, &["lint", "--root", ".", "--warn", "--format", "json"]).json();
    let mut out = Vec::new();
    for check in doc["checks"].as_array().unwrap() {
        for v in check["violations"].as_array().unwrap() {
            let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
            // Every node here is small and new, so nothing points at some of them.
            if check["id"] != "orphan-in" {
                let row = (text(&check["id"]), text(&v["severity"]), text(&v["node"]));
                out.push((row, text(&v["detail"])));
            }
        }
    }
    out
}

fn rows(root: &Path) -> Vec<Row> {
    findings(root).into_iter().map(|(row, _)| row).collect()
}

fn row(check: &str, severity: &str, node: &str) -> Row {
    let node = format!(".yidam/corpus/{node}");
    (check.to_string(), severity.to_string(), node)
}

/// The issues `graph-check` lists, each with its file.
fn graph_issues(root: &Path) -> Vec<(String, String)> {
    let doc = common::run(root, &["graph-check", "--root", ".", "--format", "json"]).json();
    let mut out = Vec::new();
    for n in doc["nodes_with_issues"].as_array().unwrap() {
        for issue in n["issues"].as_array().unwrap() {
            let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
            out.push((text(&n["node"]), text(issue)));
        }
    }
    out
}

/// A class that declares `edges`, each as `(relationship, target, direction)`.
fn class(name: &str, policy: &str, edges: &[(&str, &str, &str)]) -> String {
    let mut text = format!("class: {name}\nlabel: {name}\ndescription: A {name}.\n{policy}");
    text.push_str("edges:\n");
    for (relationship, target, direction) in edges {
        writeln!(
            text,
            "  - relationship: {relationship}\n    target: {target}\n    direction: {direction}"
        )
        .unwrap();
    }
    if edges.is_empty() {
        text = text.replace("edges:\n", "edges: []\n");
    }
    text
}

/// A node that links to its class and by each of `links`, as `(relationship, target)`.
fn node(class: &str, label: &str, links: &[(&str, &str)]) -> String {
    let mut text = format!(
        "class: {class}\nlabel: {label}\ndescription: A node.\nlinks:\n  \
         - target: ../{class}.ont.yml\n    relationship: instance-of\n"
    );
    for (relationship, target) in links {
        writeln!(
            text,
            "  - target: '{target}'\n    relationship: {relationship}"
        )
        .unwrap();
    }
    text
}

// ── #3165 ─────────────────────────────────────────────────────────────────────

/// A corpus of one class whose `edges:` is `entries`, with one node that uses none of them.
fn declaring(entries: &str) -> tempfile::TempDir {
    corpus(&[
        (
            ".yidam/corpus/gage.ont.yml",
            &format!(
                "class: gage\nlabel: Gage\ndescription: A gage.\noutgoing: optional\n{entries}"
            ),
        ),
        (
            ".yidam/corpus/gage/a.yml",
            &format!(
                "{}references:\n  - catalog/x\n",
                node("gage", "A", &[("sourced-from", "../../catalog/x.md")])
            ),
        ),
        (".yidam/catalog/x.md", "---\nname: X\n---\n\nA source.\n"),
    ])
}

/// What [`declaring`] makes `lint` say about the class file.
fn about_the_class(entries: &str) -> Vec<(Row, String)> {
    let tmp = declaring(entries);
    let mut found = findings(tmp.path());
    found.retain(|((_, _, node), _)| node.ends_with(".ont.yml"));
    found
}

#[test]
fn an_edge_to_a_class_nothing_declares_is_an_error_with_no_instance_using_it() {
    for direction in ["out", "in"] {
        let found = about_the_class(&format!(
            "edges:\n  - relationship: upstream-of\n    target: nowhere\n    direction: {direction}\n"
        ));
        assert_eq!(found.len(), 1, "{direction}: {found:?}");
        assert_eq!(
            found[0].0,
            row("edge-target-unknown-class", "error", "gage.ont.yml")
        );
        for said in ["`nowhere`", "`upstream-of`"] {
            assert!(found[0].1.contains(said), "{direction}: {found:?}");
        }
    }
}

/// Two entries that differ in `direction:` alone name one class that is not there.
#[test]
fn one_unknown_class_declared_both_ways_is_one_finding() {
    let entry = |relationship: &str, direction: &str| {
        format!(
            "  - relationship: {relationship}\n    target: nowhere\n    direction: {direction}\n"
        )
    };
    let both = about_the_class(&format!(
        "edges:\n{}{}",
        entry("near", "out"),
        entry("near", "in")
    ));
    assert_eq!(both.len(), 1, "{both:?}");
    let two = about_the_class(&format!(
        "edges:\n{}{}",
        entry("near", "out"),
        entry("by", "out")
    ));
    assert_eq!(two.len(), 2, "two relationships are two faults: {two:?}");
}

/// What is not this check's: an edge that names no class, one whose target is not a string, and
/// one into a dependency, which RFC-0100 §2.2 marks with `package:`.
#[test]
fn an_entry_another_rule_answers_for_is_passed_over() {
    let quiet = [
        "edges: []\n",
        "",
        "edges:\n  - relationship: near\n    target: gage\n    direction: out\n",
        "edges:\n  - relationship: near\n    direction: out\n",
        "edges:\n  - relationship: near\n    target:\n    direction: out\n",
        "edges:\n  - relationship: on\n    target: parcel\n    package: land-use\n    direction: out\n",
    ];
    for entries in quiet {
        let found = about_the_class(entries);
        assert!(found.is_empty(), "{entries}: {found:?}");
    }
    let found =
        about_the_class("edges:\n  - relationship: near\n    target: 42\n    direction: out\n");
    assert_eq!(found.len(), 1, "one fault, one finding: {found:?}");
    assert_eq!(found[0].0 .0, "edge-target-not-a-string");
}

/// A class of an installed dependency is not a class of this corpus, and no reader of `target:`
/// looks for it there. So the bare name is reported, and naming the package is what clears it.
#[test]
fn a_class_only_a_dependency_declares_is_not_declared_here() {
    let with = |package: &str| {
        let edge = format!(
            "class: gage\nlabel: Gage\ndescription: A gage.\noutgoing: optional\nedges:\n  \
             - relationship: on\n    target: parcel\n    direction: out\n{package}"
        );
        corpus(&[
            ("host/.yidam/corpus/gage.ont.yml", &edge),
            (
                "host/.yidam/tonpa.toml",
                "[dependencies]\nland = { path = \"../land\" }\n",
            ),
            (
                "land/.yidam/corpus/parcel.ont.yml",
                &class("parcel", "", &[]),
            ),
        ])
    };
    let bare = with("");
    let found = rows(&bare.path().join("host"));
    assert!(
        found.contains(&row("edge-target-unknown-class", "error", "gage.ont.yml")),
        "{found:?}"
    );
    let named = with("    package: land\n");
    let found = rows(&named.path().join("host"));
    assert!(
        !found.iter().any(|r| r.0 == "edge-target-unknown-class"),
        "{found:?}"
    );
}

/// A corpus with no class file has no contract for a declaration to break.
#[test]
fn a_corpus_with_no_class_file_says_nothing_of_targets() {
    let tmp = corpus(&[(
        ".yidam/corpus/gage/a.yml",
        "class: gage\nlabel: A\ndescription: A.\nlinks:\n  - target: b.yml\n    relationship: near\n",
    ), (
        ".yidam/corpus/gage/b.yml",
        "class: gage\nlabel: B\ndescription: B.\nlinks:\n  - target: a.yml\n    relationship: near\n",
    )]);
    let found = rows(tmp.path());
    assert!(!found.iter().any(|r| r.0.starts_with("edge-")), "{found:?}");
}

// ── #3169 ─────────────────────────────────────────────────────────────────────

/// `concept`, `gage` and `reach`, where `gage` alone declares that concepts write `measured-by`
/// onto it. `concept` has `policy` and its own `edges`, and `concept/a` writes `links`.
fn received(
    policy: &str,
    edges: &[(&str, &str, &str)],
    links: &[(&str, &str)],
) -> Vec<(Row, String)> {
    let tmp = corpus(&[
        (
            ".yidam/corpus/concept.ont.yml",
            &class("concept", policy, edges),
        ),
        (
            ".yidam/corpus/gage.ont.yml",
            &class("gage", "", &[("measured-by", "concept", "in")]),
        ),
        (".yidam/corpus/reach.ont.yml", &class("reach", "", &[])),
        (".yidam/corpus/concept/a.yml", &node("concept", "A", links)),
        (
            ".yidam/corpus/concept/b.yml",
            &node("concept", "B", &[("refines", "a.yml")]),
        ),
        (".yidam/corpus/gage/g.yml", &node("gage", "G", &[])),
        (".yidam/corpus/reach/r.yml", &node("reach", "R", &[])),
    ]);
    let mut found = findings(tmp.path());
    found.retain(|((_, _, node), _)| node.ends_with("concept/a.yml"));
    found
}

const REFINES: (&str, &str, &str) = ("refines", "concept", "out");
const POLICIES: [&str; 3] = [
    "",
    "edge_policy: characteristic\n",
    "edge_policy: exhaustive\n",
];

/// The contradiction #3169 reports. The node is told that `concept` declares `measured-by`, and
/// the link it then writes is not called undeclared, whatever the policy.
#[test]
fn a_link_declared_at_the_receiving_end_alone_is_declared() {
    for policy in POLICIES {
        let bare = received(policy, &[REFINES], &[]);
        assert_eq!(bare.len(), 1, "{policy}: {bare:?}");
        assert_eq!(bare[0].0, row("only-instance-of", "warn", "concept/a.yml"));
        assert!(
            bare[0].1.contains("`concept` declares `measured-by`"),
            "{bare:?}"
        );

        let linked = received(policy, &[REFINES], &[("measured-by", "../gage/g.yml")]);
        assert!(linked.is_empty(), "{policy}: {linked:?}");
    }
}

/// The declaration licenses a link onto the class that wrote it, and onto no other. Where the
/// author's class is silent or open, such a link was never an error and is not one now.
#[test]
fn a_receiving_end_licenses_a_link_onto_itself_only() {
    let onto_a_reach = [("measured-by", "../reach/r.yml")];
    for (policy, edges, severity) in [
        ("", vec![REFINES], Some("warn")),
        ("edge_policy: exhaustive\n", vec![REFINES], Some("error")),
        ("edge_policy: characteristic\n", vec![REFINES], None),
        ("", vec![], None),
        ("edge_policy: exhaustive\n", vec![], None),
    ] {
        let found = received(policy, &edges, &onto_a_reach);
        let want: Vec<Row> = severity
            .map(|s| row("unlicensed-edge", s, "concept/a.yml"))
            .into_iter()
            .collect();
        let got: Vec<Row> = found.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(got, want, "{policy:?} {edges:?}");
        for (_, detail) in &found {
            assert!(
                detail.contains("declared to target `gage`") && detail.contains("a reach"),
                "the finding says where the relationship is declared to go: {detail}"
            );
        }
    }
}

/// Both ends declare the relationship, to different classes. Either one licenses its own link,
/// and a link onto a third class is the wrong class, with both named.
#[test]
fn an_author_and_a_receiver_that_name_different_classes_are_both_read() {
    let own = [REFINES, ("measured-by", "concept", "out")];
    let onto_a_gage = received("", &own, &[("measured-by", "../gage/g.yml")]);
    assert!(onto_a_gage.is_empty(), "{onto_a_gage:?}");

    let onto_a_reach = received("", &own, &[("measured-by", "../reach/r.yml")]);
    assert_eq!(onto_a_reach.len(), 1, "{onto_a_reach:?}");
    assert_eq!(
        onto_a_reach[0].0,
        row("edge-target-class", "error", "concept/a.yml")
    );
    assert!(
        onto_a_reach[0].1.contains("target `concept` or `gage`"),
        "{onto_a_reach:?}"
    );
}

/// `yidam fit` counts the same links as `lint`, so a link declared from either end is not in it.
#[test]
fn fit_does_not_count_a_link_the_receiving_end_declares() {
    let tmp = corpus(&[
        (
            ".yidam/corpus/concept.ont.yml",
            &class("concept", "", &[REFINES]),
        ),
        (
            ".yidam/corpus/gage.ont.yml",
            &class("gage", "", &[("measured-by", "concept", "in")]),
        ),
        (
            ".yidam/corpus/concept/a.yml",
            &node("concept", "A", &[("measured-by", "../gage/g.yml")]),
        ),
        (
            ".yidam/corpus/gage/g.yml",
            &node("gage", "G", &[("coined", "../concept/a.yml")]),
        ),
    ]);
    let doc = common::run(tmp.path(), &["fit", "--root", ".", "--format", "json"]).json();
    let undeclared: Vec<&str> = doc["classes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["undeclared"].as_array().unwrap())
        .map(|u| u["relationship"].as_str().unwrap())
        .collect();
    assert_eq!(undeclared, ["coined"], "{doc:#}");
}

/// A relationship `fit` lists is dated from the commit it stopped being declared, and a commit
/// where the receiving end still declared it does not count.
#[test]
fn fit_dates_a_relationship_from_the_commit_the_receiving_end_dropped_it() {
    let tmp = corpus(&[
        (
            ".yidam/corpus/concept.ont.yml",
            &class("concept", "", &[REFINES]),
        ),
        (
            ".yidam/corpus/gage.ont.yml",
            &class("gage", "", &[("measured-by", "concept", "in")]),
        ),
        (
            ".yidam/corpus/concept/a.yml",
            &node("concept", "A", &[("measured-by", "../gage/g.yml")]),
        ),
        (".yidam/corpus/gage/g.yml", &node("gage", "G", &[])),
    ]);
    let root = tmp.path();
    write(
        root,
        &[(".yidam/corpus/gage.ont.yml", &class("gage", "", &[]))],
    );
    git::git(root, &["add", "-A"]);
    git::git(
        root,
        &["commit", "-q", "-m", "migrate: drop the declaration"],
    );
    let head = git::out(root, &["rev-parse", "HEAD"]);

    let doc = common::run(
        root,
        &[
            "fit", "--root", ".", "--class", "concept", "--format", "json",
        ],
    )
    .json();
    let since = &doc["classes"][0]["undeclared"][0]["since"];
    assert_eq!(since["commit"], head, "{doc:#}");
    assert_eq!(since["commits"], 1, "{doc:#}");
}

// ── #3255, a link ─────────────────────────────────────────────────────────────

/// Two corpora side by side, `here` and `there`, each below the top of one repository. `here/a`
/// links by each of `targets`.
fn beside(targets: &[&str]) -> tempfile::TempDir {
    let links: Vec<(&str, &str)> = targets.iter().map(|t| ("near", *t)).collect();
    let note = class(
        "note",
        "edge_policy: characteristic\n",
        &[("near", "note", "out")],
    );
    corpus(&[
        ("here/.yidam/corpus/note.ont.yml", &note),
        ("here/.yidam/corpus/note/a.yml", &node("note", "A", &links)),
        (
            "here/.yidam/corpus/note/b.yml",
            &node("note", "B", &[("near", "a.yml")]),
        ),
        ("here/.yidam/corpus/README.md", "# The corpus\n"),
        (
            "here/.yidam/catalog/x.md",
            "---\nname: X\n---\n\nA source.\n",
        ),
        ("here/.yidam/decisions/0001-d.yml", "id: d\ntitle: D\n"),
        ("here/.yidam/corpus-old/note/z.yml", &node("note", "Z", &[])),
        ("here/.yidam/config.toml", ""),
        ("here/README.md", "# Here\n"),
        ("there/.yidam/corpus/note.ont.yml", &note),
        (
            "there/.yidam/corpus/note/far.yml",
            &node("note", "Far", &[("near", "far.yml")]),
        ),
        (
            "there/.yidam/catalog/y.md",
            "---\nname: Y\n---\n\nA source.\n",
        ),
    ])
}

/// What both gates say about the links of `here/note/a`, as `(lint's rows, graph-check's issues)`.
fn about_a(tmp: &tempfile::TempDir) -> (Vec<Row>, Vec<String>) {
    let here = tmp.path().join("here");
    let mut found = rows(&here);
    found.retain(|r| r.2.ends_with("note/a.yml"));
    let issues = graph_issues(&here)
        .into_iter()
        .filter(|(node, _)| node.ends_with("note/a.yml"))
        .map(|(_, text)| text)
        .collect();
    (found, issues)
}

#[test]
fn a_link_out_of_the_corpus_is_an_error_in_both_gates() {
    for target in [
        "../../../../there/.yidam/corpus/note/far.yml",
        "../../../../there/.yidam/corpus/note.ont.yml",
        "../../../../there/.yidam/catalog/y.md",
        "../../../README.md",
        "../../config.toml",
        // A directory whose name begins with the corpus's is not in the corpus.
        "../../corpus-old/note/z.yml",
        // `\` is a separator on every platform (#1951).
        "..\\..\\..\\..\\there\\.yidam\\corpus\\note\\far.yml",
    ] {
        let (found, issues) = about_a(&beside(&["b.yml", target]));
        assert_eq!(
            found,
            [row("edge-leaves-the-corpus", "error", "note/a.yml")],
            "{target}"
        );
        assert_eq!(issues, [format!("link leaves the corpus: {target}")]);
    }
}

#[test]
fn a_link_to_what_this_corpus_holds_is_clean() {
    let targets = [
        "b.yml",
        "../note/b.yml",
        "..\\note\\b.yml",
        "../note.ont.yml",
        "../README.md",
        "../../catalog/x.md",
        // RFC-0091: a `[verified]` claim may rest on one.
        "../../decisions/0001-d.yml",
        // Out of the corpus, out of the repository's corpus directory, and back.
        "../../../../here/.yidam/corpus/note/b.yml",
        "../../../../there/../here/.yidam/catalog/x.md",
    ];
    let (found, issues) = about_a(&beside(&targets));
    assert!(found.is_empty(), "{found:?}");
    assert!(issues.is_empty(), "{issues:?}");
}

/// A target that is not there is `dangling-edge`'s, wherever it would have been.
#[test]
fn a_link_to_nothing_outside_the_corpus_is_one_finding() {
    let target = "../../../../there/.yidam/corpus/note/gone.yml";
    let (found, issues) = about_a(&beside(&["b.yml", target]));
    assert_eq!(found, [row("dangling-edge", "error", "note/a.yml")]);
    assert_eq!(issues, [format!("broken link: {target}")]);
}

/// A path is judged by where it sits. A catalog that is a symlink is the catalog, and so is a
/// corpus reached through one. A link whose own path is outside is outside, though the file it
/// reaches is a node here: the graph reads paths, and does not see that it is.
#[cfg(unix)]
#[test]
fn a_symlink_is_judged_by_where_it_sits() {
    use std::os::unix::fs::symlink;
    let tmp = beside(&["b.yml", "../../catalog/x.md"]);
    let here = tmp.path().join("here");
    let shared = tmp.path().join("shared-catalog");
    std::fs::rename(here.join(".yidam/catalog"), &shared).unwrap();
    symlink(&shared, here.join(".yidam/catalog")).unwrap();
    let (found, issues) = about_a(&tmp);
    assert!(
        found.is_empty() && issues.is_empty(),
        "{found:?} {issues:?}"
    );

    let alias = tmp.path().join("alias");
    symlink(&here, &alias).unwrap();
    let through: Vec<Row> = common::run(
        tmp.path(),
        &["lint", "--root", "alias", "--warn", "--format", "json"],
    )
    .json()["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"] == "edge-leaves-the-corpus")
        .flat_map(|c| c["violations"].as_array().unwrap().clone())
        .map(|v| row("", "", v["node"].as_str().unwrap()))
        .collect();
    assert!(through.is_empty(), "{through:?}");

    let tmp = beside(&["b.yml", "../../../../alias/.yidam/corpus/note/b.yml"]);
    symlink(tmp.path().join("here"), tmp.path().join("alias")).unwrap();
    let (found, _) = about_a(&tmp);
    assert_eq!(
        found,
        [row("edge-leaves-the-corpus", "error", "note/a.yml")]
    );
}

// ── #3255, a reference ────────────────────────────────────────────────────────

fn referring(entries: &[&str]) -> Vec<(Row, String)> {
    let list: String = entries.iter().map(|e| format!("  - {e}\n")).collect();
    let note = class("note", "", &[("near", "note", "out")]);
    let tmp = corpus(&[
        (".yidam/corpus/note.ont.yml", &note),
        (
            ".yidam/corpus/note/a.yml",
            &format!("{}references:\n{list}", node("note", "A", &[("near", "b.yml")])),
        ),
        (".yidam/corpus/note/b.yml", &node("note", "B", &[("near", "a.yml")])),
        (
            ".yidam/corpus/note/sub/c.yml",
            "class: note\nlabel: C\ndescription: C.\nlinks:\n  - target: ../a.yml\n    relationship: near\n",
        ),
    ]);
    let mut found = findings(tmp.path());
    found.retain(|((_, _, node), _)| node.ends_with("note/a.yml"));
    found
}

#[test]
fn a_reference_to_a_node_that_is_not_here_is_a_warning() {
    for entry in ["node/note/gone", "note/gone", "yidam://corpus/note/gone"] {
        let found = referring(&["node/note/b", entry]);
        assert_eq!(found.len(), 1, "{entry}: {found:?}");
        assert_eq!(
            found[0].0,
            row("reference-unresolved", "warn", "note/a.yml")
        );
        assert!(found[0].1.contains(&format!("`{entry}`")), "{found:?}");
    }
}

/// A node that is here, another kind, another corpus and a pinned revision. This tree answers
/// for the first and not for the others.
#[test]
fn a_reference_this_corpus_does_not_answer_for_is_passed_over() {
    let found = referring(&[
        "node/note/b",
        "note/b",
        "node/sub/c",
        "issue/362",
        "catalog/gone",
        "decision/gone",
        "crate/gone",
        "yidam://elsewhere/node/note/gone",
        "node/note/gone@abc1234",
    ]);
    assert!(found.is_empty(), "{found:?}");
}

/// An entry the grammar refuses is the grammar's finding, and is not reported twice.
#[test]
fn a_reference_outside_the_grammar_is_one_finding() {
    let found = referring(&["see the old wiki"]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0 .0, "reference-not-in-the-grammar");
}

/// The baseline takes each new error by its check and its node, and a second run is clean.
#[test]
fn a_blessed_finding_stays_blessed() {
    let tmp = beside(&["b.yml", "../../../README.md"]);
    let here: PathBuf = tmp.path().join("here");
    write(
        &here,
        &[(
            ".yidam/corpus/note.ont.yml",
            &class(
                "note",
                "",
                &[("near", "note", "out"), ("on", "nowhere", "out")],
            ),
        )],
    );
    git::git(tmp.path(), &["commit", "-qam", "revise: two faults"]);
    common::run(&here, &["lint", "--root", "."]).failed();
    common::run(&here, &["lint", "--root", ".", "--bless"]).ok();
    common::run(&here, &["lint", "--root", "."]).ok();
    let baseline = std::fs::read_to_string(here.join(".yidam/lint-baseline.yml"))
        .unwrap_or_else(|e| panic!("no baseline: {e}"));
    for check in ["edge-leaves-the-corpus", "edge-target-unknown-class"] {
        assert_eq!(baseline.matches(check).count(), 1, "{check}: {baseline}");
    }
}
