//! `yidam rename` leaves no reference to the old name that `lint` reports (#3253).
//!
//! One test for each kind of reference, over a corpus of two classes with no finding in it, and
//! the same plan applied by an editor. Each test reads `lint` on both sides of the rename: what a
//! rename may not edit, it has to name.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use serde_json::{json, Value};

use crate::common::{self, git};

pub(crate) const OLD: &str = "gage/low-flow";

pub(crate) fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub(crate) fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// A node of `class` with `description` and whatever `more` adds at its top level.
pub(crate) fn node(class: &str, description: &str, links: &str, more: &str) -> String {
    format!(
        "class: {class}\nlabel: A {class}\ndescription: |\n  {description}\nlinks:\n  \
         - target: ../{class}.ont.yml\n    relationship: instance-of\n{links}{more}"
    )
}

/// Two classes that allow the same edges, the node that is renamed, and one that links to it.
pub(crate) fn corpus() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    for class in ["gage", "reach"] {
        write(
            root,
            &format!(".yidam/corpus/{class}.ont.yml"),
            &format!(
                "class: {class}\nlabel: {class}\ndescription: |\n  A {class}.\nedges:\n  \
                 - relationship: near\n    direction: out\n    description: Beside it.\n"
            ),
        );
    }
    write(
        root,
        &format!(".yidam/corpus/{OLD}.yml"),
        &node("gage", "The summer minimum.", "", ""),
    );
    write(
        root,
        ".yidam/corpus/gage/upper.yml",
        &node(
            "gage",
            "Above it.",
            "  - target: ../gage/low-flow.yml\n    relationship: near\n",
            "",
        ),
    );
    write(root, "README.md", "# A corpus\n");
    git::init(root, "t@t.co", "Test");
    commit(root);
    tmp
}

pub(crate) fn commit(root: &Path) {
    git::git(root, &["add", "-A"]);
    git::git(root, &["commit", "-q", "-m", "establish: a corpus"]);
}

