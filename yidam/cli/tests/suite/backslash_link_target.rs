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

/// With the file and no node at `a/b/x.yml`, the link cannot be made to reach the file. The
/// model still names the id it resolves to, as it does for any target nothing answers to, and
/// `graph` and `lint` say there is nothing there.
#[cfg(unix)]
#[test]
fn a_file_named_with_a_backslash_cannot_be_linked_to() {
    let a = ask(&[("a/n.yml", N), ("a/b\\x.yml", "class: a\nlabel: Lit\n")]);
    assert!(a.edge_drawn(), "{}\n{}", a.pack, a.graphml);
    assert!(a.graph_missing(), "{}", a.graph);
    assert!(a.lint_dangling(), "{}", a.lint);
}
