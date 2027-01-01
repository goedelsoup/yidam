//! A tracked file under `.yidam/corpus/` or `.yidam/decisions/` that no walk reads (#3332).
//!
//! `lint` passed over one in silence. Each rule a walk reads by has a file here that misses it,
//! and each file that belongs there without being read is here too. A test names every finding
//! its corpus has, because one fault has to be one finding.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{self, git};

const CHECK: &str = "file-not-read";

/// `rel` under `root`, joined part by part so that the path is native on Windows.
fn at(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s))
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = at(root, rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn node(to: &str) -> String {
    format!(
        "class: concept\nlabel: To {to}\ndescription: A node that links to {to}.\nlinks:\n  \
         - target: ../concept/{to}.yml\n    relationship: relates-to\n"
    )
}

/// A corpus `lint` has nothing to say of, as files that are not in a repository yet.
fn files(root: &Path) {
    write(
        root,
        ".yidam/corpus/concept.ont.yml",
        "class: concept\nlabel: Concept\ndescription: A unit of understanding.\nedges:\n  \
         - relationship: relates-to\n    target: concept\n    direction: out\n",
    );
    write(root, ".yidam/corpus/concept/a.yml", &node("b"));
    write(root, ".yidam/corpus/concept/b.yml", &node("a"));
}

/// [`files`], committed, with `more` staged and not committed.
fn corpus(more: &[(&str, &str)]) -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    files(src.path());
    let tmp = common::stage(src.path(), "genesis: a corpus with nothing to report");
    for (rel, text) in more {
        write(tmp.path(), rel, text);
    }
    git::git(tmp.path(), &["add", "-A"]);
    tmp
}

fn commit(root: &Path, message: &str) {
    git::git(root, &["add", "-A"]);
    git::git_at(root, &["commit", "-q", "-m", message], git::FIXTURE_DATE);
}

fn lint(root: &Path, args: &[&str]) -> common::Run {
    // The root is named, since one below the top of its repository is not where `lint` looks.
    common::run(root, &[&["lint", "--root", "."], args].concat())
}

/// Every finding, as its check, its severity, its node and its detail.
fn found(root: &Path) -> Vec<[String; 4]> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let doc = lint(root, &["--warn", "--format", "json"]).json();
    let mut out = Vec::new();
    for check in doc["checks"].as_array().unwrap() {
        for v in check["violations"].as_array().unwrap() {
            out.push([
                text(&check["id"]),
                text(&v["severity"]),
                text(&v["node"]),
                text(&v["detail"]),
            ]);
        }
    }
    out
}

/// The corpus has one finding, it is this check's, and `lint` fails on it.
#[track_caller]
fn only(root: &Path, node: &str, says: &str) {
    let found = found(root);
    let [[check, severity, on, detail]] = found.as_slice() else {
        panic!("{node}: {found:#?}");
    };
    assert_eq!([check, severity, on], [CHECK, "error", node]);
    assert!(detail.contains(says), "{node}: {detail}");
    lint(root, &[]).failed();
}

#[track_caller]
fn clean(root: &Path) {
    assert_eq!(found(root), Vec::<[String; 4]>::new());
    lint(root, &[]).ok();
}

/// Each row of the issue's table, and a node written as Markdown. The name begins as it does so
/// that the Windows job runs it.
#[test]
fn journey_smoke_a_file_no_walk_reads_fails_lint() {
    clean(corpus(&[]).path());
    let node = node("a");
    for (rel, text, says) in [
        (
            "corpus/concept/two.yaml",
            node.as_str(),
            "Rename it to `two.yml`",
        ),
        ("corpus/concept/two.YML", &node, "Rename it to `two.yml`"),
        (
            "corpus/two.yml",
            &node,
            "Move it to `.yidam/corpus/<class>/two.yml`",
        ),
        (
            "corpus/thing.ont.yaml",
            "class: thing\n",
            "Make it `.yidam/corpus/thing.ont.yml`",
        ),
        (
            "decisions/x.md",
            "# A decision\n",
            "`.yidam/decisions/<name>.yml`",
        ),
        (
            "decisions/s/x.yml",
            "id: x\n",
            "Make it `.yidam/decisions/x.yml`",
        ),
        (
            "corpus/concept/two.md",
            "---\nclass: concept\n---\n",
            "never Markdown",
        ),
    ] {
        let rel = format!(".yidam/{rel}");
        only(corpus(&[(&rel, text)]).path(), &rel, says);
    }
}

