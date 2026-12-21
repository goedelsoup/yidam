//! `yidam catalog` — the catalog commands, as one subcommand group (#2446).
//!
//! They were `catalog-audit`, `catalog-fetch`, `catalog-extract` and `catalog-profile`,
//! hyphenated at the top level while `vault` and `source` beside them were groups. The
//! hyphenated names are gone as of cli/v0.33.0 (#2453). `catalog-reconcile`, retired since
//! RFC-0053 §2.4, is gone rather than moved, as its help had promised.
//!
//! The built-in cluster steps keep their names, `catalog-fetch` and `catalog-extract`: a step
//! name is a key in a derived repository's workflow, not a command line.

use anyhow::Result;
use clap::Subcommand;

use super::args::CatalogFetchArgs;
use super::{CatalogAuditArgs, CatalogExtractArgs, CatalogProfileArgs};

/// `yidam catalog`'s arguments.
#[derive(clap::Args, Debug)]
pub struct CatalogArgs {
    #[command(subcommand)]
    sub: CatalogCommand,
}

#[derive(Debug, Subcommand)]
enum CatalogCommand {
    /// Audit catalog sources: which are cited by the corpus, and which are not.
    ///
    /// Prints the `<!-- REGEN: yidam catalog-audit -->` block of the repository's README, and
    /// writes nothing; `yidam regen catalog-audit` writes it. The block keeps its name.
    Audit(CatalogAuditArgs),
    /// Follow a catalog entry's declared address and record what came back.
    ///
    /// Fetches the bytes, files them in the local vault cache under their content address,
    /// appends an `artifacts:` record to the entry, and commits it as `refresh:`.
    ///
    /// It stops there, and the boundary is RFC-0026's: a run authors operational commits
    /// directly and never authors a node. Turning a payload into concepts is `establish:`,
    /// which is a person's act. Uploading to a remote store is `yidam vault push`.
    ///
    /// `kind: file` locations need no network. `url` and `url_template` need the
    /// `catalog-fetch` feature, which is in the default build.
    Fetch(CatalogFetchArgs),
    /// Take the readings each catalog artifact still lacks: a PDF's text, or a pack's extract.
    ///
    /// Reads the artifact from the local vault cache, files the reading there under its own
    /// content address, records that digest, its media type and what took it under the
    /// artifact's record in `readings:`, and commits it as `extract:`. Lint compares a
    /// quotation of a PDF with its text reading and never runs an extractor itself.
    ///
    /// An artifact fetched from an identifier whose source pack declares an `extract`
    /// transform is read by that transform. Running one needs the `source-transforms`
    /// feature, which is outside the default build; without it the artifact is reported as
    /// skipped. A reading already taken is kept. PDF extraction needs the `pdf-text`
    /// feature, which is in the default build.
    ///
    /// A file inside a zip is read when the location the zip was fetched from lists it under
    /// `members:`. It is unpacked into the cache under its own digest and recorded with
    /// `member:` and `by: unzip`.
    Extract(CatalogExtractArgs),
    /// Read a dataset's table whole and print a draft of its `columns:` and `key:`.
    ///
    /// The entry is named by its stem or its path. Its one `file` location must be a tracked
    /// `.tsv` or `.csv`. Every row is read; each column's type, `required`, closed `values:` and
    /// a key are inferred, and each line carries the counts behind it as a comment. The draft is
    /// read back as a declaration and the rows held to it before it is printed; a draft `lint`
    /// would reject is refused instead. It writes nothing (RFC-0073).
    Profile(CatalogProfileArgs),
}

impl CatalogArgs {
    /// Run `yidam catalog` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.sub {
            CatalogCommand::Audit(args) => args.run(),
            CatalogCommand::Fetch(args) => args.run(),
            CatalogCommand::Extract(args) => args.run(),
            CatalogCommand::Profile(args) => args.run(),
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{CatalogArgs, CatalogCommand};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CatalogArgs,
    }

    fn parse(argv: &[&str]) -> Result<CatalogCommand, clap::Error> {
        Harness::try_parse_from(std::iter::once("catalog").chain(argv.iter().copied()))
            .map(|h| h.args.sub)
    }

    #[test]
    fn each_of_the_four_parses_under_the_group() {
        assert!(matches!(parse(&["audit"]), Ok(CatalogCommand::Audit(_))));
        assert!(matches!(parse(&["fetch"]), Ok(CatalogCommand::Fetch(_))));
        assert!(matches!(
            parse(&["extract"]),
            Ok(CatalogCommand::Extract(_))
        ));
        assert!(matches!(
            parse(&["profile", "entry"]),
            Ok(CatalogCommand::Profile(_))
        ));
    }

    #[test]
    fn reconcile_is_gone() {
        assert!(parse(&["reconcile"]).is_err());
    }
}
