//! What `build.rs` asks cargo to watch.
//!
//! Cargo reads a watched path that does not exist as one that changed, so naming a missing file
//! is a full recompile on every build, with nothing printed to say why. `build.rs` named
//! `../../.git/HEAD`, which is missing in every git worktree, where `.git` is a file.
//!
//! These read what the script printed for the build under test, which cargo keeps beside
//! `OUT_DIR`, rather than its source: whether a path exists depends on the checkout.
//!
//! One checkout is one layout, so the rest run `head_watch.rs`, the part of the script that
//! chooses the paths, in repositories made for each.

use crate::common::git;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[path = "../../head_watch.rs"]
mod head_watch;

fn crate_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Every path the build script told cargo to watch, resolved as cargo resolves it: against the
/// crate root.
fn watched() -> Vec<PathBuf> {
    let output = Path::new(env!("OUT_DIR")).with_file_name("output");
    let text = std::fs::read_to_string(&output)
        .unwrap_or_else(|e| panic!("cargo's record at {} is unreadable: {e}", output.display()));
    let paths: Vec<PathBuf> = text
        .lines()
        .filter_map(|l| l.strip_prefix("cargo:rerun-if-changed="))
        .map(|p| crate_root().join(p))
        .collect();
    assert!(
        !paths.is_empty(),
        "{} names no watched path",
        output.display()
    );
    paths
}

#[test]
fn every_path_the_build_script_watches_exists() {
    let missing: Vec<PathBuf> = watched().into_iter().filter(|p| !p.exists()).collect();
    assert!(
        missing.is_empty(),
        "build.rs watches paths that do not exist, so cargo recompiles this crate on every \
         build: {missing:?}"
    );
}

/// The build under test watched what the tests below hold [`head_watch::watched`] to: that
/// `build.rs` calls it, and names what it returns.
#[test]
fn the_build_script_watches_what_a_commit_moves() {
    let recorded: Vec<PathBuf> = watched()
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    for path in watched_in(crate_root()) {
        // Gone since it was named: cargo runs the script again for that.
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        assert!(
            recorded.contains(&path),
            "build.rs does not watch {}, so the commit `yidam --version` reports can be an old \
             one",
            path.display()
        );
    }
}

/// What `build.rs` would name to cargo, built in `dir`.
fn watched_in(dir: &Path) -> Vec<PathBuf> {
    head_watch::watched(dir, |args| {
        let out = git::raw(dir, args);
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    })
    .iter()
    .map(|p| dir.join(p))
    .collect()
}

/// The newest modification at or under `path`, which is what cargo compares for a watched
/// directory. A path that is gone counts as changed, as it does to cargo.
fn newest(path: &Path) -> SystemTime {
    let Ok(meta) = std::fs::metadata(path) else {
        return SystemTime::now();
    };
    let own = meta.modified().unwrap();
    if !meta.is_dir() {
        return own;
    }
    std::fs::read_dir(path)
        .unwrap()
        .map(|entry| newest(&entry.unwrap().path()))
        .fold(own, SystemTime::max)
}

/// Whether anything `watched` names changes while `act` runs.
fn moves(watched: &[PathBuf], act: impl FnOnce()) -> bool {
    let marker = tempfile::NamedTempFile::new().unwrap();
    let mark = marker.path().metadata().unwrap().modified().unwrap();
    // Longer than the tick a filesystem stamps with.
    std::thread::sleep(Duration::from_millis(50));
    act();
    watched.iter().any(|p| newest(p) > mark)
}

/// Stages a file, commits it and commits again, asking each time what a build beforehand would
/// have watched. `repo` is the root of a work tree.
fn assert_commits_are_followed(layout: &str, repo: &Path) {
    // Below the root, where the crate is, so that git spells its paths relative to here.
    let dir = repo.join("cli");
    std::fs::create_dir_all(&dir).unwrap();
    for round in ["first", "second"] {
        std::fs::write(dir.join(round), round).unwrap();
        let watched = watched_in(&dir);
        for path in &watched {
            assert!(
                path.exists(),
                "{layout}: {} is watched and missing, so every build recompiles",
                path.display()
            );
        }
        assert!(
            !moves(&watched, || git::git(repo, &["add", "-A"])),
            "{layout}: staging moves no commit, and reruns the build script: {watched:?}"
        );
        assert!(
            moves(&watched, || git::git(repo, &["commit", "-q", "-m", round])),
            "{layout}: the {round} commit changed nothing in {watched:?}, so the binary goes \
             on reporting the commit before"
        );
    }
}

