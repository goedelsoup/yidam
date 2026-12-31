use anyhow::Result;
use clap::{Parser, Subcommand};
use yidam_harness::Runner;

#[derive(Parser)]
#[command(name = "harness", about = "yidam bootstrap test harness")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a scenario through the bootstrap and evaluate the result
    Run {
        /// Path to the scenario file
        #[arg(long)]
        scenario: std::path::PathBuf,

        /// CLI to run the bootstrap. The judge always uses Claude.
        #[arg(long, value_enum, default_value = "claude")]
        runner: Runner,

        /// Bootstrap model (Claude defaults to claude-sonnet-4-6, required for Codex)
        #[arg(long, required_if_eq("runner", "codex"), value_parser = clap::builder::NonEmptyStringValueParser::new())]
        model: Option<String>,

        /// Model to score the result with. Omit to run the structural checks only —
        /// the judge costs a second model call, and a run being iterated on rarely needs it.
        #[arg(long)]
        judge_model: Option<String>,

        /// Score with the default judge (see `judge::DEFAULT_JUDGE_MODEL`).
        #[arg(long, conflicts_with = "judge_model")]
        judge: bool,

        /// Where to write the result snapshot. Created if missing, and refused if not empty.
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// Run structural checks against an existing result directory
    Check {
        /// Path to the result directory
        #[arg(long)]
        result: std::path::PathBuf,

        /// Compare the recomputed checks against the snapshot recorded in that directory and
        /// fail on any difference. This is the gate for a committed baseline: the corpus is
        /// fixed, so a change in the verdicts is a change in the checks.
        #[arg(long)]
        verify: bool,
    },
    /// Score a captured result against the quality criteria, without re-running the bootstrap
    Judge {
        /// Path to the result directory
        #[arg(long)]
        result: std::path::PathBuf,

        /// The scenario the result was produced from — the judge needs its reference
        /// description to score Q7
        #[arg(long)]
        scenario: std::path::PathBuf,

        /// Model to score with
        #[arg(long, default_value = yidam_harness::judge::DEFAULT_JUDGE_MODEL)]
        model: String,
    },
    /// Record an owner's acceptance of a Codex model request without a resolved identity
    AcceptRequestedModel {
        /// Captured result directory
        #[arg(long)]
        result: std::path::PathBuf,
        /// Owner accepting the uncertainty for this run
        #[arg(long)]
        owner: String,
        /// Why this baseline is useful despite the unverified model identity
        #[arg(long)]
        reason: String,
    },
    /// Carry a committed baseline forward to the current protocol version, without re-running
    /// it. Refuses unless the recorded verdicts are what the current checks produce and the
    /// recorded bands are the criteria the rubric states.
    Rebaseline {
        /// Path to the result directory
        #[arg(long)]
        result: std::path::PathBuf,

        /// Why the recorded verdicts still mean under the current protocol what they meant
        /// under the recorded one. Required: the checks agreeing on this corpus is necessary
        /// and not sufficient, and this is the part no check can supply.
        #[arg(long)]
        reason: String,
    },
    /// Compare two result snapshots and report regressions
    Diff {
        /// Path to the baseline result
        #[arg(long)]
        baseline: std::path::PathBuf,

        /// Path to the candidate result
        #[arg(long)]
        candidate: std::path::PathBuf,
    },
    /// Load every scenario file and report the ones that do not parse. Calls no model.
    Scenarios {
        /// Directory of scenario files. Defaults to `yidam/tests/scenarios` in this repository.
        #[arg(long)]
        dir: Option<std::path::PathBuf>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Run {
            runner,
            scenario,
            model,
            judge_model,
            judge,
            output,
        } => {
            let judge_model = judge_model
                .or_else(|| judge.then(|| yidam_harness::judge::DEFAULT_JUDGE_MODEL.to_string()));
            let model = model.unwrap_or_else(|| "claude-sonnet-4-6".into());
            yidam_harness::run(scenario, runner, model, judge_model, output)
        }
        Command::Check { result, verify } => yidam_harness::check(result, verify),
        Command::Judge {
            result,
            scenario,
            model,
        } => yidam_harness::judge_result(result, scenario, model),
        Command::AcceptRequestedModel {
            result,
            owner,
            reason,
        } => yidam_harness::accept_requested_model(result, owner, reason),
        Command::Rebaseline { result, reason } => yidam_harness::rebaseline(result, reason),
        Command::Diff {
            baseline,
            candidate,
        } => yidam_harness::diff(baseline, candidate),
        Command::Scenarios { dir } => yidam_harness::scenarios(dir),
    }
}
