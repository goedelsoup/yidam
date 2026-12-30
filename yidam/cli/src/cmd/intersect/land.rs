//! `intersect run <name> --land`: what a run returned, committed as a record (RFC-0079, the
//! landed record; #2124).
//!
//! A landed row is a receipt. It says the named rule files at the named pins, read through
//! the named binding, returned this, and it is nobody's claim about the subject. So the
//! record sits under `.yidam/runs/`, beside the receipts `gather` and `yidam run` keep, and
//! nothing in the corpus reads it.
//!
//! Each row carries `rests_on`, a list of [`Package`]s: the host's, with the binding file
//! and, where the host is the subject, one digest over its corpus; a dependency subject's,
//! with its pin; and the layer's, with `role.toml` and the files that one norm used.
//! `derive check` holds a row to them through a `[[derive.records]]` mapping that gives
//! `package`, and this module holds the same check over the bytes before it commits them.
//!
//! The order is evaluate, refuse, build, read back, commit. Everything before the commit
//! only reads, so a landing that stops has written nothing. A record a later yidam landed is
//! refused before the evaluation ([`refuse_later`]).
//!
//! `intersect collate <name> --land` lands a collation the same way, with a row per cell, and
//! refuses the whole table where one seat is not pinned or one cell was withheld (RFC-0086,
//! the Phase 6 amendment; #2355).

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Serialize;

use super::binding::Seats;
use super::collate::{self, Cell, CollateReport, SeatColumn, SeatGap, Template};
use super::evaluate::evaluate_binding;
use super::print::print_run;
use super::report::{Basis, FileRow, Gap, NormRow, RunReport};
use crate::cmd::operational::{Commit, Writer};
use crate::derive::{Package, PackageFile};
use crate::newer::PinAt;
use crate::record_format::{self, Answer};
use crate::report::Format;

/// Who a landed record is authored by: the command, not the person at the keyboard. The
/// cluster lander holds a pod's record to it (#2286).
pub(crate) fn who() -> crate::git::Author {
    crate::git::author("intersect")
}

/// The pointers a `[[derive.records]]` mapping reads a landed record through. The read-back
/// uses them, and so does the mapping this command prints.
const RECORDS: &str = "/rows/*";
const PACKAGE: &str = "0/rests_on";
/// The glob that mapping names its files by.
const PATHS: &str = ".yidam/runs/intersect/**";

const FORMAT_VERSION: u32 = 1;

/// What `--land` did, as the report carries it.
#[derive(Debug, Serialize)]
pub struct Landed {
    /// The record, from the repository's root.
    pub path: String,
    /// The commit that holds it, abbreviated, or `None` when the committed record already
    /// held these bytes.
    pub commit: Option<String>,
}

#[derive(Serialize)]
struct Record<'a> {
    format_version: u32,
    intersection: &'a str,
    /// The CLI that evaluated the rows. Nothing compares it.
    version: &'static str,
    rows: Vec<Row<'a>>,
    gaps: &'a [Gap],
}

/// One norm row of the report, and what it rests on.
#[derive(Serialize)]
struct Row<'a> {
    #[serde(flatten)]
    norm: &'a NormRow,
    rests_on: Vec<Package>,
}

/// Where a binding's record is kept.
pub(crate) fn record_path(name: &str) -> String {
    format!(".yidam/runs/intersect/{name}/record.json")
}

fn files(rows: &[FileRow]) -> Vec<PackageFile> {
    rows.iter()
        .map(|f| PackageFile {
            path: f.path.clone(),
            sha256: f.sha256.clone(),
        })
        .collect()
}

/// Refuse where `text`, the record `file` names, is in a later format (#3301). A landing writes
/// the record whole, so it would drop what that format added.
///
/// A record that does not parse holds no row to keep, and is landed over.
pub(crate) fn refuse_later(file: &str, text: &[u8], pin: &PinAt) -> Result<()> {
    match record_format::json::<serde::de::IgnoredAny>(file, text, FORMAT_VERSION) {
        Answer::Newer(newer) => {
            let error = anyhow::Error::from(newer).context("nothing was landed");
            Err(crate::newer::explain(error, pin))
        }
        Answer::Current(_) | Answer::Older(_) | Answer::Unreadable(_) => Ok(()),
    }
}

