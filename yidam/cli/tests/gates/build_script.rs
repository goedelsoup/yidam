//! What `build.rs` asks cargo to watch.
//!
//! Cargo reads a watched path that does not exist as one that changed, so naming a missing file
//! is a full recompile on every build, with nothing printed to say why. `build.rs` named
//! `../../.git/HEAD`, which is missing in every git worktree, where `.git` is a file.
//!
//! These read what the script printed for the build under test, which cargo keeps beside
//! `OUT_DIR`, rather than its source: whether a path exists depends on the checkout.

use crate::common::git;
use std::path::{Path, PathBuf};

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

/// `HEAD` alone is not enough: it holds a branch's name, so a commit on that branch leaves it
/// alone and the binary goes on reporting the commit before.
#[test]
fn the_build_script_watches_what_a_commit_moves() {
    if !git::succeeded(crate_root(), &["rev-parse", "--git-dir"]) {
        return; // a tarball has no commit to follow
    }
    let watched: Vec<PathBuf> = watched()
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    for file in ["HEAD", "logs/HEAD"] {
        let path = crate_root().join(git::out(crate_root(), &["rev-parse", "--git-path", file]));
        // A clone can be set to keep no log.
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        assert!(
            watched.contains(&path),
            "build.rs does not watch {}, so the commit `yidam --version` reports can be an old \
             one",
            path.display()
        );
    }
}
