//! `yidam vault gc`: drop the cached artifacts no committed file names, and the leftovers of
//! interrupted writes.
//!
//! The entry function, the live set, its plan, the sweep and the renderers, with their tests.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::{cache, human_size, Disk, Log};
use crate::config::Config;
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash};

// ── reclaiming, and putting artifacts where a person can open them ───────────

/// Every digest a committed file names.
///
/// **This is the whole live set, and it is exactly computable** — which is the property the
/// design bought by keeping every pointer into a vault in git. Two sources: the catalog's
/// records, and `.yidam/index.lock`.
fn live_set(root: &Path) -> Result<std::collections::BTreeSet<ContentHash>> {
    let mut live: std::collections::BTreeSet<ContentHash> = vault::named_artifacts(root)
        .into_iter()
        .map(|a| a.hash)
        .collect();
    let lock = vault::load_lock(root)?;
    for d in vault::Derived::ALL {
        if let Some(e) = lock.get(d) {
            if let Ok(h) = ContentHash::parse(&e.sha256) {
                live.insert(h);
            }
        }
    }
    Ok(live)
}

/// **The cache is machine-wide, and this command cannot see the other repositories using it.**
///
/// `Cache` is deliberately not partitioned by repository or by vault — two corpora citing the
/// same paper store it once, which is most of why it exists. The consequence is that "no
/// committed file names this" is answerable only about *this* working tree, and a blob this
/// repository has never heard of may be the one another one is relying on.
///
/// Usually that costs a re-fetch and nothing more, because a vault holds a copy. The exception
/// is the artifact routed `vault: none` — the local cache and nowhere else, by decision — for
/// which the cache *is* the only copy. This command cannot distinguish one of those belonging
/// to another repository from an orphan, so it does not try: it reports, states the hazard, and
/// deletes only when told to.
///
/// **It also sweeps the temporaries an interrupted write left (#1658)** — a `.part` or a
/// `.packing` file whose process has exited. Each is named for the process writing it, so a
/// file whose process is still running is a write in progress, and is reported but never
/// removed. The question is asked again just before each removal.
///
/// **And the `.part` files an interrupted `put` left in a `file://` store (#1704).** A pid
/// says nothing there, because two machines can share the directory, so age decides: one
/// older than [`STORE_TEMPORARY_EXPIRES`] is an interrupted write, and a younger one may be a
/// put in progress and is left. A store of any other scheme is never opened.
///
/// **`--damaged` is a different sweep (#2198).** It re-hashes every cached artifact and acts
/// on those whose bytes do not match their digest, and on nothing else. See [`gc_damaged`].
pub(super) fn gc(at: Option<&Path>, yes: bool, damaged: bool) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    if damaged {
        return gc_damaged(&root, yes);
    }
    let stores = store_dirs(&Config::at(&root).strict()?.vault, &root);
    let cache = cache()?;
    let plan = plan_gc(&cache, &live_set(&root)?, &stores, &Disk)?;
    print!("{}", gc_listing(&plan, yes));
    let outcome = reclaim(&plan, yes, &Disk, &mut render_gc_step);
    if let Some(outcome) = &outcome {
        print!("{}", gc_summary(&plan, outcome));
    }
    gc_verdict(
        outcome.as_ref().map_or(0, GcOutcome::failed),
        plan.unreadable(),
    )
}

// ── gc: decide, then remove, then say (#1643) ────────────────────────────────
//
// The same three steps as a push. A **plan** lists the cache and names everything it would
// remove and everything it keeps, and why; it asks after processes and removes nothing. A
// **sweep** is the only code in this path that removes a file, and a run without `--yes`
// never reaches it. **Rendering** prints the plan, then each failure as the sweep meets it,
// then the counts.

/// What `gc` asks of the machine. The seam a test replaces with one that records what it was
/// asked.
trait Sweeper {
    /// Whether the process a temporary is named for is still running.
    fn still_writing(&self, l: &vault::Leftover) -> bool;
    /// Remove one file from the cache or a store.
    fn remove(&self, path: &Path) -> std::io::Result<()>;
    /// The time a store temporary's age is measured to.
    fn now(&self) -> std::time::SystemTime;
    /// When a file in a store was last written.
    fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime>;
}

impl Sweeper for Disk {
    fn still_writing(&self, l: &vault::Leftover) -> bool {
        still_writing(l)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }

    fn now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }

    fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime> {
        std::fs::symlink_metadata(path)?.modified()
    }
}

/// How long a `.part` file sits in a store before `gc` takes it for an interrupted write
/// (#1704). A put copies one artifact; a day is longer than any copy, and a younger file may
/// be a put running now on another machine that shares the directory.
const STORE_TEMPORARY_EXPIRES: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Whether a store temporary last written at `modified` is older than
/// [`STORE_TEMPORARY_EXPIRES`] at `now`. Exactly that old, written in the future, or of a time
/// that cannot be read, it is not: each is left.
fn expired(now: std::time::SystemTime, modified: &std::io::Result<std::time::SystemTime>) -> bool {
    modified.as_ref().is_ok_and(|m| {
        now.duration_since(*m)
            .is_ok_and(|age| age > STORE_TEMPORARY_EXPIRES)
    })
}

/// A directory one or more `file://` vaults name.
#[derive(Debug, PartialEq, Eq)]
struct StoreDir {
    /// `file://<dir>`, or the url itself when it names no directory.
    label: String,
    /// The vaults that name it, in order.
    vaults: Vec<String>,
    /// The directory, or why the url names none.
    root: std::result::Result<PathBuf, String>,
}

/// The directories the repository's `file://` vaults name, each once. A url of any other
/// scheme is skipped by its text: no store is opened and no client is built.
/// A `file:dir` url names a directory inside `repo`.
fn store_dirs(declared: &BTreeMap<String, vault::VaultConfig>, repo: &Path) -> Vec<StoreDir> {
    let mut out: Vec<StoreDir> = Vec::new();
    let mut seen: BTreeMap<PathBuf, usize> = BTreeMap::new();
    for (name, cfg) in declared {
        let root = match vault::anchor(&cfg.url, repo) {
            Ok(url) => vault::file_store_root(&url),
            Err(e) => Some(Err(e)),
        };
        let Some(root) = root else {
            continue;
        };
        let root = match root {
            Ok(root) => root,
            Err(e) => {
                out.push(StoreDir {
                    label: cfg.url.trim().to_string(),
                    vaults: vec![name.clone()],
                    root: Err(format!("{e:#}")),
                });
                continue;
            }
        };
        // Two spellings of one directory are one store, read once.
        let key = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        if let Some(&i) = seen.get(&key) {
            out[i].vaults.push(name.clone());
            continue;
        }
        seen.insert(key, out.len());
        out.push(StoreDir {
            label: vault::file_url(&root),
            vaults: vec![name.clone()],
            root: Ok(root),
        });
    }
    out
}

/// What a `gc` found in one store.
struct StorePlan {
    label: String,
    vaults: Vec<String>,
    root: PathBuf,
    /// Removed: temporaries older than [`STORE_TEMPORARY_EXPIRES`] — unless one is no longer
    /// by the time the sweep reaches it.
    expired: Vec<vault::Leftover>,
    /// Kept: not older, or of an age that cannot be read. Possibly a put in progress.
    recent: Vec<vault::Leftover>,
    /// Why the store could not be read, when it could not.
    unreadable: Option<String>,
}

impl StorePlan {
    fn is_clean(&self) -> bool {
        self.expired.is_empty() && self.recent.is_empty() && self.unreadable.is_none()
    }
}

