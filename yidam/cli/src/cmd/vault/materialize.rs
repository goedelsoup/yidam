//! `yidam vault materialize`: put cached artifacts in the working tree under names a person
//! can use.
//!
//! The entry function, its plan, the placement, the renderers and the ignore guard, with their
//! tests.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::{cache, Disk, Log, SelectArgs};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash, Verdict};

/// The extension a media type implies, for a filename a person can open.
///
/// Deliberately short. A type nobody listed becomes `.bin`, which is honest — the alternative
/// is a lookup table nobody maintains that eventually guesses wrong about something that
/// mattered.
fn extension_for(media_type: Option<&str>) -> &'static str {
    match media_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
    {
        "application/pdf" => "pdf",
        "text/csv" => "csv",
        "application/json" => "json",
        "text/plain" => "txt",
        "text/html" => "html",
        "application/zip" => "zip",
        "application/gzip" | "application/x-gzip" => "gz",
        "text/markdown" => "md",
        _ => "bin",
    }
}

/// Put cached artifacts in the working tree under names a person can use.
///
/// The cache is content-addressed, which is right for storage and useless for opening: nobody
/// wants to hand a colleague `9f2c8e…` with no extension. This hardlinks each cached artifact
/// to `.yidam/vault/<entry slug>/<slug>.<ext>`, so a person, a connector or a PDF reader has a
/// real file with a real name — and the bytes are not duplicated.
///
/// **Nothing is written until `.yidam/vault/` is known to be ignored.** A licensed PDF landing
/// in a tracked path is precisely the leak the push guard exists to prevent, arriving through
/// the back door of `git add -A` — which this repository's own bootstrap prescribes.
///
/// **A selection that admits nothing is refused** (#2399), as it is in every other command that
/// takes one. Before, `--entry` naming no entry was an empty plan and a successful run.
pub(super) fn materialize(
    at: Option<&Path>,
    select: &SelectArgs,
    entry: Option<&str>,
) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let selected = select
        .selection(&root, entry)?
        .apply(vault::named_artifacts(&root))?;
    let cache = cache()?;
    ensure_ignored(&root, &materialized_root(&root))?;

    let plan = plan_materialize(&root, &selected, &cache)?;
    let outcome = place_materialize(&plan, &Disk, &mut render_materialize_step);
    // A write that fails ends the command where it happened, with the paths already placed
    // said and no count under them.
    if let Some(e) = outcome.stopped {
        return Err(e);
    }
    crate::stderr::log_text!("{}", materialize_summary(&outcome));
    // A damaged artifact is not placed, and the run says so by failing with the remedy
    // `verify` gives for the same finding (#2164).
    match outcome.damaged() {
        0 => Ok(()),
        n => Err(crate::report::GateFailed::saying(super::verify::corrupt_verdict(n)).into()),
    }
}

// ── materialize: decide, then place, then say (#1643) ───────────────────────
//
// The same three steps as a verify. A **plan** names, for each artifact the entry filter
// admits, that the cache lacks it, that the cache's copy is damaged, or the file it will become;
// it re-hashes each cached copy and writes nothing (#2164). A hit by name alone would place
// damaged bytes under the name their digest claims, and nothing after this would notice.
//
// A **placement** is the only code in this path that writes to the working tree, through a
// [`Placer`], and it says what it did for each artifact as a value, handed on as each is
// placed, and returns the error that stopped it, if one did. **Rendering** prints each path as
// it is placed, and each damaged artifact on stderr, then the count.
//
// The guard comes before all three: no plan is made until `.yidam/vault/` is known to be
// ignored.

/// What `materialize` asks of the working tree. The seam a test replaces with one that records
/// what it was asked and fails where it is told to.
trait Placer {
    /// Make a directory and every missing parent.
    fn create_dir_all(&self, dir: &Path) -> std::io::Result<()>;
    /// Whether something is already at `path`, read through a symlink.
    fn exists(&self, path: &Path) -> bool;
    /// Remove the file at `path`.
    fn remove(&self, path: &Path) -> std::io::Result<()>;
    /// Hardlink `dest` to `src`.
    fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()>;
    /// Copy `src`'s bytes to a new file at `dest`, refusing with `AlreadyExists` if anything is
    /// there. A file at `dest` may be a hardlink to another cached artifact, and writing into
    /// it would write into the cache.
    fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()>;
}

impl Placer for Disk {
    fn create_dir_all(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }

    fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
        std::fs::hard_link(src, dest)
    }

    fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
        // Not `fs::copy`, which opens what is at `dest` and writes through it. `create_new`
        // is `O_EXCL`: it refuses an existing file, and a symlink even when it dangles.
        let mut from = std::fs::File::open(src)?;
        let permissions = from.metadata()?.permissions();
        let mut to = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)?;
        std::io::copy(&mut from, &mut to)?;
        to.set_permissions(permissions)
    }
}

/// Where materialized artifacts go: `.yidam/vault/` under the repository root.
fn materialized_root(root: &Path) -> PathBuf {
    root.join(".yidam").join("vault")
}

/// What a `vault materialize` writes, settled before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MaterializePlan {
    /// One item per artifact the entry filter admits, in the order `named` lists them — for
    /// [`vault::named_artifacts`], by entry and then by digest.
    items: Vec<MaterializeItem>,
}

