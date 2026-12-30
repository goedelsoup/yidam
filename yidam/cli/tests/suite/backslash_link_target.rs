//! A `\` in a link target is a separator in every command, on every platform (#1951).
//!
//! The model, and so `pack` and the exports, turned the `\` into a `/`. `graph` and `lint` asked
//! the filesystem, where on macOS and Linux a `\` is a character in a file name, and called the
//! same link missing. The four commands are held here to one answer for one link, `b\x.yml` in
//! `a/n.yml`, over three corpora: the node at `a/b/x.yml` alone, that node beside a file whose
//! name really is `b\x.yml`, and that file alone. The decision is that the `\` is a separator
//! everywhere, so a file named with one can no longer be linked to.

use crate::common;

use std::path::Path;

const CLASSES: &[(&str, &str)] = &[
    (
        "a.ont.yml",
        "properties: []\nedges:\n  - relationship: cites\n    target: b\n",
    ),
    ("b.ont.yml", "properties: []\n"),
];

const N: &str = "class: a\nlabel: N\nlinks:\n  - target: 'b\\x.yml'\n    relationship: cites\n";
const BX: &str = "class: b\nlabel: B X\n";

/// What each command says of the link.
struct Answers {
    graph: String,
    lint: String,
    pack: String,
    graphml: String,
}

impl Answers {
    fn edge_drawn(&self) -> bool {
        self.pack.contains("Links: [[a/b/x]]")
            && self.graphml.contains("source=\"a/n\" target=\"a/b/x\"")
    }

    fn graph_missing(&self) -> bool {
        self.graph
            .contains("a/n.yml -[cites]-> a/b/x.yml  (missing)")
    }

    fn graph_found(&self) -> bool {
        self.graph.contains("a/n.yml -[cites]-> a/b/x.yml") && !self.graph_missing()
    }

    fn lint_dangling(&self) -> bool {
        self.lint.contains("dangling-edge")
    }
}

