//! `yidam vault verify`: re-hash every cached artifact and report any that is not what its name claims.
//!
//! The entry function, its plan, the check, the outcome and the renderers, with their tests.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::{cache, Log, SelectArgs};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash, Verdict};

/// With no selection, the whole cache, and no repository is read. With one, only the cached
/// artifacts it chooses (#2399): digests alone are checked against the cache, and anything
/// else is resolved against the catalog, which needs a repository.
pub(super) fn verify(at: Option<&Path>, select: &SelectArgs) -> Result<()> {
    let cache = cache()?;
    let plan = match wanted(at, select, &cache)? {
        None => plan_verify(&cache)?,
        Some(wanted) => plan_verify_selected(&cache, &wanted)?,
    };
    if plan.selected.is_none()
        && plan.entries.is_empty()
        && plan.misplaced.is_empty()
        && plan.misnamed.is_empty()
    {
        println!("{}", verify_nothing(&cache));
        return Ok(());
    }
    let outcome = check_verify(&plan, &mut render_verify_step);
    // A cache that cannot be read ends the command where it happened, with the warnings
    // already said and no count under them.
    if let Some(e) = outcome.stopped {
        return Err(e);
    }
    print!("{}", verify_summary(&plan, &outcome));
    outcome.verdict()
}

/// The digests a selection asks `verify` about, or `None` for the whole cache.
///
/// A digest typed as a target must be cached: there is nothing else for `verify` to look in,
/// and a typo must not pass as a check of nothing. An artifact chosen through the catalog may
/// simply not be fetched yet, and is counted rather than refused.
fn wanted(
    at: Option<&Path>,
    select: &SelectArgs,
    cache: &Cache,
) -> Result<Option<Vec<ContentHash>>> {
    if !select.is_given() {
        return Ok(None);
    }
    if let Some(digests) = select.digests_only()? {
        if let Some(absent) = digests.iter().find(|h| !cache.contains(h)) {
            bail!(
                "the cache holds no {absent}, so there is nothing to verify.\n  \
                 `yidam vault get {absent}` fetches it from a vault that holds it."
            );
        }
        return Ok(Some(digests));
    }
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let chosen = select
        .selection(&root, None)?
        .apply(vault::named_artifacts(&root))?;
    Ok(Some(chosen.into_iter().map(|a| a.hash).collect()))
}

// ── verify: list, then re-hash, then say (#1643) ─────────────────────────────
//
// The same three steps as a gc. A **plan** lists the cache; it hashes nothing. A **check** is
// the only code in this path that reads an artifact's bytes, and it says what it found for
// each as a value, handed on as each is re-hashed, and returns the error that stopped it, if
// one did. **Rendering** prints a warning for each artifact that went missing as the check
// meets it, then the count, then each artifact that is not what its name claims.

/// What a `vault verify` re-hashes, settled before any artifact is read.
struct VerifyPlan<'a> {
    cache: &'a Cache,
    /// Every artifact the cache holds, in the cache's own order.
    entries: Vec<ContentHash>,
    /// Every file named for a digest but filed under another shard (#1898): not an artifact,
    /// so neither counted nor hashed, and named in a line of its own.
    misplaced: Vec<PathBuf>,
    /// Every file whose name parses as a digest without being exactly one, such as one with a
    /// trailing space (#1928): not an artifact either, and named the same way.
    misnamed: Vec<PathBuf>,
    /// With a selection, how many distinct artifacts it chose; `None` for the whole cache.
    /// Those the cache lacks are this less `entries`.
    selected: Option<usize>,
}

/// List the cache. Reads no artifact's bytes.
fn plan_verify(cache: &Cache) -> Result<VerifyPlan<'_>> {
    Ok(VerifyPlan {
        cache,
        entries: cache.entries()?,
        misplaced: cache.misplaced()?,
        misnamed: cache.misnamed()?,
        selected: None,
    })
}