/// What the plan decided about one artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MaterializeItem {
    /// The cache does not hold it, so nothing is written for it.
    Uncached(ContentHash),
    /// The cache holds it, and this is where it goes.
    Place(Placement),
    /// The cache holds bytes under its name that hash to something else (#2164). Nothing is
    /// written for it, and what an earlier run placed at `at.dest` is removed.
    Damaged {
        expected: ContentHash,
        found: ContentHash,
        /// Where it would have gone, and the cache's copy that is damaged.
        at: Placement,
    },
}

/// Where one cached artifact is written, and from where.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Placement {
    /// The entry's directory under `.yidam/vault/`, made if it is missing.
    dir: PathBuf,
    /// The file written: `<dir>/<stem>.<ext>`.
    dest: PathBuf,
    /// The cache's copy it is linked or copied from.
    src: PathBuf,
    /// `dest` relative to the repository root, as the run prints it.
    shown: PathBuf,
}

/// Decide, for every artifact `named` lists — already narrowed by the selection — whether the
/// cache holds it intact and what file it becomes. Re-hashes each cached copy; writes nothing.
///
/// A cached copy that cannot be read is the error, before anything is written.
fn plan_materialize(root: &Path, named: &[vault::Named], cache: &Cache) -> Result<MaterializePlan> {
    let dest_root = materialized_root(root);
    let mut items = Vec::new();
    for a in named {
        let slug = Path::new(&a.rel)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let found = match cache
            .verify(&a.hash)
            .with_context(|| format!("re-hashing the cached copy of {}", a.hash))?
        {
            Verdict::Absent => {
                items.push(MaterializeItem::Uncached(a.hash.clone()));
                continue;
            }
            Verdict::Intact => None,
            Verdict::Corrupt { found } => Some(found),
        };
        // One entry may name several artifacts, and two files called `pearl-2009.pdf` in one
        // directory cannot both exist. The digest disambiguates only where it has to, so the
        // common case keeps the clean name.
        // Counted per extension: a PDF and its text reading (#1172) are two files already.
        let ext = extension_for(a.media_type.as_deref());
        let siblings = named
            .iter()
            .filter(|o| o.rel == a.rel && extension_for(o.media_type.as_deref()) == ext)
            .count();
        let stem = match siblings {
            1 => slug.clone(),
            _ => format!("{slug}-{}", &a.hash.as_str()[..8]),
        };
        let dir = dest_root.join(&slug);
        let dest = dir.join(format!("{stem}.{ext}"));
        let shown = PathBuf::from(crate::paths::rel_to(root, &dest));
        let at = Placement {
            dir,
            dest,
            src: cache.path_of(&a.hash),
            shown,
        };
        items.push(match found {
            None => MaterializeItem::Place(at),
            Some(found) => MaterializeItem::Damaged {
                expected: a.hash.clone(),
                found,
                at,
            },
        });
    }
    Ok(MaterializePlan { items })
}

/// How a placed artifact's bytes got to its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlacedBy {
    /// A hardlink to the cache's copy: no bytes duplicated.
    Linked,
    /// The hardlink was refused, so the bytes were copied.
    Copied,
}

/// What a placement did with one artifact, in the order it met them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MaterializeStep {
    /// Not cached, so nothing was written.
    Uncached(ContentHash),
    /// Written at `shown`, relative to the repository root.
    Placed {
        shown: PathBuf,
        by: PlacedBy,
        /// Something was at the destination and was removed first. One that could not be
        /// removed is not a step but the error that ended the placement.
        replaced: bool,
    },
    /// The cache's copy at `src` hashes to `found`, not `expected`, so nothing was written at
    /// `shown` (#2164).
    Damaged {
        expected: ContentHash,
        found: ContentHash,
        src: PathBuf,
        shown: PathBuf,
        /// What an earlier run placed at `shown` was removed. It was a hardlink to the damaged
        /// copy, or a copy of what may already have been damaged.
        removed: bool,
    },
}

/// What a `vault materialize` did.
#[derive(Debug, Default)]
struct MaterializeOutcome {
    steps: Vec<MaterializeStep>,
    /// The error that ended the placement early, if one did.
    stopped: Option<anyhow::Error>,
}

impl MaterializeOutcome {
    /// How many artifacts were written into the working tree.
    fn materialized(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, MaterializeStep::Placed { .. }))
            .count()
    }

    /// How many artifacts the cache did not hold.
    fn uncached(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, MaterializeStep::Uncached(_)))
            .count()
    }

    /// How many artifacts were not placed because the cache's copy is damaged.
    fn damaged(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, MaterializeStep::Damaged { .. }))
            .count()
    }
}

