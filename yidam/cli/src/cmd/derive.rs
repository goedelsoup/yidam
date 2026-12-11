//! `yidam derive` — the arguments a repository derives from its corpus, checked (RFC-0045).
//!
//! The predicate is [`crate::derive`]; this is the command around it. One subcommand today,
//! `check`, because the other verbs RFC-0045 considered — scaffolding an artifact, computing a
//! tier to paste into one — are writes, and a write belongs after the read has been lived with.

use anyhow::Result;
use clap::Subcommand;
use serde::Serialize;
use std::fmt::Write as _;

use crate::derive::{admitted_by, Derivation};
use crate::report::Format;

#[derive(Debug, Subcommand)]
pub enum DeriveCommand {
    /// Check every artifact under `[derive] paths` against the corpus it cites
    ///
    /// Each cited span must be in one paragraph of the node it names; the artifact's tier is the
    /// weakest standing beneath those spans, and must be one its declared reach admits; and
    /// every refusal a cited paragraph declares under `refuses:` must be answered. Exits
    /// non-zero on any error. A cited paragraph that reads like a refusal and declares none is
    /// reported for a person to look at and never fails the check.
    Check {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

/// `yidam derive <sub>`.
pub fn run(root: Option<&std::path::Path>, sub: DeriveCommand) -> Result<()> {
    match sub {
        DeriveCommand::Check { format } => check(root, format),
    }
}

/// The report, under names no other command's report uses — `findings` is `check-diff`'s.
#[derive(Serialize)]
struct Payload {
    derive_paths: Vec<String>,
    /// How many span records the `[[derive.records]]` mappings matched (RFC-0063 §3.5). A
    /// consumer holds it above zero, which also fails a CLI too old to emit it.
    records: usize,
    derivations: Vec<Derivation>,
}

fn check(root: Option<&std::path::Path>, format: Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    let config = crate::config::Config::at(&root);
    let derive = &config.strict()?.derive;
    let globs = derive.paths.clone();
    let mut derivations = if globs.is_empty() {
        Vec::new()
    } else {
        let corpus = crate::corpus::Corpus::open(&root);
        crate::derive::check(&root, &globs, &corpus)
    };
    let (records, read) = crate::derive::check_records(&root, &derive.records);
    derivations.extend(read);
    let passed = derivations.iter().all(|d| d.errors() == 0);
    let report = Payload {
        derive_paths: globs,
        records,
        derivations,
    };
    let mappings = derive.records.len();
    crate::report::gate(&root, format, report, passed, |r| {
        print!(
            "{}",
            render(&r.derive_paths, mappings, r.records, &r.derivations)
        )
    })
}

/// The text report: one block per artifact, its tier against its reach, then what was found.
pub(crate) fn render(
    globs: &[String],
    mappings: usize,
    records: usize,
    derivations: &[Derivation],
) -> String {
    let mut out = String::new();
    if globs.is_empty() && mappings == 0 {
        out.push_str(
            "derive check: no `[derive] paths` and no `[[derive.records]]` in \
             .yidam/config.toml, so there is nothing to read.\n",
        );
        return out;
    }
    if derivations.is_empty() {
        let mut under = globs.join(", ");
        if mappings > 0 {
            if !under.is_empty() {
                under.push_str(", ");
            }
            let _ = write!(under, "{mappings} record mapping(s)");
        }
        let _ = writeln!(out, "derive check: no artifact under {under}.");
        return out;
    }
    for d in derivations {
        if let Some(record) = &d.record {
            let tier = d.tier.map_or("—".to_string(), |t| format!("[{t}]"));
            let _ = writeln!(out, "{} {record}  tier {tier}", d.path);
            for f in &d.findings {
                let at = f
                    .node
                    .as_deref()
                    .map_or(String::new(), |n| format!(" {n}:"));
                let _ = writeln!(out, "  {:<5} {}{at} {}", f.severity, f.check, f.message);
            }
            continue;
        }
        let reach = d.reach.as_deref().unwrap_or("—");
        let tier = d.tier.map_or("—".to_string(), |t| format!("[{t}]"));
        let admits = d
            .reach
            .as_deref()
            .and_then(admitted_by)
            .map_or(String::new(), |w| format!(", admits [{w}]+"));
        let _ = writeln!(out, "{}", d.path);
        let _ = writeln!(
            out,
            "  reach {reach}{admits} · tier {tier} · {} span(s)",
            d.spans.len()
        );
        for f in &d.findings {
            let at = f
                .node
                .as_deref()
                .map_or(String::new(), |n| format!(" {n}:"));
            let _ = writeln!(out, "  {:<5} {}{at} {}", f.severity, f.check, f.message);
        }
        out.push('\n');
    }
    let errors: usize = derivations.iter().map(Derivation::errors).sum();
    let failing = derivations.iter().filter(|d| d.errors() > 0).count();
    let artifacts = derivations.iter().filter(|d| d.record.is_none()).count();
    let _ = writeln!(
        out,
        "derive check: {artifacts} artifact(s), {}{failing} failing, {errors} error(s).",
        if mappings > 0 {
            format!("{records} record(s), ")
        } else {
            String::new()
        }
    );
    out
}

/// `yidam derive`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct DeriveArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: DeriveCommand,
}

impl DeriveArgs {
    /// Run `yidam derive` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{DeriveArgs, DeriveCommand};

    #[derive(Parser)]
    struct DeriveArgsHarness {
        #[command(flatten)]
        args: DeriveArgs,
    }

    fn derive_args(argv: &[&str]) -> Result<DeriveArgs, clap::Error> {
        DeriveArgsHarness::try_parse_from(std::iter::once("derive").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn derive_declares_root_and_one_required_subcommand() {
        assert_eq!(
            crate::cmd::args::declared::<DeriveArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<DeriveArgsHarness>();
        assert!(required);
        assert_eq!(names, ["check"]);
    }

    #[test]
    fn derive_root_and_check_land_in_their_own_fields() {
        let a = derive_args(&["check"]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(matches!(a.sub, DeriveCommand::Check { format } if !format.is_json()));
        let a = derive_args(&["--root", "there", "check", "--format", "json"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, DeriveCommand::Check { format } if format.is_json()));
    }

    #[test]
    fn derive_refuses_no_subcommand_an_unknown_one_and_root_after_it() {
        let e = derive_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = derive_args(&["build"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = derive_args(&["check", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = derive_args(&["check", "--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidValue);
    }
}