/// Names and places the issue does not list. Each is a finding of its own, with its own repair.
#[test]
fn each_other_file_says_what_it_missed() {
    let rows = [
        (
            ".yidam/corpus/Universal.yaml",
            "It is read as `universal.yml`",
        ),
        (
            ".yidam/corpus/actions.md",
            "`.yidam/corpus/<class>/ACTIONS.md`",
        ),
        (".yidam/corpus/concept/.yml", "holds nodes and class files"),
        (
            ".yidam/corpus/concept/README.MD",
            "Only the spelling `README.md`",
        ),
        (
            ".yidam/corpus/concept/c.Ont.YML",
            "Make it `.yidam/corpus/c.ont.yml`",
        ),
        (
            ".yidam/corpus/concept/d.ont.yml",
            "Make it `.yidam/corpus/d.ont.yml`",
        ),
        (
            ".yidam/corpus/concept/map.png",
            "Register a source in `.yidam/catalog/`",
        ),
        (
            ".yidam/corpus/concept/sub/ACTIONS.md",
            "is in the directory of a class",
        ),
        (".yidam/corpus/corpus.TOML", "It is read as `corpus.toml`"),
        (".yidam/corpus/notes.txt", "holds nodes and class files"),
        (".yidam/decisions/ACTIONS.md", "never Markdown"),
        (".yidam/decisions/map.png", "holds decision records"),
        (
            ".yidam/decisions/s/y.YAML",
            "Make it `.yidam/decisions/y.yml`",
        ),
        (
            ".yidam/decisions/universal.yaml",
            "Make it `.yidam/decisions/universal.yml`",
        ),
    ];
    let more: Vec<(&str, &str)> = rows.iter().map(|(rel, _)| (*rel, "x\n")).collect();
    let tmp = corpus(&more);
    let found = found(tmp.path());
    let names: Vec<&str> = found.iter().map(|[_, _, node, _]| node.as_str()).collect();
    assert_eq!(names, rows.map(|(rel, _)| rel), "{found:#?}");
    for ([check, severity, node, detail], (_, says)) in found.iter().zip(rows) {
        assert_eq!([check, severity], [CHECK, "error"], "{node}");
        assert!(detail.contains(says), "{node}: {detail}");
    }
}

/// Each file that belongs there and is no node, class or record, at each place it may be.
#[test]
fn the_files_that_belong_there_pass() {
    let mut more = vec![
        (
            ".yidam/corpus/concept/ACTIONS.md".to_string(),
            "# Actions\n",
        ),
        (
            ".yidam/corpus/universal.yml".to_string(),
            "properties: []\n",
        ),
        (
            ".yidam/corpus/corpus.toml".to_string(),
            "id = \"0123456789ab\"\n",
        ),
    ];
    for dir in [
        "corpus",
        "corpus/concept",
        "corpus/concept/sub",
        "corpus/empty",
        "decisions",
    ] {
        for name in ["README.md", ".gitkeep", ".gitignore", ".gitattributes"] {
            more.push((format!(".yidam/{dir}/{name}"), ""));
        }
    }
    let more: Vec<(&str, &str)> = more
        .iter()
        .map(|(rel, text)| (rel.as_str(), *text))
        .collect();
    clean(corpus(&more).path());
}

/// A node may be at any depth below its class, so this one is read.
#[test]
fn a_node_below_a_subdirectory_of_its_class_is_read() {
    const DEEP: &str = ".yidam/corpus/concept/sub/c.yml";
    let text = "class: concept\nlabel: C\ndescription: A node with no links.\n";
    let tmp = corpus(&[(DEEP, text)]);
    let found = found(tmp.path());
    let rows: Vec<[&str; 2]> = found.iter().map(|f| [&*f[0], &*f[2]]).collect();
    assert!(rows.contains(&["orphan-out", DEEP]), "{found:#?}");
    assert!(!rows.iter().any(|[check, _]| *check == CHECK), "{found:#?}");
}

