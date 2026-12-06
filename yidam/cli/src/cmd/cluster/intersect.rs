//! `cluster step intersect/<name>` — an intersection's record, built in a pod (#2286).
//!
//! `yidam intersect run <name> --land` evaluates a binding and commits its record to the
//! current branch. A pod has no branch to commit to, so this is the same landing with the ref
//! write taken out of it, the split `cluster step` draws for a capability (RFC-0026 §7):
//!
//! - The pod clones the pin it was handed, so "local at `HEAD`" is that commit. `--land`'s
//!   refusals are its own, called here unchanged: [`prepare`] is the code `--land` runs.
//! - Each dependency seat is installed from its lock first, from the vault when it holds the
//!   bundle and from its lock url when it does not, by the code an asker installs a peer with.
//!   A pinned path dependency has no bundle, and a live one no pin; both are refused here,
//!   and neither is ever a step (RFC-0079, third amendment).
//! - The record is written through [`Writer::Detached`] on the pin: one commit, one path. It is
//!   bundled and put in the vault like a step's, and the lander decides where it goes.
//!
//! The lander holds the commit to what this builds — one `compute:` commit by `yidam
//! intersect`, adding or changing the record and nothing else — and moves it onto a tip that
//! moved only when nothing it rests on did (RFC-0079, landing from a cluster run).

use std::path::Path;

use anyhow::{bail, Context, Result};

use super::gather::{place, Fetch};
use super::{StepOutcome, StepOutput, CONTRACT_VERSION};
use crate::cmd::intersect::land::{commit_with, one_segment, prepare, record_path};
use crate::cmd::intersect::{binding_file, Seats};
use crate::cmd::operational::{Detached, Writer};
use crate::vault::Store;

/// The step-name prefix an intersection runs under, beside `gather/`.
pub(crate) const PREFIX: &str = "intersect/";