/// Sort the temporaries in each store by age. Lists the stores; removes nothing.
fn plan_stores(stores: &[StoreDir], sweeper: &dyn Sweeper) -> Vec<StorePlan> {
    let now = sweeper.now();
    stores
        .iter()
        .map(|s| {
            let mut plan = StorePlan {
                label: s.label.clone(),
                vaults: s.vaults.clone(),
                root: s.root.clone().unwrap_or_default(),
                expired: Vec::new(),
                recent: Vec::new(),
                unreadable: None,
            };
            let listed = match &s.root {
                Ok(root) => vault::FileStore::new(root)
                    .temporaries()
                    .map_err(|e| format!("{e:#}")),
                Err(e) => Err(e.clone()),
            };
            match listed {
                Ok(temporaries) => {
                    (plan.expired, plan.recent) = temporaries
                        .into_iter()
                        .partition(|l| expired(now, &sweeper.modified(&l.path)));
                }
                Err(e) => plan.unreadable = Some(e),
            }
            plan
        })
        .collect()
}

/// What a `gc` would remove and what it keeps, settled before anything is removed.
struct GcPlan<'a> {
    cache: &'a Cache,
    /// How many digests this repository names, cached or not: the listing's second line. What
    /// the cache holds of them is kept, and is in neither list below.
    named: usize,
    /// Removed: what the cache holds that nothing here names, with its size.
    unreferenced: Vec<(ContentHash, u64)>,
    /// Removed: temporaries whose process has exited — unless one has started under that pid
    /// by the time the sweep reaches it.
    stale: Vec<vault::Leftover>,
    /// Kept because its process is running: a write in progress.
    writing: Vec<vault::Leftover>,
    /// Each `file://` store the repository declares, once.
    stores: Vec<StorePlan>,
}

impl GcPlan<'_> {
    /// Whether there is nothing for `--yes` to remove.
    fn removes_nothing(&self) -> bool {
        self.unreferenced.is_empty()
            && self.stale.is_empty()
            && self.stores.iter().all(|s| s.expired.is_empty())
    }

    /// How many stores could not be read.
    fn unreadable(&self) -> usize {
        self.stores
            .iter()
            .filter(|s| s.unreadable.is_some())
            .count()
    }
}

/// Sort what the cache holds against the live set, and every temporary by whether its process
/// is still running. Lists the cache; removes nothing.
fn plan_gc<'a>(
    cache: &'a Cache,
    live: &std::collections::BTreeSet<ContentHash>,
    stores: &[StoreDir],
    sweeper: &dyn Sweeper,
) -> Result<GcPlan<'a>> {
    let mut unreferenced = Vec::new();
    for hash in cache.entries()? {
        if live.contains(&hash) {
            continue;
        }
        let bytes = std::fs::metadata(cache.path_of(&hash))
            .map(|m| m.len())
            .unwrap_or(0);
        unreferenced.push((hash, bytes));
    }
    let (stale, writing): (Vec<vault::Leftover>, Vec<vault::Leftover>) = cache
        .leftovers()?
        .into_iter()
        .partition(|l| !sweeper.still_writing(l));
    Ok(GcPlan {
        cache,
        named: live.len(),
        unreferenced,
        stale,
        writing,
        stores: plan_stores(stores, sweeper),
    })
}

/// What a plan says before anything is removed: the cache, what it holds, and — without
/// `--yes` — that nothing was deleted and why the list wants reading first.
fn gc_listing(plan: &GcPlan<'_>, yes: bool) -> String {
    let mut out = String::new();
    let (unreferenced, stale, writing) = (&plan.unreferenced, &plan.stale, &plan.writing);
    let _ = writeln!(out, "{}", plan.cache.root().display());
    let _ = writeln!(
        out,
        "  {} artifact{} named by this repository",
        plan.named,
        if plan.named == 1 { "" } else { "s" }
    );
    if unreferenced.is_empty() {
        let _ = writeln!(out, "  nothing unreferenced.");
        if !stale.is_empty() {
            let _ = writeln!(out);
        }
    } else {
        let total: u64 = unreferenced.iter().map(|(_, b)| b).sum();
        let _ = writeln!(
            out,
            "  {} unreferenced, {}",
            unreferenced.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for (hash, bytes) in unreferenced {
            let _ = writeln!(out, "  {hash}  {}", human_size(*bytes));
        }
        if !stale.is_empty() || !writing.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !stale.is_empty() {
        let total: u64 = stale.iter().map(|l| l.bytes).sum();
        let _ = writeln!(
            out,
            "  {} left by an interrupted write, {}",
            stale.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for l in stale {
            let _ = writeln!(
                out,
                "  {}  {}",
                leftover_name(plan.cache, l),
                human_size(l.bytes)
            );
        }
        if !writing.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !writing.is_empty() {
        let _ = writeln!(
            out,
            "  {} still being written by a running process, left alone",
            writing.len()
        );
    }
    for store in plan.stores.iter().filter(|s| !s.is_clean()) {
        store_listing(&mut out, store);
    }
    if plan.removes_nothing() {
        return out;
    }
    let _ = writeln!(out);

    if !yes {
        let _ = writeln!(
            out,
            "Nothing was deleted. `yidam vault gc --yes` deletes the above."
        );
        if !unreferenced.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "  Read the list first. This cache is shared by every yidam repository on this\n  \
                 machine, and an artifact another one names looks exactly like an orphan from\n  \
                 here. Most of the time that costs a re-fetch — but an artifact recorded\n  \
                 `vault: none` is in a cache and nowhere else by decision, and deleting one\n  \
                 deletes the only copy."
            );
        }
    }
    out
}

/// One store's part of the listing. Nothing for a clean store, so a repository whose stores
/// hold no temporary lists what it listed before #1704.
fn store_listing(out: &mut String, store: &StorePlan) {
    let names = store
        .vaults
        .iter()
        .map(|v| format!("`{v}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let noun = if store.vaults.len() == 1 {
        "vault"
    } else {
        "vaults"
    };
    let _ = writeln!(out);
    let _ = writeln!(out, "{}  ({noun} {names})", store.label);
    if let Some(e) = &store.unreadable {
        let _ = writeln!(out, "  could not be read: {e}");
        return;
    }
    if !store.expired.is_empty() {
        let total: u64 = store.expired.iter().map(|l| l.bytes).sum();
        let _ = writeln!(
            out,
            "  {} left by an interrupted write over 24 hours ago, {}",
            store.expired.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for l in &store.expired {
            let _ = writeln!(
                out,
                "  {}  {}",
                store_temporary_name(store, l),
                human_size(l.bytes)
            );
        }
        if !store.recent.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !store.recent.is_empty() {
        let _ = writeln!(
            out,
            "  {} not over 24 hours old, possibly a write in progress, left alone",
            store.recent.len()
        );
    }
}

/// A store temporary's path under the store's directory, which the listing has printed.
fn store_temporary_name(store: &StorePlan, l: &vault::Leftover) -> String {
    crate::paths::rel_to(&store.root, &l.path)
}

/// One thing a sweep did, in the order it did it.
#[derive(Debug, PartialEq, Eq)]
enum GcStep {
    Removed(ContentHash, u64),
    Unremoved {
        hash: ContentHash,
        error: String,
    },
    /// Every unreferenced artifact has been tried, the line between the two halves of a sweep.
    /// Taken only when the plan named one.
    Reclaimed {
        removed: usize,
        freed: u64,
        failed: usize,
    },
    Swept(vault::Leftover),
    /// Its process had exited when the plan was made, and one is running under its pid now.
    Spared(vault::Leftover),
    Unswept {
        name: String,
        error: String,
    },
    /// Removed from a store: older than a day when the plan was made and when it was reached.
    Expired(vault::Leftover),
    /// Left in a store: not older than a day when it was reached, or of an age that could not
    /// be read then.
    Renewed(vault::Leftover),
    /// Gone from a store before it was removed: its put finished. Not a failure.
    Finished(vault::Leftover),
    /// A damaged copy removed from the cache (#2198).
    Cleared(ContentHash, u64),
    /// A damaged copy left: when the sweep reached it, it hashed to its name, or was gone.
    Mended(ContentHash),
}

/// What a sweep did.
struct GcOutcome {
    steps: Vec<GcStep>,
}

impl GcOutcome {
    fn swept(&self) -> (usize, u64) {
        self.steps.iter().fold((0, 0), |(n, b), s| match s {
            GcStep::Swept(l) => (n + 1, b + l.bytes),
            _ => (n, b),
        })
    }

    fn unswept(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Unswept { .. }))
            .count()
    }

    fn spared(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Spared(_)))
            .count()
    }

    fn failed(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Unremoved { .. } | GcStep::Unswept { .. }))
            .count()
    }
}

