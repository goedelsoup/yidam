//! What one command invocation is answered about.
//!
//! A [`Corpus`] is read once and handed to whatever asks, and `lint` hands it to every check.
//! Most other commands took a path and each helper under them decided how to load: one
//! `yidam doctor` opened three corpora, and one `yidam due` with every clock declared opened
//! five (#2701). The reads agreed, so nothing printed differently. What it cost was that an
//! overlay or a snapshot reached only the code that had been given a [`Corpus`].
//!
//! [`Invocation`] is the root, that corpus and the configuration, as one value. A command
//! builds it where it starts and passes it down, or passes down the part a helper reads: a
//! helper that takes a [`Corpus`] takes it as a `lint` check does. Adopted command by command.
//! `doctor` and `due` hold one; `tests/gates/config_reads.rs` is why the command builds the
//! [`Config`] and this does not.

use std::path::{Path, PathBuf};

use super::Corpus;
use crate::config::Config;

/// One invocation's root, its corpus and its `.yidam/config.toml`.
///
/// Free to build: the corpus is lazy and so is the configuration, so a command that reads
/// neither pays for neither. The corpus is a read and not a handle, as [`Corpus`] says, so a
/// command that writes to the corpus must not hold this across the write.
pub(crate) struct Invocation {
    corpus: Corpus,
    config: Config,
}

impl Invocation {
    /// `root`'s corpus beside `config`, which the command read for `root`.
    pub(crate) fn new(root: PathBuf, config: Config) -> Self {
        Self {
            corpus: Corpus::open(&root),
            config,
        }
    }

    pub(crate) fn root(&self) -> &Path {
        self.corpus.root()
    }

    /// The one corpus this invocation reads.
    pub(crate) fn corpus(&self) -> &Corpus {
        &self.corpus
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }
}
