use anyhow::{bail, Result};
use std::path::Path;

use super::config::{
    github_base, load_config, load_lock, refuse_unknown_keys, resolve_url, save_lock, Dependency,
    LockFile, LockedPackage,
};
use super::install::{
    corpus_nodes, install_package, latest_tag, no_bundle_on, refuse_links, verify_installed,
};
use crate::deps::git_dir_installed;

// ── list ──────────────────────────────────────────────────────────────────────

pub fn cmd_list(lock_path: &Path) -> Result<()> {
    let lock = load_lock(lock_path)?;
    if lock.packages.is_empty() {
        println!("No installed packages.");
        return Ok(());
    }

    let w = lock
        .packages
        .iter()
        .map(|p| p.name.len())
        .max()
        .unwrap_or(4)
        .max(4);

    println!("{:<w$}  {:>8}  {:<36}  GENESIS", "NAME", "NODES", "MODEL");
    println!("{}", "─".repeat(w + 55));
    for p in &lock.packages {
        println!(
            "{:<w$}  {:>8}  {:<36}  {}",
            p.name,
            p.nodes.unwrap_or(0),
            p.model.as_deref().unwrap_or("—"),
            p.genesis.as_deref().unwrap_or("—"),
        );
    }
    Ok(())
}

// ── status ────────────────────────────────────────────────────────────────────

pub fn cmd_status(tonpa_dir: &Path, config_path: &Path, lock_path: &Path) -> Result<()> {
    let config = load_config(config_path)?;
    let lock = load_lock(lock_path)?;

    if config.dependencies.is_empty() {
        println!("No dependencies declared in .yidam/tonpa.toml");
        return Ok(());
    }

    let mut issues = 0usize;
    for (name, dep) in &config.dependencies {
        // A path dependency has nothing to install and nothing to pin, so every question
        // this loop asks below is the wrong one. Until this branch existed it fell through
        // to `[missing lock] — run \`yidam tonpa install\``, and that install then failed
        // with "not yet supported" — about a dependency `deps::resolved` was reading
        // correctly the whole time. Three commands disagreed about whether the feature
        // existed.
        if let Some((rel, rev)) = dep.pinned_path() {
            let locked = lock.packages.iter().find(|p| &p.name == name);
            let at = short(rev);
            match locked {
                Some(lk) if lk.rev.as_deref() == Some(rev) => {
                    if let Some(why) = git_dir_installed(name, tonpa_dir, lk) {
                        println!("  [git directory]  {name}  → {rel} @ {at}  — {why}");
                        issues += 1;
                    } else if verify_installed(name, tonpa_dir, lk).unwrap_or(false) {
                        println!("  [ok]             {name}  → {rel} @ {at}  (path, pinned)");
                    } else if !crate::deps::installed_marker(name, tonpa_dir, lk).exists() {
                        println!("  [not installed]  {name}  → {rel} @ {at}  — run `yidam tonpa install`");
                        issues += 1;
                    } else {
                        println!("  [hash mismatch]  {name}  → {rel} @ {at}  — run `yidam tonpa install`");
                        issues += 1;
                    }
                }
                // Declared at one commit and locked at another — someone edited `rev` by
                // hand, or the lock is from before the edit. Either way the copy on disk is
                // not the one declared.
                Some(_) => {
                    println!("  [pin moved]      {name}  → {rel} @ {at}  — tonpa.lock is at another commit; run `yidam tonpa install`");
                    issues += 1;
                }
                None => {
                    println!(
                        "  [missing lock]   {name}  → {rel} @ {at}  — run `yidam tonpa install`"
                    );
                    issues += 1;
                }
            }
            continue;
        }
        if let Some(rel) = &dep.path {
            let corpus =
                crate::paths::yidam_corpus_dir(&crate::worktree::sibling(&root_of(tonpa_dir), rel));
            if corpus.is_dir() {
                println!("  [linked]         {name}  → {rel}  (path, unpinned)");
            } else {
                println!("  [path missing]   {name}  → {rel}  — no {rel}/.yidam/corpus/");
                issues += 1;
            }
            continue;
        }

        let locked = lock.packages.iter().find(|p| &p.name == name);
        match locked {
            None => {
                println!("  [missing lock]   {name}  — run `yidam tonpa install`");
                issues += 1;
            }
            Some(lk) => {
                // A fresh clone could not install it again after the producer's next release
                // (#2327). Said of a copy that is intact, or is but for a git directory in it.
                let moving = dep.github.is_some() && dep.tag.is_none();
                let warn_moving = || {
                    println!(
                        "  [moving]         {name}  — locked at the releases/latest address, \
                         which serves the next release's bytes once there is one; run \
                         `yidam tonpa update {name}` to pin its tag"
                    );
                };
                if !tonpa_dir.join(name).exists() {
                    println!("  [not installed]  {name}  — run `yidam tonpa install`");
                    issues += 1;
                } else if let Some(why) = git_dir_installed(name, tonpa_dir, lk) {
                    println!("  [git directory]  {name}  — {why}");
                    issues += 1;
                    if moving {
                        warn_moving();
                        issues += 1;
                    }
                } else if verify_installed(name, tonpa_dir, lk).unwrap_or(false) {
                    if moving {
                        warn_moving();
                        issues += 1;
                    } else {
                        println!(
                            "  [ok]             {name}  ({} nodes)",
                            lk.nodes.unwrap_or(0)
                        );
                    }
                } else {
                    println!("  [hash mismatch]  {name}  — run `yidam tonpa install`");
                    issues += 1;
                }
            }
        }
    }

    for p in &lock.packages {
        if !config.dependencies.contains_key(&p.name) {
            println!(
                "  [orphaned]       {}  — run `yidam tonpa remove {}`",
                p.name, p.name
            );
            issues += 1;
        }
    }

    if issues == 0 {
        println!("All {} package(s) up to date.", config.dependencies.len());
    }
    Ok(())
}