/// A run's error: how many files the plan said to remove are still there, and how many stores
/// could not be read, with or without `--yes`.
fn gc_verdict(failed: usize, unreadable: usize) -> Result<()> {
    let mut said = Vec::new();
    if failed > 0 {
        said.push(format!("{failed} could not be removed"));
    }
    if unreadable > 0 {
        said.push(format!(
            "{unreadable} store{} could not be read",
            if unreadable == 1 { "" } else { "s" }
        ));
    }
    if !said.is_empty() {
        bail!("{}.", said.join("; "));
    }
    Ok(())
}

/// What `--yes` buys: the sweep, and nothing without it. `None` is a run that removed nothing
/// because it was not told to, or because the plan names nothing to remove.
fn reclaim(
    plan: &GcPlan<'_>,
    yes: bool,
    sweeper: &dyn Sweeper,
    emit: &mut dyn FnMut(&GcStep),
) -> Option<GcOutcome> {
    if !yes || plan.removes_nothing() {
        return None;
    }
    Some(sweep_gc(plan, sweeper, emit))
}

/// Remove what the plan names: the only code in `gc` that removes a file.
///
/// A file that cannot be removed is reported and the sweep goes on to the next; the count of
/// them is the run's error. Each stale temporary's process is asked about again just before
/// its removal: a process that started since the listing may hold the same pid.
fn sweep_gc(plan: &GcPlan<'_>, sweeper: &dyn Sweeper, emit: &mut dyn FnMut(&GcStep)) -> GcOutcome {
    let mut log = Log::new(emit);
    let (mut removed, mut freed, mut failed) = (0usize, 0u64, 0usize);
    for (hash, bytes) in &plan.unreferenced {
        match sweeper.remove(&plan.cache.path_of(hash)) {
            Ok(()) => {
                removed += 1;
                freed += bytes;
                log.push(GcStep::Removed(hash.clone(), *bytes));
            }
            Err(e) => {
                failed += 1;
                log.push(GcStep::Unremoved {
                    hash: hash.clone(),
                    error: e.to_string(),
                });
            }
        }
    }
    if !plan.unreferenced.is_empty() {
        log.push(GcStep::Reclaimed {
            removed,
            freed,
            failed,
        });
    }
    for l in &plan.stale {
        if sweeper.still_writing(l) {
            log.push(GcStep::Spared(l.clone()));
            continue;
        }
        match sweeper.remove(&l.path) {
            Ok(()) => log.push(GcStep::Swept(l.clone())),
            Err(e) => log.push(GcStep::Unswept {
                name: leftover_name(plan.cache, l),
                error: e.to_string(),
            }),
        }
    }
    // A store temporary's age is asked again just before its removal: a put that started
    // since the listing may have written one under the same name.
    for l in plan.stores.iter().flat_map(|s| &s.expired) {
        let modified = sweeper.modified(&l.path);
        if modified
            .as_ref()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            log.push(GcStep::Finished(l.clone()));
            continue;
        }
        if !expired(sweeper.now(), &modified) {
            log.push(GcStep::Renewed(l.clone()));
            continue;
        }
        match sweeper.remove(&l.path) {
            Ok(()) => log.push(GcStep::Expired(l.clone())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log.push(GcStep::Finished(l.clone()));
            }
            Err(e) => log.push(GcStep::Unswept {
                name: l.path.display().to_string(),
                error: e.to_string(),
            }),
        }
    }
    GcOutcome { steps: log.steps }
}

/// What a sweep says on stdout the moment a step is done: the artifact line, and nothing for
/// the others. A removal that failed is counted on the line that counts the removals, so a
/// reader of stdout alone does not take a run in which none succeeded for one that did.
fn gc_step_text(step: &GcStep) -> Option<String> {
    match step {
        GcStep::Reclaimed {
            removed,
            freed,
            failed,
        } => Some(format!(
            "Removed {removed} artifact(s), {}{}.",
            human_size(*freed),
            could_not_be_removed(*failed)
        )),
        _ => None,
    }
}

/// `; 2 could not be removed` after a count of removals, and nothing when none failed.
fn could_not_be_removed(failed: usize) -> String {
    if failed == 0 {
        String::new()
    } else {
        format!("; {failed} could not be removed")
    }
}

fn render_gc_step(step: &GcStep) {
    if let Some(text) = gc_step_text(step) {
        println!("{text}");
    }
    match step {
        GcStep::Unremoved { hash, error } => {
            crate::stderr::log_line!("could not remove {hash}: {error}")
        }
        GcStep::Unswept { name, error } => {
            crate::stderr::log_line!("could not remove {name}: {error}")
        }
        GcStep::Reclaimed { .. }
        | GcStep::Removed(..)
        | GcStep::Swept(_)
        | GcStep::Spared(_)
        | GcStep::Expired(_)
        | GcStep::Renewed(_)
        | GcStep::Finished(_)
        | GcStep::Cleared(..)
        | GcStep::Mended(_) => {}
    }
}

/// The lines after a sweep: what it did with the temporaries.
fn gc_summary(plan: &GcPlan<'_>, outcome: &GcOutcome) -> String {
    let mut out = String::new();
    if !plan.stale.is_empty() {
        let (swept, bytes) = outcome.swept();
        let _ = writeln!(
            out,
            "Removed {swept} interrupted write(s), {}{}.",
            human_size(bytes),
            could_not_be_removed(outcome.unswept())
        );
    }
    let spared = outcome.spared();
    if spared > 0 {
        let _ = writeln!(
            out,
            "Left {spared} alone: a running process now has its pid."
        );
    }
    for store in plan.stores.iter().filter(|s| !s.expired.is_empty()) {
        // A step is this store's when this store's plan listed its file. A prefix test would
        // also claim the files of a store nested inside this one.
        let mine = |l: &vault::Leftover| store.expired.iter().any(|e| e.path == l.path);
        let named = |name: &str| {
            store
                .expired
                .iter()
                .any(|e| e.path.display().to_string() == name)
        };
        let (mut removed, mut bytes, mut failed, mut left) = (0usize, 0u64, 0usize, 0usize);
        for step in &outcome.steps {
            match step {
                GcStep::Expired(l) if mine(l) => {
                    removed += 1;
                    bytes += l.bytes;
                }
                GcStep::Renewed(l) | GcStep::Finished(l) if mine(l) => left += 1,
                GcStep::Unswept { name, .. } if named(name) => failed += 1,
                _ => {}
            }
        }
        let _ = writeln!(
            out,
            "Removed {removed} interrupted write(s) from {}, {}{}.",
            store.label,
            human_size(bytes),
            could_not_be_removed(failed)
        );
        if left > 0 {
            let _ = writeln!(
                out,
                "Left {left} in {}: not over 24 hours old when reached, or already gone.",
                store.label
            );
        }
    }
    out
}

