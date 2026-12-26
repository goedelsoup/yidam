//! What `rename` and `migrate` tell a reader to stage before they commit (#2847).
//!
//! Both commands write to the working tree and leave the index alone. They used to move a node
//! with `git mv`, which stages, and write everything else unstaged, so a plain `git commit` under
//! the subject they print recorded the move with every link to it still naming the old path. Git
//! finds a rename from the content of the two files, so nothing is lost by not staging one.
//!
//! A subject alone would then invite a commit that records nothing. So the subject is printed
//! below the `git add` that stages what the command wrote, and nothing else.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use crate::git::Git;

/// Past this many files the command names their directories instead. A class rename can touch
/// every node in a corpus, and nobody reads a line of five hundred paths.
const NAMED: usize = 10;

/// How to stage what a command wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToStage {
    /// The whole `git add` command. Empty where git ignores everything that was written.
    command: String,
    /// Paths it wrote that git ignores, so that no `git add` of them works.
    ignored: Vec<String>,
}

/// How to stage `files`, each a repository-relative path that was written, moved or deleted.
/// `None` where there is no repository to stage into, or nothing git would take.
pub(crate) fn to_stage(root: &Path, files: impl IntoIterator<Item = String>) -> Option<ToStage> {
    let names = |git: Git| -> Option<BTreeSet<String>> {
        let out = git.try_run()?;
        let names = out.split('\0').filter(|n| !n.is_empty());
        Some(names.map(String::from).collect())
    };
    // `git add` refuses its whole command over a path that is neither on disk nor in the index,
    // which is what the old path of an untracked node is.
    let tracked = names(Git::new(root).args(["ls-files", "-z"]))?;
    let on_disk = |f: &String| root.join(f).exists();
    let (mut paths, unknown): (BTreeSet<String>, BTreeSet<String>) = files
        .into_iter()
        .partition(|f| tracked.contains(f) || on_disk(f));
    // A node that moved twice since the last commit is tracked at neither of the paths this move
    // knows. The one it is tracked at is gone from the disk, and staging all of `.yidam/` is what
    // takes that in: a commit without it holds the node twice.
    let gone = |f: &String| f.starts_with(".yidam/") && !paths.contains(f) && !on_disk(f);
    let earlier = !unknown.is_empty() && tracked.iter().any(gone);
    // It exits nonzero where it ignores none of them. A tracked path is never ignored.
    let asked = paths.iter().map(|p| format!("{p}\0")).collect::<String>();
    let ignored = names(
        Git::new(root)
            .args(["check-ignore", "-z", "--stdin"])
            .stdin(asked),
    )
    .unwrap_or_default();
    paths.retain(|p| !ignored.contains(p));
    if earlier {
        paths = BTreeSet::from([".yidam".to_string()]);
    } else if paths.len() > NAMED {
        paths = paths.iter().map(|p| area(p).to_string()).collect();
    }
    if paths.is_empty() && ignored.is_empty() {
        return None;
    }
    // Every path is from the top of the repository, and git reads one from where it is run.
    let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
    let here = std::env::current_dir().is_ok_and(|cwd| same(&cwd, root));
    let from = if here { "" } else { ":/" };
    let words = paths.iter().map(|p| quoted(&format!("{from}{p}")));
    let command = match paths.is_empty() {
        true => String::new(),
        false => format!("git add -A {}", words.collect::<Vec<_>>().join(" ")),
    };
    Some(ToStage {
        command,
        ignored: ignored.into_iter().collect(),
    })
}

/// The directory of `.yidam/` a path is in, or the path itself where it is in none.
fn area(path: &str) -> &str {
    let Some(within) = path.strip_prefix(".yidam/") else {
        return path;
    };
    match within.find('/') {
        Some(end) => &path[..".yidam/".len() + end],
        None => path,
    }
}

/// `path` as one word of a shell command.
fn quoted(path: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "._/-@+:,".contains(c);
    match path.chars().all(plain) {
        true => path.to_string(),
        false => format!("'{}'", path.replace('\'', r"'\''")),
    }
}

/// The lines a report ends with: what to stage, then the subject to commit it under.
pub(crate) fn render(to_stage: Option<&ToStage>, subject: &str) -> String {
    let mut out = String::new();
    if let Some(s) = to_stage {
        if !s.ignored.is_empty() {
            out.push_str("\ngit ignores these, so a commit leaves them out:");
            for path in &s.ignored {
                let _ = write!(out, "\n  {path}");
            }
        }
        if !s.command.is_empty() {
            let _ = write!(out, "\nstage: {}", s.command);
        }
    }
    let _ = write!(out, "\ncommit: {subject}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_one_word_of_the_command() {
        assert_eq!(
            quoted(".yidam/corpus/a/é-b_1.yml"),
            ".yidam/corpus/a/é-b_1.yml"
        );
        assert_eq!(quoted("a b$(x).md"), "'a b$(x).md'");
        assert_eq!(quoted("it's.md"), r"'it'\''s.md'");
    }

    #[test]
    fn an_area_is_the_directory_below_yidam() {
        assert_eq!(area(".yidam/corpus/gage/a.yml"), ".yidam/corpus");
        assert_eq!(area(".yidam/config.toml"), ".yidam/config.toml");
        assert_eq!(area("AGENTS.md"), "AGENTS.md");
    }

    #[test]
    fn there_is_nothing_to_stage_outside_a_repository() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.md"), "a\n").unwrap();
        assert_eq!(to_stage(tmp.path(), ["a.md".to_string()]), None);
        assert_eq!(render(None, "migrate: a"), "\ncommit: migrate: a");
    }
}
