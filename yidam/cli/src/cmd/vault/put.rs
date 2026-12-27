//! `yidam vault put`: hash one file and keep it in the machine-wide cache.
//!
//! The entry function, its plan, the store step, the outcome and the renderer, with their tests.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::{cache, human_size};
use crate::vault::{Cache, ContentHash};

pub(super) fn put(path: &Path) -> Result<()> {
    let plan = plan_put(path)?;
    let cache = cache()?;
    let outcome = store_put(&plan, &cache)?;
    render_put(&outcome);
    Ok(())
}

// ── put: decide, then store, then say (#1643) ────────────────────────────────
//
// The same three steps as a get, for one artifact. A **plan** says which file is taken in; it
// reads only whether the path is a file. A **store** is the only code in this path that hashes
// the file or writes the cache, and it says what it did as a value. **Rendering** prints that
// value: the line a person reads on stderr, and the digest alone on stdout.

/// What a `vault put` takes in, settled from its argument before the cache is resolved.
struct PutPlan<'a> {
    path: &'a Path,
}

/// Refuse a path that is not a file.
fn plan_put(path: &Path) -> Result<PutPlan<'_>> {
    if !path.is_file() {
        bail!("{} is not a file", path.display());
    }
    Ok(PutPlan { path })
}

/// What a `vault put` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PutOutcome {
    /// The file that was taken in, as the person named it.
    path: PathBuf,
    /// What its bytes hash to: the name the cache files them under.
    pub(super) hash: ContentHash,
    /// The source file's size, read after the cache write; none when it could no longer be read.
    size: Option<u64>,
}

/// Hash the file and keep it in the cache. The size is read after the write, so a source that
/// vanished meanwhile says "unknown size".
fn store_put(plan: &PutPlan<'_>, cache: &Cache) -> Result<PutOutcome> {
    let hash = ContentHash::of_file(plan.path)
        .with_context(|| format!("hashing {}", plan.path.display()))?;
    cache.put_file(plan.path, &hash)?;
    let size = std::fs::metadata(plan.path).ok().map(|m| m.len());
    Ok(PutOutcome {
        path: plan.path.to_path_buf(),
        hash,
        size,
    })
}

/// The line a person reads, without its newline.
fn put_stderr_text(outcome: &PutOutcome) -> String {
    let size = outcome
        .size
        .map_or_else(|| "unknown size".to_string(), human_size);
    format!("cached {} ({size})", outcome.path.display())
}

/// The digest alone, without its newline, so `yidam vault put x | …` is usable.
fn put_stdout_text(outcome: &PutOutcome) -> String {
    outcome.hash.to_string()
}

/// Print the outcome: everything a person wants to read to stderr, the digest alone to stdout.
fn render_put(outcome: &PutOutcome) {
    crate::stderr::log_line!("{}", put_stderr_text(outcome));
    println!("{}", put_stdout_text(outcome));
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    // ── put and path (#1643) ─────────────────────────────────────────────────

    pub(in crate::cmd::vault) fn put_outcome(tmp: &Path, bytes: &[u8]) -> (Cache, PutOutcome) {
        let src = tmp.join("report.pdf");
        std::fs::write(&src, bytes).unwrap();
        let cache = Cache::at(tmp.join("cache"));
        let plan = plan_put(&src).unwrap();
        let outcome = store_put(&plan, &cache).unwrap();
        (cache, outcome)
    }

    #[test]
    fn a_put_plan_refuses_a_directory_and_a_missing_path_with_the_same_words() {
        let tmp = tempfile::TempDir::new().unwrap();
        let refused = |p: &Path| plan_put(p).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            refused(tmp.path()),
            format!("{} is not a file", tmp.path().display())
        );
        let missing = tmp.path().join("nope");
        assert_eq!(
            refused(&missing),
            format!("{} is not a file", missing.display())
        );
        let file = tmp.path().join("f");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(plan_put(&file).unwrap().path, file.as_path());
    }

    #[test]
    fn a_put_caches_the_bytes_under_their_digest_and_says_the_digest_and_size() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, outcome) = put_outcome(tmp.path(), &[7u8; 2048]);
        let want = ContentHash::of_file(&tmp.path().join("report.pdf")).unwrap();
        assert_eq!(outcome.hash, want);
        assert_eq!(outcome.size, Some(2048));
        assert!(cache.contains(&want));
        assert_eq!(
            std::fs::read(cache.path_of(&want)).unwrap(),
            vec![7u8; 2048]
        );
    }

    #[test]
    fn a_second_put_of_the_same_bytes_is_the_same_outcome() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, first) = put_outcome(tmp.path(), b"same bytes");
        let plan = plan_put(&first.path).unwrap();
        let second = store_put(&plan, &cache).unwrap();
        assert_eq!(first, second);
        assert_eq!(cache.entries().unwrap(), vec![first.hash.clone()]);
    }

    #[test]
    fn the_two_put_lines_are_the_cached_line_and_the_digest_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (_, outcome) = put_outcome(tmp.path(), &[0u8; 2048]);
        let path = tmp.path().join("report.pdf");
        assert_eq!(
            put_stderr_text(&outcome),
            format!("cached {} (2.0 KiB)", path.display())
        );
        assert_eq!(put_stdout_text(&outcome), outcome.hash.to_string());
        assert_eq!(put_stdout_text(&outcome).len(), 64);
        let gone = PutOutcome {
            size: None,
            ..outcome
        };
        assert_eq!(
            put_stderr_text(&gone),
            format!("cached {} (unknown size)", path.display())
        );
    }
}
