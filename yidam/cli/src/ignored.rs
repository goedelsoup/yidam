//! Which files git ignores, for the REGEN blocks and for nothing else (#3232).
//!
//! A REGEN block is committed, so it may hold only what every checkout of the commit agrees on. A
//! file git ignores is in this checkout and in no commit. A block that counted one was current
//! here and stale in every clone.
//!
//! Only what feeds a block asks this. `lint`, `graph-check`, a query, and what a report command
//! prints read every file on disk, ignored or not. That is why the walks in [`crate::walk`] know
//! nothing of it: a [`Corpus`](crate::corpus::Corpus) is told what to leave out by the caller that
//! writes a block, and the generators that walk for themselves are handed the same list.
//!
//! Git is asked, once, for the ignored files among those a block reads. So a file that is tracked
//! and matches a rule is kept, as git keeps it, and one that is untracked and matches none is
//! counted before `git add`. The rules may be in any `.gitignore`, in `.git/info/exclude` or in
//! the person's own `core.excludesFile`. The last two are in no commit, but a file they cover is
//! in none either.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;

use crate::git::Git;

/// The files left out of a block. The default leaves out none.
#[derive(Debug, Clone, Default)]
pub(crate) struct Ignored {
    root: PathBuf,
    /// `/`-separated, and relative to `root`. A repository of its own that git ignores is listed
    /// by its folder alone, which stands for all that is in it.
    paths: Arc<BTreeSet<String>>,
    /// See [`Self::touches_corpus`].
    corpus: bool,
}

impl Ignored {
    /// Which of `wanted`, files and folders relative to `root`, git ignores.
    ///
    /// None where there is no repository. Where git ignores the whole `.yidam/` and
    /// tracks nothing in it, as a person does who keeps a corpus to themselves in a repository
    /// they share: then nothing in it is left out. No clone has that corpus, so no other checkout is there to disagree, and
    /// leaving out all of it would write a block that says it is empty.
    pub(crate) fn among(root: &Path, wanted: &[String]) -> Result<Self> {
        let asked = || -> Result<Vec<String>> {
            let mut found = listed(&root.canonicalize()?, wanted)?;
            if found.iter().any(|p| in_corpus(p)) && keeps_none(root)? {
                found.retain(|p| !in_corpus(p));
            }
            Ok(found)
        };
        let found = crate::git::asked::asked(root, asked())?;
        Ok(Self::of(root, found))
    }

    /// Git ends a folder's name with a `/`.
    fn of(root: &Path, found: Vec<String>) -> Self {
        let read = |p: &str| {
            let extension = Path::new(p).extension().and_then(std::ffi::OsStr::to_str);
            p.ends_with('/') || matches!(extension, Some("yml" | "md" | "toml"))
        };
        Self {
            root: root.to_path_buf(),
            corpus: found.iter().any(|p| in_corpus(p) && read(p)),
            paths: Arc::new(
                found
                    .iter()
                    .map(|p| p.trim_end_matches('/').to_string())
                    .collect(),
            ),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Whether anything left out is under `.yidam/` and is of a kind a corpus is read from. What a
    /// file manager drops there, such as `.DS_Store`, is not.
    pub(crate) fn touches_corpus(&self) -> bool {
        self.corpus
    }

    /// Whether the file at `rel`, relative to the root, is left out.
    pub(crate) fn names(&self, rel: &str) -> bool {
        !self.paths.is_empty()
            && (self.paths.contains(rel)
                || rel
                    .match_indices('/')
                    .any(|(at, _)| self.paths.contains(&rel[..at])))
    }

    /// Whether the file at `path`, which starts with the root as the caller spelled it, is left
    /// out.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        !self.paths.is_empty() && self.names(&crate::paths::rel_to(&self.root, path))
    }

    /// `paths`, less what is left out.
    pub(crate) fn keep(&self, mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
        paths.retain(|p| !self.holds(p));
        paths
    }
}

fn in_corpus(rel: &str) -> bool {
    rel.starts_with(".yidam/")
}

/// Whether git tracks nothing under `.yidam/` and would add nothing there.
fn keeps_none(root: &Path) -> Result<bool> {
    let kept = Git::new(root)
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .paths([".yidam"])
        .nul_fields()?;
    Ok(kept.is_empty())
}

/// The ignored files among `wanted`, all relative to `root`. An empty name stands for all of it.
fn listed(root: &Path, wanted: &[String]) -> Result<Vec<String>> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut git = Git::new(root).args(["ls-files", "--others", "--ignored", "--exclude-standard"]);
    if !wanted.iter().any(String::is_empty) {
        git = git.paths(wanted);
    }
    let mut found = git.nul_fields()?;
    // A submodule has rules of its own, and git answers for one repository at a time.
    for below in submodules(root)? {
        let inside = format!("{below}/");
        let there: Vec<String> = wanted
            .iter()
            .filter_map(|w| match w.strip_prefix(&inside) {
                Some(rest) => Some(rest.to_string()),
                None if w.is_empty() || *w == below || below.starts_with(&format!("{w}/")) => {
                    Some(String::new())
                }
                None => None,
            })
            .collect();
        let theirs = listed(&root.join(&below), &there)?;
        found.extend(theirs.into_iter().map(|p| format!("{inside}{p}")));
    }
    Ok(found)
}