/// What a clone would have is what is reported: nothing that was never added, nothing git
/// ignores, and nothing that is gone from the disk.
#[test]
fn only_a_tracked_file_on_disk_is_reported() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let tmp = corpus(&[]);
    let root = tmp.path();
    write(root, STRAY, &node("a"));
    clean(root);
    // Ignored, and then ignored and tracked, which git keeps.
    write(root, ".gitignore", "*.yaml\n");
    git::git(root, &["add", "-A"]);
    clean(root);
    git::git(root, &["add", "-f", STRAY]);
    only(root, STRAY, "Rename it");
    lint(root, &["--staged"]).failed();
    commit(root, "extract: a node yidam does not read");
    only(root, STRAY, "Rename it");
    std::fs::remove_file(at(root, STRAY)).unwrap();
    clean(root);
}

/// One path with a side for each parent is one file.
#[test]
fn a_file_in_conflict_is_one_finding() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let tmp = corpus(&[]);
    let root = tmp.path();
    git::git(root, &["switch", "-q", "-c", "other"]);
    write(root, STRAY, &node("a"));
    commit(root, "extract: one side");
    git::git(root, &["switch", "-q", "-"]);
    write(root, STRAY, &node("b"));
    commit(root, "extract: the other side");
    assert!(!git::succeeded(root, &["merge", "-q", "other"]));
    only(root, STRAY, "Rename it");
}

/// The walks follow no link, so a node that is one is not read, whatever it is called.
#[cfg(unix)]
#[test]
fn a_symbolic_link_is_not_read() {
    for (rel, to) in [
        (".yidam/corpus/concept/two.yml", "a.yml"),
        (".yidam/corpus/linked", "concept"),
    ] {
        let tmp = corpus(&[]);
        std::os::unix::fs::symlink(to, at(tmp.path(), rel)).unwrap();
        git::git(tmp.path(), &["add", "-A"]);
        only(tmp.path(), rel, "It is a symbolic link");
    }
}

/// A name that is no UTF-8 is spelled the same by git's list and by the walk. macOS has no file of
/// such a name, so there the index alone holds it.
#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf8_is_read_or_reported_by_its_ending() {
    let tmp = corpus(&[]);
    let root = tmp.path();
    let blob = git::out(root, &["rev-parse", "HEAD:.yidam/corpus/concept/a.yml"]);
    let mut entry = format!("100644 {blob}\t").into_bytes();
    entry.extend_from_slice(b".yidam/corpus/concept/tw\xff.yaml\0");
    let listed = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(listed.path(), entry).unwrap();
    git::git_from(root, &["update-index", "-z", "--index-info"], listed.path());
    only(
        root,
        ".yidam/corpus/concept/tw\u{fffd}.yaml",
        "ends in `.yml`",
    );
}