// ── gc --damaged: the copies whose bytes are wrong (#2198) ───────────────────

/// **`gc --damaged`: delete the cached copies whose bytes do not hash to their name.**
///
/// `pull --verify` (#2192) replaces a damaged copy when a vault holds the artifact. A copy
/// recorded `vault: none`, or one whose store lost it, has nothing to replace it, and plain
/// `gc` keeps it because the corpus names it. This is the sweep that reaches it.
///
/// It touches nothing else: no orphan and no temporary. Deleting a damaged copy loses nothing,
/// in this repository or any other sharing the cache, because no reader can use its bytes. So
/// the remedy `verify` prints can name it without also naming the orphan hazard.
///
/// It reads every byte in the cache, which is the cost of asking.
fn gc_damaged(root: &Path, yes: bool) -> Result<()> {
    let cache = cache()?;
    let plan = plan_damaged(&cache, &live_set(root)?)?;
    print!("{}", damaged_listing(&plan, yes));
    if !yes || plan.damaged.is_empty() {
        return Ok(());
    }
    let steps = sweep_damaged(&plan, &Disk, &mut render_gc_step);
    print!("{}", damaged_summary(&steps));
    let failed = steps
        .iter()
        .filter(|s| matches!(s, GcStep::Unremoved { .. }))
        .count();
    gc_verdict(failed, 0)
}

/// One cached copy whose bytes do not hash to the name it is filed under.
#[derive(Debug, PartialEq, Eq)]
struct DamagedCopy {
    /// The name it is filed under.
    hash: ContentHash,
    /// What its bytes hash to.
    found: ContentHash,
    bytes: u64,
    /// Whether a committed file in this repository names it.
    named: bool,
}

/// What a `gc --damaged` found, settled before anything is removed.
struct DamagedPlan<'a> {
    cache: &'a Cache,
    /// How many cached artifacts were re-hashed.
    checked: usize,
    damaged: Vec<DamagedCopy>,
}

/// Re-hash every artifact in the cache. Reads the cache; removes nothing.
fn plan_damaged<'a>(
    cache: &'a Cache,
    live: &std::collections::BTreeSet<ContentHash>,
) -> Result<DamagedPlan<'a>> {
    let entries = cache.entries()?;
    let mut damaged = Vec::new();
    for hash in &entries {
        if let vault::Verdict::Corrupt { found } = cache.verify(hash)? {
            let bytes = std::fs::metadata(cache.path_of(hash))
                .map(|m| m.len())
                .unwrap_or(0);
            damaged.push(DamagedCopy {
                hash: hash.clone(),
                found,
                bytes,
                named: live.contains(hash),
            });
        }
    }
    Ok(DamagedPlan {
        cache,
        checked: entries.len(),
        damaged,
    })
}

/// What a `gc --damaged` plan says before anything is removed.
fn damaged_listing(plan: &DamagedPlan<'_>, yes: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}", plan.cache.root().display());
    let _ = writeln!(
        out,
        "  {} cached artifact{} re-hashed",
        plan.checked,
        if plan.checked == 1 { "" } else { "s" }
    );
    if plan.damaged.is_empty() {
        let _ = writeln!(out, "  nothing damaged.");
        return out;
    }
    let total: u64 = plan.damaged.iter().map(|d| d.bytes).sum();
    let _ = writeln!(
        out,
        "  {} damaged, {}",
        plan.damaged.len(),
        human_size(total)
    );
    let _ = writeln!(out);
    for d in &plan.damaged {
        let named = if d.named {
            ", named by this repository"
        } else {
            ""
        };
        let _ = writeln!(out, "  {}  {}{named}", d.hash, human_size(d.bytes));
        let _ = writeln!(out, "    hashes to {}", d.found);
    }
    let _ = writeln!(out);
    if !yes {
        let _ = writeln!(
            out,
            "Nothing was deleted. `yidam vault gc --damaged --yes` deletes the above."
        );
        let _ = writeln!(out);
    }
    let _ = writeln!(
        out,
        "  No repository can use a damaged copy, so deleting one loses nothing. Then\n  \
         `yidam vault pull` fetches each one a vault holds. File one recorded\n  \
         `vault: none` again with `yidam vault put`."
    );
    out
}

/// Remove what the plan names. Each copy is re-hashed just before its removal: a
/// `pull --verify` since the listing may have put the right bytes there.
fn sweep_damaged(
    plan: &DamagedPlan<'_>,
    sweeper: &dyn Sweeper,
    emit: &mut dyn FnMut(&GcStep),
) -> Vec<GcStep> {
    let mut log = Log::new(emit);
    for d in &plan.damaged {
        match plan.cache.verify(&d.hash) {
            Ok(vault::Verdict::Corrupt { .. }) => {}
            Ok(vault::Verdict::Intact | vault::Verdict::Absent) => {
                log.push(GcStep::Mended(d.hash.clone()));
                continue;
            }
            Err(e) => {
                log.push(GcStep::Unremoved {
                    hash: d.hash.clone(),
                    error: format!("could not re-hash it: {e:#}"),
                });
                continue;
            }
        }
        match sweeper.remove(&plan.cache.path_of(&d.hash)) {
            Ok(()) => log.push(GcStep::Cleared(d.hash.clone(), d.bytes)),
            Err(e) => log.push(GcStep::Unremoved {
                hash: d.hash.clone(),
                error: e.to_string(),
            }),
        }
    }
    log.steps
}

/// The lines after a `gc --damaged` sweep.
fn damaged_summary(steps: &[GcStep]) -> String {
    let (mut removed, mut bytes, mut failed, mut mended) = (0usize, 0u64, 0usize, 0usize);
    for step in steps {
        match step {
            GcStep::Cleared(_, b) => {
                removed += 1;
                bytes += b;
            }
            GcStep::Unremoved { .. } => failed += 1,
            GcStep::Mended(_) => mended += 1,
            _ => {}
        }
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Removed {removed} damaged artifact(s), {}{}.",
        human_size(bytes),
        could_not_be_removed(failed)
    );
    if mended > 0 {
        let _ = writeln!(
            out,
            "Left {mended} alone: it hashed to its name when reached, or was gone."
        );
    }
    out
}

/// Whether the process a temporary is named for is still running — this one included, though
/// `gc` writes none.
fn still_writing(l: &vault::Leftover) -> bool {
    l.pid == std::process::id() || crate::staged::alive(l.pid, &l.path)
}