/// List the cached artifacts among `wanted`, in the cache's order. A misplaced or misnamed
/// file is no artifact anybody selected, so a narrowed run leaves those to the whole one.
fn plan_verify_selected<'a>(cache: &'a Cache, wanted: &[ContentHash]) -> Result<VerifyPlan<'a>> {
    let wanted: std::collections::BTreeSet<&ContentHash> = wanted.iter().collect();
    Ok(VerifyPlan {
        cache,
        entries: cache
            .entries()?
            .into_iter()
            .filter(|h| wanted.contains(h))
            .collect(),
        misplaced: Vec::new(),
        misnamed: Vec::new(),
        selected: Some(wanted.len()),
    })
}

/// What one cached artifact turned out to be, in the order the check met it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum VerifyStep {
    /// Its bytes hash to the name it is filed under.
    Intact(ContentHash),
    /// They do not: the name it is filed under, and what its bytes hash to.
    Corrupt {
        expected: ContentHash,
        found: ContentHash,
    },
    /// Listed a moment ago and gone now. Rare, and not a corpus problem — reported as what it
    /// is rather than folded into corruption, which means something much worse.
    Vanished(ContentHash),
}

/// What a `vault verify` found.
#[derive(Debug, Default)]
struct VerifyOutcome {
    steps: Vec<VerifyStep>,
    /// The error that ended the check early, if one did.
    stopped: Option<anyhow::Error>,
}

impl VerifyOutcome {
    /// Each artifact that is not what its name claims, with what its bytes hash to.
    fn corrupt(&self) -> Vec<(&ContentHash, &ContentHash)> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                VerifyStep::Corrupt { expected, found } => Some((expected, found)),
                _ => None,
            })
            .collect()
    }

    /// An error naming how many cached artifacts do not match their name.
    fn verdict(&self) -> Result<()> {
        let corrupt = self.corrupt().len();
        if corrupt > 0 {
            return Err(crate::report::GateFailed::saying(corrupt_verdict(corrupt)).into());
        }
        Ok(())
    }
}

/// Re-hash every artifact the plan lists, in order. A failure to read one ends the check where
/// it happened: what was found before it comes back with the error, and nothing after it is
/// read.
fn check_verify(plan: &VerifyPlan<'_>, emit: &mut dyn FnMut(&VerifyStep)) -> VerifyOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for hash in &plan.entries {
            log.push(match plan.cache.verify(hash)? {
                Verdict::Intact => VerifyStep::Intact(hash.clone()),
                Verdict::Corrupt { found } => VerifyStep::Corrupt {
                    expected: hash.clone(),
                    found,
                },
                Verdict::Absent => VerifyStep::Vanished(hash.clone()),
            });
        }
        Ok(())
    })();
    VerifyOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// The line a step says on stderr the moment it is found, without its newline: the warning
/// for an artifact that went missing, and nothing for the others.
fn verify_step_text(step: &VerifyStep) -> Option<String> {
    match step {
        VerifyStep::Vanished(hash) => {
            Some(format!("warning: {hash} disappeared while being verified"))
        }
        VerifyStep::Intact(_) | VerifyStep::Corrupt { .. } => None,
    }
}

fn render_verify_step(step: &VerifyStep) {
    if let Some(text) = verify_step_text(step) {
        crate::stderr::log_line!("{text}");
    }
}

/// The line for a cache that holds nothing, without its newline.
fn verify_nothing(cache: &Cache) -> String {
    format!("Nothing cached at {}.", cache.root().display())
}