/// Git lists a repository inside this one as one entry and not as files, so a stray in it is for
/// that repository's own `lint`. The files of a bare one are listed, and are one finding.
#[test]
fn a_repository_inside_the_corpus() {
    let tmp = corpus(&[]);
    let root = tmp.path();
    let inner = at(root, ".yidam/corpus/concept/inner");
    std::fs::create_dir_all(&inner).unwrap();
    git::init(&inner, "fixture@yidam.test", "Fixture");
    write(&inner, "two.yaml", &node("a"));
    commit(&inner, "genesis: a repository of its own");
    git::git(root, &["add", "-A"]);
    let listed = git::out(
        root,
        &["ls-files", "--stage", ".yidam/corpus/concept/inner"],
    );
    assert!(listed.starts_with("160000 "), "{listed}");
    clean(root);

    let bare = at(root, ".yidam/corpus/concept/bare");
    git::git(root, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    git::git(root, &["add", "-A"]);
    only(
        root,
        ".yidam/corpus/concept/bare",
        "This is a git directory",
    );
}

/// On a disk that ignores case, git goes on with the old name after a rename it was not told of.
/// The walk reads the name on disk, and a clone on Linux gets the name git has.
#[test]
fn a_case_git_and_the_disk_disagree_about_is_reported() {
    const READ: &str = ".yidam/corpus/concept/b.yml";
    const SKIPPED: &str = ".yidam/corpus/concept/b.YML";
    let tmp = corpus(&[]);
    let root = tmp.path();
    std::fs::rename(at(root, READ), at(root, SKIPPED)).unwrap();
    if !at(root, READ).exists() {
        // A disk that tells the two apart: the tracked file is gone, and the other is not added.
        let found = found(root);
        assert!(!found.iter().any(|f| f[0] == CHECK), "{found:#?}");
        return;
    }
    let mine = |root: &Path| -> Vec<[String; 4]> {
        let found = found(root).into_iter();
        found.filter(|f| f[0] == CHECK).collect()
    };
    let said = mine(root);
    assert_eq!(said.len(), 1, "{said:#?}");
    assert_eq!(said[0][2], READ);
    assert!(said[0][3].contains("on this disk it is `.yidam/corpus/concept/b.YML`"));
    // The other way round: the name git has is the one that is not read.
    std::fs::rename(at(root, SKIPPED), at(root, READ)).unwrap();
    git::git(root, &["config", "core.ignorecase", "false"]);
    git::git(root, &["rm", "-q", "--cached", READ]);
    let blob = git::out(root, &["hash-object", "-w", READ]);
    let entry = format!("100644,{blob},{SKIPPED}");
    git::git(root, &["update-index", "--add", "--cacheinfo", &entry]);
    let said = mine(root);
    assert_eq!(said.len(), 1, "{said:#?}");
    assert_eq!(said[0][2], SKIPPED);
}

/// macOS keeps an accent as it was typed, and git stores it composed. The node is read.
#[test]
fn an_accent_git_spells_otherwise_is_still_read() {
    let tmp = corpus(&[(".yidam/corpus/concept/cafe\u{301}.yml", &node("a"))]);
    let found = found(tmp.path());
    assert!(!found.iter().any(|f| f[0] == CHECK), "{found:#?}");
    assert!(found.iter().any(|f| f[2].contains("caf")), "{found:#?}");
}

/// A corpus below the top of its repository, a linked worktree and a shallow clone. Each names the
/// file from the corpus's own root, and finds nothing where there is nothing.
#[test]
fn every_layout_of_a_repository_is_asked_alike() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let tmp = tempfile::tempdir().unwrap();
    let top = tmp.path().join("top");
    let below = top.join("kb");
    files(&below);
    // The same name outside the corpus, and a corpus beside it with a stray of its own.
    write(&top, ".yidam/corpus/concept/other.yaml", "x\n");
    write(&top, "kb/corpus/two.yaml", "x\n");
    git::init(&top, "fixture@yidam.test", "Fixture");
    commit(&top, "genesis: a corpus below the top");
    clean(&below);
    write(&below, STRAY, &node("a"));
    commit(&top, "extract: a node yidam does not read");
    only(&below, STRAY, "Rename it");
    lint(&below, &["--staged"]).failed();

    let linked = tmp.path().join("linked");
    git::git(&top, &["worktree", "add", "-q", linked.to_str().unwrap()]);
    only(&linked.join("kb"), STRAY, "Rename it");

    let url = format!("file://{}", url_path(&top));
    let thin = tmp.path().join("thin");
    git::git(
        tmp.path(),
        &["clone", "-q", "--depth", "1", &url, thin.to_str().unwrap()],
    );
    only(&thin.join("kb"), STRAY, "Rename it");
}

/// A path as a `file://` URL writes it: `/C:/x` for `C:\x`.
fn url_path(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    match path.starts_with('/') {
        true => path,
        false => format!("/{path}"),
    }
}

/// With no repository there is nothing to ask. With one git cannot read, nothing was checked, and
/// the check says so without failing a corpus that may be sound.
#[test]
fn a_list_git_cannot_give_is_not_a_clean_one() {
    let stray = (".yidam/corpus/concept/two.yaml", "x\n");
    let tmp = corpus(&[stray]);
    let root = tmp.path();
    std::fs::write(root.join(".git").join("index"), "junk").unwrap();
    let said = found(root);
    let [[check, severity, node, detail]] = said.as_slice() else {
        panic!("{said:#?}");
    };
    assert_eq!([check, severity, node], [CHECK, "warn", ".yidam/corpus"]);
    assert!(detail.contains("git could not be asked"), "{detail}");
    assert!(detail.contains("`git ls-files` failed: "), "{detail}");
    lint(root, &[]).ok();

    std::fs::remove_dir_all(root.join(".git")).unwrap();
    clean(root);
    // With no commit yet, the index is there to read.
    git::init(root, "fixture@yidam.test", "Fixture");
    git::git(root, &["add", "-A"]);
    only(root, stray.0, "Rename it");
}

