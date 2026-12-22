//! `yidam regen --resolve`: a merge's conflicts inside REGEN blocks, regenerated (#2538).
//!
//! Every test makes its conflict with `git merge`, not by writing markers into a file: which
//! lines git puts in a hunk is half of what is under test.

use crate::common::git::{git_at, init, out, raw_at, FIXTURE_DATE};
use crate::common::{repo_root, run, Run};
use std::path::Path;

const INDEX: &str = ".yidam/corpus/README.md";

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(root: &Path, subject: &str) {
    git_at(root, &["add", "-A"], FIXTURE_DATE);
    git_at(root, &["commit", "-q", "-m", subject], FIXTURE_DATE);
}

fn block(command: &str) -> String {
    format!("<!-- REGEN: {command}\n-->\n_placeholder_\n<!-- /REGEN -->\n")
}

/// The issue's repository: `yidam init`, the scaffold's node index, and every block refreshed.
fn corpus(extra: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init(root, "fixture@yidam.test", "Fixture");
    run(root, &["init"]).ok();
    write(root, INDEX, &read(&repo_root(), "sadhana/corpus/README.md"));
    write(
        root,
        "README.md",
        &format!("# r\n\n{}", block("yidam status")),
    );
    for (rel, text) in extra {
        write(root, rel, text);
    }
    commit(root, "genesis: a corpus");
    run(root, &["regen"]).ok();
    commit(root, "regen: every block");
    tmp
}

/// On a new branch from `main`: add one node, make `edit`, refresh the blocks and commit.
fn branch(root: &Path, name: &str, node: &str, edit: impl Fn(&Path)) {
    git_at(root, &["switch", "-q", "-c", name, "main"], FIXTURE_DATE);
    write(
        root,
        &format!(".yidam/corpus/concept/{node}.yml"),
        &format!(
            "class: concept\nlabel: {node}\ndescription: A thing called {node}. [open]\n\
             links:\n  - target: ./example.yml\n    relationship: relates-to\n"
        ),
    );
    edit(root);
    run(root, &["regen"]).ok();
    commit(root, &format!("establish: {node}"));
}

/// Merge `a` into the branch checked out, which conflicts.
fn merge(root: &Path, style: &str) {
    let style = format!("merge.conflictStyle={style}");
    let o = raw_at(root, &["-c", &style, "merge", "a"], FIXTURE_DATE);
    assert!(!o.status.success(), "the merge has to conflict");
}

fn resolve(root: &Path) -> Run {
    run(root, &["regen", "--resolve"])
}

