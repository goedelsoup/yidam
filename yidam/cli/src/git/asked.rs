//! Whether a git call that failed is a failure to report, or a question with nothing behind it.
//!
//! Below the command layer (#1635), because `lint`'s checks and [`crate::kuten`] ask it alike
//! (#3175).

use std::path::Path;

use anyhow::{Error, Result};

use super::{names_commit, with_remedy, Git};

/// Why a check could not read what it asks about, on one line, or `None` where there was nothing
/// to ask about.
///
/// Outside a repository, and in one with no commit yet, git fails at everything and every
/// record is a draft. That is not a failure to report. It is asked only once a call has failed,
/// so a repository git reads pays nothing for it.
pub(crate) fn reason(root: &Path, why: &Error) -> Option<String> {
    let why = match has_history(root) {
        // Its own reason and not `why`: git says of `HEAD` there that it names nothing.
        Ok(false) => broken_checked_out_branch(root)?.to_string(),
        Ok(true) | Err(_) => format!("{why:#}"),
    };
    Some(crate::yaml_text::one_line(&why))
}

/// What a call read, for a caller that has nowhere but an error to say why it could not.
///
/// Where there was nothing to ask about the answer is the empty one, as [`reason`] has it.
pub(crate) fn asked<T: Default>(root: &Path, read: Result<T>) -> Result<T> {
    read.or_else(|why| match reason(root, &why) {
        Some(why) => Err(anyhow::anyhow!(why)),
        None => Ok(T::default()),
    })
}

/// Whether there is a history to ask about: a repository whose `HEAD` names a commit.
///
/// A repository git refuses to open is an error and not one with no history. A checkout another
/// user owns is that (`detected dubious ownership`), which a job in a container meets.
fn has_history(root: &Path) -> Result<bool> {
    match names_commit(root, "HEAD") {
        // Only where git looked and found no repository. A `.git` file that points at one which
        // is gone says `not a git repository: <path>`, and that is a failure.
        Err(why) if why.to_string().contains("not a git repository (or any") => Ok(false),
        said => said,
    }
}

/// What git says of the checked-out branch where it cannot read its ref, and how to clear it.
///
/// `rev-parse --quiet` exits 1 for that branch and for one with no commit yet, so
/// [`has_history`] cannot tell them apart. `for-each-ref` can: it warns of the first and lists
/// nothing for the second. The branch is read from the `HEAD` file, because `symbolic-ref` and
/// `rev-parse --symbolic-full-name` both fail on a `HEAD` that names a broken one.
fn broken_checked_out_branch(root: &Path) -> Option<Error> {
    let at = Git::new(root)
        .args(["rev-parse", "--git-path", "HEAD"])
        .lines()?;
    let head = std::fs::read_to_string(root.join(at.first()?)).ok()?;
    let branch = head.strip_prefix("ref: ")?.trim_end();
    let out = Git::new(root)
        .args(["for-each-ref", "--format=%(refname)", branch])
        .output()
        .ok()?;
    let heard = String::from_utf8_lossy(&out.stderr);
    let broken = heard
        .lines()
        .find(|line| line.ends_with(&format!(" {branch}")))?;
    // Deleting the file alone would leave the branch with no commit at all.
    Some(anyhow::anyhow!(
        "`git for-each-ref` failed: {}. It is the branch checked out here, so then put it back: \
         `git update-ref {branch} <commit>`",
        with_remedy(broken.trim())
    ))
}