/// The lines after the check, every newline included: how many artifacts the cache holds, and
/// either that all are intact or each one that is not, with what its bytes hash to; then each
/// misplaced file (#1898), then each misnamed one (#1928), whether or not the artifacts are
/// intact.
fn verify_summary(plan: &VerifyPlan<'_>, outcome: &VerifyOutcome) -> String {
    let mut out = String::new();
    let n = plan.entries.len();
    let _ = writeln!(
        out,
        "{n} artifact{} at {}",
        if n == 1 { "" } else { "s" },
        plan.cache.root().display()
    );
    if let Some(uncached) = plan
        .selected
        .map(|s| s.saturating_sub(n))
        .filter(|u| *u > 0)
    {
        let _ = writeln!(
            out,
            "{uncached} selected not cached (`yidam vault pull` fetches them)"
        );
    }
    let corrupt = outcome.corrupt();
    if corrupt.is_empty() {
        // Over no artifacts there is nothing to call intact.
        if n > 0 {
            let _ = writeln!(out, "All intact.");
        }
    } else {
        let _ = writeln!(out);
        for (expected, found) in corrupt {
            let _ = writeln!(out, "corrupt  {expected}");
            let _ = writeln!(out, "         hashes to {found}");
        }
    }
    if !plan.misplaced.is_empty() || !plan.misnamed.is_empty() {
        let _ = writeln!(out);
        for path in &plan.misplaced {
            let _ = writeln!(out, "{}", misplaced_line(plan.cache, path));
        }
        for path in &plan.misnamed {
            let _ = writeln!(out, "{}", misnamed_line(plan.cache, path));
        }
    }
    out
}

/// The line for a file whose name parses as a digest without being exactly one, naming it
/// relative to the cache, without its newline. Quoted, because what is wrong with the name is
/// whitespace a bare name would hide, and a newline in it would break the line (#1928).
fn misnamed_line(cache: &Cache, path: &Path) -> String {
    format!(
        "misnamed   {:?}: not named exactly for a digest, so not counted as an artifact",
        crate::paths::rel_to(cache.root(), path)
    )
}

/// The line for a file named for a digest but filed under another shard, naming it relative to
/// the cache, without its newline.
fn misplaced_line(cache: &Cache, path: &Path) -> String {
    format!(
        "misplaced  {}: not filed under its own shard, so not counted as an artifact",
        crate::paths::rel_to(cache.root(), path)
    )
}