/// The repository root, or `.` when there is no repository.
///
/// Matching `add`'s resolution: a `path` in `tonpa.toml` is relative to the repository root,
/// which is what someone writing `../sibling` means.
/// The repository a `.yidam/tonpa` directory belongs to — the root `yidam tonpa` was given
/// (`--root`, `YIDAM_ROOT`, or the working directory), recovered from the path it built.
fn root_of(tonpa_dir: &Path) -> std::path::PathBuf {
    tonpa_dir
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| std::path::PathBuf::from("."), Path::to_path_buf)
}

/// A commit as a status line shows it.
fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

// ── verify ────────────────────────────────────────────────────────────────────

pub fn cmd_verify(tonpa_dir: &Path, config_path: &Path, lock_path: &Path) -> Result<()> {
    let config = load_config(config_path)?;
    let lock = load_lock(lock_path)?;
    if lock.packages.is_empty() {
        println!("Nothing to verify.");
        return Ok(());
    }

    // Whether a copy is one that installing alone does not mend.
    let (mut failed, mut holding) = (false, false);
    // An export declared and not locked is what a CLI from before exports leaves behind: its
    // `install` rewrote the entry without one (RFC-0063 §1, "Older CLIs"). The hashes below
    // would pass it, because there is no export hash to compare.
    for (name, dep) in &config.dependencies {
        let Some(export) = &dep.export else { continue };
        // On any other form the lock is not the problem, and naming it would send the reader
        // to `install`, which refuses for the reason given here.
        if dep.pinned_path().is_none() {
            println!(
                "  FAIL  {name} — {}",
                super::config::export_refusal(dep, export)
            );
            failed = true;
            continue;
        }
        let locked = lock.packages.iter().find(|p| &p.name == name);
        if locked.is_some_and(|p| p.export.as_ref() == Some(export) && p.export_sha256.is_some()) {
            continue;
        }
        println!("  FAIL  {name} — export {export} is declared and tonpa.lock has no hash for it");
        failed = true;
    }
    for p in &lock.packages {
        // The roles a CLI from before the field dropped from the lock (RFC-0079 §11). The
        // installed copy verifies against an empty set, so only the sibling can say.
        if let Some((rel, _)) = config
            .dependencies
            .get(&p.name)
            .and_then(|d| d.pinned_path())
        {
            if super::pinned::roles_unlocked(&crate::worktree::sibling(&root_of(tonpa_dir), rel), p)
            {
                println!(
                    "  FAIL  {} — has roles at {} and tonpa.lock has no hash for them",
                    p.name,
                    short(p.rev.as_deref().unwrap_or_default())
                );
                failed = true;
                continue;
            }
        }
        if let Some(why) = git_dir_installed(&p.name, tonpa_dir, p) {
            println!("  FAIL  {} — {why}", p.name);
            (failed, holding) = (true, true);
            continue;
        }
        if verify_installed(&p.name, tonpa_dir, p)? {
            // A base the pin does not declare is somebody else's word for where the dependency's
            // owner publishes. One missing from the lock is an older `tonpa`'s, and no lie.
            let declared = match (&p.public_base, config.dependencies.get(&p.name)) {
                (Some(_), Some(dep)) => declared_base(p, dep, tonpa_dir),
                _ => None,
            };
            if declared.is_some_and(|d| d.unwrap_or_default() != p.public_base) {
                println!(
                    "  FAIL  {} — tonpa.lock holds a public_base its pin does not declare",
                    p.name
                );
                failed = true;
                continue;
            }
            println!("  ok    {}", p.name);
            continue;
        }
        let moved = if p.rev.is_some() {
            super::pinned::moved_roles(tonpa_dir, p)?
        } else {
            Vec::new()
        };
        if moved.is_empty() {
            println!("  FAIL  {} — hash mismatch or bundle.yiz missing", p.name);
        } else {
            println!(
                "  FAIL  {} — role {} does not match tonpa.lock",
                p.name,
                moved.join(", ")
            );
        }
        failed = true;
    }

    if failed {
        return Err(crate::report::GateFailed::saying(if holding {
            "verification failed — each line above says what restores that dependency, or run \
             `yidam tonpa install`"
        } else {
            "verification failed — run `yidam tonpa install` to restore"
        })
        .into());
    }
    println!("All {} package(s) verified.", lock.packages.len());
    Ok(())
}

