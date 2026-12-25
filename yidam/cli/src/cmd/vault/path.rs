//! `yidam vault path`: say where the cache holds an artifact, or fail if it does not.
//!
//! The entry function, its plan, the cache lookup, the outcome and the renderer, with their tests.

use std::path::PathBuf;

use anyhow::Result;

use super::cache;
use crate::vault::{Cache, ContentHash};

pub(super) fn path_of(sha256: &str) -> Result<()> {
    let plan = plan_path(sha256)?;
    let cache = cache()?;
    let outcome = locate_path(&plan, &cache);
    render_path(&outcome);
    path_verdict(&outcome)
}

// ── path: decide, then ask, then say (#1643) ─────────────────────────────────
//
// The same three steps as a get that never fetches. A **plan** says which artifact is asked
// for; it reads nothing. A **locate** is the only code in this path that asks the cache, and
// it says whether the cache holds the artifact, and where, as a value. **Rendering** prints the
// path when it is held; when it is not, the verdict is the error.

/// What a `vault path` asks for, settled from its argument before the cache is resolved.
struct PathPlan {
    hash: ContentHash,
}

/// Refuse a digest that does not parse.
fn plan_path(sha256: &str) -> Result<PathPlan> {
    Ok(PathPlan {
        hash: ContentHash::parse(sha256)?,
    })
}

/// What the cache said.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PathOutcome {
    /// The cache holds it: the cache's own path for the artifact.
    Held { at: PathBuf },
    /// It does not: the digest and the cache that was asked.
    Absent { hash: ContentHash, root: PathBuf },
}

/// Ask the cache whether it holds the artifact.
fn locate_path(plan: &PathPlan, cache: &Cache) -> PathOutcome {
    if cache.contains(&plan.hash) {
        PathOutcome::Held {
            at: cache.path_of(&plan.hash),
        }
    } else {
        PathOutcome::Absent {
            hash: plan.hash.clone(),
            root: cache.root().to_path_buf(),
        }
    }
}

/// The line `path` prints on stdout, without its newline: the cached file's path, and nothing
/// when the cache lacks it.
fn path_stdout_text(outcome: &PathOutcome) -> Option<String> {
    match outcome {
        PathOutcome::Held { at } => Some(at.display().to_string()),
        PathOutcome::Absent { .. } => None,
    }
}

/// Print the path on stdout, so `yidam vault path $h` can be read by a script.
fn render_path(outcome: &PathOutcome) {
    if let Some(text) = path_stdout_text(outcome) {
        println!("{text}");
    }
}

/// The run's verdict: success when held, else an error rather than an empty line, so
/// `yidam vault path $h || fetch` works. Not held is an answer, so it exits 1 and not 2.
fn path_verdict(outcome: &PathOutcome) -> Result<()> {
    match outcome {
        PathOutcome::Held { .. } => Ok(()),
        PathOutcome::Absent { hash, root } => Err(crate::report::GateFailed::saying(format!(
            "{hash} is not in the local cache at {}",
            root.display()
        ))
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::put::tests::put_outcome;

    #[test]
    fn a_path_plan_refuses_a_digest_that_does_not_parse() {
        let refused = |s: &str| plan_path(s).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            refused("abc"),
            "not a sha256: expected 64 hex characters, got 3 in \"abc\""
        );
        assert_eq!(
            plan_path(&format!(" {}\n", "a".repeat(64)))
                .unwrap()
                .hash
                .as_str(),
            "a".repeat(64)
        );
    }

    #[test]
    fn a_path_says_held_with_the_caches_own_path_and_absent_with_an_error_naming_the_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, put) = put_outcome(tmp.path(), b"held bytes");

        let held = locate_path(&plan_path(put.hash.as_str()).unwrap(), &cache);
        let at = cache.path_of(&put.hash);
        assert_eq!(held, PathOutcome::Held { at: at.clone() });
        assert_eq!(path_stdout_text(&held), Some(at.display().to_string()));
        path_verdict(&held).unwrap();

        let other = "b".repeat(64);
        let absent = locate_path(&plan_path(&other).unwrap(), &cache);
        assert_eq!(path_stdout_text(&absent), None);
        assert_eq!(
            path_verdict(&absent).unwrap_err().to_string(),
            format!(
                "{other} is not in the local cache at {}",
                cache.root().display()
            )
        );
    }
}
