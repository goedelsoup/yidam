//! `yidam gates run` — every gate yidam gives a derived repository, in one command (#2542).
//!
//! The gates used to be written down only as steps of a GitHub workflow, so a corpus on another
//! forge inherited none of them. [`Gate`] is the list now. The scaffold's `ci.yml`, a derived
//! repository's `mise run ci`, the `yidam gates` table and `doctor` all read it.
//!
//! **Each gate is this binary run again**, with the arguments a person would type. A gate's
//! output, its refusal and its exit code are then the command's own, and one that cannot run
//! does not stop the ones after it.
//!
//! **Nothing about the forge is read here.** Two facts belong to it: whether the repository is
//! public, and which branch a change is against. The caller passes both. Without the first,
//! the repository is taken to be public, because the other guess passes material it should not.

use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};
use clap::ValueEnum;

/// One gate. The order is the order they run in.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    /// No path in `.yidam/private-paths` sits in a public repository
    PrivatePaths,
    /// Every edge resolves, and every node has a class, a label and a link
    GraphCheck,
    /// No lint error the baseline does not hold
    Lint,
    /// Every REGEN block is current
    Regen,
}

impl Gate {
    /// As it is typed.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::PrivatePaths => "private-paths",
            Self::GraphCheck => "graph-check",
            Self::Lint => "lint",
            Self::Regen => "regen",
        }
    }

    /// The command it runs, less what the caller passes.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::PrivatePaths => "policy gate disclose/at_rest",
            Self::GraphCheck => "graph-check",
            Self::Lint => "lint --commits",
            Self::Regen => "regen --check",
        }
    }

    /// Whether it reads the corpus. `private-paths` reads where the files are, not what they say.
    pub(crate) fn reads_the_corpus(self) -> bool {
        self != Self::PrivatePaths
    }

    /// The arguments this binary is run with.
    fn argv(self, private: bool, range: Option<&str>, format: RunFormat) -> Vec<String> {
        let mut argv: Vec<String> = self.command().split(' ').map(str::to_string).collect();
        match self {
            Self::PrivatePaths if !private => argv.push("--public".into()),
            Self::Lint => {
                if let Some(range) = range {
                    argv.push(format!("--range={range}"));
                }
            }
            _ => {}
        }
        if format == RunFormat::Github && matches!(self, Self::GraphCheck | Self::Lint) {
            argv.extend(["--format".into(), "github".into()]);
        }
        argv
    }
}

/// How the gates that have findings print them. Neither of the other two gate formats is here:
/// JSON and SARIF are one document each, and four gates would write four.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RunFormat {
    /// Human-readable prose
    #[default]
    Text,
    /// `graph-check` and `lint` also annotate the file each finding is about, on GitHub Actions
    Github,
}

/// The gates each `yidam gates run` in one line of shell asks for. Comments are the caller's.
pub(crate) fn called_in(line: &str) -> Vec<Vec<Gate>> {
    const CALL: &str = "yidam gates run";
    line.match_indices(CALL)
        .map(|(at, _)| &line[at + CALL.len()..])
        .filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_'))
        .map(|rest| {
            let end = rest.find([';', '&', '|', ')']).unwrap_or(rest.len());
            let named: Vec<Gate> = rest[..end]
                .split_whitespace()
                .filter_map(|w| Gate::from_str(w.trim_matches(['"', '\'', '`']), false).ok())
                .collect();
            in_order(&named)
        })
        .collect()
}

/// The gates to run for the names given, in list order. No name is every gate.
fn in_order(named: &[Gate]) -> Vec<Gate> {
    Gate::value_variants()
        .iter()
        .copied()
        .filter(|g| named.is_empty() || named.contains(g))
        .collect()
}

/// `yidam gates run`'s arguments.
#[derive(clap::Args, Debug)]
pub struct GatesRunArgs {
    /// The gates to run; all of them when none is named
    #[arg(value_enum, value_name = "GATE")]
    gates: Vec<Gate>,
    /// The forge says this repository is private, so `private-paths` refuses nothing
    ///
    /// Without it the repository is taken to be public. Pass it only where the forge itself
    /// says so, such as `github.event.repository.private`.
    #[arg(long)]
    private: bool,
    /// The commits `lint` checks against the commit vocabulary, such as `origin/main..HEAD`
    ///
    /// Defaults to what HEAD adds to the first of its upstream, `origin/HEAD` and `origin/main`
    /// that is here, and to the whole log when none is. That check reports and never fails.
    #[arg(long)]
    range: Option<String>,
    #[arg(long, value_enum, default_value_t = RunFormat::Text)]
    format: RunFormat,
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl GatesRunArgs {
    /// Run `yidam gates run` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let root = crate::paths::resolve_root(self.root.as_deref())?;
        crate::paths::require_yidam_repo(&root)?;
        let exe = std::env::current_exe().context("finding this yidam binary to run again")?;
        let gates = in_order(&self.gates);
        let range = gates
            .contains(&Gate::Lint)
            .then(|| commits(&root, self.range))
            .flatten();

        let mut failed = Vec::new();
        let mut unrun = Vec::new();
        for &gate in &gates {
            let argv = gate.argv(self.private, range.as_deref(), self.format);
            println!("── {}: yidam {}", gate.name(), argv.join(" "));
            // The child writes to the same stream, and what is buffered here belongs above it.
            std::io::stdout().flush()?;
            let status = Command::new(&exe)
                .args(&argv)
                // Not `--root`, which `policy` takes ahead of its subcommand.
                .env(crate::env::ROOT.name, &root)
                .status()
                .with_context(|| format!("running the {} gate", gate.name()))?;
            match status.code() {
                Some(0) => {}
                Some(1) => {
                    failed.push(gate.name());
                    // A gate that could not run refused nothing, so there is nothing to explain.
                    if gate == Gate::PrivatePaths && !self.private {
                        println!(
                            "The repository was taken to be public. Pass `--private` only where \
                             the forge says it is private."
                        );
                    }
                }
                _ => unrun.push(gate.name()),
            }
            println!();
        }
        if failed.is_empty() && unrun.is_empty() {
            println!("gates: {} passed", gates.len());
        }
        for (which, names) in [("failed", &failed), ("could not run", &unrun)] {
            if !names.is_empty() {
                println!(
                    "gates: {} of {} {which}: {}",
                    names.len(),
                    gates.len(),
                    names.join(", ")
                );
            }
        }
        // As `grep` does over several files: one that could not be read outranks a verdict on
        // the rest, because the run as a whole did not answer.
        match unrun.is_empty() {
            true => crate::report::verdict(failed.is_empty()),
            false => Err(crate::report::CouldNotRun.into()),
        }
    }
}