/// Stage `files` under `.yidam/corpus/`, with the classes, and ask the four commands.
fn ask(files: &[(&str, &str)]) -> Answers {
    let src = tempfile::tempdir().unwrap();
    let corpus = src.path().join(".yidam/corpus");
    for (rel, body) in CLASSES.iter().chain(files) {
        let path = corpus.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let staged = common::stage(src.path(), "genesis: backslash link");
    let root: &Path = staged.path();

    let out = tempfile::tempdir().unwrap();
    let graphml = out.path().join("corpus.graphml");
    common::run(
        root,
        &[
            "export",
            "--format",
            "graphml",
            "--out",
            graphml.to_str().unwrap(),
        ],
    )
    .ok();
    Answers {
        graph: common::run(root, &["graph"]).ok().stdout.clone(),
        lint: common::run(root, &["lint"]).said(),
        pack: common::run(root, &["pack", "*"]).ok().stdout.clone(),
        graphml: std::fs::read_to_string(graphml).unwrap(),
    }
}

#[test]
fn the_four_commands_agree_on_a_backslash_link_to_a_node() {
    let a = ask(&[("a/n.yml", N), ("a/b/x.yml", BX)]);
    assert!(a.edge_drawn(), "{}\n{}", a.pack, a.graphml);
    assert!(a.graph_found(), "{}", a.graph);
    assert!(!a.lint_dangling(), "{}", a.lint);
}

/// A file named `b\x.yml` beside the node at `a/b/x.yml` is not what the link reaches: every
/// command reaches the node.
#[cfg(unix)]
#[test]
fn a_file_named_with_a_backslash_does_not_take_the_link_from_the_node() {
    let a = ask(&[
        ("a/n.yml", N),
        ("a/b/x.yml", BX),
        ("a/b\\x.yml", "class: a\nlabel: Lit\n"),
    ]);
    assert!(a.edge_drawn(), "{}\n{}", a.pack, a.graphml);
    assert!(a.graph_found(), "{}", a.graph);
    assert!(!a.lint_dangling(), "{}", a.lint);
}

/// With the file and no node at `a/b/x.yml`, the link cannot be made to reach the file. `pack`
/// still names the id it resolves to, as it does for any target nothing answers to. The GraphML
/// draws no edge, because the file's own id is `a/b\x` (#2952), and `graph` and `lint` say there
/// is nothing there.
#[cfg(unix)]
#[test]
fn a_file_named_with_a_backslash_cannot_be_linked_to() {
    let a = ask(&[("a/n.yml", N), ("a/b\\x.yml", "class: a\nlabel: Lit\n")]);
    assert!(a.pack.contains("Links: [[a/b/x]]"), "{}", a.pack);
    assert!(a.graphml.contains(r#"<node id="a/b\x">"#), "{}", a.graphml);
    assert!(!a.graphml.contains("<edge"), "{}", a.graphml);
    assert!(a.graph_missing(), "{}", a.graph);
    assert!(a.lint_dangling(), "{}", a.lint);
}

/// A corpus with a node named `b\x.yml` and another at `b/x.yml`, both in the class `a`. The
/// first cites `c/t.yml` and the second cites nothing.
#[cfg(unix)]
fn two_nodes() -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    let corpus = src.path().join(".yidam/corpus");
    let cites = "class: a\nlabel: Lit\nlinks:\n  - target: ../c/t.yml\n    relationship: cites\n";
    for (rel, body) in [
        (
            "a.ont.yml",
            "properties: []\nedges:\n  - relationship: cites\n    target: c\n",
        ),
        ("c.ont.yml", "properties: []\n"),
        ("a/b\\x.yml", cites),
        ("a/b/x.yml", "class: a\nlabel: Nested\n"),
        ("c/t.yml", "class: c\nlabel: T\n"),
    ] {
        let path = corpus.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    common::stage(src.path(), "genesis: two nodes")
}

#[cfg(unix)]
fn changed(root: &Path) -> Vec<String> {
    let text = common::git::out(
        root,
        &["ls-files", "-z", "--modified", "--deleted", "--others"],
    );
    let mut files: Vec<String> = text
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect();
    files.sort();
    files.dedup();
    files
}

/// Off Windows a `\` in a file's own name is a character of it (#2952). Each reader names the
/// two nodes apart, and does not give one the name of the other.
#[cfg(unix)]
#[test]
fn a_node_named_with_a_backslash_has_its_own_id() {
    let staged = two_nodes();
    let root = staged.path();
    let graph = common::run(root, &["graph", "--format", "json"])
        .ok()
        .stdout
        .clone();
    assert!(graph.contains(r#""node": "a/b\\x.yml""#), "{graph}");
    assert!(graph.contains(r#""node": "a/b/x.yml""#), "{graph}");
    let near = common::run(root, &["neighbors", r"a/b\x"]);
    assert!(near.ok().stdout.contains("c/t"), "{}", near.stdout);
}

/// A command that edits a node writes the file it read, and not the one a `/` would name.
#[cfg(unix)]
#[test]
fn a_node_named_with_a_backslash_is_edited_in_place() {
    let lit = ".yidam/corpus/a/b\\x.yml";
    for (args, files) in [
        (
            &["rename", "c/t", "c/u"][..],
            vec![lit, ".yidam/corpus/c/t.yml", ".yidam/corpus/c/u.yml"],
        ),
        (
            &["rename", "a/b\\x", "a/plain"],
            vec![lit, ".yidam/corpus/a/plain.yml"],
        ),
    ] {
        let staged = two_nodes();
        let root = staged.path();
        let text = common::run(root, args).ok().stdout.clone();
        assert_eq!(changed(root), files, "{args:?}: {text}");
    }
    let staged = two_nodes();
    let root = staged.path();
    let text = common::run(root, &["migrate", "class", "c", "d"])
        .ok()
        .stdout
        .clone();
    let node = std::fs::read_to_string(root.join(lit)).unwrap();
    assert!(node.contains("../d/t.yml"), "{node}\n{text}");
    let text = common::run(root, &["migrate", "class", "a", "e"])
        .ok()
        .stdout
        .clone();
    let corpus = root.join(".yidam/corpus/e");
    assert!(corpus.join("b\\x.yml").is_file(), "{text}");
    assert!(!root.join(lit).exists(), "{text}");
}
