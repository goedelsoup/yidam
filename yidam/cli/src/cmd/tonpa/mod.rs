mod add;
mod config;
mod fetch_limits;
pub(crate) mod install;
pub(crate) mod pinned;
mod query;
mod remove;
mod split;

pub use config::{LockFile, LockedPackage, TonpaConfig};

use anyhow::Result;
use clap::Subcommand;

use crate::paths::{tonpa_config_path, tonpa_dir};

#[derive(Debug, Subcommand)]
pub enum TonpaCommand {
    /// Add a bundle dependency, fetch it, and update the lock file
    Add {
        /// Bundle URL (https://...), GitHub shorthand (org/repo[@tag]), or a sibling
        /// repository path (../sibling), optionally pinned to a commit (../sibling@<sha>)
        source: String,
        /// Override the package name derived from the URL
        #[arg(long)]
        name: Option<String>,
        /// A file in a pinned path dependency's repository to read at the pin, unpack to
        /// .yidam/tonpa/<name>/export/ and lock
        #[arg(long)]
        export: Option<String>,
        /// A git URL that holds a pinned path dependency's commit, for `tonpa install` to
        /// fetch it from on a machine with no sibling at the path, such as a CI runner
        #[arg(long)]
        remote: Option<String>,
    },
    /// Install all dependencies declared in .yidam/tonpa.toml
    Install,
    /// Remove a dependency and delete its installed files
    Remove {
        /// Package name to remove
        name: String,
    },
    /// List installed packages with node counts and model info
    List,
    /// Show the status of each declared dependency (installed / missing / stale)
    Status,
    /// Verify installed bundle hashes against the lock file
    Verify,
    /// Re-fetch and update one or all dependencies to the latest bundle (or, for a pinned
    /// path dependency, move the pin to the sibling's HEAD, or with an export to the commit
    /// on HEAD's history that last wrote it)
    Update {
        /// Package name to update (omit to update all)
        name: Option<String>,
    },
    /// Report what moving classes into a new corpus would cross, and write nothing: the
    /// nodes that move, the edges that cross by relationship and direction, the shared
    /// sources, and which side would hold the seams
    Split {
        /// The classes to move. Every instance of a named class moves, and no other does
        #[arg(required = true, value_name = "CLASS")]
        classes: Vec<String>,
        /// Report only. Required: the split that moves files is not built
        #[arg(long)]
        dry_run: bool,
        /// Where the new corpus would be written. Optional on a dry run, which reports
        /// whether it exists
        #[arg(long, value_name = "DIR")]
        into: Option<std::path::PathBuf>,
        /// Which side depends on the other, and so holds the seams: `dependent` for the
        /// new corpus, `dependency` for this one. Required, with no default
        #[arg(long = "as", value_enum, value_name = "SIDE")]
        side: Option<split::Side>,
        #[command(flatten)]
        format: crate::cmd::FormatArg,
    },
}

pub async fn run(sub: TonpaCommand, root: Option<&std::path::Path>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let dir = tonpa_dir(&root);
    let config_path = tonpa_config_path(&root);
    let lock_path = crate::paths::tonpa_lock_path(&root);

    match sub {
        TonpaCommand::Add {
            source,
            name,
            export,
            remote,
        } => {
            add::cmd_add(
                &source,
                name.as_deref(),
                export.as_deref(),
                remote.as_deref(),
                &dir,
                &config_path,
                &lock_path,
            )
            .await
        }
        TonpaCommand::Install => query::cmd_install(&dir, &config_path, &lock_path).await,
        TonpaCommand::Remove { name } => remove::cmd_remove(&name, &dir, &config_path, &lock_path),
        TonpaCommand::List => query::cmd_list(&lock_path),
        TonpaCommand::Status => query::cmd_status(&dir, &config_path, &lock_path),
        TonpaCommand::Verify => query::cmd_verify(&dir, &config_path, &lock_path),
        TonpaCommand::Update { name } => {
            query::cmd_update(name.as_deref(), &dir, &config_path, &lock_path).await
        }
        TonpaCommand::Split {
            classes,
            dry_run,
            into,
            side,
            format,
        } => split::cmd_split(
            &root,
            &classes,
            into.as_deref(),
            side,
            dry_run,
            format.value,
        ),
    }
}

