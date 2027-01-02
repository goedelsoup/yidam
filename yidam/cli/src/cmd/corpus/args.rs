//! `yidam graph-check`'s arguments (#1629).
//!
//! A file of its own, beside the gate rather than in `corpus.rs`, so the struct and the
//! `--staged` guard are one place a unit test can reach, and the module that checks the graph
//! is not edited to hold them.

use anyhow::Result;

use super::graph_check;

/// `yidam graph-check`'s arguments.
#[derive(clap::Args, Debug)]
pub struct GraphCheckArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Check the tree the next commit would hold — the index — not the working tree.
    /// Needs a commit at HEAD.
    #[arg(long)]
    staged: bool,
    #[command(flatten)]
    format: crate::cmd::GateFormatArg,
}

/// What `yidam graph-check`'s flags ask for, decided before anything is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `--staged`: this same invocation again, over the tree the next commit would hold
    /// ([`crate::staged::rerun`]).
    Staged,
    /// Check the graph here.
    Here,
}

impl GraphCheckArgs {
    /// The plan these flags select. The rerun carries `--format` to the child, which decides
    /// again without `--staged`.
    pub(crate) fn plan(&self) -> Plan {
        if self.staged {
            Plan::Staged
        } else {
            Plan::Here
        }
    }

    /// Run `yidam graph-check` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.plan() {
            Plan::Staged => crate::annotate::reported(self.format.value, || {
                crate::staged::rerun(
                    self.root.as_deref(),
                    std::env::args_os().skip(1).collect(),
                    &crate::env::Env::process(),
                    &|_, unread| match unread.in_corpus(&["corpus"]) {
                        true => vec!["`yidam graph-check`".to_string()],
                        false => vec![],
                    },
                )
            }),
            Plan::Here => graph_check(self.root.as_deref(), self.format.value),
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{GraphCheckArgs, Plan};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: GraphCheckArgs,
    }

    fn parse(argv: &[&str]) -> GraphCheckArgs {
        Harness::try_parse_from(std::iter::once("graph-check").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_checks_here() {
        assert_eq!(parse(&[]).plan(), Plan::Here);
        assert_eq!(parse(&["--format", "json"]).plan(), Plan::Here);
    }

    #[test]
    fn staged_reruns() {
        assert_eq!(parse(&["--staged"]).plan(), Plan::Staged);
        assert_eq!(
            parse(&["--staged", "--format", "json"]).plan(),
            Plan::Staged
        );
    }
}
