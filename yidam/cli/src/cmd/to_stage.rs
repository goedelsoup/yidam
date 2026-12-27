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

const YIDAM: &str = ".yidam/";

/// How to stage what a command wrote. The default is what a run that wrote nothing has.
///
/// JSON carries [`Self::paths`] alone, as a plain array (#2898).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub(crate) struct ToStage {
    /// What the command names, each path as it is on disk: not quoted, and with no pathspec magic.
    paths: Vec<String>,
    /// The whole `git add` command. Empty where git ignores everything that was written.
    #[serde(skip)]
    command: String,
    /// Paths it wrote that git ignores, so that no `git add` of them works.
    #[serde(skip)]
    ignored: Vec<String>,
}

/// How to stage `files`, each a repository-relative path that was written, moved or deleted.
/// Empty where there is no repository to stage into.
pub(crate) fn to_stage(root: &Path, files: impl IntoIterator<Item = String>) -> ToStage {
    let names = |git: Git| -> Option<BTreeSet<String>> {
        let out = git.try_run()?;
        let names = out.split('\0').filter(|n| !n.is_empty());
        Some(names.map(String::from).collect())
    };
    // `git add` refuses its whole command over a path that is neither on disk nor in the index,
    // which is what the old path of an untracked node is.
    let Some(tracked) = names(Git::new(root).args(["ls-files", "-z"])) else {
        return ToStage::default();
    };
    let on_disk = |f: &String| root.join(f).exists();
    let mut paths: BTreeSet<String> = files
        .into_iter()
        .filter(|f| tracked.contains(f) || on_disk(f))
        .collect();
    // A tracked file gone from the disk that this command did not touch is an earlier move nobody
    // has staged. That move may be of this node, or of another one that a file named here links
    // to, and staging the second without the first records links to a path that is not in the
    // commit. Its new paths are not known here, so all of `.yidam/` is staged. A file the reader
    // deleted looks the same, and widens the command too.
    let gone = |f: &String| f.starts_with(YIDAM) && !paths.contains(f) && !on_disk(f);
    let earlier = tracked.iter().any(gone);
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
        paths.retain(|p| !p.starts_with(YIDAM));
        paths.insert(".yidam".to_string());
    } else if paths.len() > NAMED {
        paths = paths.iter().map(|p| area(p).to_string()).collect();
    }
    // Every path is from the top of the repository, and git reads one from where it is run.
    let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
    let here = std::env::current_dir().is_ok_and(|cwd| same(&cwd, root));
    let words = paths.iter().map(|p| quoted(&pathspec(p, here)));
    let command = match paths.is_empty() {
        true => String::new(),
        false => format!("git add -A {}", words.collect::<Vec<_>>().join(" ")),
    };
    ToStage {
        paths: paths.into_iter().collect(),
        command,
        ignored: ignored.into_iter().collect(),
    }
}

/// The directory of `.yidam/` a path is in, or the path itself where it is in none.
fn area(path: &str) -> &str {
    let Some(within) = path.strip_prefix(YIDAM) else {
        return path;
    };
    match within.find('/') {
        Some(end) => &path[..YIDAM.len() + end],
        None => path,
    }
}

/// `path`, which is from the top of the repository, as git reads it from the top or from below.
///
/// Git reads `[1]`, `*` and `?` in a pathspec as a pattern, so a name that holds one is marked
/// literal. The short form is kept for every other, because a reader has to recognize it.
fn pathspec(path: &str, at_top: bool) -> String {
    let magic = match (path.contains(['*', '?', '[', '\\']), at_top) {
        (false, true) => "",
        (false, false) => ":/",
        (true, true) => ":(literal)",
        (true, false) => ":(top,literal)",
    };
    format!("{magic}{path}")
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
pub(crate) fn render(to_stage: &ToStage, subject: &str) -> String {
    let mut out = String::new();
    if !to_stage.ignored.is_empty() {
        out.push_str("\ngit ignores these, so a commit leaves them out:");
        for path in &to_stage.ignored {
            let _ = write!(out, "\n  {path}");
        }
    }
    if !to_stage.command.is_empty() {
        let _ = write!(out, "\nstage: {}", to_stage.command);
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
    fn a_name_that_reads_as_a_pattern_is_marked_literal() {
        assert_eq!(pathspec("a/b.yml", true), "a/b.yml");
        assert_eq!(pathspec("a/b.yml", false), ":/a/b.yml");
        assert_eq!(pathspec("a/b[1].yml", true), ":(literal)a/b[1].yml");
        assert_eq!(pathspec("a/b*.yml", false), ":(top,literal)a/b*.yml");
    }

    /// The old move's new paths are unknown, so all of `.yidam/` is named. A file outside it that
    /// this command wrote is still named beside it.
    #[test]
    fn a_tracked_file_gone_from_yidam_widens_the_command_and_drops_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |f: &str| std::fs::write(tmp.path().join(f), "a\n").unwrap();
        std::fs::create_dir(tmp.path().join(".yidam")).unwrap();
        for f in [".yidam/a.yml", ".yidam/x.yml", "AGENTS.md"] {
            write(f);
        }
        for args in [&["init", "-q"][..], &["add", "-A"]] {
            Git::new(tmp.path()).args(args).try_run().unwrap();
        }
        let line = || {
            let files = [".yidam/x.yml", "AGENTS.md"].map(String::from);
            to_stage(tmp.path(), files).command
        };
        assert_eq!(line(), "git add -A :/.yidam/x.yml :/AGENTS.md");
        std::fs::remove_file(tmp.path().join(".yidam/a.yml")).unwrap();
        assert_eq!(line(), "git add -A :/.yidam :/AGENTS.md");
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
        let none = to_stage(tmp.path(), ["a.md".to_string()]);
        assert_eq!(none, ToStage::default());
        assert_eq!(render(&none, "migrate: a"), "\ncommit: migrate: a");
        assert_eq!(serde_json::to_string(&none).unwrap(), "[]");
    }
}
