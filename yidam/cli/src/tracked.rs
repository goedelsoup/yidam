//! What git tracks at a root, as a reader asks it.
//!
//! Below the command layer (#1635). [`crate::coupling`] lists the tracked set to find what cites
//! a file, and it is not a command. The copies in `cmd::tracked` read the same list, so a file
//! one of them sees is a file the other sees.

use anyhow::Result;
use std::path::Path;

/// Every path git tracks at `root`, repository-relative. **Empty is an answer.**
///
/// The reading half, with no verdict attached. A repository that tracks nothing is a
/// repository that tracks nothing: for a copy that is a refusal, and
/// [`paths`](crate::cmd::tracked::paths) states it — but for a reader asking which files
/// exist, it is simply the empty set, and borrowing a
/// refusal written for the copy would hand that reader a message about the template it was
/// never asking about.
///
/// Measured: `yidam regen --check` against an initialised-but-uncommitted derived repository
/// printed *"cannot read the template … Run this from a git checkout of yidam"*, the one
/// sentence that is untrue of where it was run.
pub(crate) fn list(root: &Path) -> Result<Vec<String>> {
    // Through [`crate::git::Git`], which is the only production code that spawns git
    // (#929). It owns `-C`, strips an inherited `GIT_DIR` that would otherwise redirect
    // this read past the directory named here, and pins the config — all three of which
    // this function would have had to re-decide.
    let out = crate::git::Git::new(root)
        .args(["ls-files", "-z", "--full-name"])
        .output()?;

    if !out.status.success() {
        return Ok(Vec::new());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}