/// The step an intersection runs as.
pub(crate) fn step_name(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// Every binding `.yidam/intersections/` holds that a cluster step can name, in order.
pub(crate) fn intersections(root: &Path) -> Result<Vec<String>> {
    Ok(crate::cmd::intersect::binding_names(root)?
        .into_iter()
        .filter(|n| one_segment(n))
        .collect())
}

/// How a binding runs on a cluster, as the workflow generator reads it from a checkout.
pub(crate) enum OnACluster {
    /// Every seat is local or a fetched bundle the lock pins. `fetches` says whether there is
    /// any dependency, whose bundle a pod may fetch by its lock url when the vault lacks it.
    Runs { fetches: bool },
    /// A seat no pod can install. The binding is not a step: its pod would refuse on every
    /// run, and stop the chain behind it.
    Cannot(Skipped),
}

/// Why a binding is not a step, and what lands its record instead (#2326). The workflow's
/// header and `cluster workflow`'s stderr both say it.
pub(crate) struct Skipped {
    /// The binding's name.
    pub(crate) name: String,
    /// The seat no pod can install, and why.
    pub(crate) why: String,
    /// What to do instead. A live path is refused by `--land` too, so it is not told to land
    /// from a checkout.
    pub(crate) instead: String,
}

/// Whether `name`'s step can run in a pod: every dependency seat is locked, as a fetched
/// bundle. A path dependency never runs on a cluster (RFC-0079, third amendment): a live one
/// has no pin, and a pinned one is materialised from a checkout no cluster task has.
pub(crate) fn on_a_cluster(root: &Path, name: &str) -> Result<OnACluster> {
    let file = binding_file(name);
    let text =
        std::fs::read_to_string(root.join(&file)).with_context(|| format!("reading {file}"))?;
    let seats = Seats::of(&file, &text)?;
    let deps = seats.dependencies();
    if deps.is_empty() {
        return Ok(OnACluster::Runs { fetches: false });
    }
    let skipped = |why: String, instead: String| {
        Ok(OnACluster::Cannot(Skipped {
            name: name.to_string(),
            why,
            instead,
        }))
    };
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    for dep in deps {
        // A live path never enters the lock, so it is named before the lock is read.
        if config
            .dependencies
            .get(dep)
            .is_some_and(crate::deps::Dependency::is_live_path)
        {
            return skipped(
                format!("`{dep}` is a live path dependency, which has no pin"),
                "`intersect run --land` refuses it too. Pin it with `yidam tonpa add \
                 <path>@<commit>` to land the record from a checkout, or depend on a fetched \
                 bundle to land it from a cluster run"
                    .to_string(),
            );
        }
        match lock.packages.iter().find(|p| p.name == dep) {
            None => {
                return skipped(
                    format!("`{dep}` is not locked, so no pod can install it"),
                    "Run `yidam tonpa install` to lock it".to_string(),
                )
            }
            Some(p) if p.rev.is_some() => {
                return skipped(
                    format!("`{dep}` is a pinned path dependency, which a pod has no checkout of"),
                    format!(
                        "Land the record from a checkout with `yidam intersect run {name} \
                         --land`, or depend on a fetched bundle"
                    ),
                )
            }
            Some(_) => {}
        }
    }
    Ok(OnACluster::Runs { fetches: true })
}

/// Build `name`'s record at `input`, in the clone at `root`, and ship it.
pub(super) fn step_in(
    root: &Path,
    name: &str,
    input: &str,
    store: &dyn Store,
    scratch: &Path,
    fetch: Fetch,
) -> Result<StepOutput> {
    if !one_segment(name) {
        bail!("`{PREFIX}{name}` names no binding: an intersection is one name, with no `/`");
    }
    install_seats(root, name, store, fetch)?;
    let prepared = prepare(root, name)?;
    let mut writer = Writer::Detached(Detached::new(root, input)?);
    let wrote = commit_with(root, &mut writer, &prepared)?;
    let record = |outcome, sha: Option<String>, bundle: Option<String>| StepOutput {
        format_version: CONTRACT_VERSION,
        step: step_name(name),
        outcome,
        sha,
        class: "operational".to_string(),
        verb: "compute".to_string(),
        receipt: record_path(name),
        input: input.to_string(),
        bundle,
    };
    let (Some(_), Writer::Detached(d)) = (wrote, &writer) else {
        // The pin already holds these bytes: a landed record is current, and nothing is built.
        return Ok(record(StepOutcome::Unchanged, None, None));
    };
    let sha = d.tip().to_string();
    let digest = super::step::ship(root, input, &sha, store, scratch)?;
    Ok(record(StepOutcome::Ran, Some(sha), Some(digest)))
}

/// Put each dependency seat's locked bundle where `tonpa install` would have.
///
/// A seat the lock does not name is left alone: [`prepare`] refuses it by name, with the
/// reason `--land` gives.
fn install_seats(root: &Path, name: &str, store: &dyn Store, fetch: Fetch) -> Result<()> {
    let file = binding_file(name);
    let text = match std::fs::read_to_string(root.join(&file)) {
        Ok(text) => text,
        // `prepare` says which bindings there are.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("reading {file}")),
    };
    let seats = Seats::of(&file, &text)?;
    let deps = seats.dependencies();
    if deps.is_empty() {
        return Ok(());
    }
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    for dep in deps {
        let Some(locked) = lock.packages.iter().find(|p| p.name == dep) else {
            continue;
        };
        if locked.rev.is_some() {
            bail!(
                "`{dep}` is a pinned path dependency, and a pod has no checkout of the path it \
                 is materialised from, so `{PREFIX}{name}` cannot run on a cluster.\n  \
                 Depend on it as a fetched bundle (`yidam tonpa add <url>`), or land the record \
                 from a checkout with `yidam intersect run {name} --land`."
            );
        }
        place(store, root, dep, &locked.url, &locked.sha256, fetch)
            .with_context(|| format!("installing `{dep}` for `{PREFIX}{name}`"))?;
    }
    Ok(())
}
