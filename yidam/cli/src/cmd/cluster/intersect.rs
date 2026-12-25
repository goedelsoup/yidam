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
//!
//! A collation is a step the same way, built by [`prepare_collation`], with one pod per seat
//! before it (RFC-0086, the Phase 6 amendment; #2355):
//!
//! - `cluster step intersect/<name> --seat <seat>` installs the template and that one seat,
//!   evaluates the seat at the pin, and puts its column in the vault. It emits a
//!   [`SeatOutput`] and lands nothing.
//! - `cluster step intersect/<name> --columns <outputs>` reads every seat's column back from
//!   the vault and builds the record from them, refusing what `--land` refuses. Without
//!   `--columns` the step evaluates every seat itself, and builds the same record.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::gather::{checkout, place, Fetch};
use super::{bundle, deliver, StepOutcome, StepOutput, VaultArgs, CONTRACT_VERSION};
use crate::cmd::intersect::collate::{SeatColumn, Template};
use crate::cmd::intersect::land::{
    commit_with, one_segment, prepare, prepare_collation, record_path, Prepared,
};
use crate::cmd::intersect::{binding_file, Seats};
use crate::cmd::operational::{Detached, Writer};
use crate::cmd::run::exec::Scratch;
use crate::newer::PinAt;
use crate::report::Format;
use crate::vault::Store;

/// The step-name prefix an intersection runs under, beside `gather/`.
pub(crate) const PREFIX: &str = "intersect/";

