//! What a linked worktree on a detached HEAD can do next (#2563).
//!
//! An agent harness makes one checkout per task with `git worktree add --detach`: Codex does so
//! by default, so that several can start from `main` without a branch each. Git lets a branch
//! be checked out in one worktree at a time, and `main` is usually checked out in the one the
//! person is using. So *check out the baseline first*, the advice every refusal here once gave,
//! is a command git refuses. These are the facts the refusals need to name one that works.
//!
//! Nothing here writes, except the probe [`write_blocked`] makes and removes.

use std::path::{Path, PathBuf};

use crate::git::Git;

/// The *other* worktree `branch` is checked out in, if one is.
///
/// `None` where it is checked out here, or nowhere, or git cannot say.
pub(crate) fn holding(root: &Path, branch: &str) -> Option<PathBuf> {
    let lines = Git::new(root)
        .args(["worktree", "list", "--porcelain"])
        .lines()?;
    let wanted = format!("branch refs/heads/{branch}");
    let mut at = None;
    for line in &lines {
        if let Some(path) = line.strip_prefix("worktree ") {
            at = Some(PathBuf::from(path));
        } else if *line == wanted {
            return at.filter(|p| !crate::index_source::same_dir(p, root));
        }
    }
    None
}

/// Where a path `tonpa.toml` gives relative to the repository root is, on this machine.
///
/// `../sibling` means *beside the repository*, and a linked worktree is often made somewhere
/// else: Codex keeps its own under `$CODEX_HOME/worktrees`. So a relative path with nothing at
/// it is read from the main worktree instead, by RFC-0069's rule for the index: this checkout's
/// own answer always wins. With nothing at either, the answer is this checkout's, so a refusal
/// names the path a reader expects.
pub(crate) fn sibling(root: &Path, rel: &str) -> PathBuf {
    let here = root.join(rel);
    if here.exists() || Path::new(rel).is_absolute() {
        return here;
    }
    crate::index_source::main_worktree(root)
        .map(|main| main.join(rel))
        .filter(|there| there.exists())
        .unwrap_or(here)
}

/// The commands that take a detached checkout onto a phase, one per line.
///
/// It names the baseline as an argument and never chooses one: a detached HEAD at `main`'s
/// commit is not `main`, and which branch a phase settles onto is the person's to say.
pub(crate) fn from_detached(root: &Path) -> String {
    let mut out = Vec::new();
    let here = Git::new(root)
        .args([
            "for-each-ref",
            "--points-at=HEAD",
            "--format=%(refname:short)",
            "refs/heads/phase/",
        ])
        .lines()
        .unwrap_or_default();
    for phase in here.iter().filter(|p| !p.is_empty()).take(3) {
        out.push(match holding(root, phase) {
            None => format!("`git switch {phase}` continues {phase}, which stands at this commit."),
            Some(at) => format!(
                "{phase} stands at this commit and is checked out at {}; continue it there.",
                at.display()
            ),
        });
    }
    out.push(
        "`yidam phases` lists the open phases, and `git switch phase/<name>` continues one."
            .to_string(),
    );
    out.push(format!(
        "`yidam phase start <name> --type <type> --from {}` opens a new one.",
        crate::git::base_branch(root).unwrap_or_else(|| "<baseline>".into())
    ));
    out.join("\n  ")
}

/// Whether this process can write the repository's git directory, and what that stops if not.
///
/// A linked worktree's objects and refs are in the main checkout's `.git`, outside the worktree.
/// A sandbox that lets an agent write its worktree alone therefore blocks every commit, and git
/// reports it as a permission error on a path nobody named. Asked by writing one empty file and
/// removing it, because a sandbox's refusal is not in the mode bits.
pub(crate) fn write_blocked(root: &Path) -> Option<String> {
    let dir = Git::new(root)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .try_run()?;
    let dir = PathBuf::from(dir.trim());
    let probe = dir.join(format!("yidam-write-probe-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            None
        }
        Err(e) => Some(format!(
            "this process cannot write {} ({e}), so no commit or branch can be made from here.\n  \
             Reading still works. Allow writes to that directory, or run the same command where \
             they are allowed.",
            dir.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(root: &Path, args: &[&str]) {
        crate::git::fixture::git(root, args);
    }

    /// A repository with one commit on `main`, beside a `sibling/`, and a detached linked
    /// worktree in a directory of its own.
    fn detached() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let main = tmp.path().join("work/corpus");
        let linked = tmp.path().join("codex/a1b2/corpus");
        std::fs::create_dir_all(&main).unwrap();
        std::fs::create_dir_all(tmp.path().join("work/sibling")).unwrap();
        crate::git::fixture::repo(&main, "genesis: x");
        let at = linked.to_str().unwrap();
        git(&main, &["worktree", "add", "-q", "--detach", at]);
        (tmp, main, linked)
    }

    #[test]
    fn holding_names_the_other_worktree_and_never_this_one() {
        let (_tmp, main, linked) = detached();
        let there = holding(&linked, "main").expect("main is checked out in the main worktree");
        assert_eq!(there.canonicalize().unwrap(), main.canonicalize().unwrap());
        assert_eq!(holding(&main, "main"), None);
        assert_eq!(holding(&linked, "nowhere"), None);
    }

    #[test]
    fn a_sibling_path_is_read_beside_the_main_worktree_only_when_it_is_not_beside_this_one() {
        let (_tmp, main, linked) = detached();
        let same = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
        assert!(same(
            &sibling(&linked, "../sibling"),
            &main.join("../sibling")
        ));
        // Nothing at either: this checkout's own spelling.
        assert_eq!(sibling(&linked, "../absent"), linked.join("../absent"));
        // This checkout's own wins.
        std::fs::create_dir_all(linked.join("../sibling")).unwrap();
        assert_eq!(sibling(&linked, "../sibling"), linked.join("../sibling"));
    }

    #[test]
    fn the_advice_names_a_phase_at_this_commit_and_where_it_is_checked_out() {
        let (_tmp, main, linked) = detached();
        assert!(from_detached(&linked).contains("--from main"));
        git(&main, &["branch", "phase/low-flow"]);
        assert!(from_detached(&linked).contains("`git switch phase/low-flow`"));
        git(&main, &["switch", "-q", "phase/low-flow"]);
        let held = from_detached(&linked);
        assert!(held.contains("phase/low-flow stands at this commit and is checked out at"));
        assert!(!held.contains("`git switch phase/low-flow`"), "{held}");
    }

    #[test]
    fn a_writable_git_directory_is_not_blocked_and_keeps_no_probe() {
        let (_tmp, main, linked) = detached();
        assert_eq!(write_blocked(&linked), None);
        let left = std::fs::read_dir(main.join(".git"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("probe")
            })
            .count();
        assert_eq!(left, 0);
    }
}