// ── install ───────────────────────────────────────────────────────────────────

pub async fn cmd_install(tonpa_dir: &Path, config_path: &Path, lock_path: &Path) -> Result<()> {
    let config = load_config(config_path)?;
    let mut lock = load_lock(lock_path)?;
    super::add::refuse_lock_overlap(&config, &lock)?;

    if config.dependencies.is_empty() {
        println!("No dependencies declared.");
        return Ok(());
    }

    // Before anything is fetched. Where every entry is there, the rest is asked of `save_lock`: an
    // install that changes none of them leaves the lock as it is.
    if !config
        .dependencies
        .iter()
        .all(|(n, d)| is_locked(n, d, &lock))
    {
        refuse_unknown_keys(lock_path)?;
    }

    let mut changed = false;
    // A dependency that fails, pinned or fetched, is collected rather than `?`-ed: the rest are
    // still installed, the lock records every one that moved, and the command then exits
    // non-zero naming each that failed.
    let mut failed: Vec<String> = Vec::new();
    for (name, dep) in &config.dependencies {
        // Materialised from the sibling's objects at the declared commit. A failure here is
        // collected rather than `?`-ed, for the reason the branch below gives about path
        // dependencies: one sibling missing on this machine must not stop every other
        // dependency from installing.
        if let (Some(export), None) = (&dep.export, dep.pinned_path()) {
            crate::stderr::log_line!(
                "  FAIL {name}: {}",
                super::config::export_refusal(dep, export)
            );
            failed.push(name.clone());
            continue;
        }
        // A remote is where a pin is fetched from, so only a pinned path has one (#3088).
        if let (Some(remote), None) = (&dep.remote, dep.pinned_path()) {
            crate::stderr::log_line!(
                "  FAIL {name}: {}",
                super::pinned::remote_needs_a_pin(remote)
            );
            failed.push(name.clone());
            continue;
        }
        // Before the copy is verified, which would read it through the link.
        if !dep.is_live_path() {
            if let Err(e) = refuse_links(tonpa_dir, name) {
                crate::stderr::log_line!("  FAIL {name}: {e:#}");
                failed.push(name.clone());
                continue;
            }
        }
        if let Some((rel, rev)) = dep.pinned_path() {
            let existing = lock
                .packages
                .iter()
                .find(|p| &p.name == name && p.rev.as_deref() == Some(rev))
                .cloned();
            if let Some(lk) = &existing {
                // Left for its owner to delete, rather than replaced.
                if let Some(why) = git_dir_installed(name, tonpa_dir, lk) {
                    crate::stderr::log_line!("  FAIL {name}: {why}");
                    failed.push(name.clone());
                    continue;
                }
                // An export added or changed since the lock was written is not installed,
                // whatever the corpus digest says.
                // So are roles the lock does not hash (RFC-0079 §11).
                if lk.export == dep.export
                    && verify_installed(name, tonpa_dir, lk).unwrap_or(false)
                    && !super::pinned::roles_unlocked(
                        &crate::worktree::sibling(&root_of(tonpa_dir), rel),
                        lk,
                    )
                {
                    println!(
                        "  ok  {name} (pinned path → {rel} @ {}, already installed)",
                        short(rev)
                    );
                    if let Some(p) = lock
                        .packages
                        .iter_mut()
                        .find(|p| &p.name == name && p.rev.as_deref() == Some(rev))
                    {
                        changed |= correct_nodes(p, corpus_nodes(name, &tonpa_dir.join(name)));
                        changed |= correct_base(p, dep, tonpa_dir);
                    }
                    continue;
                }
            }
            // The sibling when it is here, and its remote when it is not (#3088): a runner
            // that checked out this repository alone has the lock and no sibling.
            let sibling = crate::worktree::sibling(&root_of(tonpa_dir), rel);
            let token = super::install::token_for(&crate::env::Env::process(), name);
            let installed = super::pinned::objects(
                name,
                &sibling,
                dep.remote.as_deref(),
                rev,
                tonpa_dir,
                token.as_ref(),
            )
            .and_then(|objects| {
                let locked = super::pinned::materialize(
                    name,
                    rel,
                    objects.path(),
                    rev,
                    dep.export.as_deref(),
                    tonpa_dir,
                    existing.as_ref(),
                )?;
                Ok((locked, objects.fetched()))
            });
            match installed {
                Ok((locked, fetched)) => {
                    let from = match (&dep.remote, fetched) {
                        (Some(remote), true) => format!(", fetched from {remote}"),
                        _ => String::new(),
                    };
                    println!(
                        "  installed {name} (pinned path → {rel} @ {}{from})",
                        short(rev)
                    );
                    lock.packages.retain(|p| p.name != *name);
                    lock.packages.push(locked);
                    changed = true;
                }
                Err(e) => {
                    crate::stderr::log_line!("  FAIL {name}: {e:#}");
                    failed.push(name.clone());
                }
            }
            continue;
        }

        // Skipped, not fetched. `resolve_url` bails on a path dependency, and because that
        // is a `?` it aborted the whole command — so one path dependency stopped every
        // fetched one after it from installing, under an error message saying the feature
        // was unsupported.
        if let Some(rel) = &dep.path {
            println!("  ok  {name} (path dependency → {rel}, nothing to fetch)");
            continue;
        }

        // A bundle that cannot be resolved, fetched or verified is collected as a pinned
        // path's failure is.
        match install_fetched(name, dep, tonpa_dir, &mut lock).await {
            Ok(moved) => changed |= moved,
            Err(e) => {
                crate::stderr::log_line!("  FAIL {name}: {e:#}");
                failed.push(name.clone());
            }
        }
    }

    if changed && save_lock(&lock, lock_path)? {
        println!("tonpa.lock updated.");
    }
    if !failed.is_empty() {
        bail!("could not install: {}", failed.join(", "));
    }
    Ok(())
}

