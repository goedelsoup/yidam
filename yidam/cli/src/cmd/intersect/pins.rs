//! A dependency seat held to `tonpa.lock`, so the pin a report gives is the one the files read
//! were installed under (RFC-0079 §11, #2285).

use std::path::Path;

use anyhow::{bail, Result};

/// A rule layer's role files must be what the report's pin says they are (RFC-0079 §11).
///
/// A live path dependency is read in place and reported `unpinned`. A pinned path dependency
/// is read from its materialised copy, which the lock must hash the role of and which must
/// still verify. A fetched bundle, or a bundled copy named only in the lock, is read from its
/// unpacked archive, which must still be the one locked and must carry `roles/`. Anything
/// else is refused by name, with no fallback: a layer read from files the pin does not cover
/// would report a pin it does not have.
pub(super) fn require_pinned_layer(
    root: &Path,
    name: &str,
    role: &str,
) -> Result<Option<crate::deps::LockedPackage>> {
    let Some(locked) = locked_seat(root, "layer", name)? else {
        return Ok(None);
    };
    let tonpa = crate::paths::tonpa_dir(root);
    if locked.rev.is_some() {
        if !locked.roles.contains_key(role) {
            bail!(
                "layer `{name}` is a pinned path dependency and tonpa.lock hashes no role \
                 `{role}` for it; run `yidam tonpa install` to lock the roles at its commit"
            );
        }
    } else if !tonpa.join(name).join("roles").is_dir() {
        bail!(
            "layer `{name}` is a bundle with no roles/; it was built before rule files \
             travelled in a bundle (RFC-0079 §11), so rebuild it with this CLI"
        );
    }
    require_installed(root, "layer", name, &locked)?;
    Ok(Some(locked))
}

/// A dependency subject is held to its pin as a layer is (#2285), less the roles a subject
/// does not read: a live path is read in place and reported `unpinned`, and an installed copy
/// must be the one `tonpa.lock` pins. Otherwise the report's `subject.pin` would name a commit
/// whose bytes were not the ones read.
pub(super) fn require_pinned_subject(
    root: &Path,
    name: &str,
) -> Result<Option<crate::deps::LockedPackage>> {
    let Some(locked) = locked_seat(root, "subject", name)? else {
        return Ok(None);
    };
    require_installed(root, "subject", name, &locked)?;
    Ok(Some(locked))
}

/// The lock entry a dependency seat is read under, or `None` for a live path dependency,
/// which has none. `seat` is `subject` or `layer`.
pub(super) fn locked_seat(
    root: &Path,
    seat: &str,
    name: &str,
) -> Result<Option<crate::deps::LockedPackage>> {
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    let dep = config.dependencies.get(name);
    if dep.is_some_and(crate::deps::Dependency::is_live_path) {
        return Ok(None);
    }
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    let Some(locked) = lock.packages.into_iter().find(|p| p.name == name) else {
        match dep {
            Some(_) => bail!(
                "{seat} `{name}` is not installed: tonpa.lock has no entry for it; run `yidam \
                 tonpa install`"
            ),
            None => bail!("{seat} `{name}` is not a dependency declared in .yidam/tonpa.toml"),
        }
    };
    Ok(Some(locked))
}

/// The copy under `.yidam/tonpa/<name>/` must be the one `locked` pins.
pub(super) fn require_installed(
    root: &Path,
    seat: &str,
    name: &str,
    locked: &crate::deps::LockedPackage,
) -> Result<()> {
    if !crate::deps::verify_installed(name, &crate::paths::tonpa_dir(root), locked)? {
        bail!(
            "{seat} `{name}` is not the copy tonpa.lock pins; run `yidam tonpa install` to \
             restore it"
        );
    }
    Ok(())
}