/// A temporary's path under the cache root, which the report has already printed.
fn leftover_name(cache: &Cache, l: &vault::Leftover) -> String {
    crate::paths::rel_to(cache.root(), &l.path)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use super::*;

    use super::super::tests::{cfg, filed, files_under, quiet};

    // ── gc against a real cache directory (#1643) ────────────────────────────

    /// A sweeper that removes for real, records every removal it is asked for, fails the one
    /// path it is told to, and reads a pid as running only when it is in `running`.
    #[derive(Default)]
    struct Recorder {
        removed: RefCell<Vec<PathBuf>>,
        running: RefCell<BTreeSet<u32>>,
        refuse: Option<PathBuf>,
        /// More paths the disk says no to.
        refuse_also: Vec<PathBuf>,
        /// When a store file was last written, by path: `None` is a time that cannot be read.
        /// A path not here answers with its real modification time.
        written: RefCell<BTreeMap<PathBuf, Option<std::time::SystemTime>>>,
    }

    /// The time every recorder reads as now, so no test depends on the wall clock.
    fn now() -> std::time::SystemTime {
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(2_000_000_000)
    }

    fn hours(n: u64) -> std::time::Duration {
        std::time::Duration::from_secs(n * 60 * 60)
    }

    impl Sweeper for Recorder {
        fn still_writing(&self, l: &vault::Leftover) -> bool {
            self.running.borrow().contains(&l.pid)
        }

        fn remove(&self, path: &Path) -> std::io::Result<()> {
            self.removed.borrow_mut().push(path.to_path_buf());
            if self.refuse.as_deref() == Some(path) || self.refuse_also.iter().any(|p| p == path) {
                return Err(std::io::Error::other("the disk said no"));
            }
            std::fs::remove_file(path)
        }

        fn now(&self) -> std::time::SystemTime {
            now()
        }

        fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime> {
            let real = std::fs::symlink_metadata(path)?.modified();
            match self.written.borrow().get(path) {
                Some(Some(t)) => Ok(*t),
                Some(None) => Err(std::io::Error::other("no modification time")),
                None => real,
            }
        }
    }

    /// The pid of a temporary whose process has exited, and of one whose process runs.
    const EXITED: u32 = 4242;
    const RUNNING: u32 = 4343;

    fn recorder() -> Recorder {
        let r = Recorder::default();
        r.running.borrow_mut().insert(RUNNING);
        r
    }

    /// Write `body` at `rel` under the cache root, as an interrupted write would leave it.
    fn left(cache: &Cache, rel: &str, body: &str) -> PathBuf {
        let p = cache.root().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    /// A temporary of a put or fetch, filed under the shard of `digest`.
    fn part(digest: &str, pid: u32) -> String {
        format!("sha256/{}/.{digest}.{pid}.part", &digest[..2])
    }

    fn on_disk(cache: &Cache) -> Vec<String> {
        let mut out: Vec<String> = files_under(cache.root())
            .iter()
            .map(|p| crate::paths::rel_to(cache.root(), p))
            .collect();
        out.sort();
        out
    }

    fn live(hashes: &[&ContentHash]) -> BTreeSet<ContentHash> {
        hashes.iter().map(|h| (*h).clone()).collect()
    }

    const HAZARD: &str =
        "  Read the list first. This cache is shared by every yidam repository on this
  machine, and an artifact another one names looks exactly like an orphan from
  here. Most of the time that costs a re-fetch — but an artifact recorded
  `vault: none` is in a cache and nowhere else by decision, and deleting one
  deletes the only copy.
";

    const NOTHING_DELETED: &str =
        "Nothing was deleted. `yidam vault gc --yes` deletes the above.\n";

    /// The listing of an empty cache — no directory at all — is the same with and without
    /// `--yes`, and there is nothing for `--yes` to do. A digest the repository names that the
    /// cache does not hold still counts as named.
    #[test]
    fn gc_lists_an_empty_cache_and_has_nothing_to_remove() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let named = ContentHash::of_bytes(b"not cached");
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&named]), &[], &r).unwrap();

        let want = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n",
            cache.root().display()
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());

        let empty = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        assert_eq!(
            gc_listing(&empty, true),
            format!(
                "{}\n  0 artifacts named by this repository\n  nothing unreferenced.\n",
                cache.root().display()
            )
        );
    }

    /// A cache holding only what the repository names keeps all of it, `--yes` or not.
    #[test]
    fn gc_keeps_a_cache_of_only_live_objects_whole() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let a = filed(&cache, tmp.path(), "a paper");
        let b = filed(&cache, tmp.path(), "another paper");
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&a, &b]), &[], &r).unwrap();

        assert!(plan.removes_nothing());
        assert!(plan.writing.is_empty());
        let want = format!(
            "{}\n  2 artifacts named by this repository\n  nothing unreferenced.\n",
            cache.root().display()
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(on_disk(&cache), before);
    }

    /// Unreferenced objects are listed with their sizes, and only a run without `--yes` says
    /// nothing was deleted and why the list wants reading first.
    #[test]
    fn gc_lists_unreferenced_objects_as_a_run_prints_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let mut orphans = [
            filed(&cache, tmp.path(), "nothing names this"),
            filed(&cache, tmp.path(), "nor this, which is longer"),
        ];
        orphans.sort();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &recorder()).unwrap();

        let size = |h: &ContentHash| std::fs::metadata(cache.path_of(h)).unwrap().len();
        let listed = format!(
            "{}\n  1 artifact named by this repository\n  2 unreferenced, 43 bytes\n\n  \
             {}  {} bytes\n  {}  {} bytes\n\n",
            cache.root().display(),
            orphans[0],
            size(&orphans[0]),
            orphans[1],
            size(&orphans[1]),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}\n{HAZARD}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// Temporaries an interrupted write left are listed by their path under the cache root;
    /// with nothing unreferenced there is no hazard to state.
    #[test]
    fn gc_lists_stale_temporaries_as_a_run_prints_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = part(paper.as_str(), EXITED);
        left(&cache, &stale, "partial");
        left(&cache, &format!(".index.{EXITED}.packing"), "packed");
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &recorder()).unwrap();

        let listed = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n\n  \
             2 left by an interrupted write, 13 bytes\n\n  .index.{EXITED}.packing  6 bytes\n  \
             {stale}  7 bytes\n\n",
            cache.root().display(),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// A temporary still being written is counted, never listed by name, and on its own leaves
    /// `--yes` nothing to do.
    #[test]
    fn gc_counts_a_write_in_progress_and_leaves_it_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let writing = part(paper.as_str(), RUNNING);
        left(&cache, &writing, "still writing");
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();

        assert!(plan.stale.is_empty());
        assert_eq!(plan.writing.len(), 1);
        let want = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n  \
             1 still being written by a running process, left alone\n",
            cache.root().display(),
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(on_disk(&cache), before);
    }

    /// Everything at once: live, unreferenced, stale, still being written, and two files that
    /// are not temporaries at all.
    fn crowded(tmp: &Path) -> (Cache, BTreeSet<ContentHash>, ContentHash) {
        let cache = Cache::at(tmp.join("cache"));
        let paper = filed(&cache, tmp, "a paper");
        let orphan = filed(&cache, tmp, "nothing names this");
        left(&cache, &part(paper.as_str(), EXITED), "partial");
        left(
            &cache,
            &format!(".bundle.{EXITED}.packing"),
            "packed bundle",
        );
        left(&cache, &part(paper.as_str(), RUNNING), "still writing");
        left(&cache, "sha256/de/.deadbeef.9.part", "not ours");
        left(&cache, "notes.txt", "not ours");
        (cache, live(&[&paper]), orphan)
    }

    #[test]
    fn gc_lists_a_crowded_cache_as_a_run_prints_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, orphan) = crowded(tmp.path());
        let paper = live.iter().next().unwrap().clone();
        let plan = plan_gc(&cache, &live, &[], &recorder()).unwrap();

        let listed = format!(
            "{}\n  1 artifact named by this repository\n  1 unreferenced, 18 bytes\n\n  \
             {orphan}  18 bytes\n\n  2 left by an interrupted write, 20 bytes\n\n  \
             .bundle.{EXITED}.packing  13 bytes\n  {}  7 bytes\n\n  \
             1 still being written by a running process, left alone\n\n",
            cache.root().display(),
            part(paper.as_str(), EXITED),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}\n{HAZARD}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// **Without `--yes` nothing is removed**: the sweep is never asked to remove a file, and
    /// every file is still there.
    #[test]
    fn a_gc_without_yes_asks_the_sweep_to_remove_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, _) = crowded(tmp.path());
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live, &[], &r).unwrap();
        assert!(!plan.removes_nothing(), "the plan has something to remove");

        let mut emitted = 0;
        assert!(reclaim(&plan, false, &r, &mut |_| emitted += 1).is_none());
        assert_eq!(emitted, 0);
        assert!(r.removed.borrow().is_empty(), "{:?}", r.removed.borrow());
        assert_eq!(on_disk(&cache), before);
    }

    /// **With `--yes` exactly what the plan named is removed**: every removal asked for is a
    /// path the plan listed, every path it listed is asked for, and what it keeps — the live
    /// object, the write in progress, the files that are not temporaries — is all still there.
    #[test]
    fn a_gc_with_yes_removes_exactly_what_the_plan_names_and_nothing_live() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, orphan) = crowded(tmp.path());
        let paper = live.iter().next().unwrap().clone();
        let r = recorder();
        let plan = plan_gc(&cache, &live, &[], &r).unwrap();

        let mut named: Vec<PathBuf> = plan
            .unreferenced
            .iter()
            .map(|(h, _)| cache.path_of(h))
            .chain(plan.stale.iter().map(|l| l.path.clone()))
            .collect();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        let mut asked = r.removed.borrow().clone();
        asked.sort();
        named.sort();
        assert_eq!(asked, named);
        assert_eq!(
            on_disk(&cache),
            [
                "notes.txt".to_string(),
                part(paper.as_str(), RUNNING),
                "sha256/de/.deadbeef.9.part".to_string(),
                format!("sha256/{}/{paper}", paper.shard()),
            ]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        assert_eq!(
            outcome.steps[..2],
            [
                GcStep::Removed(orphan, 18),
                GcStep::Reclaimed {
                    removed: 1,
                    freed: 18,
                    failed: 0
                }
            ]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 2 interrupted write(s), 20 bytes.\n"
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// A file that cannot be removed is reported, the sweep goes on to the rest, the counts
    /// leave it out, and the run fails naming how many are still there.
    #[test]
    fn a_gc_removal_that_fails_is_reported_and_the_sweep_goes_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let mut orphans = [
            filed(&cache, tmp.path(), "orphan one"),
            filed(&cache, tmp.path(), "orphan two"),
        ];
        orphans.sort();
        let stale = part(orphans[0].as_str(), EXITED);
        left(&cache, &stale, "partial");
        let r = Recorder {
            refuse: Some(cache.path_of(&orphans[0])),
            ..recorder()
        };
        let plan = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert_eq!(
            outcome.steps[..3],
            [
                GcStep::Unremoved {
                    hash: orphans[0].clone(),
                    error: "the disk said no".to_string()
                },
                GcStep::Removed(orphans[1].clone(), 10),
                GcStep::Reclaimed {
                    removed: 1,
                    freed: 10,
                    failed: 1
                },
            ]
        );
        assert_eq!(
            on_disk(&cache),
            vec![format!("sha256/{}/{}", orphans[0].shard(), orphans[0])]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 1 interrupted write(s), 7 bytes.\n"
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "1 could not be removed."
        );
    }

    /// **A run in which every removal failed does not read as one that removed something
    /// (#1864).** The artifact line and the temporaries' line each say how many could not be
    /// removed, and say nothing of it when none failed.
    #[test]
    fn a_gc_run_in_which_every_removal_failed_says_so_where_it_counts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let orphan = filed(&cache, tmp.path(), "orphan");
        let other = filed(&cache, tmp.path(), "another orphan");
        let stale = left(&cache, &part(orphan.as_str(), EXITED), "partial");
        let r = Recorder {
            refuse: Some(cache.path_of(&orphan)),
            refuse_also: vec![cache.path_of(&other), stale],
            ..recorder()
        };
        let plan = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        let mut said = Vec::new();
        let outcome = reclaim(&plan, true, &r, &mut |s| said.extend(gc_step_text(s))).unwrap();

        assert_eq!(
            said,
            ["Removed 0 artifact(s), 0 bytes; 2 could not be removed."]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 0 interrupted write(s), 0 bytes; 1 could not be removed.\n"
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "3 could not be removed."
        );
        assert_eq!(
            gc_step_text(&GcStep::Reclaimed {
                removed: 3,
                freed: 30,
                failed: 0
            })
            .as_deref(),
            Some("Removed 3 artifact(s), 30 bytes.")
        );
    }

    /// A stale temporary is asked about again just before it is removed: one whose pid a
    /// process took since the plan is left alone, and the summary says so.
    #[test]
    fn a_gc_spares_a_temporary_whose_pid_is_running_by_the_time_it_is_reached() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();
        assert_eq!(plan.stale.len(), 1);

        r.running.borrow_mut().insert(EXITED);
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert!(r.removed.borrow().is_empty());
        assert!(stale.is_file());
        assert!(matches!(outcome.steps[..], [GcStep::Spared(_)]));
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 0 interrupted write(s), 0 bytes.\n\
             Left 1 alone: a running process now has its pid.\n"
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// The machine's own answer: a temporary named for this process is a write in progress.
    #[test]
    fn the_disk_reads_a_temporary_of_this_process_as_still_being_written() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let digest = ContentHash::of_bytes(b"x");
        left(&cache, &part(digest.as_str(), std::process::id()), "mine");
        let plan = plan_gc(&cache, &live(&[]), &[], &Disk).unwrap();
        assert!(plan.stale.is_empty());
        assert_eq!(plan.writing.len(), 1);
        assert!(plan.removes_nothing());
    }

    // ── gc in a file:// store (#1704) ────────────────────────────────────────

    fn declared(urls: &[(&str, &str)]) -> BTreeMap<String, vault::VaultConfig> {
        urls.iter()
            .map(|(name, url)| {
                let mut c = cfg("anyone", &[]);
                c.url = url.to_string();
                (name.to_string(), c)
            })
            .collect()
    }

    /// A store directory under `tmp`, declared as `[vault.default]`.
    fn store_in(tmp: &Path) -> (PathBuf, Vec<StoreDir>) {
        let root = tmp.join("store");
        std::fs::create_dir_all(&root).unwrap();
        let url = vault::file_url(&root);
        (
            root,
            store_dirs(&declared(&[("default", &url)]), Path::new("/repo")),
        )
    }

    /// Write a store temporary for `digest`, as an interrupted put leaves it, and record when
    /// the recorder says it was written.
    fn left_in_store(
        r: &Recorder,
        root: &Path,
        digest: &str,
        pid: u32,
        written: Option<std::time::SystemTime>,
    ) -> PathBuf {
        // A component at a time, so its text is the one a directory listing gives.
        let p: PathBuf = std::iter::once(root.as_os_str())
            .chain(part(digest, pid).split('/').map(std::ffi::OsStr::new))
            .collect();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "partial").unwrap();
        r.written.borrow_mut().insert(p.clone(), written);
        p
    }

    /// Every edge of the age rule at once: over a day is an interrupted write; exactly a day,
    /// under a day, in the future, and a time that cannot be read are all left.
    fn aged_store(tmp: &Path, r: &Recorder) -> (PathBuf, Vec<StoreDir>, PathBuf) {
        let (root, stores) = store_in(tmp);
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let old = left_in_store(r, &root, &digest, 1, Some(now() - hours(25)));
        left_in_store(r, &root, &digest, 2, Some(now() - hours(24)));
        left_in_store(r, &root, &digest, 3, Some(now() - hours(1)));
        left_in_store(r, &root, &digest, 4, Some(now() + hours(1)));
        left_in_store(r, &root, &digest, 5, None);
        // Old, and not a name `put` writes.
        let other = root.join(format!("sha256/{}/notes.txt", &digest[..2]));
        std::fs::write(&other, "not ours").unwrap();
        r.written
            .borrow_mut()
            .insert(other, Some(now() - hours(100)));
        (root, stores, old)
    }

    #[test]
    fn a_store_temporary_is_expired_only_when_strictly_older_than_a_day() {
        let at = now();
        let read = |t: std::time::SystemTime| expired(at, &Ok(t));
        assert!(read(at - hours(24) - std::time::Duration::from_secs(1)));
        assert!(!read(at - hours(24)), "exactly a day is left");
        assert!(!read(at - hours(23)));
        assert!(!read(at + hours(1)), "written in the future is left");
        assert!(!expired(at, &Err(std::io::Error::other("unreadable"))));
    }

    /// A store's temporaries are listed under the store's url and the vault that names it, by
    /// their path in the store; a file of another name is neither listed nor counted.
    #[test]
    fn gc_lists_a_store_temporary_by_its_age() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, old) = aged_store(tmp.path(), &r);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();

        assert_eq!(plan.stores.len(), 1);
        assert_eq!(
            plan.stores[0]
                .expired
                .iter()
                .map(|l| &l.path)
                .collect::<Vec<_>>(),
            [&old]
        );
        assert_eq!(plan.stores[0].recent.len(), 4);
        let listed = format!(
            "{}\n  0 artifacts named by this repository\n  nothing unreferenced.\n\n\
             {}  (vault `default`)\n  \
             1 left by an interrupted write over 24 hours ago, 7 bytes\n\n  {}  7 bytes\n\n  \
             4 not over 24 hours old, possibly a write in progress, left alone\n\n",
            cache.root().display(),
            vault::file_url(&root),
            crate::paths::rel_to(&root, &old),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// **Without `--yes` nothing in a store is removed.**
    #[test]
    fn a_gc_without_yes_removes_nothing_from_a_store() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, _) = aged_store(tmp.path(), &r);
        let before = files_under(&root);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert!(!plan.removes_nothing());

        assert!(reclaim(&plan, false, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(files_under(&root), before);
    }

    /// **With `--yes` only the temporary over a day old goes**: the four the age rule leaves
    /// and the file of another name are all still there.
    #[test]
    fn a_gc_with_yes_removes_only_the_store_temporary_over_a_day_old() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, old) = aged_store(tmp.path(), &r);
        let before = files_under(&root);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();

        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert_eq!(*r.removed.borrow(), std::slice::from_ref(&old));
        let mut want = before;
        want.retain(|p| p != &old);
        assert_eq!(files_under(&root), want);
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 1 interrupted write(s) from {}, 7 bytes.\n",
                vault::file_url(&root)
            )
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// **The age is asked again just before each removal.** One temporary was rewritten since
    /// the plan, one cannot be read now, and one is gone because its put finished: none is
    /// removed, and none is a failure.
    #[test]
    fn a_gc_asks_a_store_temporary_its_age_again_before_removing_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores) = store_in(tmp.path());
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let day_old = Some(now() - hours(30));
        let rewritten = left_in_store(&r, &root, &digest, 1, day_old);
        let unread = left_in_store(&r, &root, &digest, 2, day_old);
        let finished = left_in_store(&r, &root, &digest, 3, day_old);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert_eq!(plan.stores[0].expired.len(), 3);

        r.written
            .borrow_mut()
            .insert(rewritten.clone(), Some(now() - hours(1)));
        r.written.borrow_mut().insert(unread.clone(), None);
        std::fs::remove_file(&finished).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert!(r.removed.borrow().is_empty(), "{:?}", r.removed.borrow());
        assert!(rewritten.is_file() && unread.is_file());
        assert!(
            matches!(
                outcome.steps[..],
                [GcStep::Renewed(_), GcStep::Renewed(_), GcStep::Finished(_)]
            ),
            "{:?}",
            outcome.steps
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 0 interrupted write(s) from {0}, 0 bytes.\n\
                 Left 3 in {0}: not over 24 hours old when reached, or already gone.\n",
                vault::file_url(&root)
            )
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// A store temporary that cannot be removed is named by its full path, and fails the run.
    #[test]
    fn a_store_temporary_that_cannot_be_removed_fails_the_run() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let (root, stores) = store_in(tmp.path());
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let mut r = recorder();
        let stuck = left_in_store(&r, &root, &digest, 1, Some(now() - hours(30)));
        r.refuse = Some(stuck.clone());
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert_eq!(
            outcome.steps,
            [GcStep::Unswept {
                name: stuck.display().to_string(),
                error: "the disk said no".to_string()
            }]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 0 interrupted write(s) from {}, 0 bytes; 1 could not be removed.\n",
                vault::file_url(&root)
            )
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "1 could not be removed."
        );
    }

    /// **A store inside another store counts only its own files.** Each step belongs to the
    /// store whose plan listed it, not to every store whose directory its path starts with:
    /// the outer store's line counts neither the inner store's removal nor its failure.
    #[test]
    fn a_store_inside_another_counts_only_its_own_temporaries() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let outer = tmp.path().join("vault");
        let inner = outer.join("sources");
        std::fs::create_dir_all(&inner).unwrap();
        let stores = store_dirs(
            &declared(&[
                ("default", &vault::file_url(&outer)),
                ("sources", &vault::file_url(&inner)),
            ]),
            Path::new("/repo"),
        );
        assert_eq!(stores.len(), 2, "{stores:?}");
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let day_old = Some(now() - hours(30));
        let mut r = recorder();
        left_in_store(&r, &outer, &digest, 1, day_old);
        let theirs = left_in_store(&r, &inner, &digest, 2, day_old);
        std::fs::write(&theirs, "unfinished").unwrap();
        let stuck = left_in_store(&r, &inner, &digest, 3, day_old);
        r.refuse = Some(stuck);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert_eq!(plan.stores[0].expired.len(), 1);
        assert_eq!(plan.stores[1].expired.len(), 2);

        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 1 interrupted write(s) from {}, 7 bytes.\n\
                 Removed 1 interrupted write(s) from {}, 10 bytes; 1 could not be removed.\n",
                vault::file_url(&outer),
                vault::file_url(&inner)
            )
        );
    }

    /// **A clean store changes nothing in the listing**, and neither does a store whose
    /// directory does not exist: the cache's listing is what it was before #1704.
    #[test]
    fn a_clean_or_absent_store_adds_nothing_to_the_listing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let (root, mut stores) = store_in(tmp.path());
        let held = root.join(format!("sha256/{}/{paper}", paper.shard()));
        std::fs::create_dir_all(held.parent().unwrap()).unwrap();
        std::fs::write(&held, "a paper").unwrap();
        let absent = vault::file_url(&tmp.path().join("nowhere"));
        stores.extend(store_dirs(
            &declared(&[("sources", &absent)]),
            Path::new("/repo"),
        ));
        assert_eq!(stores.len(), 2);

        let without = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();
        let with = plan_gc(&cache, &live(&[&paper]), &stores, &r).unwrap();
        for yes in [false, true] {
            assert_eq!(gc_listing(&with, yes), gc_listing(&without, yes));
        }
        let outcome = reclaim(&with, true, &r, &mut quiet).unwrap();
        assert_eq!(
            gc_summary(&with, &outcome),
            "Removed 1 interrupted write(s), 7 bytes.\n"
        );
        assert!(gc_verdict(outcome.failed(), with.unreadable()).is_ok());
    }

    /// **Only a `file://` url is read, and each directory once.** A vault of an unknown scheme
    /// is skipped by its text; two vaults naming one directory, one of them by another
    /// spelling, are one store; a `file://` url that names no directory is kept, to be
    /// reported as a store that cannot be read.
    #[test]
    fn gc_reads_each_file_store_directory_once_and_no_other_scheme() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("store");
        std::fs::create_dir_all(&root).unwrap();
        let spelled = vault::file_url(&root);
        let respelled = format!("{}/../store", vault::file_url(&root));
        let dirs = store_dirs(
            &declared(&[
                ("a", &spelled),
                ("b", "ftp://example.invalid/vault"),
                ("c", &respelled),
                ("d", "file://relative/dir"),
            ]),
            Path::new("/repo"),
        );

        assert_eq!(dirs.len(), 2, "{dirs:?}");
        assert_eq!(dirs[0].vaults, ["a", "c"]);
        assert_eq!(dirs[0].label, spelled);
        assert_eq!(dirs[0].root.as_ref().unwrap(), &root);
        assert_eq!(dirs[1].vaults, ["d"]);
        assert!(
            dirs[1].root.as_ref().unwrap_err().contains("absolute"),
            "{dirs:?}"
        );
    }

    /// **A store that cannot be read is listed with the reason and fails the run**, with or
    /// without `--yes`; the cache is still swept.
    #[cfg(unix)]
    #[test]
    fn a_store_that_cannot_be_read_is_listed_and_fails_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let (root, stores) = store_in(tmp.path());
        let sealed = root.join("sha256");
        std::fs::create_dir_all(&sealed).unwrap();
        std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o000)).unwrap();
        // As root a sealed directory stops nothing, and there is nothing to assert.
        let readable = std::fs::read_dir(&sealed).is_ok();
        let plan = plan_gc(&cache, &live(&[&paper]), &stores, &r);
        std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o755)).unwrap();
        if readable {
            return;
        }
        let plan = plan.unwrap();

        assert_eq!(plan.unreadable(), 1);
        let said = gc_listing(&plan, false);
        let head = format!(
            "\n{}  (vault `default`)\n  could not be read: reading ",
            vault::file_url(&root)
        );
        assert!(said.contains(&head), "{said}");
        assert_eq!(
            gc_verdict(0, plan.unreadable()).unwrap_err().to_string(),
            "1 store could not be read."
        );
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert!(!stale.exists(), "the cache is still swept");
        assert_eq!(
            gc_verdict(outcome.failed(), plan.unreadable())
                .unwrap_err()
                .to_string(),
            "1 store could not be read."
        );
        assert_eq!(
            gc_verdict(2, 2).unwrap_err().to_string(),
            "2 could not be removed; 2 stores could not be read."
        );
    }

    // ── gc --damaged (#2198) ─────────────────────────────────────────────────

    /// Overwrite the cached copy of `hash` with other bytes, and say what they hash to.
    fn damage(cache: &Cache, hash: &ContentHash, body: &str) -> ContentHash {
        std::fs::write(cache.path_of(hash), body).unwrap();
        ContentHash::of_bytes(body.as_bytes())
    }

    /// A cache in which every copy is intact has nothing damaged, and the listing says it
    /// re-hashed them.
    #[test]
    fn gc_damaged_finds_nothing_in_an_intact_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let a = filed(&cache, tmp.path(), "a paper");
        filed(&cache, tmp.path(), "an orphan");
        let plan = plan_damaged(&cache, &live(&[&a])).unwrap();
        assert!(plan.damaged.is_empty());
        assert_eq!(
            damaged_listing(&plan, false),
            format!(
                "{}\n  2 cached artifacts re-hashed\n  nothing damaged.\n",
                cache.root().display()
            )
        );
    }

    /// `--damaged` lists a damaged copy whether or not the repository names it, and nothing
    /// else: not the intact orphan and not the interrupted write, which plain `gc` would list.
    /// Without `--yes` it deletes nothing; with it, exactly the damaged copies go.
    #[test]
    fn gc_damaged_removes_only_the_damaged_copies() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let intact = filed(&cache, tmp.path(), "an intact paper");
        let named = filed(&cache, tmp.path(), "a named paper");
        let orphan = filed(&cache, tmp.path(), "a damaged orphan");
        let kept = filed(&cache, tmp.path(), "an intact orphan");
        let stale = left(&cache, &part(intact.as_str(), EXITED), "half");
        let named_found = damage(&cache, &named, "rot");
        let orphan_found = damage(&cache, &orphan, "more rot");

        let plan = plan_damaged(&cache, &live(&[&intact, &named])).unwrap();
        assert_eq!(plan.checked, 4);
        let mut got: Vec<(ContentHash, ContentHash, bool)> = plan
            .damaged
            .iter()
            .map(|d| (d.hash.clone(), d.found.clone(), d.named))
            .collect();
        got.sort();
        let mut want = vec![
            (named.clone(), named_found.clone(), true),
            (orphan.clone(), orphan_found.clone(), false),
        ];
        want.sort();
        assert_eq!(got, want);

        let mut rows = String::new();
        for d in &plan.damaged {
            let tag = if d.named {
                ", named by this repository"
            } else {
                ""
            };
            let _ = write!(
                rows,
                "  {}  {}{tag}\n    hashes to {}\n",
                d.hash,
                human_size(d.bytes),
                d.found
            );
        }
        let advice = "  No repository can use a damaged copy, so deleting one loses nothing. Then
  `yidam vault pull` fetches each one a vault holds. File one recorded
  `vault: none` again with `yidam vault put`.