/// Whether the lock already has the entry `dep` installs from. A live path dependency has none.
fn is_locked(name: &str, dep: &Dependency, lock: &LockFile) -> bool {
    if dep.is_live_path() {
        return true;
    }
    let mut entries = lock.packages.iter().filter(|p| p.name == name);
    match dep.pinned_path() {
        Some((_, rev)) => entries.any(|p| p.rev.as_deref() == Some(rev) && p.export == dep.export),
        None => entries.next().is_some(),
    }
}

/// One fetched dependency installed: `true` when its lock entry changed. The entry is replaced
/// only once its bundle is installed, so an error leaves it as it was.
async fn install_fetched(
    name: &str,
    dep: &Dependency,
    tonpa_dir: &Path,
    lock: &mut LockFile,
) -> Result<bool> {
    let url = resolve_url(dep)?;
    let existing = lock.packages.iter().find(|p| p.name == name).cloned();

    let locked = match existing {
        Some(ref lk) if tonpa_dir.join(name).exists() => {
            if verify_installed(name, tonpa_dir, lk)? {
                println!("  ok  {name} (already installed)");
                let nodes = corpus_nodes(name, &tonpa_dir.join(name));
                let Some(p) = lock.packages.iter_mut().find(|p| p.name == name) else {
                    return Ok(false);
                };
                let counted = correct_nodes(p, nodes);
                let marked = correct_mark(p, tonpa_dir);
                return Ok(correct_base(p, dep, tonpa_dir) | counted | marked);
            }
            // Files present but hash wrong — re-fetch at the pinned hash
            println!("  reinstalling {name} (hash mismatch) …");
            install_package(name, &url, tonpa_dir, Some(&lk.sha256)).await?
        }
        // In lock but not on disk — fetch at the pinned hash
        Some(ref lk) => install_package(name, &url, tonpa_dir, Some(&lk.sha256)).await?,
        // Not in lock yet — fetch freely, hash, add
        None => install_package(name, &url, tonpa_dir, None).await?,
    };
    lock.packages.retain(|p| p.name != name);
    lock.packages.push(locked);
    Ok(true)
}

