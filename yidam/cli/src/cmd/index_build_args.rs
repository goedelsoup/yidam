//! `yidam index-build`'s arguments (#1629).
//!
//! Ungated, unlike the build itself: the command is declared in every build, and a build
//! without `vector-read` has to parse it to refuse it.

use anyhow::Result;

/// `yidam index-build`'s arguments.
#[derive(clap::Args, Debug)]
pub struct IndexBuildArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Embedding model to use (overrides .yidam/config.toml [index] model and the default)
    #[arg(long)]
    model: Option<String>,
}

impl IndexBuildArgs {
    /// Run `yidam index-build` as these arguments ask, or refuse it in a build that cannot.
    pub fn run(self) -> Result<()> {
        #[cfg(feature = "vector-read")]
        {
            super::index_build::index_build(self.root.as_deref(), self.model)
        }
        // The root comes first, as `model fetch` resolves it: a `--root` naming no corpus is
        // the refusal either build gives.
        #[cfg(not(feature = "vector-read"))]
        {
            let Self { root, model } = self;
            let _ = model;
            let root = crate::paths::resolve_root(root.as_deref())?;
            anyhow::bail!(
                "`index-build` needs the `vector-read` feature to build an index for {} — \
                 reinstall with `cargo install yidam --locked --features vector-read` (pulls \
                 fastembed and an ONNX runtime; no protoc).\n  \
                 Or fetch an index built elsewhere — see `yidam vault pull --index`.",
                root.display()
            )
        }
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::IndexBuildArgs;

    #[derive(Parser)]
    struct IndexBuildArgsHarness {
        #[command(flatten)]
        args: IndexBuildArgs,
    }

    fn index_build_args(argv: &[&str]) -> Result<IndexBuildArgs, clap::Error> {
        IndexBuildArgsHarness::try_parse_from(
            std::iter::once("index-build").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn index_build_declares_root_and_model() {
        assert_eq!(
            crate::cmd::args::declared::<IndexBuildArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                "--model <MODEL> — Embedding model to use (overrides .yidam/config.toml [index] \
                 model and the default)",
            ]
        );
    }

    #[test]
    fn index_build_bare_reads_here_with_the_configured_model() {
        let a = index_build_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(a.model.is_none());
    }

    #[test]
    fn index_build_flags_land_in_their_own_fields() {
        let a = index_build_args(&["--model", "some/model", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert_eq!(a.model.as_deref(), Some("some/model"));
    }

    #[test]
    fn index_build_model_needs_a_value() {
        let e = index_build_args(&["--model"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[test]
    fn index_build_takes_no_format() {
        let e = index_build_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