";
        let head = format!(
            "{}\n  4 cached artifacts re-hashed\n  2 damaged, {}\n\n{rows}\n",
            cache.root().display(),
            human_size(3 + 8)
        );
        assert_eq!(
            damaged_listing(&plan, false),
            format!(
                "{head}Nothing was deleted. `yidam vault gc --damaged --yes` deletes the \
                 above.\n\n{advice}"
            )
        );
        assert_eq!(damaged_listing(&plan, true), format!("{head}{advice}"));

        let r = recorder();
        let steps = sweep_damaged(&plan, &r, &mut quiet);
        let mut removed = r.removed.borrow().clone();
        removed.sort();
        let mut want_removed = vec![cache.path_of(&named), cache.path_of(&orphan)];
        want_removed.sort();
        assert_eq!(removed, want_removed);
        assert!(cache.path_of(&intact).is_file());
        assert!(cache.path_of(&kept).is_file());
        assert!(stale.is_file());
        assert_eq!(
            damaged_summary(&steps),
            format!("Removed 2 damaged artifact(s), {}.\n", human_size(11))
        );
    }

    /// Each copy is re-hashed just before its removal. One a `pull --verify` mended since the
    /// listing is left, and a removal the disk refuses is counted, not fatal.
    #[test]
    fn gc_damaged_re_hashes_before_removing_and_counts_a_refusal() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let mended = filed(&cache, tmp.path(), "mended later");
        let refused = filed(&cache, tmp.path(), "refused");
        damage(&cache, &mended, "rot");
        damage(&cache, &refused, "rot too");
        let plan = plan_damaged(&cache, &live(&[&mended, &refused])).unwrap();
        assert_eq!(plan.damaged.len(), 2);

        std::fs::write(cache.path_of(&mended), "mended later").unwrap();
        let r = Recorder {
            refuse: Some(cache.path_of(&refused)),
            ..Recorder::default()
        };
        let steps = sweep_damaged(&plan, &r, &mut quiet);

        assert_eq!(*r.removed.borrow(), vec![cache.path_of(&refused)]);
        assert!(steps.contains(&GcStep::Mended(mended.clone())));
        assert!(steps.contains(&GcStep::Unremoved {
            hash: refused.clone(),
            error: "the disk said no".to_string(),
        }));
        assert_eq!(
            damaged_summary(&steps),
            format!(
                "Removed 0 damaged artifact(s), {}; 1 could not be removed.\n\
                 Left 1 alone: it hashed to its name when reached, or was gone.\n",
                human_size(0)
            )
        );
    }
}