/// The submodules below `root` that are checked out, relative to it. Git is asked only where the
/// repository has a `.gitmodules`.
fn submodules(root: &Path) -> Result<Vec<String>> {
    let Some(top) = root.ancestors().find(|dir| dir.join(".git").exists()) else {
        return Ok(Vec::new());
    };
    if !top.join(".gitmodules").is_file() {
        return Ok(Vec::new());
    }
    // Named from `top`, where git runs: `root` is canonical, and on Windows git does not open the
    // `\\?\` form of a file it is handed (#3403). Every key and not the paths alone, because
    // `--get-regexp` fails where it matches none, and a file git cannot read has to be an error.
    let declared = Git::new(top)
        .args(["config", "--file", ".gitmodules", "--list"])
        .nul_fields()?;
    Ok(declared
        .iter()
        // `<key>`, a newline and the value. Git writes the key's first and last parts in lower case.
        .filter_map(|entry| entry.split_once('\n'))
        .filter(|(key, _)| key.starts_with("submodule.") && key.ends_with(".path"))
        .map(|(_, path)| top.join(path))
        .filter(|dir| dir != root && dir.join(".git").exists())
        .filter_map(|dir| Some(crate::paths::slash(dir.strip_prefix(root).ok()?)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{git, init, repo, write};

    fn wanted(rels: &[&str]) -> Vec<String> {
        rels.iter().map(ToString::to_string).collect()
    }

    fn left_out(root: &Path, rels: &[&str]) -> Vec<String> {
        let found = Ignored::among(root, &wanted(rels)).unwrap();
        found.paths.iter().cloned().collect()
    }

    /// Every layout the walk meets, below the top of a repository: a rule in a nested
    /// `.gitignore`, one in `info/exclude`, a name git would quote, a tracked file that matches a
    /// rule, an untracked one that matches none, and a repository git ignores whole.
    #[test]
    fn what_git_ignores_is_left_out_and_nothing_else_is() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let root = tmp.path().join("a corpus");
        write(tmp.path(), ".gitignore", "*.local.yml\nclone.x\n");
        for (rel, text) in [
            (".yidam/corpus/c/.gitignore", "*.tmp.yml\n"),
            (".yidam/corpus/c/kept.local.yml", ""),
            (".yidam/corpus/c/new.yml", ""),
            (".yidam/corpus/c/a.local.yml", ""),
            (".yidam/corpus/c/b.tmp.yml", ""),
            (".yidam/corpus/c/mine.yml", ""),
            (".yidam/corpus/c/caf\u{e9} [x].local.yml", ""),
            (".yidam/corpus/d/b.tmp.yml", ""),
            (".yidam/corpus/clone.x/one.yml", ""),
            ("other/z.local.yml", ""),
        ] {
            write(&root, rel, text);
        }
        write(tmp.path(), ".git/info/exclude", "mine.yml\n");
        init(&root.join(".yidam/corpus/clone.x"));
        git(&root, &["add", "-f", ".yidam/corpus/c/kept.local.yml"]);

        let found = Ignored::among(&root, &wanted(&[".yidam/corpus", "absent"])).unwrap();
        assert_eq!(
            found.paths.iter().map(String::as_str).collect::<Vec<_>>(),
            [
                ".yidam/corpus/c/a.local.yml",
                ".yidam/corpus/c/b.tmp.yml",
                ".yidam/corpus/c/caf\u{e9} [x].local.yml",
                ".yidam/corpus/c/mine.yml",
                ".yidam/corpus/clone.x",
            ]
        );
        assert!(found.touches_corpus());
        // What is below an ignored repository goes with it, and a longer name does not.
        assert!(found.holds(&root.join(".yidam/corpus/clone.x/one.yml")));
        assert!(!found.names(".yidam/corpus/clone.xy/one.yml"));
        let all = vec![
            root.join(".yidam/corpus/c/a.local.yml"),
            root.join(".yidam/corpus/c/kept.local.yml"),
        ];
        assert_eq!(found.keep(all.clone()), all[1..]);
        assert_eq!(Ignored::default().keep(all.clone()), all);
    }

    #[test]
    fn a_folder_that_is_no_repository_ignores_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), ".gitignore", "*.yml\n");
        write(tmp.path(), ".yidam/corpus/c/a.yml", "");
        assert!(left_out(tmp.path(), &[".yidam/corpus"]).is_empty());
    }

    /// A repository git cannot read is no folder without one, so it is an error and not an answer.
    #[test]
    fn a_repository_git_cannot_read_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), ".git", "gitdir: /nowhere/at/all\n");
        assert!(Ignored::among(tmp.path(), &wanted(&[".yidam/corpus"])).is_err());
    }

    /// A corpus kept out of the repository it sits in: every clone lacks all of it. One file the
    /// person did add makes it a corpus the repository holds.
    #[test]
    fn a_corpus_git_holds_no_file_of_is_left_whole() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        write(tmp.path(), ".git/info/exclude", ".yidam/\n");
        write(tmp.path(), ".yidam/corpus/c/a.yml", "");
        write(tmp.path(), ".yidam/config.toml", "");
        write(tmp.path(), "packages/web/package.json", "{}");
        write(tmp.path(), ".gitignore", "packages/web/\n");
        let asked = [".yidam/corpus", "packages/web/package.json"];
        assert_eq!(left_out(tmp.path(), &asked), [asked[1]]);
        git(tmp.path(), &["add", "-f", ".yidam/config.toml"]);
        let found = left_out(tmp.path(), &[".yidam/corpus"]);
        assert_eq!(found, [".yidam/corpus/c/a.yml"]);
    }

    /// The rules of a submodule are its own, wherever it is beside what was asked for.
    #[test]
    fn a_submodule_is_asked_for_its_own() {
        for (at, ask, want) in [
            (
                "packages/held",
                "packages/held/x.local",
                "packages/held/x.local",
            ),
            (".yidam/corpus", ".yidam/corpus", ".yidam/corpus/x.local"),
            (
                ".yidam/corpus/c",
                ".yidam/corpus",
                ".yidam/corpus/c/x.local",
            ),
            (".yidam", ".yidam/corpus", ".yidam/corpus/x.local"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            init(root);
            std::fs::create_dir_all(root.join(at)).unwrap();
            init(&root.join(at));
            write(&root.join(at), ".gitignore", "*.local\n");
            write(root, want, "");
            let modules = format!("[submodule \"held\"]\n\tpath = {at}\n\turl = ../held\n");
            write(root, ".gitmodules", &modules);
            git(&root.join(at), &["add", ".gitignore"]);
            git(&root.join(at), &["commit", "-q", "-m", "establish: held"]);
            git(root, &["add", at, ".gitmodules"]);
            assert_eq!(left_out(root, &[ask]), [want], "a submodule at {at}");
        }
    }

    /// A `.gitmodules` that declares no path names no submodule. One git cannot read may name any,
    /// so it is an error.
    #[test]
    fn a_gitmodules_git_cannot_read_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        repo(tmp.path(), "genesis: a corpus");
        for none in ["", "[submodule \"held\"]\n\turl = ../held\n\tpath\n"] {
            write(tmp.path(), ".gitmodules", none);
            assert!(left_out(tmp.path(), &["packages"]).is_empty(), "{none}");
        }
        write(tmp.path(), ".gitmodules", "<<<<<<< ours\n");
        let why = Ignored::among(tmp.path(), &wanted(&["packages"])).unwrap_err();
        assert!(why.to_string().contains(".gitmodules"), "{why}");
    }

    /// Only what a corpus is read from makes a second reading of it worth its cost.
    #[test]
    fn a_file_managers_litter_does_not_touch_the_corpus() {
        let of = |rel: &str| Ignored::of(Path::new(""), vec![rel.to_string()]);
        assert!(!of(".yidam/corpus/.DS_Store").touches_corpus());
        assert!(!of("packages/web/package.json").touches_corpus());
        assert!(of(".yidam/corpus/c/a.yml").touches_corpus());
        assert!(of(".yidam/corpus/clone/").touches_corpus());
    }
}