/// The baseline holds one of these like any other finding: a blessed one passes, a new one fails,
/// and a repaired one is a stale entry.
#[test]
fn a_blessed_file_passes_until_it_is_repaired() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let tmp = corpus(&[(STRAY, &node("a"))]);
    let root = tmp.path();
    commit(root, "extract: a node yidam does not read");
    lint(root, &[]).failed();
    lint(root, &["--bless"]).ok();
    lint(root, &[]).ok();

    write(root, ".yidam/decisions/x.md", "# x\n");
    git::git(root, &["add", "-A"]);
    let said = lint(root, &[]);
    assert!(
        said.failed().said().contains("1 introduced"),
        "{}",
        said.said()
    );
    git::git(root, &["rm", "-qf", ".yidam/decisions/x.md"]);

    git::git(root, &["mv", STRAY, ".yidam/corpus/concept/two.yml"]);
    let said = lint(root, &[]);
    assert!(said.failed().said().contains("1 stale"), "{}", said.said());
}

/// A code host puts the finding on the file, which is no node.
#[test]
fn an_annotation_and_a_sarif_result_are_on_the_file() {
    const STRAY: &str = ".yidam/corpus/concept/map.png";
    let tmp = corpus(&[(STRAY, "x\n")]);
    let said = lint(tmp.path(), &["--format", "github"]);
    let line = format!("::error file={STRAY},title={CHECK}");
    assert!(said.failed().stdout.contains(&line), "{}", said.stdout);
    let sarif = lint(tmp.path(), &["--warn", "--format", "sarif"]).json();
    let results = sarif["runs"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "{results:#?}");
    assert_eq!(results[0]["ruleId"], CHECK);
    let place = &results[0]["locations"][0]["physicalLocation"];
    assert_eq!(place["artifactLocation"]["uri"], STRAY);
}

/// A later yidam may read the file, so a pin that names one comes first. A symbolic link is a
/// fault of the checkout, and no release explains it.
#[test]
fn a_pin_on_a_later_release_is_named_first() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let pin = |release: &str| {
        let text = format!("[yidam]\ncommit = \"abc\"\nrelease = \"{release}\"\n");
        let tmp = corpus(&[(STRAY, &node("a")), (".yidam.toml", &text)]);
        found(tmp.path())
            .into_iter()
            .find(|f| f[0] == CHECK)
            .map(|f| f[3].clone())
            .unwrap()
    };
    let said = pin("cli/v99.0.0");
    let line = "this corpus is pinned to cli/v99.0.0, newer than this binary";
    assert!(said.starts_with(line), "{said}");
    assert!(said.contains("install cli/v99.0.0"), "{said}");
    assert!(said.contains("Rename it to `two.yml`"), "{said}");
    assert!(pin("cli/v0.1.0").starts_with("yidam does not read"));
}

/// A link to the file as it is named is not a second finding. A link to the name it should have is
/// one about the link, and it goes away with the repair.
#[test]
fn a_link_to_the_file_is_reported_only_where_it_is_broken() {
    const STRAY: &str = ".yidam/corpus/concept/two.yaml";
    let tmp = corpus(&[
        (STRAY, &node("a")),
        (
            ".yidam/corpus/concept/c.yml",
            &node("a").replace("a.yml", "two.yaml"),
        ),
        (
            ".yidam/corpus/concept/a.yml",
            &node("b").replace("b.yml", "c.yml"),
        ),
        (".yidam/corpus/concept/b.yml", &node("a")),
    ]);
    let root = tmp.path();
    let ids = |root: &Path| -> Vec<String> {
        let errors = found(root).into_iter().filter(|f| f[1] == "error");
        errors.map(|f| f[0].clone()).collect()
    };
    assert_eq!(ids(root), [CHECK]);
    git::git(root, &["mv", STRAY, ".yidam/corpus/concept/two.yml"]);
    assert_eq!(ids(root), ["dangling-edge"]);
    write(root, STRAY, &node("a"));
    std::fs::remove_file(at(root, ".yidam/corpus/concept/two.yml")).unwrap();
    write(root, ".yidam/corpus/concept/c.yml", &node("two"));
    git::git(root, &["add", "-A"]);
    assert_eq!(ids(root), [CHECK, "dangling-edge"]);
    git::git(root, &["mv", STRAY, ".yidam/corpus/concept/two.yml"]);
    assert_eq!(ids(root), Vec::<String>::new());
}
