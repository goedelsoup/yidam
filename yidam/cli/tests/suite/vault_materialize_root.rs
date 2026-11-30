//! `vault materialize` and `serve` ask git about the directory they write into, and the answer
//! does not depend on how the root was spelled (#1915).
//!
//! The guard runs `git -C <root> check-ignore -- <probe>`, so the probe has to be named from
//! `<root>`. It was named from the caller's directory: under `--root ../repo` git was asked about
//! `../repo/.yidam/vault/probe` from inside `repo`, answered 128, and the command told the
//! reader to add a rule the repository already held.
//!
//! The layout is the issue's: `<F>/repo` holds the rule, `<F>/plain` is an empty directory beside
//! it, and each test runs from `plain`, from `<F>`, or from `repo` itself. No vault is declared,
//! so nothing is fetched and the run materializes nothing; what is asserted is the refusal or its
//! absence, which comes before any artifact is touched.

use crate::common::{self, yidam, Run};
use std::path::Path;
use std::process::Stdio;

/// `<F>/repo` (a repository whose `.yidam/` is a corpus) beside `<F>/plain`, with `ignore` as the
/// repository's ignore file when given.
fn layout(ignore: Option<&str>) -> tempfile::TempDir {
    let f = tempfile::tempdir().unwrap();
    let repo = f.path().join("repo");
    std::fs::create_dir_all(repo.join(".yidam")).unwrap();
    std::fs::write(repo.join(".yidam/config.toml"), "[serve]\nrecord = true\n").unwrap();
    if let Some(rules) = ignore {
        std::fs::write(repo.join(".gitignore"), rules).unwrap();
    }
    std::fs::create_dir_all(f.path().join("plain")).unwrap();
    common::git::init(&repo, "fixture@yidam.test", "Fixture");
    f
}

fn materialize(dir: &Path, cache: &Path, root: Option<&str>, env_root: Option<&str>) -> Run {
    let mut cmd = yidam();
    cmd.current_dir(dir).env("YIDAM_VAULT_CACHE", cache);
    cmd.arg("vault");
    if let Some(r) = root {
        cmd.args(["--root", r]);
    }
    if let Some(r) = env_root {
        cmd.env("YIDAM_ROOT", r);
    }
    cmd.arg("materialize");
    Run::of(&mut cmd)
}

const RULE: &str = ".yidam/vault/\n";

#[test]
fn a_relative_root_gets_the_answer_the_absolute_one_gets() {
    let f = layout(Some(RULE));
    let cache = tempfile::tempdir().unwrap();
    let repo = f.path().join("repo");
    let repo: &Path = &repo;
    let plain = f.path().join("plain");
    let plain: &Path = &plain;
    let abs = repo.to_str().unwrap();

    for (from, root, env_root, what) in [
        (repo, None, None, "from the repository"),
        (repo, Some("."), None, "--root ."),
        (plain, Some(abs), None, "--root <absolute>"),
        (plain, Some("../repo"), None, "--root ../repo"),
        (f.path(), Some("repo"), None, "--root repo from above"),
        (plain, None, Some("../repo"), "YIDAM_ROOT=../repo"),
    ] {
        let run = materialize(from, cache.path(), root, env_root);
        assert!(run.success(), "{what} should be accepted:\n{}", run.said());
        assert!(
            run.stderr.contains("0 materialized"),
            "{what} should reach the end of the command:\n{}",
            run.said()
        );
    }
}

#[test]
fn a_missing_rule_is_still_refused_by_name_under_a_relative_root() {
    let f = layout(None);
    let cache = tempfile::tempdir().unwrap();
    let plain = f.path().join("plain");
    let plain: &Path = &plain;
    for (from, root, env_root) in [
        (plain, Some("../repo"), None),
        (f.path(), Some("repo"), None),
        (plain, None, Some("../repo")),
    ] {
        let run = materialize(from, cache.path(), root, env_root);
        run.failed();
        let said = run.said();
        assert!(
            said.contains(".yidam/vault is not ignored by git"),
            "{said}"
        );
        assert!(
            said.contains("Add `.yidam/vault/` to `.gitignore`"),
            "{said}"
        );
    }
}

#[test]
fn a_git_that_cannot_answer_is_reported_as_that_and_not_as_a_missing_rule() {
    // The rule is there. `.git` names a directory that does not exist, so git exits 128 on
    // every question, and the honest report is that it could not answer.
    let f = layout(Some(RULE));
    let repo = f.path().join("repo");
    std::fs::remove_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join(".git"), "gitdir: ../nowhere\n").unwrap();
    let cache = tempfile::tempdir().unwrap();

    for root in [None, Some("../repo")] {
        let from = if root.is_some() {
            f.path().join("plain")
        } else {
            repo.clone()
        };
        let run = materialize(&from, cache.path(), root, None);
        run.failed();
        let said = run.said();
        assert!(said.contains("git could not answer"), "{said}");
        // Git's own words follow the status. Which words is not pinned: git words a `.git`
        // file naming a missing directory differently across versions.
        assert!(
            said.contains("exit status 128: fatal: "),
            "git's own words: {said}"
        );
        assert!(
            !said.contains("gitignore"),
            "a git that could not answer must not send the reader to edit the rules:\n{said}"
        );
    }
}

#[test]
fn serve_opens_its_record_under_a_relative_root() {
    // `[serve] record` is guarded the same way over `.yidam/record/`. The server reads stdin
    // until it closes, so a closed stdin is a server that starts, opens the record and leaves.
    let f = layout(Some(".yidam/record/\n"));
    let serve = |from: &Path, root: &str| {
        Run::of(
            yidam()
                .current_dir(from)
                .args(["serve", "--mcp", "--root", root])
                .stdin(Stdio::null()),
        )
    };
    let run = serve(&f.path().join("plain"), "../repo");
    assert!(run.success(), "--root ../repo:\n{}", run.said());
    assert!(run.said().contains("record: DECLARED"), "{}", run.said());
    let run = serve(f.path(), "repo");
    assert!(run.success(), "--root repo:\n{}", run.said());

    let bare = layout(None);
    let run = serve(&bare.path().join("plain"), "../repo");
    run.failed();
    assert!(
        run.said().contains("Add `.yidam/record/` to `.gitignore`"),
        "{}",
        run.said()
    );
}