// ── update ────────────────────────────────────────────────────────────────────

pub async fn cmd_update(
    name: Option<&str>,
    tonpa_dir: &Path,
    config_path: &Path,
    lock_path: &Path,
) -> Result<()> {
    let mut config = load_config(config_path)?;
    let mut lock = load_lock(lock_path)?;
    super::add::refuse_lock_overlap(&config, &lock)?;

    // What every citation in this corpus resolves to, **before** anything is fetched (#267).
    // An update moves a pin; the question it was never able to answer is what that does to the
    // claims resting on the other side of it, and the only way to answer it is to have looked
    // first. `.yidam/tonpa/<pkg>/` is overwritten in place a few lines down.
    //
    // The repository root is the tonpa directory's grandparent: `<root>/.yidam/tonpa`.
    let root = tonpa_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(tonpa_dir)
        .to_path_buf();
    let before = crate::cmd::lint::citations::survey(&root)?;

    let targets: Vec<String> = match name {
        Some(n) => {
            let Some(dep) = config.dependencies.get(n) else {
                bail!("no dependency named '{n}'");
            };
            // Naming a path dependency explicitly is worth an error rather than a silent
            // skip: the person asked for this one and needs to know why nothing happened.
            if let (Some(export), None) = (&dep.export, dep.pinned_path()) {
                bail!("'{n}': {}", super::config::export_refusal(dep, export));
            }
            if let (true, Some(rel)) = (dep.is_live_path(), &dep.path) {
                bail!(
                    "'{n}' is a path dependency → {rel}\n  \
                     There is nothing to update: it is read from that directory as it \
                     currently stands. Update it by editing it."
                );
            }
            vec![n.to_string()]
        }
        // Whereas updating everything should update everything updatable, and say so.
        None => config
            .dependencies
            .iter()
            .filter(|(_, d)| !d.is_live_path())
            .map(|(k, _)| k.clone())
            .collect(),
    };

    // Every declared dependency is a path one, so `targets` is empty. Saying so beats
    // exiting 0 in silence, which reads as "updated, no changes" rather than "there was
    // nothing here that update applies to".
    if targets.is_empty() {
        println!("Nothing to update: every declared dependency is an unpinned path dependency.");
        return Ok(());
    }

    crate::deps::refuse_linked_config(config_path)?;
    // Before anything is fetched: an update replaces each installed copy in place.
    refuse_unknown_keys(lock_path)?;
    let mut changed = false;
    let mut config_changed = false;
    // A node count or a base corrected in the lock (#1960, #2568). It saves the lock, but it
    // is not an update: nothing was moved, so it does not print the citation survey below.
    let mut counted = false;
    // A dependency that fails, pinned or fetched, is collected rather than `?`-ed, as `install`
    // collects it: one stale export or one bundle that cannot be fetched must not leave the pins
    // already moved on disk without the lock and declaration that record them, nor stop the
    // dependencies after it.
    let mut failed: Vec<String> = Vec::new();
    for n in &targets {
        let dep = config.dependencies[n].clone();

        // "Latest" for a pinned path is the sibling's HEAD: the pin moves to it, in the
        // declaration and in the lock, in one step. This is the refresh a consumer of local
        // siblings used to do by hand across every copied file.
        if let (Some(export), None) = (&dep.export, dep.pinned_path()) {
            crate::stderr::log_line!(
                "  FAIL {n}: {}",
                super::config::export_refusal(&dep, export)
            );
            failed.push(n.clone());
            continue;
        }
        if let Err(e) = refuse_links(tonpa_dir, n) {
            crate::stderr::log_line!("  FAIL {n}: {e:#}");
            failed.push(n.clone());
            continue;
        }
        if let Some((rel, rev)) = dep.pinned_path() {
            match update_pinned(n, &dep, rel, rev, tonpa_dir, &lock) {
                Ok(None) => {
                    println!("  {n} is already at {}", short(rev));
                    // Only a copy that verifies is counted: `update` does not reinstall one
                    // that is missing, and a missing copy would count as 0.
                    if let Some(p) = lock
                        .packages
                        .iter_mut()
                        .find(|p| &p.name == n && p.rev.as_deref() == Some(rev))
                    {
                        if let Some(why) = git_dir_installed(n, tonpa_dir, p) {
                            crate::stderr::log_line!("  FAIL {n}: {why}");
                            failed.push(n.clone());
                        } else if verify_installed(n, tonpa_dir, p).unwrap_or(false) {
                            counted |= correct_nodes(p, corpus_nodes(n, &tonpa_dir.join(n)));
                            counted |= correct_base(p, &dep, tonpa_dir);
                        }
                    }
                }
                Ok(Some((locked, head))) => {
                    println!("  {n}: {} → {}", short(rev), short(&head));
                    lock.packages.retain(|p| &p.name != n);
                    lock.packages.push(locked);
                    if let Some(d) = config.dependencies.get_mut(n) {
                        d.rev = Some(head);
                    }
                    changed = true;
                    config_changed = true;
                }
                Err(e) => {
                    crate::stderr::log_line!("  FAIL {n}: {e:#}");
                    failed.push(n.clone());
                }
            }
            continue;
        }

        match update_fetched(n, &dep, tonpa_dir, &mut lock).await {
            Ok(Fetched::Moved { tag }) => {
                changed = true;
                // A `github` dependency is declared at the release the lock now pins (#2327),
                // as a pinned path's `rev` moves with its lock entry above.
                if let (Some(tag), Some(d)) = (tag, config.dependencies.get_mut(n)) {
                    if d.tag.as_deref() != Some(tag.as_str()) {
                        d.tag = Some(tag);
                        config_changed = true;
                    }
                }
            }
            Ok(Fetched::Current { counted: c }) => counted |= c,
            Err(e) => {
                crate::stderr::log_line!("  FAIL {n}: {e:#}");
                failed.push(n.clone());
            }
        }
    }

    if changed || counted {
        save_lock(&lock, lock_path)?;
    }
    if config_changed {
        super::config::save_config(&config, config_path)?;
    }

    // In terms of *my* graph rather than theirs. A diff of the dependency would be the
    // producer's news; this is the consumer's, and the consumer is the one accountable for
    // the claims.
    //
    // Only when something was actually fetched. `changed` is false exactly when every target
    // was already at the installed hash, so no bundle was replaced and no citation can have
    // moved — the second survey would be the first one, byte for byte, and printing "nothing
    // moved" there is a reassurance about a comparison that had nothing to compare.
    if changed {
        println!();
        println!(
            "{}",
            crate::cmd::lint::citations::render_movements(&crate::cmd::lint::citations::moved(
                &before,
                &crate::cmd::lint::citations::survey(&root)?
            ))
        );
    }
    if !failed.is_empty() {
        bail!("could not update: {}", failed.join(", "));
    }
    Ok(())
}

