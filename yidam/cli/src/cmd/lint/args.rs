//! `yidam lint`'s arguments (#1629).
//!
//! A file of its own, beside the checks rather than in `mod.rs`, so the struct, the `--staged`
//! guard and the mapping onto [`Options`] are one place a unit test can reach, and the module
//! that runs the checks is not edited to hold them.

use anyhow::Result;

use super::{lint, Options};

/// `yidam lint`'s arguments.
#[derive(clap::Args, Debug)]
pub struct LintArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Report findings but always exit 0
    #[arg(long)]
    warn: bool,
    /// Print each check's rationale alongside its findings
    #[arg(long)]
    explain: bool,
    /// Also check the git log against the commit vocabulary in GRAPH.md
    #[arg(long)]
    commits: bool,
    /// Restrict --commits to a revision range (e.g. main..HEAD). One that names no commit
    /// here is refused
    #[arg(long, value_name = "RANGE", requires = "commits")]
    range: Option<String>,
    /// Rewrite .yidam/lint-baseline.yml from this run instead of gating on it
    #[arg(long)]
    bless: bool,
    /// Write .yidam/lint-baseline.yml only if it does not exist, then exit.
    /// Safe to run unconditionally — this is the adoption path, called by
    /// `mise run yidam-vendor-update`
    #[arg(long, conflicts_with = "bless")]
    init_baseline: bool,
    /// Check the tree the next commit would hold — the index — not the working tree.
    /// Needs a commit at HEAD.
    #[arg(long, conflicts_with_all = ["commits", "bless", "init_baseline"])]
    staged: bool,
    /// Make the repairs with exactly one correct edit, then lint again. Never writes the
    /// baseline
    #[arg(long, conflicts_with_all = ["bless", "init_baseline", "staged"])]
    fix: bool,
    /// With --fix, print the edits as a diff and write nothing
    #[arg(long, requires = "fix")]
    dry_run: bool,
    /// Merge both sides of a .yidam/lint-baseline.yml in conflict, then lint. Keeps every
    /// `since` and `note`, and stages nothing
    #[arg(long, conflicts_with_all = ["bless", "init_baseline", "staged", "fix", "warn"])]
    resolve: bool,
    #[command(flatten)]
    format: crate::cmd::GateFormatArg,
}

/// What `yidam lint`'s flags ask for, decided before anything is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `--staged`: this same invocation again, over the tree the next commit would hold
    /// ([`crate::staged::rerun`]).
    Staged,
    /// Run the checks here, with [`LintArgs::options`].
    Here,
}

/// The directories of `.yidam/` whose records the checks read. A staged run does not pass where a
/// submodule in one could not be read (#2974). Elsewhere, a file is missed where it is cited, and a
/// check says so.
const READS: &[&str] = &["corpus", "catalog", "decisions", "sangha", "skills"];

impl LintArgs {
    /// The plan these flags select. `--staged` is decided first, whatever else is set: the
    /// rerun carries the other flags to the child, which decides again without it.
    pub(crate) fn plan(&self) -> Plan {
        if self.staged {
            Plan::Staged
        } else {
            Plan::Here
        }
    }

    /// The options a run here takes. `--warn` is the one flag whose name differs.
    pub(crate) fn options(&self) -> Options {
        Options {
            warn_only: self.warn,
            explain: self.explain,
            commits: self.commits,
            range: self.range.clone(),
            bless: self.bless,
            init_baseline: self.init_baseline,
            fix: self.fix,
            dry_run: self.dry_run,
            resolve: self.resolve,
            format: self.format.value,
            history: Default::default(),
        }
    }

    /// Run `yidam lint` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.plan() {
            Plan::Staged => crate::annotate::reported(self.format.value, || {
                crate::staged::rerun(
                    self.root.as_deref(),
                    std::env::args_os().skip(1).collect(),
                    &crate::env::Env::process(),
                    &|_, unread| match unread.in_corpus(READS) {
                        true => vec!["`yidam lint`".to_string()],
                        false => vec![],
                    },
                )
            }),
            Plan::Here => lint(self.root.as_deref(), self.options()),
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{LintArgs, Plan};
    use crate::annotate::GateFormat;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: LintArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<LintArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("lint").chain(argv.iter().copied())).map(|h| h.args)
    }

    fn parse(argv: &[&str]) -> LintArgs {
        try_parse(argv).unwrap()
    }

    #[test]
    fn no_flag_lints_here_with_nothing_set() {
        let args = parse(&[]);
        assert_eq!(args.plan(), Plan::Here);
        let o = args.options();
        assert!(!o.warn_only && !o.explain && !o.commits && !o.bless && !o.init_baseline);
        assert_eq!(o.range, None);
        assert!(matches!(o.format, GateFormat::Text));
    }

    #[test]
    fn each_flag_reaches_its_option() {
        assert!(parse(&["--warn"]).options().warn_only);
        assert!(parse(&["--explain"]).options().explain);
        assert!(parse(&["--commits"]).options().commits);
        assert!(parse(&["--bless"]).options().bless);
        assert!(parse(&["--init-baseline"]).options().init_baseline);
        assert!(parse(&["--fix"]).options().fix);
        assert!(!parse(&["--fix"]).options().dry_run);
        assert!(parse(&["--fix", "--dry-run"]).options().dry_run);
        assert!(parse(&["--resolve"]).options().resolve);
        let o = parse(&["--commits", "--range", "main..HEAD"]).options();
        assert_eq!(o.range.as_deref(), Some("main..HEAD"));
        assert!(matches!(
            parse(&["--format", "json"]).options().format,
            GateFormat::Json
        ));
    }

    #[test]
    fn staged_is_decided_first() {
        assert_eq!(parse(&["--staged"]).plan(), Plan::Staged);
        assert_eq!(
            parse(&["--staged", "--warn", "--explain"]).plan(),
            Plan::Staged
        );
        // A combination clap refuses, set directly: the guard does not depend on it.
        let mut args = parse(&["--bless"]);
        args.staged = true;
        assert_eq!(args.plan(), Plan::Staged);
    }

    /// The flag conflicts the variant declares, held here because the plan relies on them.
    #[test]
    fn clap_refuses_what_the_plan_does_not_decide() {
        assert!(try_parse(&["--range", "main..HEAD"]).is_err());
        assert!(try_parse(&["--bless", "--init-baseline"]).is_err());
        for flag in ["--commits", "--bless", "--init-baseline"] {
            assert!(try_parse(&["--staged", flag]).is_err(), "{flag}");
        }
        for flag in ["--staged", "--bless", "--init-baseline"] {
            assert!(try_parse(&["--fix", flag]).is_err(), "{flag}");
        }
        for flag in ["--staged", "--bless", "--init-baseline", "--fix", "--warn"] {
            assert!(try_parse(&["--resolve", flag]).is_err(), "{flag}");
        }
        assert!(try_parse(&["--dry-run"]).is_err());
        // What runs beside `--fix`: neither writes anything of its own.
        assert!(try_parse(&["--fix", "--commits", "--range", "main..HEAD", "--warn"]).is_ok());
    }
}
