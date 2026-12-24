//! `yidam bench`'s arguments (#1629).
//!
//! A file of its own, beside the measurement rather than in `mod.rs`, so the module that
//! measures is not edited to hold them. `--keyword` and `--scaling` refuse each other in
//! [`super::bench`], where the refusal was already, and not in the parser: the message is that
//! function's.

use anyhow::Result;

use super::{bench, write};

/// `yidam bench`'s arguments.
#[derive(clap::Args, Debug)]
pub struct BenchArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// The flat arm's budget — `retrieve`'s `k`, defaulting to the 5 `serve --mcp` uses
    #[arg(long, default_value_t = 5)]
    budget: usize,
    /// Measure the arms that are functions of N over generated corpora, rather than
    /// this repository's corpus. Needs no index: the flat arm is constant in N and is
    /// excluded by argument
    #[arg(long)]
    scaling: bool,
    /// Measure keyword search: every arm runs on it, index or not, and needs no model.
    /// Reports scores and never fails on them; not comparable with a run without it
    #[arg(long)]
    keyword: bool,
    /// With `--scaling`: write generated corpora as git repositories, each in its own
    /// directory under DIR, and measure nothing. For timing a command at a size
    #[arg(long, value_name = "DIR", requires = "scaling")]
    write: Option<std::path::PathBuf>,
    /// With `--write`: the generated corpus to write, or the set of them
    #[arg(long, value_name = "NAME", requires = "write", default_value = "table")]
    corpus: String,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl BenchArgs {
    /// Run `yidam bench` as these arguments ask.
    pub fn run(self) -> Result<()> {
        if let Some(dir) = self.write {
            return write(&dir, &self.corpus, self.keyword, self.format.value);
        }
        bench(
            self.root.as_deref(),
            self.budget,
            self.scaling,
            self.keyword,
            self.format.value,
        )
    }
}

#[cfg(test)]
mod args_tests {
    use super::BenchArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: BenchArgs,
    }

    fn parse(argv: &[&str]) -> BenchArgs {
        Harness::try_parse_from(std::iter::once("bench").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_measures_this_corpus_at_five() {
        let a = parse(&[]);
        assert_eq!(a.budget, 5);
        assert!(!a.scaling && !a.keyword);
    }

    #[test]
    fn each_flag_sets_its_own_field() {
        let a = parse(&["--scaling"]);
        assert!(a.scaling && !a.keyword);
        let a = parse(&["--keyword"]);
        assert!(a.keyword && !a.scaling);
        assert_eq!(parse(&["--budget", "9"]).budget, 9);
    }

    /// Writing is what `--scaling`'s generator does, and `--corpus` names what is written. Alone,
    /// either would be read past, which is worse than being refused.
    #[test]
    fn write_needs_scaling_and_corpus_needs_write() {
        let refused = |argv: &[&str]| {
            Harness::try_parse_from(std::iter::once("bench").chain(argv.iter().copied())).is_err()
        };
        assert!(refused(&["--write", "d"]));
        assert!(refused(&["--scaling", "--corpus", "4k"]));
        let a = parse(&["--scaling", "--write", "d"]);
        assert_eq!(a.write.as_deref(), Some(std::path::Path::new("d")));
        assert_eq!(a.corpus, "table");
        assert_eq!(
            parse(&["--scaling", "--write", "d", "--corpus", "4k"]).corpus,
            "4k"
        );
    }

    /// The parser accepts both; refusing the pair is `bench`'s, so this holds that the parser
    /// does not do it first with a different message.
    #[test]
    fn the_parser_leaves_the_refusal_of_both_flags_to_bench() {
        let a = parse(&["--scaling", "--keyword"]);
        assert!(a.scaling && a.keyword);
    }
}