/// What `update` did to one fetched dependency.
enum Fetched {
    /// A new bundle replaced the locked entry, or added one. `tag` is the release a `github`
    /// dependency is now at, for its declaration.
    Moved { tag: Option<String> },
    /// The bundle is the locked one; `counted` when its locked node count was corrected.
    Current { counted: bool },
}

/// One fetched dependency fetched again. The lock entry is touched only once the bundle is
/// installed, so an error leaves it as it was.
///
/// "Again" for a `github` dependency is its repository's latest release, whatever `tag` it is
/// declared at (#2327). Every `org/repo` that `add` writes carries a tag, so a tag that held a
/// dependency in place would leave `update` nothing to move.
async fn update_fetched(
    n: &str,
    dep: &Dependency,
    tonpa_dir: &Path,
    lock: &mut LockFile,
) -> Result<Fetched> {
    let old = lock.packages.iter().find(|p| p.name == n).cloned();

    println!("Updating {n} …");
    let (url, latest) = match &dep.github {
        Some(github) => {
            let env = crate::env::Env::process();
            let token = super::install::token_for(&env, n);
            let tag = latest_tag(&github_base(&env)?, github, token.as_ref()).await?;
            let at = Dependency {
                tag: Some(tag.clone()),
                ..dep.clone()
            };
            (resolve_url(&at)?, Some((github.clone(), tag)))
        }
        None => (resolve_url(dep)?, None),
    };
    let locked = install_package(n, &url, tonpa_dir, None)
        .await
        .map_err(|e| match &latest {
            Some((github, tag)) => no_bundle_on(e, github, tag),
            None => e,
        })?;
    let tag = latest.map(|(_, tag)| tag);

    match old {
        // The same bytes at the same address, declared where they are. A lock still at
        // `releases/latest` is moved to the tagged address even when the bytes agree: that
        // address is what it lacks.
        Some(p)
            if p.sha256 == locked.sha256
                && p.url == locked.url
                && (tag.is_none() || tag == dep.tag) =>
        {
            match &tag {
                Some(t) => println!("  {n} is already at {t}"),
                None => println!("  {n} is already up to date"),
            }
            // The entry just made is dropped, all but its count, its base and its mark: the bundle
            // is the locked one, and only a lock written before #1945 counted it differently, or
            // one written before #2568 or #2900 lacks the base or the mark.
            let counted = match (lock.packages.iter_mut().find(|p| p.name == n), locked.nodes) {
                (Some(p), Some(nodes)) => {
                    let counted = correct_nodes(p, nodes);
                    let marked = set_mark(p, locked.uncommitted);
                    set_base(p, locked.public_base) | counted | marked
                }
                _ => false,
            };
            return Ok(Fetched::Current { counted });
        }
        Some(_) => match (&dep.tag, &tag) {
            (Some(from), Some(to)) if from != to => println!("  {n}: {from} → {to}"),
            (None, Some(to)) => println!("  {n}: releases/latest → {to}"),
            _ => println!("  {n} updated"),
        },
        None => println!("  {n} added to lock"),
    }

    lock.packages.retain(|p| p.name != n);
    lock.packages.push(locked);
    Ok(Fetched::Moved { tag })
}

