//! The file a finding is about, which is what a draft reads and writes (#2937).
//!
//! `lint` names a finding by what tells it from the next one, and that is not always a path.
//! `broken-prose-link` and others name `path:line`, and a check may name a branch or a commit.
//! The names stay as they are, since the baseline compares them. [`Found::read`] asks the
//! baseline first, and then puts each finding under its file, so that nothing after it takes a
//! name for a path.
//!
//! A name is resolved by what the commit holds and never by its spelling alone: `a:7.md` is a
//! legal file name.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;

use super::draft::Live;
use crate::cmd::lint::{json::node_line, model::Check};
use crate::git::Git;

/// Why a finding whose name is no file `propose` may write has no draft.
pub(super) const NO_FILE: &str = "it names no file committed under `.yidam/`, and a question is \
                                  written only into one that is";

/// Why a finding on some other file of `.yidam/` has no draft. Nothing closes a question there,
/// and it would hold back every later one of its check on the file (#2963).
pub(super) const NO_KIND: &str = "it is on a file that is not a node, a class, a catalog entry or \
                                  a decision record, and nothing would close a question there";

/// The files a finding's name may mean: those `HEAD` holds under `.yidam/`.
///
/// The commit and not the disk, because an ignored file is on disk and a draft would add it. Only
/// `.yidam/`, because that is all [`super::write::require_committed_corpus`] holds to the commit:
/// a draft on a file outside it could carry somebody's uncommitted edit.
#[derive(Debug, Default)]
pub(super) struct Files(BTreeSet<String>);

impl Files {
    pub fn committed(root: &Path) -> Result<Self> {
        let held = Git::new(root)
            .args(["ls-tree", "-r", "--name-only", "HEAD", "--", ".yidam"])
            .nul_fields()?;
        Ok(Self(held.into_iter().collect()))
    }

    pub fn holds(&self, path: &str) -> bool {
        self.0.contains(path)
    }

    /// The file `node` names, or `None` where it names none of these.
    ///
    /// The line reading first. The two are both there where an earlier release wrote a file
    /// named after a line of another, and that one holds nothing `lint` reads.
    pub fn of<'n>(&self, node: &'n str) -> Option<&'n str> {
        node_line(node)
            .map(|(path, _)| path)
            .into_iter()
            .chain([node])
            .find(|path| self.holds(path))
    }

    /// The file `node` names, or `node` where it names none.
    pub fn or_name<'n>(&self, node: &'n str) -> &'n str {
        self.of(node).unwrap_or(node)
    }
}

/// What a run of `lint` found, each finding under its file. One that has none keeps its name.
pub(super) struct Found {
    pub checks: Vec<Check>,
    /// The findings failing the gate.
    pub live: Live,
    pub files: Files,
}

impl Found {
    pub fn read(root: &Path, mut checks: Vec<Check>) -> Result<Self> {
        let files = Files::committed(root)?;
        let live = super::gating(root, &checks, &files)?;
        for v in checks.iter_mut().flat_map(|c| &mut c.violations) {
            if let Some(file) = files.of(&v.node) {
                v.node = file.to_string();
            }
        }
        Ok(Self {
            checks,
            live,
            files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_file_the_commit_holds() {
        let held = ["d.md", "a:7.md", "b:7", "e.md", "e.md:7"];
        let files = Files(held.iter().map(|f| f.to_string()).collect());
        for (node, file) in [
            ("d.md", Some("d.md")),
            ("d.md:7", Some("d.md")),
            ("a:7.md", Some("a:7.md")),
            ("a:7.md:3", Some("a:7.md")),
            // A name that ends as a line does, where no file is named by what is before it.
            ("b:7", Some("b:7")),
            ("b:7:3", Some("b:7")),
            // The second was written by an earlier release, for line 7 of the first.
            ("e.md:7", Some("e.md")),
            ("gone.md:7", None),
            ("d.md:seven", None),
            ("claude/a-branch", None),
        ] {
            assert_eq!(files.of(node), file, "{node}");
        }
    }
}
