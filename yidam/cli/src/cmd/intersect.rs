//! `yidam intersect`: one corpus's rules, read against another corpus through a role
//! (RFC-0079, Phases 2 to 4, 6 and 8: #2118, #2119, #2120, #2122 and #2124).
//!
//! A **role** is a directory in the rule corpus, `.yidam/roles/<role>/`, whose `role.toml`
//! declares abstract classes, their typed properties, and the relationships between them. The
//! rule corpus's **norms** are ordinary nodes of the class the role names, and each carries a
//! `selects` query written in the role's vocabulary. A **binding**,
//! `.yidam/intersections/<name>.toml`, is authored by the host and says how a **subject**
//! corpus fills the role.
//!
//! Phase 2 answers one question: which subject nodes does each norm apply to, and what
//! could not be asked. It does it with the query checker and executor `query` already has.
//! A role becomes a schema the checker reads, so a norm is typechecked with no subject in
//! sight. A norm's `selects` is translated into the subject's names, one query per
//! combination of subject classes, and each translation passes the subject's own check before
//! it runs. No executor is written here, and nothing is written to disk.
//!
//! Phase 3 evaluates a norm's `judges` module over the reduct of what the norm selected
//! ([`reduct`]), and holds the module to the equivariance law ([`judge`]): each selected node
//! is `satisfied`, `violated` or `undetermined`, and a module that breaks the law, or fails
//! any other way, gives no verdict at all and is listed under `failures`.
//!
//! Phase 4 evaluates a norm's `measures` script over the same reduct ([`measure`]) and holds
//! its rows to the same law: each selected node may carry named quantities, and a script that
//! fails gives none. A build without `calculators-gluon` evaluates no script and reports the
//! measure `declined`, which is not a failure.
//!
//! Phase 8 (#2124) lets `run --land` commit what a run returned ([`land`]): one record per
//! binding, each row naming the files and pins it rests on. Every other invocation still
//! writes nothing.
//!
//! Phase 6 (#2122) reads a subject against several layers at once. Each layer is evaluated
//! alone, and the host's `[[precedence]]` marks a preempted verdict, or quantity (RFC-0087
//! §5), without changing it.
//! Nodes that norms of two layers select with no precedence between them are listed under
//! `overlaps`, and not judged.
//!
//! This file holds the command's arguments, its entry point and `check`. The rest is in modules:
//!
//! - [`decl`]: `role.toml`, a fixture and a binding as written, and where a host keeps them.
//! - [`pins`]: a dependency seat held to `tonpa.lock`.
//! - [`opened`]: a corpus read for this command, from disk or a commit's tree.
//! - [`role`]: a role, its norms and its fixtures, loaded and checked.
//! - [`binding`]: a binding, its layers held to their role and subject, and the corpora it reads.
//! - [`report`]: the rows and reports `--format json` writes.
//! - [`evaluate`]: a role over its fixtures, and a binding over its subject.
//! - [`precedence`]: `[[precedence]]` and the overlaps between layers.
//! - [`mod@print`]: the reports as text.

use std::path::Path;

use anyhow::Result;
use clap::Subcommand;

use crate::report::Format;

mod binding;
pub(crate) mod collate;
mod decl;
pub(crate) mod diff;
mod evaluate;
mod judge;
#[cfg(test)]
pub(crate) mod keys;
pub(crate) mod land;
pub(crate) mod maps;
mod measure;
mod opened;
mod pins;
mod precedence;
mod print;
mod reduct;
mod report;
mod role;

pub(crate) use binding::Seats;
pub(crate) use decl::{binding_file, binding_names, collation_names};
use decl::{shape_on_disk, Shape};
use evaluate::{evaluate_binding, evaluate_role};
use opened::Opened;
use print::{print_check, print_run};
use report::{CheckReport, RoleRow, RunReport};
use role::load_roles;

