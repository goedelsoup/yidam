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
//! only reads, so a landing that stops has written nothing.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Serialize;

use super::{evaluate_binding, print_run, Basis, FileRow, Gap, NormRow, RunReport, Seats};
use crate::cmd::operational::{Commit, Writer};
use crate::derive::{Package, PackageFile};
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

/// A dependency seat must be the copy `tonpa.lock` pins, or the row could not say what it
/// read. `seat` is `subject` or `layer`.
fn require_pinned_seat(root: &Path, seat: &str, name: &str) -> Result<()> {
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
    Ok(())
}

/// Every path a record's rows rest on in this repository, as `git status` and `ls-tree` take
/// them: the binding, the dependency declaration and its lock, each local role, and the
/// corpus when any seat is local.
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
    let local = seats.subject == "." || !local_roles.is_empty();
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
        bail!(
            "{} norm(s) could not be evaluated ({}), and a record without their rows would \
             read as a record of every norm; nothing was landed. `yidam intersect run {name}` \
             says why each failed.",
            norms.len(),
            norms.join(", ")
        );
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

/// A record built, read back and ready to commit: what [`prepare`] hands a writer.
pub(crate) struct Prepared {
    pub report: RunReport,
    /// The record, from the repository's root.
    pub path: String,
    pub text: String,
    pub subject: String,
    pub body: String,
}

/// Commit `p`'s record through `writer`: the working tree on a laptop, a detached index in a
/// cluster pod (#2286). `None` when the record already held these bytes.
pub(crate) fn commit_with(
    root: &Path,
    writer: &mut Writer,
    p: &Prepared,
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
    let Some(landed) = &report.landed else {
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
        subject: report.subject.corpus.clone(),
        layers: report
            .layers
            .iter()
            .map(|l| (l.corpus.clone(), l.role.clone()))
            .collect(),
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
    crate::report::finish(root, format, report, |r| print_landed(r, mapped))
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