/// The sentence `verify` ends a failing run with, agreeing with how many artifacts are corrupt.
pub(super) fn corrupt_verdict(corrupt: usize) -> String {
    if corrupt == 1 {
        "1 cached artifact does not match the name it is filed under. `yidam vault pull \
         --verify` fetches a fresh copy if the corpus names it and a vault holds it; `yidam \
         vault gc --damaged --yes` deletes it otherwise. The digest in the corpus is what is \
         authoritative."
            .to_string()
    } else {
        format!(
            "{corrupt} cached artifacts do not match the name they are filed under. `yidam \
             vault pull --verify` fetches a fresh copy of each the corpus names and a vault \
             holds; `yidam vault gc --damaged --yes` deletes the rest. The digest in the \
             corpus is what is authoritative."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verify_says_one_corrupt_artifact_does_not_match_and_two_do_not() {
        assert_eq!(
            corrupt_verdict(1),
            "1 cached artifact does not match the name it is filed under. `yidam vault pull \
             --verify` fetches a fresh copy if the corpus names it and a vault holds it; \
             `yidam vault gc --damaged --yes` deletes it otherwise. The digest in the corpus \
             is what is authoritative."
        );
        assert_eq!(
            corrupt_verdict(2),
            "2 cached artifacts do not match the name they are filed under. `yidam vault pull \
             --verify` fetches a fresh copy of each the corpus names and a vault holds; `yidam \
             vault gc --damaged --yes` deletes the rest. The digest in the corpus is what is \
             authoritative."
        );
    }

    // ── verify against a real cache directory (#1643) ────────────────────────

    /// What a verify check did: every step it handed on, and the error that stopped it.
    fn run_verify(plan: &VerifyPlan<'_>) -> VerifyOutcome {
        let mut emitted = Vec::new();
        let outcome = check_verify(plan, &mut |s: &VerifyStep| emitted.push(s.clone()));
        assert_eq!(
            emitted, outcome.steps,
            "each step is handed on as it is taken"
        );
        outcome
    }

    /// File `body` in `cache` under its own digest.
    fn cache_bytes(cache: &Cache, tmp: &Path, body: &[u8]) -> ContentHash {
        let hash = ContentHash::of_bytes(body);
        let src = tmp.join(format!("{}.src", &hash.as_str()[..8]));
        std::fs::write(&src, body).unwrap();
        cache.put_file(&src, &hash).unwrap();
        hash
    }

    /// Three digests in the cache's order, each filed under its own bytes.
    fn three_cached(cache: &Cache, tmp: &Path) -> [ContentHash; 3] {
        let mut hashes =
            [b"first".as_slice(), b"second", b"third"].map(|body| cache_bytes(cache, tmp, body));
        hashes.sort();
        hashes
    }

    #[test]
    fn a_verify_plan_lists_every_cached_artifact_in_the_cache_s_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        assert_eq!(plan_verify(&cache).unwrap().entries, Vec::new());

        let [x, y, z] = three_cached(&cache, tmp.path());
        // A rotted artifact is still listed: the plan reads no bytes.
        std::fs::write(cache.path_of(&y), b"rotted").unwrap();
        assert_eq!(plan_verify(&cache).unwrap().entries, [x, y, z]);
    }

    /// A narrowed plan keeps the cache's order, leaves the misplaced and misnamed files to a
    /// whole run, and counts what it chose that the cache lacks (#2399).
    #[test]
    fn a_selected_verify_plan_lists_only_what_was_chosen_and_counts_what_is_not_cached() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, _y, z] = three_cached(&cache, tmp.path());
        let uncached = ContentHash::of_bytes(b"never fetched");

        let plan =
            plan_verify_selected(&cache, &[z.clone(), uncached, x.clone(), z.clone()]).unwrap();
        assert_eq!(plan.entries, [x, z]);
        assert_eq!(
            plan.selected,
            Some(3),
            "a digest chosen twice is one artifact"
        );
        assert!(plan.misplaced.is_empty() && plan.misnamed.is_empty());

        let outcome = run_verify(&plan);
        let said = verify_summary(&plan, &outcome);
        assert!(
            said.contains("1 selected not cached (`yidam vault pull` fetches them)"),
            "{said}"
        );
        assert!(said.contains("All intact."), "{said}");
    }

    #[test]
    fn a_verify_check_says_what_each_artifact_is_in_the_order_it_meets_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, z] = three_cached(&cache, tmp.path());
        let plan = plan_verify(&cache).unwrap();
        // After the listing: `x` goes missing and `z` rots.
        std::fs::remove_file(cache.path_of(&x)).unwrap();
        std::fs::write(cache.path_of(&z), b"rotted").unwrap();

        let outcome = run_verify(&plan);
        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            outcome.steps,
            [
                VerifyStep::Vanished(x.clone()),
                VerifyStep::Intact(y),
                VerifyStep::Corrupt {
                    expected: z.clone(),
                    found: ContentHash::of_bytes(b"rotted"),
                },
            ]
        );
        let said: Vec<_> = outcome.steps.iter().filter_map(verify_step_text).collect();
        assert_eq!(
            said,
            [format!("warning: {x} disappeared while being verified")]
        );
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "1 cached artifact does not match the name it is filed under. `yidam vault pull \
             --verify` fetches a fresh copy if the corpus names it and a vault holds it; \
             `yidam vault gc --damaged --yes` deletes it otherwise. The digest in the corpus \
             is what is authoritative."
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_verify_that_cannot_read_an_artifact_stops_there_with_what_it_found_before() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, z] = three_cached(&cache, tmp.path());
        std::fs::write(cache.path_of(&z), b"rotted").unwrap();
        let locked = cache.path_of(&y);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&locked).is_ok() {
            // Running as a user no permission stops; there is nothing to hold here.
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }

        let outcome = run_verify(&plan_verify(&cache).unwrap());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(outcome.steps, [VerifyStep::Intact(x)]);
        assert_eq!(
            outcome.stopped.map(|e| e.to_string()),
            Some(format!("opening {} to hash", locked.display()))
        );
    }

    #[test]
    fn a_verify_summary_counts_every_listed_artifact_and_says_all_are_intact() {
        let cache = Cache::at("/var/cache/yidam");
        let [x, y, z] = [b"x".as_slice(), b"y", b"z"].map(ContentHash::of_bytes);
        let one = VerifyPlan {
            cache: &cache,
            entries: vec![x.clone()],
            misplaced: vec![],
            misnamed: vec![],
            selected: None,
        };
        let intact = VerifyOutcome {
            steps: vec![VerifyStep::Intact(x.clone())],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&one, &intact),
            "1 artifact at /var/cache/yidam\nAll intact.\n"
        );
        assert!(intact.verdict().is_ok());

        // One that went missing is still counted, and is not corruption.
        let three = VerifyPlan {
            cache: &cache,
            entries: vec![x.clone(), y.clone(), z.clone()],
            misplaced: vec![],
            misnamed: vec![],
            selected: None,
        };
        let vanished = VerifyOutcome {
            steps: vec![
                VerifyStep::Intact(x),
                VerifyStep::Vanished(y),
                VerifyStep::Intact(z),
            ],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&three, &vanished),
            "3 artifacts at /var/cache/yidam\nAll intact.\n"
        );
        assert!(vanished.verdict().is_ok());
    }

    #[test]
    fn a_verify_summary_names_each_corrupt_artifact_and_what_it_hashes_to() {
        let cache = Cache::at("/var/cache/yidam");
        let [w, x, y, z] = [b"w".as_slice(), b"x", b"y", b"z"].map(ContentHash::of_bytes);
        let plan = VerifyPlan {
            cache: &cache,
            entries: vec![w.clone(), x.clone(), y.clone()],
            misplaced: vec![],
            misnamed: vec![],
            selected: None,
        };
        let outcome = VerifyOutcome {
            steps: vec![
                VerifyStep::Corrupt {
                    expected: w.clone(),
                    found: z.clone(),
                },
                VerifyStep::Intact(x.clone()),
                VerifyStep::Corrupt {
                    expected: y.clone(),
                    found: x.clone(),
                },
            ],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!(
                "3 artifacts at /var/cache/yidam\n\
                 \n\
                 corrupt  {w}\n\
                 \x20        hashes to {z}\n\
                 corrupt  {y}\n\
                 \x20        hashes to {x}\n"
            )
        );
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "2 cached artifacts do not match the name they are filed under. `yidam vault pull \
             --verify` fetches a fresh copy of each the corpus names and a vault holds; `yidam \
             vault gc --damaged --yes` deletes the rest. The digest in the corpus is what is \
             authoritative."
        );
    }

    #[test]
    fn verify_says_a_missing_artifact_on_stderr_and_an_empty_cache_on_stdout() {
        let x = ContentHash::of_bytes(b"x");
        assert_eq!(
            verify_step_text(&VerifyStep::Vanished(x.clone())),
            Some(format!("warning: {x} disappeared while being verified"))
        );
        assert_eq!(verify_step_text(&VerifyStep::Intact(x.clone())), None);
        assert_eq!(
            verify_step_text(&VerifyStep::Corrupt {
                expected: x.clone(),
                found: x,
            }),
            None
        );
        assert_eq!(
            verify_nothing(&Cache::at("/var/cache/yidam")),
            "Nothing cached at /var/cache/yidam."
        );
    }

    /// Write `bytes` at `sha256/<a shard not its own>/<hash>`, and return that path relative to
    /// the cache.
    fn misfile(cache: &Cache, hash: &ContentHash, bytes: &[u8]) -> String {
        let shard = if hash.shard() == "00" { "01" } else { "00" };
        let rel = format!("sha256/{shard}/{hash}");
        let at = cache.root().join(&rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, bytes).unwrap();
        rel
    }

    /// **A misfiled digest is not an artifact (#1898).** It is neither counted nor hashed nor
    /// said to have disappeared; it is named in a line of its own, under the verdict on the
    /// artifacts, whether that verdict is intact or not, and it does not decide the exit.
    #[test]
    fn a_verify_names_a_misfiled_digest_on_its_own_line_and_counts_only_artifacts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let x = cache_bytes(&cache, tmp.path(), b"filed once, correctly");
        // The same digest again under another shard, and a second digest only there, rotted.
        let again = misfile(&cache, &x, b"filed once, correctly");
        let lone = ContentHash::of_bytes(b"only ever misfiled");
        let rotted = misfile(&cache, &lone, b"not what its name says");

        let plan = plan_verify(&cache).unwrap();
        assert_eq!(plan.entries, std::slice::from_ref(&x));
        let outcome = run_verify(&plan);
        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(outcome.steps, [VerifyStep::Intact(x.clone())]);
        assert_eq!(
            outcome.steps.iter().filter_map(verify_step_text).count(),
            0,
            "nothing disappeared"
        );
        let mut lines = [again.clone(), rotted.clone()];
        lines.sort();
        let [first, second] = lines.map(|rel| {
            format!(
                "misplaced  {rel}: not filed under its own shard, so not counted as an artifact\n"
            )
        });
        let root = cache.root().display().to_string();
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!("1 artifact at {root}\nAll intact.\n\n{first}{second}")
        );
        assert!(outcome.verdict().is_ok());

        // Rot the artifact itself: the misplaced lines are still said, under the corruption.
        std::fs::write(cache.path_of(&x), b"rotted").unwrap();
        let plan = plan_verify(&cache).unwrap();
        let outcome = run_verify(&plan);
        let found = ContentHash::of_bytes(b"rotted");
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!(
                "1 artifact at {root}\n\ncorrupt  {x}\n         hashes to {found}\n\n\
                 {first}{second}"
            )
        );
        assert!(outcome.verdict().is_err());

        // And with no artifact at all, nothing is called intact.
        std::fs::remove_file(cache.path_of(&x)).unwrap();
        let plan = plan_verify(&cache).unwrap();
        let outcome = run_verify(&plan);
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!("0 artifacts at {root}\n\n{first}{second}")
        );
        assert!(outcome.verdict().is_ok());
    }

    /// **A name that only parses as a digest is not an artifact (#1928).** Named quoted on a
    /// line of its own after the misplaced ones, neither counted nor said to have disappeared,
    /// and it does not decide the exit.
    // Windows drops a trailing space from a file name, so this file cannot exist there.
    #[cfg(unix)]
    #[test]
    fn a_verify_names_a_misnamed_digest_quoted_and_counts_only_artifacts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let x = cache_bytes(&cache, tmp.path(), b"named exactly");
        let lone = ContentHash::of_bytes(b"named with a space");
        let spaced = format!("sha256/{}/{lone} ", lone.shard());
        let at = cache.root().join(&spaced);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, b"named with a space").unwrap();
        let misplaced = misfile(&cache, &lone, b"named with a space");

        let plan = plan_verify(&cache).unwrap();
        assert_eq!(plan.entries, std::slice::from_ref(&x));
        let outcome = run_verify(&plan);
        assert_eq!(outcome.steps, [VerifyStep::Intact(x)]);
        let root = cache.root().display().to_string();
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!(
                "1 artifact at {root}\nAll intact.\n\n\
                 misplaced  {misplaced}: not filed under its own shard, so not counted as an \
                 artifact\n\
                 misnamed   \"{spaced}\": not named exactly for a digest, so not counted as an \
                 artifact\n"
            )
        );
        assert!(outcome.verdict().is_ok());
    }

    /// `disappeared while being verified` is for a file the listing found and the check did
    /// not (#1898): said for that one, and not for a misfiled digest beside it.
    #[test]
    fn a_verify_says_disappeared_only_for_an_artifact_gone_since_the_listing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, _] = three_cached(&cache, tmp.path());
        let stray = ContentHash::of_bytes(b"misfiled");
        misfile(&cache, &stray, b"misfiled");

        let plan = plan_verify(&cache).unwrap();
        std::fs::remove_file(cache.path_of(&y)).unwrap();
        let outcome = run_verify(&plan);
        let said: Vec<_> = outcome.steps.iter().filter_map(verify_step_text).collect();
        assert_eq!(
            said,
            [format!("warning: {y} disappeared while being verified")]
        );
        assert_eq!(outcome.steps[0], VerifyStep::Intact(x));
        assert_eq!(outcome.steps.len(), 3);
    }
}