/// The findings of each check, by its id. Without `detail`, which a rename rewords.
fn findings(root: &Path) -> BTreeMap<String, usize> {
    let report = common::run(root, &["lint", "--format", "json"]).json();
    let checks = report["checks"].as_array().unwrap();
    checks
        .iter()
        .map(|c| {
            let count = c["violations"].as_array().unwrap().len();
            (c["id"].as_str().unwrap().to_string(), count)
        })
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// Rename `old` to `new` and give the report, having held that `lint` finds nothing more.
#[track_caller]
fn rename(root: &Path, old: &str, new: &str) -> Value {
    commit_if_changed(root);
    let before = findings(root);
    let run = common::run(root, &["rename", old, new, "--format", "json"]);
    let report = run.ok().json();
    assert_eq!(report["applied"], true, "{report:#}");
    let after = findings(root);
    let more: Vec<_> = after
        .iter()
        .filter(|(id, n)| before.get(*id).copied().unwrap_or(0) < **n)
        .collect();
    assert!(more.is_empty(), "the rename made {more:?}\n{report:#}");
    report
}

fn commit_if_changed(root: &Path) {
    if !git::out(root, &["status", "--porcelain"]).is_empty() {
        commit(root);
    }
}

/// `file:line` of each line the report says it left.
pub(crate) fn left(report: &Value) -> Vec<String> {
    let lines = report["unhandled"].as_array().unwrap().iter();
    lines
        .map(|u| format!("{}:{}", u["file"].as_str().unwrap(), u["line"]))
        .collect()
}

// ── a Markdown link ──────────────────────────────────────────────────────────

/// Every form `broken-prose-link` reads, in a node: with a title, in angle brackets, with a
/// fragment, twice on a line beside another link, and in each style of scalar.
#[test]
fn a_link_in_a_nodes_prose_follows_in_every_form() {
    let tmp = corpus();
    let root = tmp.path();
    let prose = "See [a](../gage/low-flow.yml), [b](../gage/low-flow.yml \"T\") and \
                 [c](<../gage/low-flow.yml>), not [d](../gage/upper.yml).\n  \
                 Also [e](../gage/low-flow.yml#notes) and [f](../../corpus/gage/low-flow.yml).";
    let literal = node("reach", prose, "", "");
    let folded = literal.replace("description: |", "description: >-");
    let plain = "class: reach\nlabel: A\ndescription: 'It''s [g](../gage/low-flow.yml).'\n";
    write(root, ".yidam/corpus/reach/literal.yml", &literal);
    write(root, ".yidam/corpus/reach/folded.yml", &folded);
    write(root, ".yidam/corpus/reach/plain.yml", plain);

    let report = rename(root, OLD, "gage/summer-minimum");
    for (rel, was) in [
        ("literal", &*literal),
        ("folded", &folded),
        ("plain", plain),
    ] {
        let now = read(root, &format!(".yidam/corpus/reach/{rel}.yml"));
        assert_eq!(now, was.replace("low-flow", "summer-minimum"), "{rel}");
    }
    assert_eq!(left(&report), [""; 0], "{report:#}");
    assert_eq!(
        report["commit_subject"],
        "migrate: gage/low-flow.yml → gage/summer-minimum.yml \
         (1 inbound link(s) and 11 prose link(s) rewritten)"
    );
}

/// Each place outside the nodes: a decision record, a skill, the corpus README, `docs/`, the
/// README at the root, and another Markdown file git tracks.
#[test]
fn a_link_follows_in_every_directory_that_is_ours() {
    let tmp = corpus();
    let root = tmp.path();
    let files = [
        (
            ".yidam/decisions/one.yml",
            "id: one\nsummary: |\n  Of [it](../corpus/gage/low-flow.yml).\n",
        ),
        (
            ".yidam/skills/read.md",
            "---\nname: read\ndescription: d\n---\n\n[it](../corpus/gage/low-flow.yml)\n",
        ),
        (
            ".yidam/corpus/README.md",
            "[it](gage/low-flow.yml) and [it](./gage/low-flow.yml)\n",
        ),
        (
            "docs/guide/a.md",
            "[it](../../.yidam/corpus/gage/low-flow.yml)\n",
        ),
        (
            "README.md",
            "# A corpus\n\n[it](.yidam/corpus/gage/low-flow.yml)\n",
        ),
        (
            "tools/NOTES.md",
            "[it](../.yidam/corpus/gage/low-flow.yml)\n",
        ),
    ];
    for (rel, text) in files {
        write(root, rel, text);
    }
    let report = rename(root, OLD, "gage/summer-minimum");
    for (rel, text) in files {
        let want = text.replace("low-flow", "summer-minimum");
        assert_eq!(read(root, rel), want, "{rel}");
    }
    assert_eq!(left(&report), [""; 0], "{report:#}");
}

/// A Rust file under `[object] paths` links to a node in a comment, and `broken-object-link`
/// reads it. A path in its code is not a link and is not named.
#[test]
fn a_link_in_the_artifact_follows() {
    let tmp = corpus();
    let root = tmp.path();
    write(
        root,
        ".yidam/config.toml",
        "[object]\npaths = [\"src/**\"]\n",
    );
    let code = "//! Of [it](../.yidam/corpus/gage/low-flow.yml).\nconst P: &str = \"gage/low-flow.yml\";\n";
    write(root, "src/lib.rs", code);
    let report = rename(root, OLD, "gage/summer-minimum");
    let want = code.replacen("low-flow", "summer-minimum", 1);
    assert_eq!(read(root, "src/lib.rs"), want);
    assert_eq!(left(&report), [""; 0], "{report:#}");
}

/// A CRLF file stays one, and a file with no newline at its end gets none.
#[test]
fn a_file_keeps_its_line_endings() {
    let tmp = corpus();
    let root = tmp.path();
    let crlf = "# A\r\n\r\n[a](../.yidam/corpus/gage/low-flow.yml) [b](../.yidam/corpus/gage/low-flow.yml)\r\n";
    let bare = "# B\n\n[it](../.yidam/corpus/gage/low-flow.yml)";
    write(root, "docs/crlf.md", crlf);
    write(root, "docs/bare.md", bare);
    rename(root, OLD, "gage/a");
    assert_eq!(read(root, "docs/crlf.md"), crlf.replace("low-flow", "a"));
    assert_eq!(read(root, "docs/bare.md"), bare.replace("low-flow", "a"));
}

/// The link in a generated block is what its command will write, so the page has no broken link
/// until it runs. The other words in the block are that command's, and are not named.
#[test]
fn a_link_in_a_generated_block_follows() {
    let tmp = corpus();
    let root = tmp.path();
    let page = "# A\n\n<!-- REGEN: yidam index\n-->\n| [low-flow.yml](../.yidam/corpus/gage/low-flow.yml) |\n<!-- /REGEN -->\n";
    write(root, "docs/a.md", page);
    let report = rename(root, OLD, "gage/a");
    let now = page.replace("gage/low-flow", "gage/a");
    assert_eq!(read(root, "docs/a.md"), now);
    assert_eq!(left(&report), [""; 0], "{report:#}");
}

/// What names the node and is not a link is named, and stays: a code span, a fence, a
/// reference-style link, a line citation, and a finding record's words.
#[test]
fn a_name_that_is_not_a_link_is_named_and_stays() {
    let tmp = corpus();
    let root = tmp.path();
    let page = "# A\n\n`[a](../.yidam/corpus/gage/low-flow.yml)`\n\n```\n\
                .yidam/corpus/gage/low-flow.yml\n```\n\nSee [it][g], low-flow.yml:12 and gage/low-flow.\n\n\
                [g]: ../.yidam/corpus/gage/low-flow.yml\n";
    write(root, "docs/a.md", page);
    let citing = node("reach", "As low-flow.yml:3 says.", "", "");
    write(root, ".yidam/corpus/reach/citing.yml", &citing);
    let report = rename(root, OLD, "gage/a");
    assert_eq!(read(root, "docs/a.md"), page);
    assert_eq!(read(root, ".yidam/corpus/reach/citing.yml"), citing);
    assert_eq!(
        left(&report),
        [
            ".yidam/corpus/reach/citing.yml:4",
            "docs/a.md:3",
            "docs/a.md:6",
            "docs/a.md:9",
            "docs/a.md:11",
        ]
    );
}

/// No line is named that refers to something else: a longer name, the same name in another class,
/// another corpus or another repository, and a path at a commit.
#[test]
fn a_line_about_something_else_is_not_named() {
    let tmp = corpus();
    let root = tmp.path();
    let other = node(
        "gage",
        "See other-low-flow.yml and low-flow.yml.bak.",
        "",
        "",
    );
    write(root, ".yidam/corpus/gage/other-low-flow.yml", &other);
    let same = node("reach", "This is low-flow.yml, in reach/low-flow.", "", "");
    write(root, ".yidam/corpus/reach/low-flow.yml", &same);
    let page = "# A\n\n[a](../.yidam/corpus/gage/other-low-flow.yml)\n\
                [b](../.yidam/corpus/reach/low-flow.yml)\n\
                https://example.org/gage/low-flow.yml\n\
                sibling::gage/low-flow and yidam://sibling/gage/low-flow\n\
                git show 5b66740c2:.yidam/corpus/gage/low-flow.yml\n\
                gage/low-flow-2 and mega-gage/low-flow and low flow\n";
    write(root, "docs/a.md", page);
    let skill = page.replace("../.yidam/", "../");
    write(root, ".yidam/skills/a.md", &skill);
    let report = rename(root, OLD, "gage/a");
    assert_eq!(left(&report), [""; 0], "{report:#}");
    assert_eq!(read(root, "docs/a.md"), page);
    assert_eq!(read(root, ".yidam/skills/a.md"), skill);
    assert_eq!(read(root, ".yidam/corpus/gage/other-low-flow.yml"), other);
}

/// The renamed node's own links follow it into another class, and one that still lands is left.
#[test]
fn the_moved_nodes_own_prose_links_follow_it() {
    let tmp = corpus();
    let root = tmp.path();
    let text = node(
        "gage",
        "By [a](upper.yml), [b](./upper.yml#top), [c](../gage/upper.yml), [me](low-flow.yml) and [gone](gone.yml).",
        "",
        "",
    );
    write(root, &format!(".yidam/corpus/{OLD}.yml"), &text);
    rename(root, OLD, "reach/summer");
    let now = read(root, ".yidam/corpus/reach/summer.yml");
    let want = "By [a](../gage/upper.yml), [b](../gage/upper.yml#top), [c](../gage/upper.yml), \
                [me](summer.yml) and [gone](gone.yml).";
    assert!(now.contains(want), "{now}");
}

/// A new name a link cannot hold refuses the whole rename, and nothing is touched.
#[test]
fn a_link_that_would_not_land_refuses_the_rename() {
    let tmp = corpus();
    let root = tmp.path();
    write(
        root,
        "docs/a.md",
        "# A\n\n[it](../.yidam/corpus/gage/low-flow.yml)\n",
    );
    commit(root);
    let run = common::run(root, &["rename", OLD, "gage/summer low"]);
    let said = run.failed().said();
    assert!(said.contains("docs/a.md:3: the link to"), "{said}");
    assert_eq!(git::out(root, &["status", "--porcelain"]), "");
}

// ── `cites:` and `references:` ───────────────────────────────────────────────

const SPAN: &str = "The summer minimum.";

/// A local `cites:` entry in each spelling the check reads follows in that spelling. An entry with
/// a `package:` names a node of another corpus and stays, and is not named.
#[test]
fn a_local_citation_follows_and_another_corpuss_stays() {
    let tmp = corpus();
    let root = tmp.path();
    let cites = format!(
        "cites:\n  - node: gage/low-flow\n    span: {SPAN}\n  - span: {SPAN}\n    \
         node: \"gage/low-flow.yml\" # by file\n  - {{node: gage/low-flow, span: {SPAN}}}\n  \
         - package: sibling\n    node: gage/low-flow\n    commit: abc1234\n    tag: verified\n    span: x\n"
    );
    let text = node("reach", "Below it.", "", &cites);
    write(root, ".yidam/corpus/reach/citing.yml", &text);
    let report = rename(root, OLD, "gage/summer");
    let want = text.replacen("low-flow", "summer", 3);
    assert_eq!(read(root, ".yidam/corpus/reach/citing.yml"), want);
    assert_eq!(left(&report), [""; 0], "{report:#}");
}

/// A `references:` entry in each form of the grammar follows. One in another corpus, and one at a
/// revision, where the node had the old name, stay.
#[test]
fn a_reference_follows_and_a_pinned_one_stays() {
    let tmp = corpus();
    let root = tmp.path();
    let entries = "references:\n  - gage/low-flow\n  - node/gage/low-flow\n  - \"gage/low-flow#label\" # why\n  \
                   - gage/upper\n  - yidam://sibling/gage/low-flow\n  - gage/low-flow@abc1234\n";
    let text = node("reach", "Below it.", "", entries);
    write(root, ".yidam/corpus/reach/block.yml", &text);
    let flow = node(
        "reach",
        "Below.",
        "",
        "references: [gage/low-flow, gage/upper]\n",
    );
    write(root, ".yidam/corpus/reach/flow.yml", &flow);
    let report = rename(root, OLD, "gage/summer");
    let want = text.replacen("low-flow", "summer", 3);
    assert_eq!(read(root, ".yidam/corpus/reach/block.yml"), want);
    let want = flow.replace("low-flow", "summer");
    assert_eq!(read(root, ".yidam/corpus/reach/flow.yml"), want);
    assert_eq!(left(&report), [""; 0], "{report:#}");
    let subject = report["commit_subject"].as_str().unwrap();
    assert!(subject.contains("4 `references:` entry(s)"), "{subject}");
}

/// An entry the scan cannot place refuses the rename, names the file, and touches nothing.
#[test]
fn a_citation_written_over_two_lines_refuses_the_rename() {
    let tmp = corpus();
    let root = tmp.path();
    let cites = format!("cites:\n  - node: >-\n      gage/low-flow\n    span: {SPAN}\n");
    write(
        root,
        ".yidam/corpus/reach/citing.yml",
        &node("reach", "B.", "", &cites),
    );
    commit(root);
    let said = common::run(root, &["rename", OLD, "gage/summer"]);
    let said = said.failed().said();
    assert!(
        said.contains("reach/citing.yml:10: the `cites:` entry"),
        "{said}"
    );
    assert_eq!(git::out(root, &["status", "--porcelain"]), "");
}

/// A `span:` still quotes its node after the node's own link is respelled by its move, and after a
/// link to the renamed node is. So does the span of a `withholds:` entry.
#[test]
fn a_quoted_sentence_follows_the_link_it_holds() {
    let tmp = corpus();
    let root = tmp.path();
    let said = "It is under [the upper one](./upper.yml) in summer.";
    let moving = node("gage", said, "", "");
    write(root, &format!(".yidam/corpus/{OLD}.yml"), &moving);
    let cites = format!(
        "cites:\n  - node: gage/upper\n    span: Above it.\n  - node: {OLD}\n    span: \"{said}\"\n"
    );
    write(
        root,
        ".yidam/corpus/gage/citing.yml",
        &node("gage", "B.", "", &cites),
    );
    rename(root, OLD, "reach/summer");
    let citing = read(root, ".yidam/corpus/gage/citing.yml");
    let now = said.replace("./upper", "../gage/upper");
    assert!(read(root, ".yidam/corpus/reach/summer.yml").contains(&now));
    assert!(
        citing.contains(&format!("node: reach/summer\n    span: \"{now}\"")),
        "{citing}"
    );

    let tmp = corpus();
    let root = tmp.path();
    let said = "Nothing is near [it](../gage/low-flow.yml) but this.";
    let withholds = format!("withholds:\n  - relationship: near\n    span: \"{said}\"\n");
    write(
        root,
        ".yidam/corpus/reach/a.yml",
        &node("reach", said, "", &withholds),
    );
    let cites = format!("cites:\n  - node: reach/a\n    span: \"{said}\"\n");
    write(
        root,
        ".yidam/corpus/gage/b.yml",
        &node("gage", "B.", "", &cites),
    );
    rename(root, OLD, "gage/summer");
    for file in ["reach/a.yml", "gage/b.yml"] {
        assert!(
            !read(root, &format!(".yidam/corpus/{file}")).contains("low-flow"),
            "{file}"
        );
    }
}

// ── whose file it is ─────────────────────────────────────────────────────────

/// A record that another one holds as it was written is not edited, and its link is named: a
/// genesis article, and a position, a resolution and a commitment. So is a link in the record of a
/// migration, whose plain words are not.
#[test]
fn a_sealed_record_is_named_and_stays() {
    let tmp = corpus();
    let root = tmp.path();
    let text = "# A\n\nOf [it](../../corpus/gage/low-flow.yml).\n";
    let article = "# An article\n\nOf [it](../corpus/gage/low-flow.yml).\n";
    write(root, ".yidam/constitution/one.md", article);
    for dir in ["positions", "resolutions", "commitments"] {
        write(root, &format!(".yidam/sangha/{dir}/one.md"), text);
    }
    let past = "from: gage/low-flow\nnote: |\n  See [it](../corpus/gage/low-flow.yml).\n";
    write(root, ".yidam/migrations/one.yml", past);
    write(
        root,
        ".yidam/sangha/README.md",
        "[it](../corpus/gage/low-flow.yml)\n",
    );
    commit(root);
    let run = common::run(root, &["rename", OLD, "gage/a", "--format", "json"]);
    let report = run.ok().json();
    assert_eq!(
        left(&report),
        [
            ".yidam/constitution/one.md:3",
            ".yidam/migrations/one.yml:3",
            ".yidam/sangha/commitments/one.md:3",
            ".yidam/sangha/positions/one.md:3",
            ".yidam/sangha/resolutions/one.md:3",
        ]
    );
    assert_eq!(read(root, ".yidam/constitution/one.md"), article);
    assert_eq!(read(root, ".yidam/migrations/one.yml"), past);
    for dir in ["positions", "resolutions", "commitments"] {
        assert_eq!(read(root, &format!(".yidam/sangha/{dir}/one.md")), text);
    }
    let readme = read(root, ".yidam/sangha/README.md");
    assert_eq!(readme, "[it](../corpus/gage/a.yml)\n");
}

/// A file in a region `.yidam/authorship.yml` declares is named and stays. The vendored prelude
/// and an unpacked dependency are neither.
#[test]
fn a_file_that_is_not_ours_stays() {
    let tmp = corpus();
    let root = tmp.path();
    let manifest = "generated:\n  - path: docs/site\n    by: make site\n";
    write(root, ".yidam/authorship.yml", manifest);
    let page = "[it](../../.yidam/corpus/gage/low-flow.yml)\n";
    for rel in [
        "docs/site/a.md",
        ".yidam/.vendor/a.md",
        ".yidam/tonpa/sibling/a.md",
    ] {
        write(root, rel, page);
    }
    commit(root);
    let run = common::run(root, &["rename", OLD, "gage/a"]);
    let said = run.ok().said();
    assert!(
        said.contains("1 reference(s) NOT rewritten, in a region `.yidam/authorship.yml`"),
        "{said}"
    );
    for rel in [
        "docs/site/a.md",
        ".yidam/.vendor/a.md",
        ".yidam/tonpa/sibling/a.md",
    ] {
        assert_eq!(read(root, rel), page, "{rel}");
    }
}

// ── between classes ──────────────────────────────────────────────────────────

/// `class:` and the `instance-of` edge follow the node, each in the form it was written in.
#[test]
fn a_move_between_classes_sets_the_class() {
    for (class, target) in [
        ("class: gage", "../gage.ont.yml"),
        ("class: \"gage\" # the kind", "./../gage.ont.yml"),
        ("class: 'gage'", "\"../gage.ont.yml\""),
    ] {
        let tmp = corpus();
        let root = tmp.path();
        let text = node("gage", "The summer minimum.", "", "")
            .replace("class: gage", class)
            .replace("../gage.ont.yml", target);
        write(root, &format!(".yidam/corpus/{OLD}.yml"), &text);
        rename(root, OLD, "reach/low-flow");
        let want = text
            .replace(class, &class.replace("gage", "reach"))
            .replace("gage.ont.yml", "reach.ont.yml");
        let now = read(root, ".yidam/corpus/reach/low-flow.yml");
        assert_eq!(now, format!("{want}moved-from: ../gage/low-flow.yml\n"));
    }
}

/// What the new class does not allow is not dropped and not guessed at: each finding the move
/// makes is named in the report.
#[test]
fn a_move_names_what_the_new_class_does_not_allow() {
    let tmp = corpus();
    let root = tmp.path();
    let declare = |class: &str, property: &str, edge: &str| {
        write(
            root,
            &format!(".yidam/corpus/{class}.ont.yml"),
            &format!(
                "class: {class}\nlabel: {class}\ndescription: |\n  A {class}.\nproperties:\n  \
                 - name: {property}\n    type: string\n    description: One.\nedges:\n  \
                 - relationship: {edge}\n    direction: out\n    description: Beside it.\n"
            ),
        );
    };
    declare("gage", "datum", "near");
    declare("reach", "length", "above");
    let near = "  - target: ../gage/upper.yml\n    relationship: near\n";
    let text = node("gage", "Low.", near, "properties:\n  datum: NAVD88\n");
    write(root, &format!(".yidam/corpus/{OLD}.yml"), &text);
    commit(root);
    let run = common::run(root, &["rename", OLD, "reach/low-flow", "--format", "json"]);
    let report = run.ok().json();
    let named: Vec<&str> = report["unhandled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["text"].as_str().unwrap().split(':').next().unwrap())
        .collect();
    assert_eq!(
        named,
        ["undeclared-property", "missing-property", "unlicensed-edge"],
        "{report:#}"
    );
    let now = read(root, ".yidam/corpus/reach/low-flow.yml");
    assert!(
        now.contains("datum: NAVD88") && now.contains("relationship: near"),
        "{now}"
    );
}

// ── a catalog entry ──────────────────────────────────────────────────────────

pub(crate) fn entry(name: &str) -> String {
    format!("---\n{name}description: A feed.\nobtained: true\n---\n\n# A feed\n")
}

/// `name:` follows where it was the file name, in its quotes and with its comment (#3271). A title
/// stays, and the report says so.
#[test]
fn a_catalog_entrys_name_follows_only_where_it_was_the_file_name() {
    for (was, now) in [
        ("name: usgs\n", "name: nwis\n"),
        ("name: \"usgs\" # the feed\n", "name: \"nwis\" # the feed\n"),
        ("name: USGS water data\n", "name: USGS water data\n"),
        ("", ""),
    ] {
        let tmp = corpus();
        let root = tmp.path();
        write(root, ".yidam/catalog/usgs.md", &entry(was));
        commit(root);
        let run = common::run(root, &["rename", "catalog/usgs", "nwis"]);
        let said = run.ok().said();
        assert_eq!(read(root, ".yidam/catalog/nwis.md"), entry(now), "{said}");
        let stays = was == now && !was.is_empty();
        assert_eq!(
            said.contains("was not its file name, so it stays"),
            stays,
            "{said}"
        );
    }
}

/// A link to an entry follows in `docs/` and the README at the root, and so does a `references:`
/// entry that names it.
#[test]
fn a_catalog_rename_reaches_as_far_as_a_nodes() {
    let tmp = corpus();
    let root = tmp.path();
    write(root, ".yidam/catalog/usgs.md", &entry("name: usgs\n"));
    write(
        root,
        "docs/a.md",
        "# A\n\n[it](../.yidam/catalog/usgs.md)\n",
    );
    write(
        root,
        "README.md",
        "# A corpus\n\n[it](.yidam/catalog/usgs.md)\n",
    );
    let text = node("reach", "Of a feed.", "", "references:\n  - catalog/usgs\n");
    write(root, ".yidam/corpus/reach/a.yml", &text);
    let report = rename(root, "catalog/usgs", "nwis");
    assert_eq!(
        read(root, "docs/a.md"),
        "# A\n\n[it](../.yidam/catalog/nwis.md)\n"
    );
    let readme = read(root, "README.md");
    assert_eq!(readme, "# A corpus\n\n[it](.yidam/catalog/nwis.md)\n");
    let now = read(root, ".yidam/corpus/reach/a.yml");
    assert_eq!(now, text.replace("usgs", "nwis"));
    assert_eq!(left(&report), [""; 0], "{report:#}");
}

// ── in an editor ─────────────────────────────────────────────────────────────

/// What `textDocument/rename` answers for the node at [`OLD`].
fn workspace_edit(root: &Path, name: &str) -> Value {
    let uri = |rel: &str| {
        let path = root.join(rel).to_string_lossy().replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    };
    let asked = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"processId": null, "rootUri": uri(""), "capabilities": {}}}),
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/rename", "params": {
            "textDocument": {"uri": uri(&format!(".yidam/corpus/{OLD}.yml"))},
            "position": {"line": 0, "character": 0},
            "newName": name,
        }}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "shutdown"}),
        json!({"jsonrpc": "2.0", "method": "exit"}),
    ];
    let mut child = common::yidam()
        .args(["serve", "--lsp"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in asked {
        let body = message.to_string();
        write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap().stdout;
    let mut rest = &out[..];
    while let Some(at) = rest.windows(4).position(|w| w == b"\r\n\r\n") {
        let head = std::str::from_utf8(&rest[..at]).unwrap();
        let length = head.split("Content-Length: ").nth(1).unwrap();
        let length: usize = length.lines().next().unwrap().trim().parse().unwrap();
        let body = &rest[at + 4..at + 4 + length];
        let message: Value = serde_json::from_slice(body).unwrap();
        if message["id"] == 2 {
            return message["result"].clone();
        }
        rest = &rest[at + 4 + length..];
    }
    panic!("no answer: {}", String::from_utf8_lossy(&out));
}

/// Apply a `WorkspaceEdit` as a client does: each document change in order, and the edits of one
/// document all against the text it had.
fn apply(edit: &Value) {
    let path = |uri: &Value| {
        let uri = uri.as_str().unwrap().strip_prefix("file://").unwrap();
        let drive = uri
            .strip_prefix('/')
            .filter(|r| r.as_bytes().get(1) == Some(&b':'));
        std::path::PathBuf::from(drive.unwrap_or(uri))
    };
    for change in edit["documentChanges"].as_array().unwrap() {
        if change["kind"] == "rename" {
            let (from, to) = (path(&change["oldUri"]), path(&change["newUri"]));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::rename(from, to).unwrap();
            continue;
        }
        let file = path(&change["textDocument"]["uri"]);
        let mut text = std::fs::read_to_string(&file).unwrap();
        let offset = |text: &str, at: &Value| {
            let line = at["line"].as_u64().unwrap() as usize;
            let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
            // Every line here is ASCII up to its edits, so a unit is a byte.
            start + at["character"].as_u64().unwrap() as usize
        };
        let mut edits: Vec<(usize, usize, String)> = change["edits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let (from, to) = (&e["range"]["start"], &e["range"]["end"]);
                let new = e["newText"].as_str().unwrap().to_string();
                (offset(&text, from), offset(&text, to), new)
            })
            .collect();
        edits.sort();
        for (from, to, new) in edits.into_iter().rev() {
            text.replace_range(from..to, &new);
        }
        std::fs::write(file, text).unwrap();
    }
}

/// The editor's rename leaves the same files as the command's, with every kind of reference in
/// them, within a class and between two.
#[test]
fn the_editors_rename_is_the_commands() {
    for new in ["gage/summer", "reach/summer"] {
        let filled = || {
            let tmp = corpus();
            let root = tmp.path();
            let links = "[a](../gage/low-flow.yml) [b](<../gage/low-flow.yml> 'T')";
            let more = format!(
                "references: [gage/low-flow, node/gage/low-flow]\ncites:\n  \
                 - {{node: gage/low-flow, span: {SPAN}}}\n"
            );
            write(
                root,
                ".yidam/corpus/reach/all.yml",
                &node("reach", links, "", &more),
            );
            let own = node("gage", "The summer minimum. By [a](upper.yml).", "", "");
            write(root, &format!(".yidam/corpus/{OLD}.yml"), &own);
            write(
                root,
                "docs/a.md",
                "# A\r\n\r\n[it](../.yidam/corpus/gage/low-flow.yml)\r\n",
            );
            write(root, "README.md", "[it](.yidam/corpus/gage/low-flow.yml)");
            commit(root);
            tmp
        };
        let (command, editor) = (filled(), filled());
        common::run(command.path(), &["rename", OLD, new]).ok();
        apply(&workspace_edit(editor.path(), new));
        for rel in [
            &format!(".yidam/corpus/{new}.yml"),
            ".yidam/corpus/gage/upper.yml",
            ".yidam/corpus/reach/all.yml",
            "docs/a.md",
            "README.md",
        ] {
            let (here, there) = (read(command.path(), rel), read(editor.path(), rel));
            assert_eq!(here, there, "{new}: {rel}");
            assert!(
                !there.contains("gage/low-flow.yml)"),
                "{new}: {rel}\n{there}"
            );
        }
        let gone = format!(".yidam/corpus/{OLD}.yml");
        assert!(!editor.path().join(gone).exists());
        assert_eq!(findings(command.path()), findings(editor.path()), "{new}");
    }
}