/// Write what the plan names, in order: the only code in `materialize` that writes to the
/// working tree.
///
/// Each destination's directory is made, anything already at the destination is removed, and
/// the cache's copy is hardlinked there, or copied into a new file if the hardlink is refused.
/// **Nothing is ever written into a file that is already there** (#1916): what is at a
/// destination may be a hardlink to another cached artifact, so a removal that fails is an
/// error naming the path, and the copy refuses a destination that is not absent.
///
/// A directory that cannot be made, a destination that cannot be removed or a copy that fails
/// ends the placement where it happened: what was placed before it comes back with the error,
/// and nothing after it is written.
fn place_materialize(
    plan: &MaterializePlan,
    placer: &dyn Placer,
    emit: &mut dyn FnMut(&MaterializeStep),
) -> MaterializeOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for item in &plan.items {
            let p = match item {
                MaterializeItem::Uncached(hash) => {
                    log.push(MaterializeStep::Uncached(hash.clone()));
                    continue;
                }
                MaterializeItem::Damaged {
                    expected,
                    found,
                    at,
                } => {
                    // What is at the destination is this run's to replace, and it would be
                    // the damaged bytes under the name their digest claims. Nothing is
                    // written in its place.
                    let removed = placer.exists(&at.dest);
                    if removed {
                        placer.remove(&at.dest).with_context(|| {
                            format!(
                                "removing {}, whose cached copy is damaged",
                                at.dest.display()
                            )
                        })?;
                    }
                    log.push(MaterializeStep::Damaged {
                        expected: expected.clone(),
                        found: found.clone(),
                        src: at.src.clone(),
                        shown: at.shown.clone(),
                        removed,
                    });
                    continue;
                }
                MaterializeItem::Place(p) => p,
            };
            placer
                .create_dir_all(&p.dir)
                .with_context(|| format!("creating {}", p.dir.display()))?;
            let replaced = placer.exists(&p.dest);
            if replaced {
                placer
                    .remove(&p.dest)
                    .with_context(|| format!("removing {} to replace it", p.dest.display()))?;
            }
            // A hardlink costs nothing and shares the bytes. It fails across filesystems,
            // which is ordinary when the cache is on a different volume from the repository,
            // so a copy is the fallback rather than the failure. The copy makes a new file, so
            // a link refused because something is still at the destination — one `exists`
            // does not see, such as a dangling symlink — ends here too rather than being
            // written through.
            let by = match placer.hard_link(&p.src, &p.dest) {
                Ok(()) => PlacedBy::Linked,
                Err(_) => {
                    placer.copy(&p.src, &p.dest).with_context(|| {
                        format!("copying {} to {}", p.src.display(), p.dest.display())
                    })?;
                    PlacedBy::Copied
                }
            };
            log.push(MaterializeStep::Placed {
                shown: p.shown.clone(),
                by,
                replaced,
            });
        }
        Ok(())
    })();
    MaterializeOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// The line a step says on stdout the moment it is taken, without its newline: the path of an
/// artifact placed, and nothing for one the cache lacks or holds damaged.
fn materialize_step_text(step: &MaterializeStep) -> Option<String> {
    match step {
        MaterializeStep::Placed { shown, .. } => Some(shown.display().to_string()),
        MaterializeStep::Uncached(_) | MaterializeStep::Damaged { .. } => None,
    }
}

/// The lines a step says on stderr the moment it is taken, without the last newline: for a
/// damaged artifact, the cache's copy to delete, what it hashes to, and the path not written.
/// The layout is `verify`'s, so the two read alike.
fn materialize_step_warning(step: &MaterializeStep) -> Option<String> {
    match step {
        MaterializeStep::Damaged {
            expected,
            found,
            src,
            shown,
            removed,
        } => Some(format!(
            "damaged  {expected}\n         hashes to {found}\n         at {}\n         \
             not placed at {}{}",
            src.display(),
            shown.display(),
            if *removed {
                "; the copy an earlier run placed there was removed"
            } else {
                ""
            }
        )),
        MaterializeStep::Placed { .. } | MaterializeStep::Uncached(_) => None,
    }
}

/// Print a step's path on stdout, so a script can read what was placed, and a damaged
/// artifact on stderr, so stdout stays only the paths.
fn render_materialize_step(step: &MaterializeStep) {
    if let Some(text) = materialize_step_text(step) {
        println!("{text}");
    }
    if let Some(text) = materialize_step_warning(step) {
        crate::stderr::log_line!("{text}");
    }
}

/// The lines on stderr after a placement that finished, every newline included: a blank line,
/// then how many were placed, how many the cache lacks and, if any, how many it holds damaged.
fn materialize_summary(outcome: &MaterializeOutcome) -> String {
    let damaged = match outcome.damaged() {
        0 => String::new(),
        n => format!("; {n} damaged (not placed)"),
    };
    format!(
        "\n{} materialized; {} not cached (`yidam vault pull` fetches them){damaged}\n",
        outcome.materialized(),
        outcome.uncached()
    )
}

