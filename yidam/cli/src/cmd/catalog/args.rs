//! `yidam catalog-fetch`'s arguments (#1629).
//!
//! A file of its own, beside the fetch rather than in it, so the struct, the reading of
//! `--archive`'s two spellings and the parsing of every `--bind` are one place a unit test can
//! reach, and the module that fetches is not edited to hold them.

use anyhow::Result;

use super::{fetch, parse_binding, FetchOptions};

/// `yidam catalog-fetch`'s arguments.
#[derive(clap::Args, Debug)]
pub struct CatalogFetchArgs {
    /// One entry, by file stem or `name:`. Absent means every entry with an address.
    entry: Option<String>,
    /// One location, by its index in that entry's own `location:` list — the same index
    /// an artifact record's `from:` carries.
    #[arg(long)]
    location: Option<usize>,
    /// Fill a `url_template` slot: `--bind site=09380000`. Repeatable.
    ///
    /// Every slot must be bound. A template fetched with a slot still in it would
    /// retrieve whatever the server makes of a literal `{site}`, and that would be
    /// committed as something this corpus obtained.
    #[arg(long, value_name = "NAME=VALUE")]
    bind: Vec<String>,
    /// Resolve every address and report what would be fetched. Writes nothing.
    #[arg(long)]
    dry_run: bool,
    /// Look each identifier up in the Wayback Machine, where its source pack says
    /// `archive = "wayback"`, and add the capture nearest its bytes' `retrieved:` date as a
    /// `wayback:` location. `--archive=url` looks each `kind: url` location up as well.
    ///
    /// A read of the availability API: it never asks the archive to capture anything.
    /// Needs an enabled pack declaring the `wayback` scheme.
    #[arg(long, value_name = "url", num_args = 0..=1, require_equals = true,
          value_parser = ["url"])]
    archive: Option<Option<String>>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

/// What `--archive` asks for: absent, bare, or `--archive=url`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Archive {
    /// No `--archive`: nothing is looked up.
    Off,
    /// `--archive`: each identifier whose pack says `archive = "wayback"`.
    Identifiers,
    /// `--archive=url`: those, and each `kind: url` location as well.
    IdentifiersAndUrls,
}

impl CatalogFetchArgs {
    /// What `--archive` asks for. Reads nothing.
    pub(crate) fn archive(&self) -> Archive {
        match &self.archive {
            None => Archive::Off,
            Some(None) => Archive::Identifiers,
            Some(Some(_)) => Archive::IdentifiersAndUrls,
        }
    }

    /// The options the fetch takes. Every `--bind` is parsed here, before anything is read,
    /// and the first that is not a binding refuses the whole invocation.
    pub(crate) fn options(&self) -> Result<FetchOptions> {
        let bind = self
            .bind
            .iter()
            .map(|b| parse_binding(b))
            .collect::<Result<Vec<_>>>()?;
        let archive = self.archive();
        Ok(FetchOptions {
            entry: self.entry.clone(),
            location: self.location,
            bind,
            dry_run: self.dry_run,
            archive: archive != Archive::Off,
            archive_urls: archive == Archive::IdentifiersAndUrls,
            format: self.format.value,
        })
    }

    /// Run `yidam catalog-fetch` as these arguments ask.
    pub fn run(self) -> Result<()> {
        fetch(&self.options()?)
    }
}

#[cfg(test)]
mod args_tests {
    use super::{Archive, CatalogFetchArgs};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CatalogFetchArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<CatalogFetchArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("catalog-fetch").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    fn parse(argv: &[&str]) -> CatalogFetchArgs {
        try_parse(argv).unwrap()
    }

    #[test]
    fn archive_reads_its_three_spellings() {
        assert_eq!(parse(&[]).archive(), Archive::Off);
        assert_eq!(parse(&["--archive"]).archive(), Archive::Identifiers);
        assert_eq!(
            parse(&["--archive=url"]).archive(),
            Archive::IdentifiersAndUrls
        );
    }

    #[test]
    fn archive_reaches_both_options() {
        let o = parse(&[]).options().unwrap();
        assert_eq!((o.archive, o.archive_urls), (false, false));
        let o = parse(&["--archive"]).options().unwrap();
        assert_eq!((o.archive, o.archive_urls), (true, false));
        let o = parse(&["--archive=url"]).options().unwrap();
        assert_eq!((o.archive, o.archive_urls), (true, true));
    }

    #[test]
    fn archive_takes_only_url_and_only_after_equals() {
        assert!(try_parse(&["--archive=page"]).is_err());
        // Without `=`, the next word is the entry rather than the archive's value.
        let args = parse(&["--archive", "url"]);
        assert_eq!(args.archive(), Archive::Identifiers);
        assert_eq!(args.entry.as_deref(), Some("url"));
    }

    #[test]
    fn the_other_flags_pass_through() {
        let o = parse(&[
            "usgs-gage",
            "--location",
            "2",
            "--dry-run",
            "--format",
            "json",
        ])
        .options()
        .unwrap();
        assert_eq!(o.entry.as_deref(), Some("usgs-gage"));
        assert_eq!(o.location, Some(2));
        assert!(o.dry_run);
        assert!(o.format.is_json());
        let o = parse(&[]).options().unwrap();
        assert_eq!((o.entry, o.location, o.dry_run), (None, None, false));
    }

    #[test]
    fn every_bind_is_parsed_in_order() {
        let o = parse(&["--bind", "site=09380000", "--bind", "q=a=b"])
            .options()
            .unwrap();
        assert_eq!(
            o.bind,
            vec![
                ("site".to_string(), "09380000".to_string()),
                ("q".to_string(), "a=b".to_string()),
            ]
        );
    }

    #[test]
    fn a_bind_without_equals_is_refused_by_its_whole_text() {
        let err = parse(&["--bind", "site=1", "--bind", "site"])
            .options()
            .err()
            .unwrap();
        assert_eq!(
            err.to_string(),
            "`site` is not a binding — write `--bind name=value`"
        );
    }

    #[test]
    fn a_bind_with_no_name_is_refused_by_its_whole_text() {
        let err = parse(&["--bind", "=1"]).options().err().unwrap();
        assert_eq!(
            err.to_string(),
            "`=1` binds nothing — the name before `=` is empty"
        );
    }
}