fn unmerged(root: &Path) -> Vec<String> {
    out(root, &["diff", "--name-only", "--diff-filter=U"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// The first conflict in `text`, markers included.
fn hunk(text: &str) -> &str {
    let start = text.find("<<<<<<< ").expect("a conflict");
    let close = start + text[start..].find("\n>>>>>>> ").expect("its end") + 1;
    let end = close + text[close..].find('\n').expect("its last line") + 1;
    &text[start..end]
}

/// **The issue's reproduction.** The merged tree holds one index with both nodes and no
/// marker, and the gate passes before the merge is committed and after.
///
/// `PRACTICE.md` rides along because its block reads history. Written during a merge, it has
/// to count both parents, or it is stale in the commit that carries it.
#[test]
fn two_branches_that_each_add_a_node_merge_into_one_index() {
    for style in ["merge", "diff3"] {
        let practice = format!("# p\n\n{}", block("yidam practice"));
        let tmp = corpus(&[("PRACTICE.md", &practice)]);
        let root = tmp.path();
        branch(root, "a", "alpha", |_| ());
        branch(root, "b", "beta", |_| ());
        merge(root, style);
        assert_eq!(unmerged(root), [INDEX], "only the index conflicts");
        let staged = out(root, &["diff", "--cached", "--name-only"]);

        let r = resolve(root);
        r.ok();
        assert!(r.stdout.contains("yidam corpus-index"), "{}", r.stdout);

        let index = read(root, INDEX);
        for row in ["(concept/alpha.yml)", "(concept/beta.yml)"] {
            assert_eq!(index.matches(row).count(), 1, "{index}");
        }
        for marker in ["<<<<<<<", "|||||||", "=======", ">>>>>>>"] {
            assert!(!index.contains(marker), "{marker} is left in:\n{index}");
        }
        // Both sides wrote the same count, so it merged without a conflict and wrong.
        assert!(read(root, "README.md").contains("**4 nodes**"));

        assert_eq!(unmerged(root), [INDEX], "nothing is staged");
        assert_eq!(out(root, &["diff", "--cached", "--name-only"]), staged);
        run(root, &["regen", "--check"]).ok();
        commit(root, "adopt: both nodes");
        run(root, &["regen", "--check"]).ok();
    }
}

/// A conflict in authored text comes back byte for byte, and the exit says one remains. The
/// block beside it in the same file is still refreshed.
#[test]
fn an_authored_conflict_is_left_byte_for_byte() {
    let tmp = corpus(&[]);
    let root = tmp.path();
    for (name, node, title) in [("a", "alpha", "# theirs"), ("b", "beta", "# ours")] {
        branch(root, name, node, |root| {
            let text = read(root, "README.md").replacen("# r", title, 1);
            write(root, "README.md", &text);
        });
    }
    merge(root, "merge");
    let before = read(root, "README.md");

    let r = resolve(root);
    assert_eq!(r.code, 1, "a conflict is left: {}", r.said());
    assert!(r.stdout.contains("README.md:1"), "{}", r.stdout);
    let after = read(root, "README.md");
    assert_eq!(hunk(&after), hunk(&before));
    assert!(after.contains("**4 nodes**"), "{after}");
    assert!(!read(root, INDEX).contains("<<<<<<<"));
}

/// A node in conflict is what the index is generated from, so nothing is written.
#[test]
fn an_unresolved_node_refuses_before_a_byte_is_written() {
    let tmp = corpus(&[]);
    let root = tmp.path();
    let node = ".yidam/corpus/concept/example.yml";
    for (name, new) in [("a", "alpha"), ("b", "beta")] {
        branch(root, name, new, |root| {
            let text = read(root, node).replacen("Example concept", new, 1);
            write(root, node, &text);
        });
    }
    merge(root, "merge");
    let before = [read(root, node), read(root, INDEX), read(root, "README.md")];

    let r = resolve(root);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains(node), "names the file: {}", r.stderr);
    assert_eq!(
        [read(root, node), read(root, INDEX), read(root, "README.md")],
        before
    );

    // Resolved in the file and not yet added, it is still undecided as far as git knows.
    write(
        root,
        node,
        &out(root, &["show", ":2:.yidam/corpus/concept/example.yml"]),
    );
    assert!(resolve(root).stderr.contains("git add"));
    git_at(root, &["add", node], FIXTURE_DATE);
    resolve(root).ok();
    run(root, &["regen", "--check"]).ok();
}

/// A block whose generator writes another file is a conflict nothing here can answer.
#[test]
fn a_block_no_generator_writes_in_that_file_is_left() {
    let page = format!("# page\n\n{}", block("yidam status"));
    let tmp = corpus(&[("docs/page.md", &page)]);
    let root = tmp.path();
    for (name, node) in [("a", "alpha"), ("b", "beta")] {
        branch(root, name, node, |root| {
            write(root, "docs/page.md", &page.replace("_placeholder_", node));
        });
    }
    merge(root, "merge");
    let before = read(root, "docs/page.md");

    let r = resolve(root);
    assert_eq!(r.code, 1, "{}", r.said());
    assert!(
        r.stdout.contains("no generator writes here"),
        "{}",
        r.stdout
    );
    assert_eq!(read(root, "docs/page.md"), before);
    assert!(!read(root, INDEX).contains("<<<<<<<"));
}

/// An inline block's conflict is its whole line. Where the words agree, only the figure moved.
#[test]
fn an_inline_figure_is_regenerated() {
    let line = "It has <!-- REGEN: yidam count concept -->0<!-- /REGEN --> concepts.\n";
    let tmp = corpus(&[("docs/page.md", line)]);
    let root = tmp.path();
    branch(root, "a", "alpha", |_| ());
    branch(root, "b", "beta", |root| {
        let text = read(root, ".yidam/corpus/concept/example.yml");
        write(root, ".yidam/corpus/concept/gamma.yml", &text);
    });
    merge(root, "merge");
    assert!(unmerged(root).contains(&"docs/page.md".to_string()));

    resolve(root).ok();
    assert_eq!(read(root, "docs/page.md"), line.replace("-->0<", "-->4<"));
}

/// A generator that fails leaves the conflicts to be resolved another way.
#[test]
fn a_failed_generator_puts_every_conflict_back() {
    let tmp = corpus(&[]);
    let root = tmp.path();
    branch(root, "a", "alpha", |_| ());
    branch(root, "b", "beta", |_| ());
    write(
        root,
        "docs/page.md",
        "<!-- REGEN: yidam count nosuchclass -->0<!-- /REGEN -->\n",
    );
    commit(root, "docs: a query that cannot run");
    merge(root, "merge");
    let before = read(root, INDEX);

    let r = resolve(root);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("nosuchclass"), "{}", r.stderr);
    assert_eq!(read(root, INDEX), before);
}

#[test]
fn a_tree_with_no_conflict_is_left_alone() {
    let tmp = corpus(&[]);
    let r = resolve(tmp.path());
    r.ok();
    assert!(r.stdout.contains("Nothing to resolve"), "{}", r.stdout);
    assert!(out(tmp.path(), &["status", "--porcelain"]).is_empty());
}
