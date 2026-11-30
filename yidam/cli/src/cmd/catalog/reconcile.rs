//! `yidam catalog-reconcile` — retired; it writes nothing (RFC-0053 §2.4).
//!
//! It rewrote a catalog entry's hand-maintained `used-by` list to match the citations, one
//! `reconcile:` commit per entry whenever a node was added. An entry no longer stores what
//! cites it: `yidam catalog-audit` reports that from the citations, and
//! `yidam migrate used-by` deletes the stored lists. With no list there is nothing to repair.
//!
//! The command stays for one release because derived guards call it. It writes nothing, with or
//! without `--dry-run`, and exits 0. Its report keeps its shape with `reconciled` always empty,
//! so a guard that fails when `reconciled` names an entry keeps passing, migrated or not. When
//! an entry still declares a list it says so on stderr, naming the migration, and changes
//! neither the exit code nor the report. The release after removes it.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::parse::parse_frontmatter;
use crate::paths::yidam_catalog_dir;
use crate::walk::walk_md_files;

pub struct ReconcileOptions {
    /// Restrict to one entry, by file stem or `name:`.
    pub entry: Option<String>,
    pub format: crate::report::Format,
}

/// `reconciled`, not `entries` — see [`super::fetch`]'s note on the same rename.
///
/// Always empty: a row was an entry this rewrote, and it rewrites none. Kept so a guard
/// reading it keeps passing for the release this command survives.
#[derive(serde::Serialize)]
struct ReconcileReport {
    reconciled: Vec<String>,
}

pub fn reconcile(opts: &ReconcileOptions) -> Result<()> {
    let root = crate::paths::working_root()?;
    let declaring = declaring(&root, opts.entry.as_deref())?;
    if !declaring.is_empty() {
        eprintln!(
            "note: {} catalog entr(ies) still declare `used-by:`, which nothing reads. \
             `yidam migrate used-by` deletes them; `yidam catalog-audit` reports what cites \
             each entry from the citations.",
            declaring.len()
        );
    }
    crate::report::finish(
        &root,
        opts.format,
        ReconcileReport { reconciled: vec![] },
        |_| {
            println!(
                "Nothing to reconcile: a catalog entry does not store what cites it. This \
                 command writes nothing, and the next release removes it."
            )
        },
    )
}

/// The entries still declaring a `used-by:` key, restricted to `entry` when one is named.
///
/// An `entry` naming nothing is refused, as it was when this command rewrote lists: a typo
/// in a guard should not read as a clean catalog.
fn declaring(root: &Path, entry: Option<&str>) -> Result<Vec<PathBuf>> {
    let mut matched = false;
    let mut out = Vec::new();
    for path in walk_md_files(&yidam_catalog_dir(root)) {
        if path.file_name().is_some_and(|n| n == "README.md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let fm = parse_frontmatter(&text);
        if let Some(want) = entry {
            let want = want.trim().trim_end_matches(".md");
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            if stem != want && fm.name.as_deref() != Some(want) {
                continue;
            }
        }
        matched = true;
        if fm.used_by.is_some() {
            out.push(path);
        }
    }
    if let (Some(want), false) = (entry, matched) {
        anyhow::bail!(
            "no catalog entry named `{want}`. `yidam catalog-audit` lists what this corpus holds."
        );
    }
    Ok(out)
}

/// `yidam catalog-reconcile`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct CatalogReconcileArgs {
    /// One entry, by file stem or `name:`. A name matching no entry is refused.
    entry: Option<String>,
    /// Accepted for the guards that pass it. Nothing is written either way.
    //
    // Parsed and then read by nothing, which is the whole of what the flag does: the command
    // writes nothing with it or without it, so it is not handed to [`ReconcileOptions`].
    #[arg(long)]
    dry_run: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CatalogReconcileArgs {
    /// The options the reconcile takes. Reads nothing; `--dry-run` is not among them.
    pub(crate) fn options(self) -> ReconcileOptions {
        ReconcileOptions {
            entry: self.entry,
            format: self.format.value,
        }
    }

    /// Run `yidam catalog-reconcile` as these arguments ask.
    pub fn run(self) -> Result<()> {
        reconcile(&self.options())
    }
}

#[cfg(test)]
mod args_tests {
    use super::CatalogReconcileArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CatalogReconcileArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<CatalogReconcileArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("catalog-reconcile").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn a_bare_reconcile_names_no_entry_and_writes_as_text() {
        let a = try_parse(&[]).unwrap();
        assert!(!a.dry_run);
        let o = a.options();
        assert_eq!(o.entry, None);
        assert!(!o.format.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_option() {
        let a = try_parse(&["--format", "json", "local-registry", "--dry-run"]).unwrap();
        assert!(a.dry_run);
        let o = a.options();
        assert_eq!(o.entry.as_deref(), Some("local-registry"));
        assert!(o.format.is_json());
    }

    #[test]
    fn a_reconcile_names_at_most_one_entry() {
        let e = try_parse(&["one", "two"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