/// The step an intersection runs as.
pub(crate) fn step_name(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// Every binding and collation `.yidam/intersections/` holds that a cluster step can name,
/// in order.
pub(crate) fn intersections(root: &Path) -> Result<Vec<String>> {
    let mut names = crate::cmd::intersect::binding_names(root)?;
    names.extend(crate::cmd::intersect::collation_names(root)?);
    names.sort();
    names.retain(|n| one_segment(n));
    Ok(names)
}

/// The seats `.yidam/intersections/<name>.toml` names, as the checkout at `root` holds it.
pub(crate) fn seats(root: &Path, name: &str) -> Result<Seats> {
    let file = binding_file(name);
    let text =
        std::fs::read_to_string(root.join(&file)).with_context(|| format!("reading {file}"))?;
    Seats::of(&file, &text, &PinAt::Disk(root.to_path_buf()))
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
    let seats = seats(root, name)?;
    let land = seats.land_command(name);
    let verb = match seats.is_collation() {
        true => "collate",
        false => "run",
    };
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
                format!(
                    "`intersect {verb} --land` refuses it too. Pin it with `yidam tonpa add \
                     <path>@<commit>` to land the record from a checkout, or depend on a fetched \
                     bundle to land it from a cluster run"
                ),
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
                        "Land the record from a checkout with `{land}`, or depend on a fetched \
                         bundle"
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
    install_seats(root, name, None, store, fetch)?;
    if is_collation(root, name)? {
        let prepared = prepare_collation(root, name, None)?;
        return ship(root, name, input, &prepared, store, scratch);
    }
    let prepared = prepare(root, name)?;
    ship(root, name, input, &prepared, store, scratch)
}

/// Commit `prepared` on the pin through the detached writer, and put the commit in the vault.
fn ship<R>(
    root: &Path,
    name: &str,
    input: &str,
    prepared: &Prepared<R>,
    store: &dyn Store,
    scratch: &Path,
) -> Result<StepOutput> {
    let mut writer = Writer::Detached(Detached::new(root, input)?);
    let wrote = commit_with(root, &mut writer, prepared)?;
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

/// Whether `.yidam/intersections/<name>.toml` is a collation. A file that is not there is
/// not, and [`prepare`] says which bindings there are.
fn is_collation(root: &Path, name: &str) -> Result<bool> {
    let file = binding_file(name);
    match std::fs::read_to_string(root.join(&file)) {
        Ok(text) => Ok(Seats::of(&file, &text, &PinAt::Disk(root.to_path_buf()))?.is_collation()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("reading {file}")),
    }
}

/// Put each dependency seat's locked bundle where `tonpa install` would have: every one, or,
/// for a collation's seat pod, the template's and the one seat's corpus.
///
/// A seat the lock does not name is left alone: [`prepare`] refuses it by name, with the
/// reason `--land` gives.
fn install_seats(
    root: &Path,
    name: &str,
    seat: Option<&str>,
    store: &dyn Store,
    fetch: Fetch,
) -> Result<()> {
    let file = binding_file(name);
    let text = match std::fs::read_to_string(root.join(&file)) {
        Ok(text) => text,
        // `prepare` says which bindings there are.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("reading {file}")),
    };
    let seats = Seats::of(&file, &text, &PinAt::Disk(root.to_path_buf()))?;
    let mut deps = seats.dependencies();
    if let Some(seat) = seat {
        let wanted: Vec<&str> = seats
            .seat_names
            .iter()
            .zip(&seats.subjects)
            .filter(|(n, _)| *n == seat)
            .map(|(_, corpus)| corpus.as_str())
            .chain(seats.layers.iter().map(|(corpus, _)| corpus.as_str()))
            .collect();
        deps.retain(|d| wanted.contains(d));
    }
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

// ── a collation's seats ───────────────────────────────────────────────────────

/// What a seat pod emits: which seat, at which pin, and the vault digest of its column.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeatOutput {
    pub format_version: u32,
    /// `intersect/<collation>`.
    pub step: String,
    pub seat: String,
    /// The pinned commit the seat was read at.
    pub input: String,
    /// The vault digest of the [`SeatColumn`], as JSON.
    pub column: String,
}

/// `cluster step intersect/<collation> --seat <seat>`.
pub(super) fn seat(
    name: &str,
    seat: &str,
    digest: &str,
    vault: &VaultArgs,
    out: Option<&Path>,
    format: Format,
) -> Result<()> {
    let store = vault.open()?;
    let scratch = Scratch::new("seat")?;
    let (root, input) = checkout(store.as_ref(), digest, scratch.path())?;
    let record = seat_in(
        &root,
        name,
        seat,
        &input,
        store.as_ref(),
        scratch.path(),
        &super::gather::fetch_url,
    )?;
    deliver(&root, format, out, record, render_seat)
}

/// Evaluate one seat of the collation `step` names, in the clone at `root` whose tip is
/// `input`, and put its column in the vault.
///
/// The column is what `intersect collate` builds for the seat, by the same function. A seat
/// that cannot be read is still a column, withheld by name, and the pod that collates refuses
/// a table that holds one (RFC-0086, the Phase 6 amendment, decision 3).
pub(crate) fn seat_in(
    root: &Path,
    step: &str,
    seat: &str,
    input: &str,
    store: &dyn Store,
    scratch: &Path,
    fetch: Fetch,
) -> Result<SeatOutput> {
    let name = collation_step(root, step, "--seat")?;
    install_seats(root, name, Some(seat), store, fetch)?;
    let template = Template::load(root, name)?;
    let Some(column) = template.columns(root, Some(seat))?.pop() else {
        bail!("`{step}` evaluated no column for the seat `{seat}`");
    };
    let file = scratch.join("column.json");
    std::fs::write(&file, column.to_bytes()?)
        .with_context(|| format!("writing {}", file.display()))?;
    Ok(SeatOutput {
        format_version: CONTRACT_VERSION,
        step: step.to_string(),
        seat: seat.to_string(),
        input: input.to_string(),
        column: bundle::put(store, &file)?,
    })
}

/// `cluster step intersect/<collation> --columns <outputs>`: the record, from the seat pods'
/// columns. Each output must be for this step and this pin, and the collation at the pin says
/// which seats there must be.
pub(crate) fn collate_in(
    root: &Path,
    step: &str,
    input: &str,
    outputs: &str,
    store: &dyn Store,
    scratch: &Path,
    fetch: Fetch,
) -> Result<StepOutput> {
    let name = collation_step(root, step, "--columns")?;
    let mut columns = Vec::new();
    for o in read_outputs(outputs)? {
        if o.format_version != CONTRACT_VERSION {
            bail!(
                "the column for `{}` is format {} and this binary reads {CONTRACT_VERSION}",
                o.seat,
                o.format_version
            );
        }
        if o.step != step {
            bail!("a column is for `{}`, and this step is `{step}`", o.step);
        }
        if o.input != input {
            bail!(
                "the column for `{}` was read at {}, and this step runs at {input}: a table is \
                 read at one pin",
                o.seat,
                o.input
            );
        }
        let file = scratch.join(format!("column-{}.json", o.column));
        bundle::fetch(store, &o.column, &file)?;
        let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
        let column = SeatColumn::from_bytes(&bytes)
            .with_context(|| format!("the column for `{}`", o.seat))?;
        if column.seat.seat != o.seat {
            bail!(
                "the column emitted for `{}` is the column of `{}`",
                o.seat,
                column.seat.seat
            );
        }
        columns.push(column);
    }
    // Every seat is installed, though none is read here: `derive check` holds each row to its
    // seat's installed copy before the record is written.
    install_seats(root, name, None, store, fetch)?;
    let prepared = prepare_collation(root, name, Some(columns))?;
    ship(root, name, input, &prepared, store, scratch)
}

/// The collation `step` names, at the checkout: `--seat` and `--columns` are a collation's.
fn collation_step<'a>(root: &Path, step: &'a str, flag: &str) -> Result<&'a str> {
    let Some(name) = step.strip_prefix(PREFIX).filter(|n| one_segment(n)) else {
        bail!("{flag} is for `{PREFIX}<collation>`, and `{step}` is not one");
    };
    if !is_collation(root, name)? {
        bail!("{flag} is for a collation, and `.yidam/intersections/{name}.toml` is not one");
    }
    Ok(name)
}

/// The seat pods' outputs, as Argo aggregates a fan-out: a JSON array whose elements are the
/// objects themselves or the JSON text of each. Unlike a gather's askers, an element that
/// does not parse is refused: a seat without its column is a table without it.
fn read_outputs(arg: &str) -> Result<Vec<SeatOutput>> {
    let text = match arg.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path)
            .with_context(|| format!("reading the seats' columns at {path}"))?,
        None => arg.to_string(),
    };
    let items: Vec<serde_json::Value> = serde_json::from_str(&text)
        .context("the seats' columns are not a JSON array of what `--seat` emits")?;
    items
        .into_iter()
        .map(|v| {
            match v {
                serde_json::Value::String(s) => serde_json::from_str(&s),
                other => serde_json::from_value(other),
            }
            .context("a seat's output is not what `--seat` emits")
        })
        .collect()
}

fn render_seat(o: &SeatOutput) -> String {
    format!(
        "{} seat {} at {}\n  column {}\n",
        o.step,
        o.seat,
        &o.input[..o.input.len().min(12)],
        o.column
    )
}