/// The range `lint` is given, said aloud where it is not the one the caller would expect.
///
/// `lint` refuses a range that names nothing here. A forge's job may not have the branch the
/// range names, so this says so and hands `lint` a range of no commits.
fn commits(root: &Path, asked: Option<String>) -> Option<String> {
    let resolves = |rev: &str| {
        crate::git::Git::new(root)
            .args(["rev-list", "-n1"])
            .revs([rev])
            .try_run()
            .is_some()
    };
    if let Some(range) = asked {
        if crate::git::subjects::unknown_range(root, &range).is_some() {
            println!("`{range}` does not resolve here, so no commit's verb is checked.");
            return resolves("HEAD").then(|| "HEAD..HEAD".to_string());
        }
        return Some(range);
    }
    let base = ["@{upstream}", "origin/HEAD", "origin/main"]
        .into_iter()
        .find(|base| resolves(base));
    if base.is_none() {
        println!("no upstream to compare against, so every commit's verb is checked.");
    }
    base.map(|base| format!("{base}..HEAD"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Gate::*;

    #[test]
    fn a_gate_s_name_is_what_the_parser_takes() {
        for gate in Gate::value_variants() {
            assert_eq!(Gate::from_str(gate.name(), false), Ok(*gate));
        }
    }

    #[test]
    fn a_call_names_its_gates_and_a_bare_one_is_all_of_them() {
        let all = Gate::value_variants().to_vec();
        let one = |line: &str| called_in(line).concat();
        assert_eq!(one("run: yidam gates run"), all);
        assert_eq!(one("yidam gates run --private --format github"), all);
        assert_eq!(one("yidam gates run lint --range a..b"), [Lint]);
        assert_eq!(
            one("yidam gates run regen graph-check"),
            [GraphCheck, Regen]
        );
        assert_eq!(one("yidam gates run regen; echo lint"), [Regen]);
        assert_eq!(one("yidam gates"), []);
        assert_eq!(one("yidam gates runner"), []);
    }

    #[test]
    fn a_repository_is_public_until_the_caller_says_otherwise() {
        let argv = |private| PrivatePaths.argv(private, None, RunFormat::Text).join(" ");
        assert_eq!(argv(false), "policy gate disclose/at_rest --public");
        assert_eq!(argv(true), "policy gate disclose/at_rest");
    }

    /// The scaffold's `ci.yml` names every gate once, so a gate added to the list and not to
    /// the workflow fails here. A step each is what lets GitHub name the one that failed.
    #[test]
    fn the_scaffold_workflow_runs_every_gate_in_a_step_of_its_own() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("sadhana/github/workflows/ci.yml")).unwrap();
        let region = text
            .split("<!-- YIDAM:CI -->")
            .nth(1)
            .and_then(|r| r.split("<!-- /YIDAM:CI -->").next())
            .expect("the YIDAM:CI region");
        let mut calls: Vec<Vec<Gate>> = region
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .flat_map(called_in)
            .collect();
        // The privacy step calls its gate from both arms of one `if`.
        calls.dedup();
        let each: Vec<Vec<Gate>> = Gate::value_variants().iter().map(|g| vec![*g]).collect();
        assert_eq!(calls, each);
        for command in ["graph-check", "lint", "regen", "policy"] {
            assert!(
                !region.lines().any(|l| {
                    let l = l.trim_start();
                    !l.starts_with('#') && l.contains(&format!("yidam {command}"))
                }),
                "a step runs `yidam {command}` itself, which is a second list of gates"
            );
        }
    }

    /// `mise run ci` in a derived repository runs the whole list, not a copy of it.
    #[test]
    fn the_scaffold_s_local_gate_is_the_whole_list() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("sadhana/root/mise.toml")).unwrap();
        let mise: toml::Value = toml::from_str(&text).unwrap();
        let run = mise["tasks"]["ci"]["run"].as_str().unwrap();
        let calls: Vec<Vec<Gate>> = run.lines().flat_map(called_in).collect();
        assert_eq!(calls, [Gate::value_variants().to_vec()], "{run}");
    }
}
