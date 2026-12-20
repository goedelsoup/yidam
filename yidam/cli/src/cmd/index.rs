//! `yidam index` — the vector index, as one subcommand group (#2446).
//!
//! The four commands were `index-build`, `index-push`, `index-verify` and `index-status`,
//! hyphenated at the top level while `vault`, `source`, `policy` and `model` were groups. A
//! reader could not predict which spelling a command had. The hyphenated names stay one
//! release as hidden aliases, each saying on stderr what it is now called.
//!
//! Each arm's arguments are the ones the top-level command took, unchanged, so a script that
//! moves from `index-build --model m` to `index build --model m` changes only the space.

use anyhow::Result;
use clap::Subcommand;

use super::{IndexBuildArgs, IndexPushArgs, IndexStatusArgs, IndexVerifyArgs};

/// `yidam index`'s arguments.
#[derive(clap::Args, Debug)]
pub struct IndexArgs {
    #[command(subcommand)]
    sub: IndexCommand,
}

#[derive(Debug, Subcommand)]
enum IndexCommand {
    /// Build the vector index from embeddings, as Arrow IPC every reader decodes
    Build(IndexBuildArgs),
    /// Mirror the local vector index into the vector bucket declared in [index.remote]
    ///
    /// Writes every row `.yidam/index/` holds and deletes the ones this corpus no longer has.
    /// Never touches a record that is not this corpus's — the embedding contract, or another
    /// corpus sharing the index.
    Push(IndexPushArgs),
    /// Check an embedding provider against an index's reproducibility contract
    Verify(IndexVerifyArgs),
    /// Report whether the vector index is present, and how stale it is against the corpus.
    ///
    /// Prints the `<!-- REGEN: yidam index-status -->` block of the repository's README, and
    /// writes nothing; `yidam regen index-status` writes it. The block keeps its name.
    Status(IndexStatusArgs),
}

impl IndexArgs {
    /// Run `yidam index` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.sub {
            IndexCommand::Build(args) => args.run(),
            IndexCommand::Push(args) => args.run(),
            IndexCommand::Verify(args) => args.run(),
            IndexCommand::Status(args) => args.run(),
        }
    }
}

/// Say on stderr that `yidam <old>` is now `yidam <new>`.
///
/// For the hidden aliases the hyphenated names survive as (#2446). On stderr, so a report on
/// stdout is unchanged and a guard parsing it keeps passing; the alias runs the command
/// either way.
pub fn note_renamed(old: &str, new: &str) {
    eprintln!(
        "note: `yidam {old}` is now `yidam {new}`. The hyphenated name still runs, and the \
         next release removes it."
    );
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{IndexArgs, IndexCommand};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: IndexArgs,
    }

    fn parse(argv: &[&str]) -> Result<IndexCommand, clap::Error> {
        Harness::try_parse_from(std::iter::once("index").chain(argv.iter().copied()))
            .map(|h| h.args.sub)
    }

    #[test]
    fn each_of_the_four_parses_under_the_group() {
        assert!(matches!(parse(&["build"]), Ok(IndexCommand::Build(_))));
        assert!(matches!(parse(&["push"]), Ok(IndexCommand::Push(_))));
        assert!(matches!(parse(&["verify"]), Ok(IndexCommand::Verify(_))));
        assert!(matches!(parse(&["status"]), Ok(IndexCommand::Status(_))));
    }

    #[test]
    fn the_group_alone_is_refused() {
        assert!(parse(&[]).is_err());
    }
}