/// `yidam tonpa`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct TonpaArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: TonpaCommand,
}

impl TonpaArgs {
    /// Run `yidam tonpa` as these arguments ask, on the crate's runtime.
    ///
    /// The one async command, so the one command whose arguments block on
    /// [`crate::runtime::block_on_local`]. Called from the binary's top level, which is the
    /// only place that function may be called from.
    pub fn run(self) -> Result<()> {
        crate::runtime::block_on_local(run(self.sub, self.root.as_deref()))
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{TonpaArgs, TonpaCommand};

    #[derive(Parser)]
    struct TonpaArgsHarness {
        #[command(flatten)]
        args: TonpaArgs,
    }

    fn tonpa_args(argv: &[&str]) -> Result<TonpaArgs, clap::Error> {
        TonpaArgsHarness::try_parse_from(std::iter::once("tonpa").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn tonpa_declares_root_and_eight_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<TonpaArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<TonpaArgsHarness>();
        assert!(required);
        assert_eq!(
            names,
            ["add", "install", "remove", "list", "status", "verify", "update", "split"]
        );
    }

    #[test]
    fn tonpa_root_and_each_subcommand_land_in_their_own_fields() {
        let a = tonpa_args(&["--root", "there", "list"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, TonpaCommand::List));
        let a = tonpa_args(&["status"]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(matches!(a.sub, TonpaCommand::Status));
        match tonpa_args(&["remove", "hydrology"]).unwrap().sub {
            TonpaCommand::Remove { name } => assert_eq!(name, "hydrology"),
            other => panic!("remove parsed as {other:?}"),
        }
        match tonpa_args(&["add", "../sibling", "--name", "s", "--export", "out.json"])
            .unwrap()
            .sub
        {
            TonpaCommand::Add {
                source,
                name,
                export,
                ..
            } => {
                assert_eq!(source, "../sibling");
                assert_eq!(name.as_deref(), Some("s"));
                assert_eq!(export.as_deref(), Some("out.json"));
            }
            other => panic!("add parsed as {other:?}"),
        }
        assert!(matches!(
            tonpa_args(&["update"]).unwrap().sub,
            TonpaCommand::Update { name: None }
        ));
    }

    #[test]
    fn split_takes_classes_a_side_and_an_optional_directory() {
        let argv = [
            "split",
            "--dry-run",
            "parameter",
            "profile-point",
            "--into",
            "../params",
            "--as",
            "dependent",
        ];
        match tonpa_args(&argv).unwrap().sub {
            TonpaCommand::Split {
                classes,
                dry_run,
                into,
                side,
                format,
            } => {
                assert_eq!(classes, ["parameter", "profile-point"]);
                assert!(dry_run);
                assert_eq!(into.as_deref(), Some(Path::new("../params")));
                assert_eq!(side, Some(super::split::Side::Dependent));
                assert!(!format.value.is_json());
            }
            other => panic!("split parsed as {other:?}"),
        }
        // `--as` and `--dry-run` are the command's own refusals, so each can say why.
        match tonpa_args(&["split", "model"]).unwrap().sub {
            TonpaCommand::Split {
                dry_run,
                into,
                side,
                ..
            } => {
                assert!(!dry_run);
                assert_eq!((into, side), (None, None));
            }
            other => panic!("split parsed as {other:?}"),
        }
        let e = tonpa_args(&["split", "--dry-run", "--as", "dependent"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e = tonpa_args(&["split", "model", "--as", "peer"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn tonpa_refuses_no_subcommand_an_unknown_one_and_root_after_it() {
        let e = tonpa_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = tonpa_args(&["fetch"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = tonpa_args(&["list", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = tonpa_args(&["remove"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
    }
}