/// A repository at `dir` holding one commit.
fn committed(dir: &Path) {
    git::init(dir, "gate@example.com", "gate");
    git::git(dir, &["commit", "-q", "--allow-empty", "-m", "root"]);
}

#[test]
fn a_commit_is_followed_in_a_clone_with_no_commits() {
    let tmp = tempfile::tempdir().unwrap();
    git::init(tmp.path(), "gate@example.com", "gate");
    assert_commits_are_followed("no commits", tmp.path());
}

/// #3082. The reflog is off while the worktree is added and on afterwards, which leaves it with
/// no `logs/HEAD` until something commits there.
#[test]
fn a_commit_is_followed_in_a_worktree_with_no_reflog() {
    let tmp = tempfile::tempdir().unwrap();
    let (repo, tree) = (tmp.path().join("repo"), tmp.path().join("tree"));
    std::fs::create_dir(&repo).unwrap();
    committed(&repo);
    git::git(
        &repo,
        &[
            "-c",
            "core.logAllRefUpdates=false",
            "worktree",
            "add",
            "-q",
            "-b",
            "topic/new",
            "../tree",
        ],
    );
    let log = git::out(&tree, &["rev-parse", "--git-path", "logs/HEAD"]);
    assert!(!tree.join(log).exists(), "the layout under test has a log");
    assert_commits_are_followed("worktree with no reflog", &tree);
}

#[test]
fn a_commit_is_followed_where_no_reflog_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    git::init(tmp.path(), "gate@example.com", "gate");
    git::git(tmp.path(), &["config", "core.logAllRefUpdates", "false"]);
    git::git(tmp.path(), &["commit", "-q", "--allow-empty", "-m", "root"]);
    assert_commits_are_followed("no reflog", tmp.path());
}

/// A packed branch has no file of its own until the next commit writes one.
#[test]
fn a_commit_is_followed_on_a_packed_branch() {
    let tmp = tempfile::tempdir().unwrap();
    committed(tmp.path());
    git::git(tmp.path(), &["config", "core.logAllRefUpdates", "false"]);
    git::git(tmp.path(), &["switch", "-q", "-c", "topic/packed"]);
    git::git(tmp.path(), &["pack-refs", "--all"]);
    assert_commits_are_followed("packed branch", tmp.path());
}

#[test]
fn a_commit_is_followed_on_a_detached_head() {
    let tmp = tempfile::tempdir().unwrap();
    committed(tmp.path());
    git::git(tmp.path(), &["switch", "-q", "--detach"]);
    assert_commits_are_followed("detached", tmp.path());
}

/// `reftable` keeps `HEAD` and `refs/heads` as stubs that no commit writes to.
#[test]
fn a_commit_is_followed_under_reftable() {
    let tmp = tempfile::tempdir().unwrap();
    let (repo, tree) = (tmp.path().join("repo"), tmp.path().join("tree"));
    std::fs::create_dir(&repo).unwrap();
    if !git::succeeded(
        &repo,
        &["init", "-q", "--ref-format=reftable", "-b", "main"],
    ) {
        return; // a git from before the format
    }
    // Not `committed`: it runs `git init` again, and under git 2.56.1 the commit that
    // followed looked for a `files` ref and found the stub at `refs/heads`.
    git::git(&repo, &["config", "user.email", "gate@example.com"]);
    git::git(&repo, &["config", "user.name", "gate"]);
    git::git(&repo, &["config", "gc.auto", "0"]);
    git::git(&repo, &["config", "maintenance.auto", "false"]);
    git::git(&repo, &["commit", "-q", "--allow-empty", "-m", "root"]);
    git::git(&repo, &["worktree", "add", "-q", "-b", "topic", "../tree"]);
    assert_commits_are_followed("reftable", &repo);
    assert_commits_are_followed("reftable worktree", &tree);
}
