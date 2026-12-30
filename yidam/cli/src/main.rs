// No `unwrap` or `expect` in production code without a stated reason (#1631). Each remaining
// site carries `#[expect(clippy::…, reason = "…")]` saying why it cannot be a `?`; a new one
// fails clippy, which is the gate, and a stale one fails it too. Under `cfg(test)` the two
// lints are not denied, so the expectations are unfulfilled there by construction: allowed
// below rather than repeated as `cfg_attr` on every site. `[lints.clippy]` is not used
// because it also reaches every test target, where unwrapping is the idiom.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(test, allow(unfulfilled_lint_expectations))]
// `yidam::say_last` in place of `eprintln!`, for the reason `stderr.rs` gives.
#![deny(clippy::print_stderr)]

use anyhow::Result;
use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches};
use yidam::cli::{command, command_with, Cli, Command};
use yidam::help;

#[cfg(test)]
mod workflow_gate;

/// The binary's exit code, and the only place this program calls [`std::process::exit`]
/// for a failure (#926).
///
/// A gate that ran and failed exits 1, and a command that could not run exits 2 (#2596):
/// [`yidam::report::exit_code`] tells them apart, and the table is in `docs/cli-reference.md`.
///
/// A gate whose report is already printed is not described here. Writing `Error: gate failed`
/// above a JSON envelope would put a second, unparseable answer on stderr. Everything else gets
/// what `fn main() -> Result<()>` used to print — anyhow's `Error: {:?}`.
fn main() {
    if let Err(e) = run() {
        if !yidam::report::already_reported(&e) {
            yidam::say_last(format_args!("Error: {e:?}"));
        }
        std::process::exit(yidam::report::exit_code(&e));
    }
}