/// Refuse to write artifacts anywhere git would offer to commit them.
///
/// `git check-ignore` is the authority rather than a `.gitignore` grep, because ignoring can
/// come from `.git/info/exclude` or a global file and a grep would report a correctly
/// configured repository as broken.
///
/// **The probe is a file inside the directory, not the directory itself.** `.yidam/vault/` is a
/// directory-only pattern, and git cannot tell that a path it is asked about is a directory
/// when the directory does not exist yet — which is exactly the state the first `materialize`
/// runs in. Asking about a path *under* it is both robust and the question actually at issue:
/// would a file written here be committable?
///
/// **The probe is named from `root`, because git runs in `root` (#1915).** `Git::new(root)` is
/// `git -C <root>`, so a path handed to it is read from inside the repository. `dest` is `root`
/// joined with what the caller wrote, so under a relative `--root ../repo` it begins `../repo`,
/// which from inside `repo` is outside the repository (status 128) or, from above it, another
/// directory entirely. The same question asked of the path below `root` has one answer however
/// the root was spelled.
///
/// **Only status 1 is "not ignored".** Any other status is git failing to answer, and says so
/// with what git printed rather than sending the reader to edit a `.gitignore` that may already
/// hold the rule.
fn ensure_ignored(root: &Path, dest: &Path) -> Result<()> {
    let rel = dest.strip_prefix(root).unwrap_or(dest);
    let probe = rel.join("probe");
    let out = match crate::git::Git::new(root)
        .args(["check-ignore", "-q"])
        .paths([&probe])
        .output()
    {
        Ok(o) => o,
        Err(e) => bail!(
            "could not ask git whether {} is ignored ({e}).\n  \
             Refusing to write artifacts into a working tree without knowing that.",
            dest.display()
        ),
    };
    match out.status.code() {
        Some(0) => Ok(()),
        Some(1) => bail!(
            "{} is not ignored by git, and materialized artifacts must never be committable.\n  \
             Add `.yidam/vault/` to `.gitignore`. A licensed document in a tracked path is the \
             leak `vault push` refuses, arriving through `git add -A` instead.",
            crate::paths::on_disk(rel)
        ),
        // Anything else means git could not answer, and an unanswered question about whether
        // these bytes would be committed is not a yes.
        other => {
            let status = other.map_or_else(
                || "ended by a signal".to_string(),
                |c| format!("exit status {c}"),
            );
            let said = String::from_utf8_lossy(&out.stderr);
            let said = said.trim();
            bail!(
                "git could not answer whether {} is ignored ({status}{}).\n  \
                 Refusing to write artifacts into a working tree without knowing that.",
                rel.display(),
                if said.is_empty() {
                    String::new()
                } else {
                    format!(": {said}")
                }
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use super::*;

    use super::super::tests::filed;
    use super::super::Selection;

    // ── the ignore guard (#1915) ─────────────────────────────────────────────

    #[test]
    fn an_ignored_directory_passes_and_an_unignored_one_names_the_ignore_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::git::fixture::init(tmp.path());
        let dest = tmp.path().join(".yidam").join("vault");
        let err = ensure_ignored(tmp.path(), &dest).unwrap_err().to_string();
        assert!(
            err.starts_with(".yidam/vault is not ignored by git"),
            "{err}"
        );
        assert!(err.contains("`.gitignore`"), "{err}");
        crate::git::fixture::write(tmp.path(), ".gitignore", ".yidam/vault/\n");
        ensure_ignored(tmp.path(), &dest).unwrap();
    }

    #[test]
    fn a_git_that_cannot_answer_is_not_reported_as_a_missing_rule() {
        // Not a repository, so `check-ignore` exits 128 with a message on stderr. Whatever
        // that is, it is not "add a rule".
        let tmp = tempfile::TempDir::new().unwrap();
        let dest = tmp.path().join(".yidam").join("vault");
        let err = ensure_ignored(tmp.path(), &dest).unwrap_err().to_string();
        assert!(err.contains("git could not answer"), "{err}");
        assert!(err.contains("exit status 128"), "{err}");
        assert!(err.contains("not a git repository"), "{err}");
        assert!(!err.contains("gitignore"), "{err}");
    }

    // ── materialize through a fake working tree (#1643) ──────────────────────

    /// One artifact the catalog entry at `.yidam/catalog/<entry>.md` names, whose bytes are
    /// `body`, with the media type it records.
    fn artifact(entry: &str, body: &str, media_type: Option<&str>) -> vault::Named {
        vault::Named {
            hash: ContentHash::of_bytes(body.as_bytes()),
            kind: "catalog".to_string(),
            rel: format!(".yidam/catalog/{entry}.md"),
            vault: None,
            redistributable: None,
            bytes: None,
            media_type: media_type.map(str::to_string),
            role: vault::Role::Artifact,
        }
    }

    /// Every file name the plan places, in the plan's order, and `-` for an uncached artifact.
    fn names_placed(plan: &MaterializePlan) -> Vec<String> {
        plan.items
            .iter()
            .map(|i| match i {
                MaterializeItem::Uncached(_) => "-".to_string(),
                MaterializeItem::Place(p) => p.shown.display().to_string(),
                MaterializeItem::Damaged { at, .. } => format!("damaged {}", at.shown.display()),
            })
            .collect()
    }

    #[test]
    fn a_materialize_plan_places_only_the_entry_selected_and_writes_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let paper = artifact("paper", "a paper", Some("application/pdf"));
        let other = artifact("other", "another", Some("text/csv"));
        filed(&cache, tmp.path(), "a paper");
        filed(&cache, tmp.path(), "another");
        let named = [paper.clone(), other];

        let chosen = Selection::parse(&root, ["paper"])
            .unwrap()
            .apply(named.to_vec())
            .unwrap();
        let plan = plan_materialize(&root, &chosen, &cache).unwrap();
        assert_eq!(
            plan.items,
            vec![MaterializeItem::Place(Placement {
                dir: root.join(".yidam/vault/paper"),
                dest: root.join(".yidam/vault/paper/paper.pdf"),
                src: cache.path_of(&paper.hash),
                shown: PathBuf::from(".yidam/vault/paper/paper.pdf"),
            })]
        );
        assert_eq!(
            names_placed(&plan_materialize(&root, &named, &cache).unwrap()),
            [
                ".yidam/vault/paper/paper.pdf",
                ".yidam/vault/other/other.csv"
            ]
        );
        // An entry no artifact belongs to is refused before anything is planned (#2399).
        let err = Selection::parse(&root, ["absent"])
            .unwrap()
            .apply(named.to_vec())
            .unwrap_err()
            .to_string();
        assert!(err.contains("\"absent\""), "{err}");
        assert!(!root.exists(), "a plan writes nothing");
    }

    #[test]
    fn a_materialize_plan_names_each_artifact_the_cache_lacks_in_the_corpus_s_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let lacking = artifact("first", "not fetched", None);
        let held = artifact("second", "fetched", None);
        filed(&cache, tmp.path(), "fetched");
        let also_lacking = artifact("second", "a reading not fetched", Some("text/plain"));

        let plan = plan_materialize(
            &root,
            &[lacking.clone(), held, also_lacking.clone()],
            &cache,
        )
        .unwrap();
        assert_eq!(plan.items[0], MaterializeItem::Uncached(lacking.hash));
        assert_eq!(names_placed(&plan)[1], ".yidam/vault/second/second.bin");
        assert_eq!(plan.items[2], MaterializeItem::Uncached(also_lacking.hash));
    }

    /// **The digest is added only where two files of one entry would share a name.** Two PDFs
    /// of one entry each get the first eight characters of their digest, its plain-text reading
    /// keeps the clean name because it is the only `.txt`, and a PDF of another entry keeps its
    /// clean name too. An artifact the cache lacks still counts as a sibling, so a name does not
    /// change when the other one is fetched.
    #[test]
    fn a_materialize_plan_adds_the_digest_only_where_one_entry_has_two_of_an_extension() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let one = artifact("pearl-2009", "first pdf", Some("application/pdf"));
        let two = artifact("pearl-2009", "second pdf", Some("application/pdf"));
        let reading = artifact("pearl-2009", "the text", Some("text/plain; charset=utf-8"));
        let alone = artifact("rubin-1976", "a lone pdf", Some("application/pdf"));
        let unfetched = artifact("rubin-1976", "an unfetched pdf", Some("application/pdf"));
        for body in ["first pdf", "second pdf", "the text", "a lone pdf"] {
            filed(&cache, tmp.path(), body);
        }
        let named = [
            one.clone(),
            two.clone(),
            reading,
            alone.clone(),
            unfetched.clone(),
        ];

        let plan = plan_materialize(&root, &named, &cache).unwrap();
        assert_eq!(
            names_placed(&plan),
            [
                format!(
                    ".yidam/vault/pearl-2009/pearl-2009-{}.pdf",
                    &one.hash.as_str()[..8]
                ),
                format!(
                    ".yidam/vault/pearl-2009/pearl-2009-{}.pdf",
                    &two.hash.as_str()[..8]
                ),
                ".yidam/vault/pearl-2009/pearl-2009.txt".to_string(),
                format!(
                    ".yidam/vault/rubin-1976/rubin-1976-{}.pdf",
                    &alone.hash.as_str()[..8]
                ),
                "-".to_string(),
            ]
        );

        // Without the uncached sibling the lone PDF keeps the clean name.
        let plan = plan_materialize(&root, &named[..4], &cache).unwrap();
        assert_eq!(
            names_placed(&plan)[3],
            ".yidam/vault/rubin-1976/rubin-1976.pdf"
        );
    }

    /// **A cached copy whose bytes hash to another digest is damaged, not placed (#2164).** It
    /// keeps the name it would have had, so an earlier run's file there can be found, and the
    /// intact artifact beside it is placed as before.
    #[test]
    fn a_materialize_plan_marks_a_cached_copy_that_does_not_match_its_digest_as_damaged() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let paper = artifact("paper", "a paper", Some("application/pdf"));
        let data = artifact("data", "a,b\n", Some("text/csv"));
        filed(&cache, tmp.path(), "a paper");
        filed(&cache, tmp.path(), "a,b\n");
        std::fs::write(cache.path_of(&paper.hash), "not the paper").unwrap();

        let plan = plan_materialize(&root, &[paper.clone(), data], &cache).unwrap();
        assert_eq!(
            plan.items[0],
            MaterializeItem::Damaged {
                expected: paper.hash.clone(),
                found: ContentHash::of_bytes(b"not the paper"),
                at: Placement {
                    dir: root.join(".yidam/vault/paper"),
                    dest: root.join(".yidam/vault/paper/paper.pdf"),
                    src: cache.path_of(&paper.hash),
                    shown: PathBuf::from(".yidam/vault/paper/paper.pdf"),
                },
            }
        );
        assert_eq!(names_placed(&plan)[1], ".yidam/vault/data/data.csv");
        assert!(!root.exists(), "a plan writes nothing");
    }

    #[test]
    fn extension_for_reads_the_type_before_its_parameters_and_calls_the_rest_bin() {
        for (media_type, ext) in [
            (Some("application/pdf"), "pdf"),
            (Some("text/csv"), "csv"),
            (Some("application/json"), "json"),
            (Some("text/plain"), "txt"),
            (Some("text/plain; charset=utf-8"), "txt"),
            (Some(" text/html ; charset=utf-8"), "html"),
            (Some("application/zip"), "zip"),
            (Some("application/gzip"), "gz"),
            (Some("application/x-gzip"), "gz"),
            (Some("text/markdown"), "md"),
            (Some("Application/PDF"), "bin"),
            (Some("application/x-nobody-listed-this"), "bin"),
            (Some(""), "bin"),
            (None, "bin"),
        ] {
            assert_eq!(extension_for(media_type), ext, "for {media_type:?}");
        }
    }

    /// A working tree that holds nothing but what it is told, records every write it is asked
    /// for, and refuses where it is told to. Like the disk, a hardlink or a copy onto a path that
    /// is already there is refused.
    #[derive(Default)]
    struct Tree {
        calls: RefCell<Vec<String>>,
        present: RefCell<BTreeSet<PathBuf>>,
        /// A path that is present but that `exists` does not see, as a dangling symlink is not.
        unseen: Option<PathBuf>,
        /// The directory that cannot be made.
        no_dir: Option<PathBuf>,
        /// The path that cannot be removed.
        stuck: Option<PathBuf>,
        /// Every hardlink is refused, as one across filesystems is.
        no_link: bool,
        /// The destination a copy cannot be written to.
        no_copy: Option<PathBuf>,
    }

    impl Tree {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn log(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }
    }

    impl Placer for Tree {
        fn create_dir_all(&self, dir: &Path) -> std::io::Result<()> {
            self.log(format!("mkdir {}", dir.display()));
            if self.no_dir.as_deref() == Some(dir) {
                return Err(std::io::Error::other("the disk said no"));
            }
            Ok(())
        }

        fn exists(&self, path: &Path) -> bool {
            self.unseen.as_deref() != Some(path) && self.present.borrow().contains(path)
        }

        fn remove(&self, path: &Path) -> std::io::Result<()> {
            self.log(format!("rm {}", path.display()));
            if self.stuck.as_deref() == Some(path) {
                return Err(std::io::Error::other("the disk said no"));
            }
            self.present.borrow_mut().remove(path);
            Ok(())
        }

        fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
            self.log(format!("ln {} {}", src.display(), dest.display()));
            if self.no_link {
                return Err(std::io::Error::other("cross-device link"));
            }
            if !self.present.borrow_mut().insert(dest.to_path_buf()) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            Ok(())
        }

        fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
            self.log(format!("cp {} {}", src.display(), dest.display()));
            if self.no_copy.as_deref() == Some(dest) {
                return Err(std::io::Error::other("the disk said no"));
            }
            if !self.present.borrow_mut().insert(dest.to_path_buf()) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            Ok(())
        }
    }

    /// A placement of the cached artifact `/cache/<name>` at `.yidam/vault/<slug>/<name>`
    /// under `/repo`.
    fn placing(slug: &str, name: &str) -> MaterializeItem {
        let shown = PathBuf::from(format!(".yidam/vault/{slug}/{name}"));
        MaterializeItem::Place(Placement {
            dir: PathBuf::from(format!("/repo/.yidam/vault/{slug}")),
            // Not a join: that writes `\` on Windows, and the calls below are read as text.
            dest: PathBuf::from(format!("/repo/{}", shown.display())),
            src: PathBuf::from(format!("/cache/{name}")),
            shown,
        })
    }

    fn placed(shown: &str, by: PlacedBy, replaced: bool) -> MaterializeStep {
        MaterializeStep::Placed {
            shown: PathBuf::from(shown),
            by,
            replaced,
        }
    }

    /// Run a placement against `tree`, collecting what it hands on as it goes.
    fn run_placement(
        plan: &MaterializePlan,
        tree: &Tree,
    ) -> (MaterializeOutcome, Vec<MaterializeStep>) {
        let mut emitted = Vec::new();
        let outcome = place_materialize(plan, tree, &mut |s| emitted.push(s.clone()));
        (outcome, emitted)
    }

    #[test]
    fn a_placement_links_each_cached_artifact_and_writes_nothing_for_an_uncached_one() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                MaterializeItem::Uncached(lacking.clone()),
                placing("b", "b.csv"),
            ],
        };
        let tree = Tree::default();
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false),
                MaterializeStep::Uncached(lacking),
                placed(".yidam/vault/b/b.csv", PlacedBy::Linked, false),
            ]
        );
        assert_eq!(
            emitted, outcome.steps,
            "each step is handed on as it is taken"
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "ln /cache/b.csv /repo/.yidam/vault/b/b.csv",
            ]
        );
        assert_eq!((outcome.materialized(), outcome.uncached()), (2, 1));
    }

    #[test]
    fn a_placement_copies_where_the_hardlink_is_refused() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf")],
        };
        let tree = Tree {
            no_link: true,
            ..Tree::default()
        };
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, false)]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **What is already at a destination is removed before the link**, and the step says so.
    #[test]
    fn a_placement_replaces_what_is_already_at_the_destination() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree::default();
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, true),
                placed(".yidam/vault/b/b.pdf", PlacedBy::Linked, false),
            ]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "rm /repo/.yidam/vault/a/a.pdf",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "ln /cache/b.pdf /repo/.yidam/vault/b/b.pdf",
            ]
        );
    }

    /// **A destination that cannot be removed ends the placement there, naming it (#1916).**
    /// What is there may be a hardlink to another cached artifact, so neither a link nor a copy
    /// is attempted over it, and nothing after it is asked for.
    #[test]
    fn a_placement_whose_destination_cannot_be_removed_stops_there_and_writes_nothing_over_it() {
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                placing("b", "b.pdf"),
                placing("c", "c.pdf"),
            ],
        };
        let tree = Tree {
            stuck: Some(PathBuf::from("/repo/.yidam/vault/b/b.pdf")),
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/b/b.pdf"));
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false)]
        );
        assert_eq!(emitted, outcome.steps);
        let e = outcome.stopped.expect("the failed removal is the error");
        assert_eq!(
            e.to_string(),
            "removing /repo/.yidam/vault/b/b.pdf to replace it"
        );
        assert_eq!(
            format!("{e:#}").rsplit(": ").next(),
            Some("the disk said no")
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "rm /repo/.yidam/vault/b/b.pdf",
            ]
        );
    }

    /// **A hardlink refused because something `exists` cannot see is at the destination is not
    /// copied over it.** A dangling symlink is the case on disk: the copy makes a new file, so it
    /// is refused too, and the refusal is the error.
    #[test]
    fn a_placement_whose_link_is_refused_by_something_unseen_does_not_copy_over_it() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree {
            unseen: Some(PathBuf::from("/repo/.yidam/vault/a/a.pdf")),
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert_eq!(outcome.steps, []);
        let e = outcome.stopped.expect("the refused copy is the error");
        assert_eq!(
            e.to_string(),
            "copying /cache/a.pdf to /repo/.yidam/vault/a/a.pdf"
        );
        assert_eq!(
            e.root_cause()
                .downcast_ref::<std::io::Error>()
                .map(std::io::Error::kind),
            Some(std::io::ErrorKind::AlreadyExists)
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **A hardlink refused across filesystems, onto what was there before, is a copy into the
    /// name the removal freed.**
    #[test]
    fn a_placement_copies_where_the_hardlink_is_refused_after_a_removal() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf")],
        };
        let tree = Tree {
            no_link: true,
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, true)]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "rm /repo/.yidam/vault/a/a.pdf",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **The disk's copy makes a new file and never opens one that is there (#1916).** A file
    /// at the destination keeps its bytes, and so does every other name for it; one that is
    /// absent gets the source's bytes and its permissions.
    #[test]
    fn the_disk_copy_refuses_a_destination_that_is_there_and_leaves_its_bytes_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let other = tmp.path().join("other");
        let dest = tmp.path().join("dest");
        std::fs::write(&src, b"the new bytes").unwrap();
        std::fs::write(&other, b"another artifact").unwrap();
        std::fs::hard_link(&other, &dest).unwrap();

        let e = Disk.copy(&src, &dest).expect_err("dest is there");
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&other).unwrap(), b"another artifact");

        std::fs::remove_file(&dest).unwrap();
        Disk.copy(&src, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"the new bytes");
        assert_eq!(std::fs::read(&other).unwrap(), b"another artifact");
        assert_eq!(
            std::fs::metadata(&dest).unwrap().permissions(),
            std::fs::metadata(&src).unwrap().permissions()
        );
    }

    /// A dangling symlink at the destination is refused rather than followed: `fs::copy` would
    /// have created the file it points to.
    #[cfg(unix)]
    #[test]
    fn the_disk_copy_refuses_a_dangling_symlink_and_creates_nothing_where_it_points() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let target = tmp.path().join("nowhere");
        let dest = tmp.path().join("dest");
        std::fs::write(&src, b"the new bytes").unwrap();
        std::os::unix::fs::symlink(&target, &dest).unwrap();

        let e = Disk.copy(&src, &dest).expect_err("dest is there");
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!target.exists());
    }

    /// **A write that fails stops the placement there.** What was placed before it comes back
    /// with the error, and nothing after it is asked for.
    #[test]
    fn a_placement_whose_copy_fails_stops_there_with_what_it_placed_before() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                placing("b", "b.pdf"),
                MaterializeItem::Uncached(lacking),
                placing("c", "c.pdf"),
            ],
        };
        let tree = Tree {
            no_link: true,
            no_copy: Some(PathBuf::from("/repo/.yidam/vault/b/b.pdf")),
            ..Tree::default()
        };
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, false)]
        );
        assert_eq!(emitted, outcome.steps);
        let e = outcome.stopped.expect("the failed copy is the error");
        assert_eq!(
            e.to_string(),
            "copying /cache/b.pdf to /repo/.yidam/vault/b/b.pdf"
        );
        assert_eq!(
            format!("{e:#}").rsplit(": ").next(),
            Some("the disk said no")
        );
        assert_eq!(
            tree.calls().last().map(String::as_str),
            Some("cp /cache/b.pdf /repo/.yidam/vault/b/b.pdf")
        );
    }

    /// A damaged item in the plan: the cached artifact `/cache/<name>` would have gone to
    /// `.yidam/vault/<slug>/<name>` under `/repo`.
    fn damaging(slug: &str, name: &str) -> MaterializeItem {
        let MaterializeItem::Place(at) = placing(slug, name) else {
            unreachable!("placing makes a placement")
        };
        MaterializeItem::Damaged {
            expected: ContentHash::of_bytes(b"expected"),
            found: ContentHash::of_bytes(b"found"),
            at,
        }
    }

    fn damaged(slug: &str, name: &str, removed: bool) -> MaterializeStep {
        MaterializeStep::Damaged {
            expected: ContentHash::of_bytes(b"expected"),
            found: ContentHash::of_bytes(b"found"),
            src: PathBuf::from(format!("/cache/{name}")),
            shown: PathBuf::from(format!(".yidam/vault/{slug}/{name}")),
            removed,
        }
    }

    /// **A damaged artifact is neither linked nor copied, and an earlier run's file at its name
    /// is removed (#2164).** That file is a hardlink to the damaged copy, or a copy of it. The
    /// artifacts after it are placed as before.
    #[test]
    fn a_placement_writes_nothing_for_a_damaged_artifact_and_removes_what_was_placed_before() {
        let plan = MaterializePlan {
            items: vec![
                damaging("a", "a.pdf"),
                damaging("b", "b.pdf"),
                placing("c", "c.pdf"),
            ],
        };
        let tree = Tree::default();
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                damaged("a", "a.pdf", true),
                damaged("b", "b.pdf", false),
                placed(".yidam/vault/c/c.pdf", PlacedBy::Linked, false),
            ]
        );
        assert_eq!(emitted, outcome.steps);
        assert_eq!(
            tree.calls(),
            [
                "rm /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/c",
                "ln /cache/c.pdf /repo/.yidam/vault/c/c.pdf",
            ]
        );
        assert_eq!(
            (
                outcome.materialized(),
                outcome.uncached(),
                outcome.damaged()
            ),
            (1, 0, 2)
        );
    }

    /// An earlier run's file at a damaged artifact's name that cannot be removed ends the
    /// placement there, naming it, as one being replaced does.
    #[test]
    fn a_placement_that_cannot_remove_a_damaged_artifact_s_earlier_file_stops_there() {
        let plan = MaterializePlan {
            items: vec![damaging("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree {
            stuck: Some(PathBuf::from("/repo/.yidam/vault/a/a.pdf")),
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert_eq!(outcome.steps, []);
        assert_eq!(
            outcome.stopped.map(|e| e.to_string()),
            Some("removing /repo/.yidam/vault/a/a.pdf, whose cached copy is damaged".to_string())
        );
        assert_eq!(tree.calls(), ["rm /repo/.yidam/vault/a/a.pdf"]);
    }

    /// A damaged artifact says nothing on stdout, which stays the paths placed, and on stderr
    /// says the digest, what it hashes to, the cache's copy and the path not written, in
    /// `verify`'s layout. The count names it only when there is one.
    #[test]
    fn materialize_says_a_damaged_artifact_on_stderr_and_counts_it() {
        let step = damaged("a", "a.pdf", true);
        let (e, f) = (
            ContentHash::of_bytes(b"expected"),
            ContentHash::of_bytes(b"found"),
        );
        assert_eq!(materialize_step_text(&step), None);
        assert_eq!(
            materialize_step_warning(&step).unwrap(),
            format!(
                "damaged  {e}\n         hashes to {f}\n         at /cache/a.pdf\n         \
                 not placed at .yidam/vault/a/a.pdf; the copy an earlier run placed there was \
                 removed"
            )
        );
        assert!(materialize_step_warning(&damaged("a", "a.pdf", false))
            .unwrap()
            .ends_with("not placed at .yidam/vault/a/a.pdf"));
        assert_eq!(
            materialize_step_warning(&placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false)),
            None
        );
        let outcome = MaterializeOutcome {
            steps: vec![
                placed(".yidam/vault/b/b.pdf", PlacedBy::Linked, false),
                step,
            ],
            stopped: None,
        };
        assert_eq!(
            materialize_summary(&outcome),
            "\n1 materialized; 0 not cached (`yidam vault pull` fetches them); 1 damaged (not \
             placed)\n"
        );
    }

    #[test]
    fn a_placement_whose_directory_cannot_be_made_stops_before_linking_it() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree {
            no_dir: Some(PathBuf::from("/repo/.yidam/vault/a")),
            ..Tree::default()
        };
        let (outcome, _) = run_placement(&plan, &tree);

        assert_eq!(outcome.steps, []);
        assert_eq!(
            outcome.stopped.map(|e| e.to_string()),
            Some("creating /repo/.yidam/vault/a".to_string())
        );
        assert_eq!(tree.calls(), ["mkdir /repo/.yidam/vault/a"]);
    }

    #[test]
    fn materialize_says_each_path_placed_and_the_counts_after() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        assert_eq!(
            materialize_step_text(&placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, true)),
            Some(".yidam/vault/a/a.pdf".to_string())
        );
        assert_eq!(
            materialize_step_text(&MaterializeStep::Uncached(lacking.clone())),
            None
        );
        let outcome = MaterializeOutcome {
            steps: vec![
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false),
                MaterializeStep::Uncached(lacking.clone()),
                placed(".yidam/vault/b/b.pdf", PlacedBy::Copied, false),
                MaterializeStep::Uncached(lacking),
                MaterializeStep::Uncached(ContentHash::of_bytes(b"x")),
            ],
            stopped: None,
        };
        assert_eq!(
            materialize_summary(&outcome),
            "\n2 materialized; 3 not cached (`yidam vault pull` fetches them)\n"
        );
        assert_eq!(
            materialize_summary(&MaterializeOutcome::default()),
            "\n0 materialized; 0 not cached (`yidam vault pull` fetches them)\n"
        );
    }
}