/// Set a locked entry's `nodes` to `nodes`, the count the model reads from its installed copy,
/// saying so when that changes it. `true` when it did.
///
/// A lock written before #1945 counted the class files too. `install` and `update` wrote the
/// count only when they unpacked a copy, so a dependency whose copy verified kept the old
/// number (#1960). Only `nodes` changes here: every other field is the lock's.
fn correct_nodes(locked: &mut LockedPackage, nodes: u64) -> bool {
    match locked.nodes {
        Some(old) if old == nodes => return false,
        Some(old) => println!("  {}: tonpa.lock nodes {old} → {nodes}", locked.name),
        None => println!("  {}: tonpa.lock nodes (none) → {nodes}", locked.name),
    }
    locked.nodes = Some(nodes);
    true
}

/// Set a locked entry's `public_base` to the one its pinned material declares, saying so when
/// that changes it. `true` when it did.
///
/// A lock an older `tonpa` wrote has none, and `install` leaves a copy that verifies alone, so
/// without this the base would wait for the next `update` (#2568). Left as it is where the pin
/// cannot be read here, as when a sibling is not on this machine.
fn correct_base(locked: &mut LockedPackage, dep: &Dependency, tonpa_dir: &Path) -> bool {
    match declared_base(locked, dep, tonpa_dir) {
        Some(declared) => {
            let base = super::install::usable(&locked.name, declared);
            set_base(locked, base)
        }
        None => false,
    }
}

