//! The paths whose change means `HEAD` may name another commit.
//!
//! A file of its own so `build.rs` and `tests/gates/build_script.rs` run the same code: the gate
//! can then make repositories of the layouts that matter, commit in them, and look.

use std::path::Path;

/// Every path returned exists, because cargo reads a watched path that is missing as changed.
///
/// `HEAD` holds a branch's name, and a commit on that branch leaves it alone, so the branch's
/// ref is watched beside it. Not `HEAD`'s reflog: a worktree added with no reflog has none until
/// something commits there (#3082), so did a clone with no commits, and one can be set never to
/// keep it.
///
/// `git` runs git in `dir` and hands back its trimmed stdout, or `None` where it failed. Paths
/// come back as git spells them, relative to `dir` or absolute.
pub fn watched(dir: &Path, git: impl Fn(&[&str]) -> Option<String>) -> Vec<String> {
    // Git is asked where the files are because `.git` is a file in a worktree, and names a
    // directory elsewhere.
    let at = |name: &str| git(&["rev-parse", "--git-path", name]);
    let Some(head) = at("HEAD").filter(|p| dir.join(p).is_file()) else {
        return Vec::new(); // a tarball has no commit to follow
    };
    let mut paths = vec![head];

    if git(&["rev-parse", "--show-ref-format"]).as_deref() == Some("reftable") {
        // Both `HEAD` and `refs/heads` are stubs here. A worktree's own refs are in its git
        // directory and the branches are in the shared one.
        for root in ["--git-dir", "--git-common-dir"] {
            let tables = git(&["rev-parse", root]).map(|r| format!("{r}/reftable"));
            paths.extend(tables.filter(|p| dir.join(p).is_dir()));
        }
        paths.dedup();
    } else if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        // A packed or unborn branch has no file until a commit writes one, so what is watched
        // is the nearest directory that file would appear under. A detached `HEAD` has no
        // branch, and a commit rewrites `HEAD` itself.
        let nearest = at(&branch).and_then(|file| {
            Path::new(&file)
                .ancestors()
                .find(|p| dir.join(p).exists())
                .and_then(|p| p.to_str().map(str::to_string))
        });
        paths.extend(nearest);
    }
    paths
}