#[derive(Debug, Subcommand)]
pub enum IntersectCommand {
    /// Check every role against its fixtures, every binding against its subject, and every
    /// collation against each of its seats
    ///
    /// With a name, checks that one binding or collation. Exits nonzero on a load error, a
    /// norm the role or a subject refuses, a seat that could not be read, or any gap.
    Check {
        /// A binding or a collation under `.yidam/intersections/`, without `.toml`
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Say which subject nodes each norm of a binding applies to, and what could not be asked
    ///
    /// Exits nonzero on a load error or a norm that could not be evaluated, and not on a gap.
    /// Exits 1 on a `violated` verdict too, where the binding sets `fail_on_violated = true`.
    /// Writes nothing unless `--land` is given.
    Run {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the rows as `.yidam/runs/intersect/<name>/record.json`, each with the files
        /// and pins it rests on. Refused unless every seat is pinned or committed
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read a binding at two commits of the host and say which bound nodes entered, left or
    /// moved
    ///
    /// Each commit is read from its tree, and neither is checked out. A node is the same node
    /// at both when its path is, or when it moved with `yidam rename`. Refuses a live path
    /// seat and a dependency seat whose pin differs between the two. Writes nothing.
    Diff {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Two commits of the host, `<base>..<head>`
        range: String,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read one role against many seats and print one table: a row per norm, a column per
    /// seat
    ///
    /// Reads a collation, `[template]` and `[[seats]]`, and evaluates the template once per
    /// seat as `run` would evaluate a binding with that seat as its subject. Exits nonzero on
    /// a load error, a seat that could not be read, or a norm that could not be evaluated,
    /// and not on a gap. Writes nothing unless `--land` is given.
    Collate {
        /// A collation under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the table as `.yidam/runs/intersect/<name>/record.json`, a row per cell with
        /// the files and pins it rests on. Refused unless every seat is pinned or committed,
        /// and every cell was evaluated
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

/// `yidam intersect`'s arguments.
#[derive(clap::Args, Debug)]
pub struct IntersectArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: IntersectCommand,
}

impl IntersectArgs {
    /// Run `yidam intersect` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

pub fn run(root: Option<&Path>, sub: IntersectCommand) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    match sub {
        IntersectCommand::Check { name, format } => check_command(&root, name.as_deref(), format),
        IntersectCommand::Run {
            name,
            land: true,
            format,
        } => land::run(&root, &name, format),
        IntersectCommand::Diff {
            name,
            range,
            format,
        } => diff::run(&root, &name, &range, format),
        IntersectCommand::Collate {
            name,
            land: true,
            format,
        } => land::run_collation(&root, &name, format),
        IntersectCommand::Collate { name, format, .. } => {
            let report = collate::evaluate(&root, &name)?;
            let passed = report.failures.is_empty();
            crate::report::gate(&root, format, report, passed, collate::print)
        }
        IntersectCommand::Run { name, format, .. } => {
            let (report, _) = evaluate_binding(&root, &name)?;
            let passed = report.passed();
            crate::report::gate(&root, format, report, passed, print_run)
        }
    }
}

/// A binding that loads and names something its corpora do not hold. A rename or a deletion in
/// one of them is enough to cause it, so it is a verdict on the repository and exits 1, where a
/// binding that contradicts itself is a load error and exits 2 (RFC-0079, the amendment on
/// missing names; #2596).
fn names_missing(why: String) -> anyhow::Error {
    crate::report::GateFailed::saying(why).into()
}

fn check_command(root: &Path, name: Option<&str>, format: Format) -> Result<()> {
    let (roles, names, collations) = match name {
        Some(name) if shape_on_disk(root, name) == Some(Shape::Collation) => {
            (Vec::new(), Vec::new(), vec![name.to_string()])
        }
        Some(name) => (Vec::new(), vec![name.to_string()], Vec::new()),
        None => {
            let host = Opened::host(root);
            let roles = load_roles(&host)?;
            (
                roles.iter().map(evaluate_role).collect(),
                binding_names(root)?,
                collation_names(root)?,
            )
        }
    };
    // Every binding is read before one that names something missing fails the check, so a load
    // error in any of them is not hidden behind it.
    let mut missing = Vec::new();
    let intersections = resolved(
        names.iter().map(|n| {
            // `check` asks whether the binding is sound, so what fails a `run` is not its to say.
            evaluate_binding(root, n).map(|(report, _)| RunReport {
                violations: None,
                ..report
            })
        }),
        &mut missing,
    )?;
    let collations = resolved(
        collations.iter().map(|n| collate::evaluate(root, n)),
        &mut missing,
    )?;
    let passed = roles.iter().all(|r: &RoleRow| r.failures.is_empty())
        && intersections
            .iter()
            .all(|r| r.failures.is_empty() && r.gaps.is_empty())
        && collations
            .iter()
            .all(|c| c.failures.is_empty() && c.gaps.is_empty())
        && missing.is_empty();
    let report = CheckReport {
        roles,
        intersections,
        collations,
        passed,
    };
    if missing.is_empty() {
        return crate::report::gate(root, format, report, passed, print_check);
    }
    crate::report::finish(root, format, report, |r| {
        // With nothing else read, the text would say this repository has no bindings.
        if !r.is_empty() {
            print_check(r);
        }
    })?;
    Err(names_missing(missing.join("\n")))
}

/// The reports among `read`, with what each binding [`names_missing`] added to `missing`. Any
/// other error ends the check.
fn resolved<R>(read: impl Iterator<Item = Result<R>>, missing: &mut Vec<String>) -> Result<Vec<R>> {
    let mut reports = Vec::new();
    for r in read {
        match r {
            Ok(report) => reports.push(report),
            Err(e) if e.downcast_ref::<crate::report::GateFailed>().is_some() => {
                missing.push(format!("{e:#}"))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(reports)
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{IntersectArgs, IntersectCommand};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: IntersectArgs,
    }

    fn parse(argv: &[&str]) -> Result<IntersectArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("intersect").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn intersect_declares_root_and_four_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<Harness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<Harness>();
        assert!(required);
        assert_eq!(names, ["check", "run", "diff", "collate"]);
    }

    #[test]
    fn check_takes_an_optional_name_and_run_requires_one() {
        let a = parse(&["--root", "there", "check"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, IntersectCommand::Check { name: None, .. }));
        let a = parse(&["check", "evidence", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Check { name: Some(n), format } if n == "evidence" && format.is_json()
        ));
        let a = parse(&["run", "evidence"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Run { name, land: false, .. } if name == "evidence"
        ));
        let a = parse(&["run", "evidence", "--land"]).unwrap();
        assert!(matches!(a.sub, IntersectCommand::Run { land: true, .. }));
        assert!(parse(&["check", "evidence", "--land"]).is_err());
        assert!(parse(&["run"]).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn diff_requires_a_name_and_a_range_and_has_no_land() {
        let a = parse(&["diff", "evidence", "main..HEAD", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Diff { name, range, format }
                if name == "evidence" && range == "main..HEAD" && format.is_json()
        ));
        assert!(parse(&["diff", "evidence"]).is_err());
        assert!(parse(&["diff"]).is_err());
        assert!(parse(&["diff", "evidence", "a..b", "--land"]).is_err());
    }
}