fn run() -> Result<()> {
    // The PDF extractor's own process (`reading.rs`), before clap can call it a mistake.
    #[cfg(feature = "pdf-text")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == yidam::READ_PDF_CHILD)
    {
        std::process::exit(yidam::read_pdf_child());
    }
    let (cli, matches) = match command()
        .try_get_matches()
        .and_then(|m| Ok((Cli::from_arg_matches(&m)?, m)))
    {
        Ok(parsed) => parsed,
        // clap says a subcommand was not recognized without saying who did not recognize
        // it, and the answer is often a binary older than the command, from somewhere the
        // caller did not mean. Name it before exiting; `--help` and `--version` are not
        // errors and take clap's own path.
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::InvalidSubcommand | ErrorKind::UnknownArgument
            ) =>
        {
            let _ = e.print();
            // clap's own last line is "For more information, try '--help'", and since #921
            // `--help` is the short list, not all of it. A reader sent there after mistyping
            // `vault-status` would not find it, and would read the short listing as the
            // whole tool. This is the one place the short listing can mislead, so it is the
            // one place that says where the rest are.
            if e.kind() == ErrorKind::InvalidSubcommand {
                yidam::say_last(format_args!(
                    "note: `yidam --help-all` lists every command, not just the common ones."
                ));
            }
            yidam::say_last(format_args!("\n{}", yidam::running_binary_note()));
            std::process::exit(2);
        }
        Err(e) => e.exit(),
    };
    // `--help-all` is answered before anything else, including the shadow check below: it is
    // a question about this binary's surface and not about any repository, and it is the
    // answer `--help` now points a reader at.
    if cli.help_all {
        command_with(help::render).print_help()?;
        return Ok(());
    }
    let Some(command) = cli.command else {
        // `arg_required_else_help` above means clap has already answered a bare `yidam`, so
        // reaching here would be a parser that stopped requiring what this match needs.
        // Printing the listing is the same thing the reader wanted either way.
        command().print_help()?;
        std::process::exit(2);
    };
    // Before the two warnings, so that neither keeps a server from starting (#2859). Held to the
    // end, so a panic in one of them is heard as one in the server is (#2914).
    #[cfg(feature = "serve-http")]
    let _heard = match &command {
        Command::Serve(args) => Some(args.never_wait_for_stderr()?),
        _ => None,
    };
    // Before doing any work, and for every subcommand: a `yidam` from elsewhere answering
    // for a repository that pins its own is the failure that reads as success.
    yidam::warn_if_shadowed();
    yidam::tiers::warn(&Cli::command(), &matches, &yidam::env::Env::process());
    let ran = match command {
        Command::Status(args) => args.run(),
        Command::OpenQuestions(args) => args.run(),
        Command::CorpusIndex(args) => args.run(),
        Command::Index(args) => args.run(),
        Command::Catalog(args) => args.run(),
        Command::Gates(args) => args.run(),
        Command::Routes(args) => args.run(),
        Command::AgentsIndex(args) => args.run(),
        Command::SkillsIndex(args) => args.run(),
        Command::NativeSkills(args) => args.run(),
        Command::CratesIndex(args) => args.run(),
        Command::PackagesIndex(args) => args.run(),
        Command::BundleStatus(args) => args.run(),
        Command::VaultStatus(args) => args.run(),
        Command::Doctor(args) => args.run(&Cli::command()),
        Command::Due(args) => args.run(),
        Command::Cycle(args) => args.run(),
        Command::Hook(args) => args.run(),
        Command::Regen(args) => args.run(),
        Command::Cohort(args) => args.run(),
        Command::Run(args) => args.run(),
        Command::Gather(args) => args.run(),
        Command::Intersect(args) => args.run(),
        Command::Dispatch(args) => args.run(),
        Command::Propose(args) => args.run(),
        Command::Rename(args) => args.run(),
        Command::Bench(args) => args.run(),
        Command::Fit(args) => args.run(),
        Command::Query(args) => args.run(),
        Command::Retrieve(args) => args.run(),
        Command::Pack(args) => args.run(),
        Command::Estimate(args) => args.run(),
        Command::Covers(args) => args.run(),
        Command::Count(args) => args.run(),
        Command::Signal(args) => args.run(),
        Command::Graph(args) => args.run(),
        Command::Neighbors(args) => args.run(),
        Command::Show(args) => args.run(),
        Command::Claims(args) => args.run(),
        Command::GraphCheck(args) => args.run(),
        Command::DecisionsLog(args) => args.run(),
        Command::Diff(args) => args.run(),
        Command::CheckDiff(args) => args.run(),
        Command::Bundle(args) => args.run(),
        Command::Export(args) => args.run(),
        Command::Embed(args) => args.run(),
        Command::Init(args) => args.run(),
        Command::Clone(args) => args.run(),
        Command::Overlay(args) => args.run(),
        Command::Backfill(args) => args.run(),
        Command::Log(args) => args.run(),
        Command::Phase(args) => args.run(),
        Command::Cluster(args) => args.run(),
        Command::Phases(args) => args.run(),
        Command::Replay(args) => args.run(),
        Command::Serve(args) => args.run(),
        Command::Lint(args) => args.run(),
        Command::Migrate(args) => args.run(),
        Command::Schema(args) => args.run(),
        Command::SamudayaAudit(args) => args.run(),
        Command::Record(args) => args.run(),
        Command::Sangha(args) => args.run(),
        Command::Vocabulary(args) => args.run(),
        #[cfg(feature = "tonpa")]
        Command::Tonpa(args) => args.run(),
        Command::Vault(args) => args.run(),
        Command::Policy(args) => args.run(),
        Command::Model(args) => args.run(),
        Command::Import(args) => args.run(),
        Command::Source(args) => args.run(),
        Command::Derive(args) => args.run(),
        Command::Kuten(args) => args.run(),
        Command::Practice(args) => args.run(),
        Command::Score(args) => args.run(),
        Command::Vendor(args) => args.run(),
    };
    yidam::note_absent_corpus();
    ran
}

// Last in the file rather than beside `workflow_gate`: RFCs cite this file by line.
#[cfg(test)]
mod surface_roster;
