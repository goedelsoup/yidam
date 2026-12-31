use anyhow::Result;
use std::path::Path;

use super::regen::say;
use crate::corpus::views::{records, render_decisions_log};
use crate::ignored::Ignored;
use crate::paths::yidam_decisions_dir;
use crate::regen::update_file_regen;

/// The record a corpus named, as a repo-relative path, or `None` when it holds no such one.
///
/// Used where a configuration key points at a decision. A pointer that resolves to nothing
/// is the interesting case, and it is why this returns an `Option` rather than a bool: the
/// caller reports the path it found, so a reader can go and read the argument.
pub(crate) fn find_decision(decisions_dir: &Path, id: &str) -> Option<String> {
    records(decisions_dir)
        .into_iter()
        .find(|d| d.id() == id)
        .map(|d| format!(".yidam/decisions/{}", d.filename()))
}

/// `yidam decisions-log`, or with `left_out` the generator of its block: see [`say`].
pub(super) fn decisions_log(root: Option<&Path>, left_out: Option<&Ignored>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let decisions_dir = yidam_decisions_dir(&root);
    let content = say(&root, left_out, |out| {
        Ok(render_decisions_log(&decisions_dir, out))
    })?;
    update_file_regen(
        &decisions_dir.join("README.md"),
        "yidam decisions-log",
        &content,
    )
}

/// `yidam decisions-log`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct DecisionsLogArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl DecisionsLogArgs {
    /// Run `yidam decisions-log` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| decisions_log(self.root.as_deref(), None))
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::DecisionsLogArgs;

    #[derive(Parser)]
    struct DecisionsLogArgsHarness {
        #[command(flatten)]
        args: DecisionsLogArgs,
    }

    fn decisions_log_args(argv: &[&str]) -> Result<DecisionsLogArgs, clap::Error> {
        DecisionsLogArgsHarness::try_parse_from(
            std::iter::once("decisions-log").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn decisions_log_bare_reads_here() {
        let a = decisions_log_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
    }

    #[test]
    fn decisions_log_root_lands_in_its_field() {
        let a = decisions_log_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn decisions_log_refuses_a_format_it_does_not_take() {
        let e = decisions_log_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