/// [`refuse_later`] over the record this checkout holds for `name`.
fn refuse_later_here(root: &Path, name: &str) -> Result<()> {
    let path = record_path(name);
    match std::fs::read(root.join(&path)) {
        Ok(text) => refuse_later(&path, &text, &PinAt::Disk(root.to_path_buf())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("reading {path}")),
    }
}

/// A dependency seat must be the copy `tonpa.lock` pins, or the row could not say what it
/// read. `seat` is `subject`, `layer`, `template` or `seat`. Returns the pin it is locked at.
fn require_pinned_seat(root: &Path, seat: &str, name: &str) -> Result<String> {
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    if config
        .dependencies
        .get(name)
        .is_some_and(crate::deps::Dependency::is_live_path)
    {
        bail!(
            "the {seat} `{name}` is a live path dependency, and --land needs every seat \
             pinned: a working tree is not a pin, so a landed row could not say what it read. \
             Pin it with `yidam tonpa add <path>@<commit>`, or install it as a fetched bundle."
        );
    }
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    let Some(locked) = lock.packages.iter().find(|p| p.name == name) else {
        bail!(
            "the {seat} `{name}` is not installed: tonpa.lock has no entry for it, so a landed \
             row would name no pin; run `yidam tonpa install`"
        );
    };
    if !crate::deps::verify_installed(name, &crate::paths::tonpa_dir(root), locked)? {
        bail!(
            "the {seat} `{name}` is not the copy tonpa.lock pins, so a landed row would name a \
             pin for files that were not the ones read; run `yidam tonpa install` to restore it"
        );
    }
    Ok(locked.pin().to_string())
}

/// Every path a record's rows rest on in this repository, as `git status` and `ls-tree` take
/// them: the binding or collation, the dependency declaration and its lock, each local role,
/// and the corpus when any seat is local.
///
/// `--land` refuses while any of them differs from `HEAD`, and the cluster lander moves a
/// pod's record onto a tip that moved only when none of them did between the two (#2286).
pub(crate) fn held_paths(binding: &str, seats: &Seats) -> Vec<String> {
    let mut paths = vec![
        binding.to_string(),
        ".yidam/tonpa.toml".to_string(),
        ".yidam/tonpa/tonpa.lock".to_string(),
    ];
    let local_roles: Vec<String> = seats
        .layers
        .iter()
        .filter(|(corpus, _)| corpus == ".")
        .map(|(_, role)| format!(".yidam/roles/{role}"))
        .collect();
    let local = seats.subjects.iter().any(|s| s == ".") || !local_roles.is_empty();
    paths.extend(local_roles);
    if local {
        paths.push(".yidam/corpus".to_string());
    }
    paths
}