fn set_base(locked: &mut LockedPackage, base: Option<String>) -> bool {
    if locked.public_base == base {
        return false;
    }
    let shown = |b: &Option<String>| b.clone().unwrap_or_else(|| "(none)".to_string());
    println!(
        "  {}: tonpa.lock public_base {} → {}",
        locked.name,
        shown(&locked.public_base),
        shown(&base)
    );
    locked.public_base = base;
    true
}

/// Set a fetched entry's `uncommitted` to what its bundle says, saying so when that changes it.
/// `true` when it did.
///
/// For a lock an older `tonpa` wrote, as [`correct_base`] is (#2900). Read from the archive the
/// lock's hash covers, which the caller has verified.
fn correct_mark(locked: &mut LockedPackage, tonpa_dir: &Path) -> bool {
    let bundle = tonpa_dir.join(&locked.name).join("bundle.yiz");
    let Ok(manifest) = std::fs::read(bundle)
        .map_err(Into::into)
        .and_then(|archive| crate::deps::archived_manifest(&archive))
    else {
        return false;
    };
    set_mark(locked, manifest.uncommitted)
}

fn set_mark(locked: &mut LockedPackage, uncommitted: bool) -> bool {
    if locked.uncommitted == uncommitted {
        return false;
    }
    println!(
        "  {}: tonpa.lock uncommitted {} → {uncommitted}",
        locked.name, locked.uncommitted
    );
    locked.uncommitted = uncommitted;
    true
}

/// The base the material `locked` pins declares, or `None` where that material is not here: the
/// archive its hash covers, or the sibling at its commit. Never the unpacked `manifest.yml`,
/// which the lock hashes nothing of.
fn declared_base(
    locked: &LockedPackage,
    dep: &Dependency,
    tonpa_dir: &Path,
) -> Option<Result<Option<String>>> {
    if let Some(rev) = locked.rev.as_deref() {
        let sibling = crate::worktree::sibling(&root_of(tonpa_dir), dep.path.as_deref()?);
        super::pinned::resolve(&sibling, rev).ok()?;
        return Some(super::pinned::base_at(&sibling, rev));
    }
    let archive = std::fs::read(tonpa_dir.join(&locked.name).join("bundle.yiz")).ok()?;
    let manifest = crate::deps::archived_manifest(&archive).ok()?;
    let declared = manifest.public_base.as_deref();
    Some(declared.map(crate::public_base::citable).transpose())
}

/// One pinned path moved to its latest commit: `None` when it is already there, else the new
/// lock entry and the commit it pins. Nothing is written before every refusal has run.
fn update_pinned(
    n: &str,
    dep: &Dependency,
    rel: &str,
    rev: &str,
    tonpa_dir: &Path,
    lock: &LockFile,
) -> Result<Option<(LockedPackage, String)>> {
    let sibling = crate::worktree::sibling(&root_of(tonpa_dir), rel);
    let mut head = super::pinned::resolve(&sibling, "HEAD")?;
    // With an export, "latest" is the commit that last wrote it: the corpus's own
    // `compute:` commit, and never a corpus newer than the export (RFC-0063 §1).
    if let Some(export) = &dep.export {
        let written = super::pinned::last_write(&sibling, &head, export)?;
        super::pinned::same_corpus(&sibling, &written, &head, export)?;
        head = written;
    }
    println!("Updating {n} …");
    if head == rev
        && lock.packages.iter().find(|p| p.name == n).is_some_and(|p| {
            p.rev.as_deref() == Some(rev)
                && p.export == dep.export
                && !super::pinned::roles_unlocked(&sibling, p)
        })
    {
        return Ok(None);
    }
    let locked = super::pinned::materialize(
        n,
        rel,
        &sibling,
        &head,
        dep.export.as_deref(),
        tonpa_dir,
        None,
    )?;
    Ok(Some((locked, head)))
}
