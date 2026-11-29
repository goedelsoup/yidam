//! `yidam index-push`'s arguments (#1629).
//!
//! Ungated, unlike the push itself: the command is declared in every build, and a build
//! without `vector-read` or `s3-vectors` has to parse it to refuse it.

use anyhow::Result;

/// Mirror the local vector index into the vector bucket declared in `[index.remote]`.
#[derive(clap::Args, Debug)]
pub struct IndexPushArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Report what would be written and deleted, print the canonical request, send nothing
    #[arg(long)]
    dry_run: bool,
    /// Create the vector index if it does not exist yet
    ///
    /// Its dimension, distance metric and non-filterable metadata keys are fixed at creation
    /// and cannot be changed afterwards, so this is deliberately not the default.
    #[arg(long)]
    create: bool,
}

impl IndexPushArgs {
    /// Run `yidam index-push` as these arguments ask, or refuse it in a build that cannot.
    pub fn run(self) -> Result<()> {
        #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
        {
            super::index_push::index_push(self.root.as_deref(), self.dry_run, self.create)
        }
        #[cfg(not(all(feature = "vector-read", feature = "s3-vectors")))]
        {
            let Self {
                root,
                dry_run,
                create,
            } = self;
            let _ = (root, dry_run, create);
            anyhow::bail!(
                "`index-push` needs the `vector-read` feature to decode the index it \
                 pushes — reinstall with `cargo install yidam --locked --features \
                 vector-read`."
            )
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::IndexPushArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: IndexPushArgs,
    }

    fn parse(argv: &[&str]) -> IndexPushArgs {
        Harness::try_parse_from(std::iter::once("index-push").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn each_flag_sets_its_own_field() {
        let a = parse(&[]);
        assert!(!a.dry_run && !a.create, "{a:?}");
        let a = parse(&["--dry-run"]);
        assert!(a.dry_run && !a.create, "{a:?}");
        let a = parse(&["--create"]);
        assert!(a.create && !a.dry_run, "{a:?}");
    }
}