/// The record names files by what `HEAD` holds, so each must be what `HEAD` holds.
fn require_committed(root: &Path, held: &[String]) -> Result<()> {
    let dirty = crate::cmd::operational::dirty(root, held)?;
    if dirty.is_empty() {
        return Ok(());
    }
    bail!(
        "these files differ from HEAD, and --land records what a commit holds:\n{}\n\n  \
         Commit them first. A landed row names its inputs by hash, and a later reader can only \
         find the ones a commit holds.",
        dirty
            .iter()
            .map(|l| format!("  {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// A record with a row missing reads as a record of all of them.
fn require_whole(report: &RunReport) -> Result<()> {
    let name = &report.intersection;
    if !report.failures.is_empty() {
        let norms: Vec<&str> = report.failures.iter().map(|f| f.norm.as_str()).collect();
        return Err(crate::report::GateFailed::saying(format!(
            "{} norm(s) could not be evaluated ({}), and a record without their rows would \
             read as a record of every norm; nothing was landed. `yidam intersect run {name}` \
             says why each failed.",
            norms.len(),
            norms.join(", ")
        ))
        .into());
    }
    let declined: Vec<&str> = report
        .norms
        .iter()
        .filter(|n| n.declined.is_some())
        .map(|n| n.norm.as_str())
        .collect();
    if !declined.is_empty() {
        bail!(
            "this build declined the measure of {} norm(s) ({}), and a record without their \
             quantities would read as a record of all of them; nothing was landed. Land with \
             a build that evaluates measures.",
            declined.len(),
            declined.join(", ")
        );
    }
    if report.norms.is_empty() {
        bail!("`{name}` yielded no row, so there is nothing to land");
    }
    Ok(())
}

/// The record's bytes: each norm row of the report, with the packages it rests on.
fn build(root: &Path, report: &RunReport, basis: &Basis) -> Result<String> {
    let local_subject = report.subject.corpus == ".";
    let host = Package {
        corpus: ".".to_string(),
        pin: "local".to_string(),
        digest: match local_subject {
            true => Some(crate::derive::subject_digest(root)?),
            false => None,
        },
        files: files(std::slice::from_ref(&basis.binding)),
    };
    let subject = (!local_subject).then(|| Package {
        corpus: report.subject.corpus.clone(),
        pin: report.subject.pin.clone(),
        digest: None,
        files: Vec::new(),
    });
    let mut rows = Vec::new();
    for norm in &report.norms {
        let Some(layer) = report.layers.iter().find(|l| l.name == norm.layer) else {
            bail!(
                "norm `{}` names layer `{}`, which the report does not carry",
                norm.norm,
                norm.layer
            );
        };
        let Some(own) = basis
            .layers
            .get(&norm.layer)
            .and_then(|l| l.norms.get(&norm.norm).map(|n| (&l.role, n)))
        else {
            bail!("norm `{}` has no files to rest on", norm.norm);
        };
        let (role, own) = own;
        let mut read = vec![role.clone()];
        read.extend(own.iter().cloned());
        let mut rests_on = vec![host.clone()];
        rests_on.extend(subject.clone());
        rests_on.push(Package {
            corpus: layer.corpus.clone(),
            pin: layer.pin.clone(),
            digest: None,
            files: files(&read),
        });
        rows.push(Row { norm, rests_on });
    }
    let record = Record {
        format_version: FORMAT_VERSION,
        intersection: &report.intersection,
        version: env!("CARGO_PKG_VERSION"),
        rows,
        gaps: &report.gaps,
    };
    let mut text = serde_json::to_string_pretty(&record).context("writing the record as JSON")?;
    text.push('\n');
    Ok(text)
}

/// Read the bytes back as `derive check` will (RFC-0056): parse them, and hold every row to
/// its packages against the files on disk. A record that would be stale the moment it lands
/// is not written.
fn read_back(root: &Path, path: &str, text: &str) -> Result<()> {
    let doc: serde_json::Value = serde_json::from_str(text)
        .with_context(|| format!("{path} would not read back as JSON; nothing was landed"))?;
    let findings: Vec<String> = crate::derive::check_packaged(root, path, &doc, RECORDS, PACKAGE)?
        .iter()
        .flat_map(|d| {
            d.findings
                .iter()
                .map(|f| format!("  {} {}", d.record.as_deref().unwrap_or(RECORDS), f.message))
        })
        .collect();
    if findings.is_empty() {
        return Ok(());
    }
    bail!(
        "{path} would not pass `derive check` as written, so nothing was landed:\n{}\n\n  \
         A file the run read changed before the record could be committed. Run it again.",
        findings.join("\n")
    )
}

/// Whether a declared `[[derive.records]]` mapping holds this record to its packages.
fn mapped(root: &Path, path: &str) -> Result<bool> {
    let config = crate::config::Config::at(root);
    let derive = &config.strict()?.derive;
    Ok(derive.records.iter().any(|m| {
        m.package.is_some()
            && m.paths
                .iter()
                .flatten()
                .any(|glob| crate::kuten::glob_covers(glob, path))
    }))
}

/// A record built, read back and ready to commit: what [`prepare`] and
/// [`prepare_collation`] hand a writer.
pub(crate) struct Prepared<R = RunReport> {
    pub report: R,
    /// The record, from the repository's root.
    pub path: String,
    pub text: String,
    pub subject: String,
    pub body: String,
}

/// Commit `p`'s record through `writer`: the working tree on a laptop, a detached index in a
/// cluster pod (#2286). `None` when the record already held these bytes.
pub(crate) fn commit_with<R>(
    root: &Path,
    writer: &mut Writer,
    p: &Prepared<R>,
) -> Result<Option<Commit>> {
    if matches!(writer, Writer::WorkingTree) {
        let file = root.join(&p.path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
    }
    writer.commit(
        root,
        who().pair(),
        &p.subject,
        &p.body,
        &[(p.path.clone(), p.text.clone())],
    )
}

/// The commit's subject and body: how many rows, and every seat at its pin.
fn message(report: &RunReport) -> (String, String) {
    let subject = format!(
        "compute: intersect {} — {} row(s) landed",
        report.intersection,
        report.norms.len()
    );
    let mut body = vec![format!(
        "subject `{}` at {}",
        report.subject.corpus, report.subject.pin
    )];
    body.extend(report.layers.iter().map(|layer| {
        format!(
            "layer `{}` role `{}` at {}",
            layer.corpus, layer.role, layer.pin
        )
    }));
    (subject, body.join("\n"))
}

fn print_landed(report: &RunReport, mapped: bool) {
    print_run(report);
    print_landing(report.landed.as_ref(), mapped);
}

/// What `--land` did, and the mapping `derive check` needs where none is declared.
fn print_landing(landed: Option<&Landed>, mapped: bool) {
    let Some(landed) = landed else {
        return;
    };
    println!();
    match &landed.commit {
        Some(sha) => println!("  landed {} in {sha}", landed.path),
        None => println!(
            "  {} already holds these rows; nothing was committed",
            landed.path
        ),
    }
    if !mapped {
        println!();
        println!("  No [[derive.records]] mapping holds this record to what it rests on. For");
        println!(
            "  `yidam derive check` to say when it has gone stale, add to .yidam/config.toml:"
        );
        println!();
        println!("    [[derive.records]]");
        println!("    paths = [\"{PATHS}\"]");
        println!("    records = [\"{RECORDS}\"]");
        println!("    package = \"{PACKAGE}\"");
    }
}

/// Evaluate `name` and build its record, refusing everything `--land` refuses: a seat that
/// is not pinned, a held file that differs from `HEAD`, a run with a row missing, and bytes
/// `derive check` would not read back. Writes nothing.
///
/// A cluster pod calls this in a clone at the pin it was dispatched at, so "local at `HEAD`"
/// is that commit there (#2286).
pub(crate) fn prepare(root: &Path, name: &str) -> Result<Prepared> {
    crate::projection::refuse_if_projection(root, "intersect run --land")?;
    // The name becomes a directory under `.yidam/runs/intersect/`, so it is one plain segment.
    if !one_segment(name) {
        bail!("`{name}` is not a binding's name: --land takes one name, with no `/` in it");
    }
    refuse_later_here(root, name)?;
    let (report, basis) = evaluate_binding(root, name)?;

    let local_subject = report.subject.corpus == ".";
    if !local_subject {
        require_pinned_seat(root, "subject", &report.subject.corpus)?;
    }
    // The host as a layer is local, as the host as the subject is: what it read is held to
    // `HEAD` below, not to a pin.
    for layer in &report.layers {
        if layer.corpus != "." {
            require_pinned_seat(root, "layer", &layer.corpus)?;
        }
    }
    let seats = Seats {
        subjects: vec![report.subject.corpus.clone()],
        layers: report
            .layers
            .iter()
            .map(|l| (l.corpus.clone(), l.role.clone()))
            .collect(),
        seat_names: Vec::new(),
    };
    require_committed(root, &held_paths(&basis.binding.path, &seats))?;
    require_whole(&report)?;

    let path = record_path(name);
    let text = build(root, &report, &basis)?;
    read_back(root, &path, &text)?;
    let (subject, body) = message(&report);
    Ok(Prepared {
        report,
        path,
        text,
        subject,
        body,
    })
}

/// Whether `name` is one plain path segment, as a binding's record directory must be.
pub(crate) fn one_segment(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

/// `yidam intersect run <name> --land`.
pub(super) fn run(root: &Path, name: &str, format: Format) -> Result<()> {
    let prepared = prepare(root, name)?;
    // Read before the commit, so a config that does not load stops the landing whole.
    let mapped = mapped(root, &prepared.path)?;
    let commit = commit_with(root, &mut Writer::WorkingTree, &prepared)?;
    let mut report = prepared.report;
    report.landed = Some(Landed {
        path: prepared.path,
        commit: commit.map(|c| c.sha),
    });
    // After the commit: a record says what the rules returned, and `violated` is an answer.
    let passed = report.passed();
    crate::report::gate(root, format, report, passed, |r| print_landed(r, mapped))
}

// ── a collation ───────────────────────────────────────────────────────────────

/// A collation's record: the template and every seat at its pin, once each, then a row per
/// cell (RFC-0086, the Phase 6 amendment).
#[derive(Serialize)]
struct CollationRecord<'a> {
    format_version: u32,
    collation: &'a str,
    /// The CLI that evaluated the rows. Nothing compares it.
    version: &'static str,
    template: TemplatePin<'a>,
    seats: Vec<SeatPin<'a>>,
    rows: Vec<CellRow<'a>>,
    gaps: &'a [SeatGap],
}

#[derive(Serialize)]
struct TemplatePin<'a> {
    corpus: &'a str,
    role: &'a str,
    pin: &'a str,
}

#[derive(Serialize)]
struct SeatPin<'a> {
    seat: &'a str,
    corpus: &'a str,
    pin: &'a str,
}

/// One cell of the table, its norm beside it, and what it rests on.
#[derive(Serialize)]
struct CellRow<'a> {
    norm: &'a str,
    #[serde(flatten)]
    cell: &'a Cell,
    rests_on: Vec<Package>,
}

/// A table with a cell withheld reads as a table of every cell, so it is not landed: neither
/// a seat that was not read nor a rule that failed on one (RFC-0086, the Phase 6 amendment,
/// decision 3).
fn require_whole_table(report: &CollateReport) -> Result<()> {
    let name = &report.collation;
    let unread: Vec<&str> = report
        .seats
        .iter()
        .filter(|s| s.status != "read")
        .map(|s| s.seat.as_str())
        .collect();
    if !unread.is_empty() {
        return Err(crate::report::GateFailed::saying(format!(
            "{} seat(s) could not be read ({}), and a table with a column withheld would read \
             as a table of every seat {} lists; nothing was landed. Read the seat, or take it \
             out of the collation file and commit that: `yidam intersect collate {name}` says \
             why it was not read.",
            unread.len(),
            unread.join(", "),
            super::decl::binding_file(name)
        ))
        .into());
    }
    if !report.failures.is_empty() {
        let cells: Vec<String> = report
            .failures
            .iter()
            .map(|f| match &f.norm {
                Some(norm) => format!("{norm} for `{}`", f.seat),
                None => format!("`{}`", f.seat),
            })
            .collect();
        return Err(crate::report::GateFailed::saying(format!(
            "{} cell(s) could not be evaluated ({}), and a table without them would read as a \
             table of every cell; nothing was landed. `yidam intersect collate {name}` says why \
             each failed.",
            cells.len(),
            cells.join(", ")
        ))
        .into());
    }
    let declined: Vec<String> = report
        .norms
        .iter()
        .flat_map(|n| {
            n.cells
                .iter()
                .filter(|c| c.declined.is_some())
                .map(move |c| format!("{} for `{}`", n.norm, c.seat))
        })
        .collect();
    if !declined.is_empty() {
        bail!(
            "this build declined the measure of {} cell(s) ({}), and a table without their \
             quantities would read as a table of all of them; nothing was landed. Land with a \
             build that evaluates measures.",
            declined.len(),
            declined.join(", ")
        );
    }
    if report.norms.is_empty() {
        bail!("`{name}` yielded no row, so there is nothing to land");
    }
    Ok(())
}

/// The record's bytes: every cell of the table, norm by norm and seat by seat, with the
/// packages it rests on.
fn build_collation(root: &Path, report: &CollateReport, template: &Template) -> Result<String> {
    let (file, text) = template.file();
    let collation_file = FileRow {
        path: file.to_string(),
        sha256: crate::deps::sha256_hex(text.as_bytes()),
    };
    let any_local = report.seats.iter().any(|s| s.corpus == ".");
    let digest = match any_local {
        true => Some(crate::derive::subject_digest(root)?),
        false => None,
    };
    let (corpus, role) = template.corpus_and_role();
    let role_file = template.role_file();
    let mut seats = Vec::new();
    for seat in &report.seats {
        let Some(pin) = seat.pin.as_deref() else {
            bail!("the seat `{}` has no pin to rest on", seat.seat);
        };
        seats.push(SeatPin {
            seat: &seat.seat,
            corpus: &seat.corpus,
            pin,
        });
    }
    let mut rows = Vec::new();
    for norm in &report.norms {
        let Some(own) = template.norm_files(&norm.norm) else {
            bail!("norm `{}` has no files to rest on", norm.norm);
        };
        let mut read = vec![role_file.clone()];
        read.extend(own);
        for cell in &norm.cells {
            let Some(seat) = seats.iter().find(|s| s.seat == cell.seat) else {
                bail!(
                    "a cell names the seat `{}`, which the table does not",
                    cell.seat
                );
            };
            let local_seat = seat.corpus == ".";
            let mut rests_on = vec![Package {
                corpus: ".".to_string(),
                pin: "local".to_string(),
                digest: match local_seat {
                    true => digest.clone(),
                    false => None,
                },
                files: files(std::slice::from_ref(&collation_file)),
            }];
            if !local_seat {
                rests_on.push(Package {
                    corpus: seat.corpus.to_string(),
                    pin: seat.pin.to_string(),
                    digest: None,
                    files: Vec::new(),
                });
            }
            rests_on.push(Package {
                corpus: corpus.to_string(),
                pin: template.pin().to_string(),
                digest: None,
                files: files(&read),
            });
            rows.push(CellRow {
                norm: &norm.norm,
                cell,
                rests_on,
            });
        }
    }
    let record = CollationRecord {
        format_version: FORMAT_VERSION,
        collation: &report.collation,
        version: env!("CARGO_PKG_VERSION"),
        template: TemplatePin {
            corpus,
            role,
            pin: template.pin(),
        },
        seats,
        rows,
        gaps: &report.gaps,
    };
    let mut text = serde_json::to_string_pretty(&record).context("writing the record as JSON")?;
    text.push('\n');
    Ok(text)
}

/// The commit's subject and body: how many cells, the template and every seat at its pin.
fn collation_message(report: &CollateReport) -> (String, String) {
    let cells: usize = report.norms.iter().map(|n| n.cells.len()).sum();
    let subject = format!(
        "compute: intersect collate {} — {cells} cell(s) landed",
        report.collation
    );
    let t = &report.template;
    let mut body = vec![format!(
        "template `{}` role `{}` at {}",
        t.corpus, t.role, t.pin
    )];
    body.extend(report.seats.iter().map(|s| {
        format!(
            "seat `{}` `{}` at {}",
            s.seat,
            s.corpus,
            s.pin.as_deref().unwrap_or("no pin")
        )
    }));
    (subject, body.join("\n"))
}

/// Collate `name` and build its record, refusing everything `--land` refuses for a binding and
/// a table with any cell withheld. Writes nothing.
///
/// `columns` are the seats' columns where a cluster built each in its own pod. `None` builds
/// them here, and reads each back through its bytes as a pod's would be, so the two paths
/// land one record.
pub(crate) fn prepare_collation(
    root: &Path,
    name: &str,
    columns: Option<Vec<SeatColumn>>,
) -> Result<Prepared<CollateReport>> {
    crate::projection::refuse_if_projection(root, "intersect collate --land")?;
    if !one_segment(name) {
        bail!("`{name}` is not a collation's name: --land takes one name, with no `/` in it");
    }
    refuse_later_here(root, name)?;
    let template = Template::load(root, name)?;
    let columns = match columns {
        Some(columns) => columns,
        None => template
            .columns(root, None)?
            .into_iter()
            .map(SeatColumn::round_trip)
            .collect::<Result<_>>()?,
    };
    let report = template.collate(columns)?;

    // Every seat pinned, the template too: one that is not refuses the whole table
    // (decision 2).
    let (corpus, role) = template.corpus_and_role();
    if corpus != "." {
        require_pinned_seat(root, "template", corpus)?;
    }
    for seat in &report.seats {
        if seat.corpus == "." {
            continue;
        }
        let pin = require_pinned_seat(root, "seat", &seat.corpus)
            .with_context(|| format!("the seat `{}` cannot be landed", seat.seat))?;
        if seat.status == "read" && seat.pin.as_deref() != Some(pin.as_str()) {
            bail!(
                "the seat `{}` was read at {}, and tonpa.lock pins `{}` at {pin}; nothing was \
                 landed",
                seat.seat,
                seat.pin.as_deref().unwrap_or("no pin"),
                seat.corpus
            );
        }
    }
    let seats = Seats {
        subjects: report.seats.iter().map(|s| s.corpus.clone()).collect(),
        layers: vec![(corpus.to_string(), role.to_string())],
        seat_names: report.seats.iter().map(|s| s.seat.clone()).collect(),
    };
    require_committed(root, &held_paths(template.file().0, &seats))?;
    require_whole_table(&report)?;

    let path = record_path(name);
    let text = build_collation(root, &report, &template)?;
    read_back(root, &path, &text)?;
    let (subject, body) = collation_message(&report);
    Ok(Prepared {
        report,
        path,
        text,
        subject,
        body,
    })
}

/// `yidam intersect collate <name> --land`.
pub(super) fn run_collation(root: &Path, name: &str, format: Format) -> Result<()> {
    let prepared = prepare_collation(root, name, None)?;
    let mapped = mapped(root, &prepared.path)?;
    let commit = commit_with(root, &mut Writer::WorkingTree, &prepared)?;
    let mut report = prepared.report;
    report.landed = Some(Landed {
        path: prepared.path,
        commit: commit.map(|c| c.sha),
    });
    crate::report::finish(root, format, report, |r| {
        collate::print(r);
        print_landing(r.landed.as_ref(), mapped);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(sha256: &str) -> String {
        serde_json::json!({
            "format_version": FORMAT_VERSION,
            "intersection": "evidence",
            "rows": [{
                "norm": "norm/claims",
                "rests_on": [{
                    "corpus": ".",
                    "pin": "local",
                    "files": [{ "path": ".yidam/intersections/evidence.toml", "sha256": sha256 }],
                }],
            }],
        })
        .to_string()
    }

    /// The read-back is `derive check`'s own check over the bytes: a record naming a hash the
    /// file on disk no longer has is refused before anything is written.
    #[test]
    fn a_record_that_would_not_pass_derive_check_is_not_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let binding = root.join(".yidam/intersections/evidence.toml");
        std::fs::create_dir_all(binding.parent().unwrap()).unwrap();
        std::fs::write(&binding, "[subject]\n").unwrap();
        let path = record_path("evidence");

        let read = crate::deps::sha256_hex(b"[subject]\n");
        read_back(root, &path, &record(&read)).unwrap();

        std::fs::write(&binding, "[subject]\n# edited\n").unwrap();
        let refused = read_back(root, &path, &record(&read)).unwrap_err();
        let said = format!("{refused:#}");
        assert!(said.contains("nothing was landed"), "{said}");
        assert!(
            said.contains(".yidam/intersections/evidence.toml"),
            "{said}"
        );
        assert!(!root.join(&path).exists());

        let unreadable = read_back(root, &path, "{").unwrap_err();
        assert!(format!("{unreadable:#}").contains("would not read back as JSON"));
    }

    #[test]
    fn a_record_sits_under_its_bindings_name() {
        assert_eq!(
            record_path("evidence"),
            ".yidam/runs/intersect/evidence/record.json"
        );
        assert!(crate::kuten::glob_covers(PATHS, &record_path("evidence")));
    }
}
