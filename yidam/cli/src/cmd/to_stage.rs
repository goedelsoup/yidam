//! What `rename` and `migrate` tell a reader to stage before they commit (#2847).
//!
//! Both commands write to the working tree and leave the index alone. They used to move a node
//! with `git mv`, which stages, and write everything else unstaged, so a plain `git commit` under
//! the subject they print recorded the move with every link to it still naming the old path. Git
//! finds a rename from the content of the two files, so nothing is lost by not staging one.
//!
//! A subject alone would then invite a commit that records nothing. So the subject is printed
//! below the `git add` that stages what the command wrote, and nothing else.
//!
//! An earlier change nobody staged is the exception. Where a file named here may rest on one, the
//! command stages all of `.yidam/`. [`Before`] holds what git said before anything was written,
//! because afterwards the edits of the two cannot be told apart (#2894).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use crate::git::Git;

/// Past this many files the command names their directories instead. A class rename can touch
/// every node in a corpus, and nobody reads a line of five hundred paths.
const NAMED: usize = 10;

const YIDAM: &str = ".yidam/";

/// How many files outside `.yidam/` [`Before::read`] asks about. They are arguments, and Windows
/// takes 32,767 characters of those. One past this many is taken as having no edits.
const ASKED: usize = 100;

/// What was not staged when a command started, before it wrote anything.
///
/// The default is a tree with nothing unstaged, which is also what git's refusal to say is read as.
#[derive(Debug, Clone, Default)]
pub(crate) struct Before {
    /// Every path with an edit that is not in the index, one git does not track among them.
    changed: BTreeSet<String>,
    /// The ones of them that are tracked and not on disk.
    gone: BTreeSet<String>,
}

impl Before {
    /// Ask git about `.yidam/`, and about the files of `named` outside it. `root` is the top of the
    /// repository, which is where git prints a path from.
    ///
    /// `status` and not `diff-files`: it compares the content of a file whose time alone changed.
    /// It also reads what `git add` would. A symbolic link is itself and not what it points at, and
    /// a file a sparse checkout leaves out is not missing. Without the optional lock it does not
    /// write the index.
    pub(crate) fn read<'a>(root: &Path, named: impl IntoIterator<Item = &'a str>) -> Self {
        let outside: BTreeSet<&str> = named
            .into_iter()
            .filter(|f| !f.starts_with(YIDAM))
            .collect();
        let status = Git::new(root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args(["status", "--porcelain", "--no-renames"])
            .args(["--untracked-files=all", "--ignore-submodules=dirty"])
            .paths(
                [".yidam"]
                    .into_iter()
                    .chain(outside.into_iter().take(ASKED)),
            );
        let mut before = Self::default();
        // Each is two letters, a space and the path. The first letter is about the index, and the
        // second about the file.
        for entry in status.nul_fields().unwrap_or_default() {
            let (Some(unstaged), Some(path)) = (entry.chars().nth(1), entry.get(3..)) else {
                continue;
            };
            if unstaged == ' ' {
                continue;
            }
            if unstaged == 'D' {
                before.gone.insert(path.to_string());
            }
            before.changed.insert(path.to_string());
        }
        before
    }

    /// Whether staging `named` alone may leave out an earlier change that it rests on.
    ///
    /// A tracked file of `.yidam/` that is gone from the disk, and that this command did not touch,
    /// is an earlier move. That move may be of this node, or of another one that a file named here
    /// links to, and staging the second without the first records links to a path that is not in the
    /// commit. A file the reader deleted looks the same.
    ///
    /// A change that deletes no tracked file shows only where the two meet: a file named here that
    /// had unstaged edits already. What those rest on is not known, and a reader's own edits look
    /// the same. So it counts only where `.yidam/` holds another unstaged change for the edits to
    /// rest on. Where it holds none, naming the files stages everything there is.
    fn rests_on_more(&self, named: &BTreeSet<String>) -> bool {
        let left_out = |f: &String| f.starts_with(YIDAM) && !named.contains(f);
        self.gone.iter().any(left_out)
            || (!self.changed.is_disjoint(named) && self.changed.iter().any(left_out))
    }
}

/// How to stage what a command wrote. The default is a run with nothing to stage.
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
    /// What the command leaves out because no one quoting of it works in every shell the platform
    /// has: each argument as git has to read it, unquoted. Always empty but on Windows.
    #[serde(skip)]
    by_hand: Vec<String>,
    /// Paths it wrote that git ignores, so that no `git add` of them works.
    #[serde(skip)]
    ignored: Vec<String>,
}

/// How to stage `files`, each a repository-relative path that was written, moved or deleted, where
/// `before` is what was not staged when the command started. Empty where there is no repository to
/// stage into.
pub(crate) fn to_stage(
    root: &Path,
    before: &Before,
    files: impl IntoIterator<Item = String>,
) -> ToStage {
    let names = |git: Git| -> Option<BTreeSet<String>> {
        Some(git.nul_fields().ok()?.into_iter().collect())
    };
    // `git add` refuses its whole command over a path that is neither on disk nor in the index,
    // which is what the old path of an untracked node is.
    let Some(tracked) = names(Git::new(root).arg("ls-files")) else {
        return ToStage::default();
    };
    let mut paths: BTreeSet<String> = files.into_iter().collect();
    // Asked while the old path of an untracked node is still named, since that is the one git knew.
    let earlier = before.rests_on_more(&paths);
    paths.retain(|f| tracked.contains(f) || root.join(f).symlink_metadata().is_ok());
    // It exits nonzero where it ignores none of them. A tracked path is never ignored.
    let asked = paths.iter().map(|p| format!("{p}\0")).collect::<String>();
    let ignored = names(
        Git::new(root)
            .args(["check-ignore", "--stdin"])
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
    let words = paths.iter().map(|p| pathspec(p, here));
    let (command, by_hand) = command(words, Platform::HERE);
    ToStage {
        paths: paths.into_iter().collect(),
        command,
        by_hand,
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

/// Whose shells the command is quoted for. An argument, so that both are tested on either.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platform {
    Posix,
    /// `cmd`, PowerShell and Git Bash, any of which may be the one it is pasted into (#2888).
    Windows,
}

impl Platform {
    const HERE: Self = match cfg!(windows) {
        true => Self::Windows,
        false => Self::Posix,
    };
}

/// `path`, from the top of the repository, as one argument of a git command that a person runs
/// there. Unquoted where no one quoting works in every shell.
pub(crate) fn git_argument(path: &str) -> String {
    let spec = pathspec(path, true);
    quoted(&spec, Platform::HERE).unwrap_or(spec)
}

/// The `git add` that stages `words`, and the words it leaves out because [`quoted`] has no
/// spelling of them.
fn command(words: impl Iterator<Item = String>, platform: Platform) -> (String, Vec<String>) {
    let (mut line, mut by_hand) = (String::new(), vec![]);
    for word in words {
        match quoted(&word, platform) {
            Some(quoted) => {
                line.push(' ');
                line.push_str(&quoted);
            }
            None => by_hand.push(word),
        }
    }
    if !line.is_empty() {
        line.insert_str(0, "git add -A");
    }
    (line, by_hand)
}

/// `path` as one word of a shell command, or none where no one spelling is that word in every
/// shell of the platform.
///
/// The three shells of Windows agree only on double quotes. Between them, `cmd` replaces `%x%`,
/// PowerShell and Git Bash read `$` and a backtick, an interactive Git Bash reads `!`, and
/// PowerShell ends the string at a typographic double quote as at a plain one. PowerShell also
/// reads a bare `,` or `@` as syntax, so a name with one is quoted there.
fn quoted(path: &str, platform: Platform) -> Option<String> {
    let plain = |c: char| match platform {
        Platform::Posix => c.is_alphanumeric() || "._/-@+:,".contains(c),
        Platform::Windows => c.is_alphanumeric() || "._/-+:".contains(c),
    };
    if path.chars().all(plain) {
        return Some(path.to_string());
    }
    match platform {
        Platform::Posix => Some(format!("'{}'", path.replace('\'', r"'\''"))),
        Platform::Windows if path.contains(READ_IN_DOUBLE_QUOTES) => None,
        Platform::Windows => Some(format!("\"{path}\"")),
    }
}

/// What some shell of Windows does not take as itself between double quotes.
const READ_IN_DOUBLE_QUOTES: [char; 8] =
    ['%', '$', '`', '!', '"', '\u{201C}', '\u{201D}', '\u{201E}'];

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
    if !to_stage.by_hand.is_empty() {
        out.push_str(
            "\nstage these too, with `git add -A` and each quoted for your own shell: no single \
             quoting of them works in cmd, PowerShell and Git Bash:",
        );
        for word in &to_stage.by_hand {
            let _ = write!(out, "\n  {word}");
        }
    }
    let _ = write!(out, "\ncommit: {subject}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture as git;

    #[test]
    fn a_path_is_one_word_of_the_command() {
        let quoted = |path| quoted(path, Platform::Posix).unwrap();
        assert_eq!(
            quoted(".yidam/corpus/a/é-b_1.yml"),
            ".yidam/corpus/a/é-b_1.yml"
        );
        assert_eq!(quoted("a b$(x).md"), "'a b$(x).md'");
        assert_eq!(quoted("it's.md"), r"'it'\''s.md'");
        assert_eq!(quoted("a,b@c.md"), "a,b@c.md");
        assert_eq!(quoted("100% `a`!.md"), "'100% `a`!.md'");
    }

    /// #2888: `cmd` does not read single quotes as quotes. All three shells read double ones.
    #[test]
    fn a_path_is_one_word_in_every_shell_of_windows() {
        let quoted = |path| quoted(path, Platform::Windows);
        for (path, word) in [
            (".yidam/corpus/a/é-b_1.yml", ".yidam/corpus/a/é-b_1.yml"),
            (":/.yidam/x.yml", ":/.yidam/x.yml"),
            ("a/low flow.yml", "\"a/low flow.yml\""),
            ("it's & (b).md", "\"it's & (b).md\""),
            ("a,b.md", "\"a,b.md\""),
            (":(literal)a/b[1].yml", "\":(literal)a/b[1].yml\""),
            (":(top,literal)a b[1].yml", "\":(top,literal)a b[1].yml\""),
        ] {
            assert_eq!(quoted(path).as_deref(), Some(word));
        }
        for path in ["100%.md", "a$b.md", "a`b.md", "a!.md", "a\"b.md", "“a”.md"] {
            assert_eq!(quoted(path), None, "{path}");
        }
    }

    /// The path is still named, as git has to read it, and the command holds the rest.
    #[test]
    fn a_path_with_no_one_quoting_is_printed_on_a_line_of_its_own() {
        let words = || ["a b.md", ":(literal)100%[1].md", "c.md"].map(String::from);
        let (line, by_hand) = command(words().into_iter(), Platform::Windows);
        let mut report = ToStage {
            command: line,
            by_hand,
            ..ToStage::default()
        };
        assert_eq!(
            render(&report, "migrate: a"),
            "\nstage: git add -A \"a b.md\" c.md\nstage these too, with `git add -A` and each \
             quoted for your own shell: no single quoting of them works in cmd, PowerShell and Git \
             Bash:\n  :(literal)100%[1].md\ncommit: migrate: a"
        );
        // With nothing else to stage there is no command to run.
        (report.command, report.by_hand) =
            command(["a$.md".to_string()].into_iter(), Platform::Windows);
        let alone = render(&report, "migrate: a");
        assert!(
            !alone.contains("\nstage: ") && alone.contains("\n  a$.md\n"),
            "{alone}"
        );

        let (line, by_hand) = command(words().into_iter(), Platform::Posix);
        assert_eq!(line, "git add -A 'a b.md' ':(literal)100%[1].md' c.md");
        assert!(by_hand.is_empty());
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
            let before = Before::read(tmp.path(), []);
            to_stage(tmp.path(), &before, files).command
        };
        assert_eq!(line(), "git add -A :/.yidam/x.yml :/AGENTS.md");
        std::fs::remove_file(tmp.path().join(".yidam/a.yml")).unwrap();
        assert_eq!(line(), "git add -A :/.yidam :/AGENTS.md");
    }

    /// A repository with `.yidam/a.yml`, `.yidam/b.yml` and `c.md` committed, then `change`d: what
    /// is unstaged in it, and what is gone.
    fn unstaged(change: impl Fn(&Path)) -> (Vec<String>, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        git::init(root);
        std::fs::create_dir(root.join(".yidam")).unwrap();
        for f in [".yidam/a.yml", ".yidam/b.yml", "c.md"] {
            std::fs::write(root.join(f), "a: 1\n").unwrap();
        }
        git::git(root, &["add", "-A"]);
        git::git(root, &["commit", "-qm", "genesis: three files"]);
        change(root);
        let index = || std::fs::read(root.join(".git/index")).ok();
        let was = index();
        let before = Before::read(root, [".yidam/a.yml", "c.md"]);
        assert_eq!(index(), was, "the index was written");
        let list = |set: BTreeSet<String>| set.into_iter().collect();
        (list(before.changed), list(before.gone))
    }

    #[test]
    fn an_unstaged_edit_is_one_of_content() {
        let a = || vec![".yidam/a.yml".to_string()];
        let none = Vec::<String>::new;
        let write = |root: &Path, text: &str| std::fs::write(root.join(".yidam/a.yml"), text);
        assert_eq!(unstaged(|_| ()), (none(), none()));
        // Written again as it was, so that only its time differs.
        let again = |root: &Path| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            write(root, "a: 1\n").unwrap();
        };
        assert_eq!(unstaged(again), (none(), none()));
        // Checked out with `\r\n`, as git does on Windows by default.
        let crlf = |root: &Path| {
            git::git(root, &["config", "core.autocrlf", "true"]);
            std::fs::remove_file(root.join(".yidam/a.yml")).unwrap();
            git::git(root, &["checkout", "--", ".yidam/a.yml"]);
            let text = std::fs::read_to_string(root.join(".yidam/a.yml")).unwrap();
            assert_eq!(text, "a: 1\r\n");
            write(root, &text).unwrap();
        };
        assert_eq!(unstaged(crlf), (none(), none()));
        // Staged is not unstaged, until it is edited again.
        let staged = |root: &Path| {
            write(root, "a: 2\n").unwrap();
            git::git(root, &["add", "-A"]);
        };
        assert_eq!(unstaged(staged), (none(), none()));
        let twice = |root: &Path| {
            staged(root);
            write(root, "a: 3\n").unwrap();
        };
        assert_eq!(unstaged(twice), (a(), none()));
        let outside = |root: &Path| {
            std::fs::write(root.join("c.md"), "c\n").unwrap();
            std::fs::write(root.join("d.md"), "not asked about\n").unwrap();
        };
        assert_eq!(unstaged(outside), (vec!["c.md".to_string()], none()));
    }

    #[test]
    fn a_tracked_file_is_gone_where_git_add_would_record_that() {
        let a = || vec![".yidam/a.yml".to_string()];
        let none = Vec::<String>::new;
        let delete = |root: &Path| std::fs::remove_file(root.join(".yidam/a.yml")).unwrap();
        assert_eq!(unstaged(delete), (a(), a()));
        for bit in ["--skip-worktree", "--assume-unchanged"] {
            let left_out = |root: &Path| {
                git::git(root, &["update-index", bit, ".yidam/a.yml"]);
                delete(root);
            };
            assert_eq!(unstaged(left_out), (none(), none()), "{bit}");
        }
        // A move with its new half staged and its old one not.
        let half = |root: &Path| {
            std::fs::rename(root.join(".yidam/a.yml"), root.join(".yidam/z.yml")).unwrap();
            git::git(root, &["add", ".yidam/z.yml"]);
        };
        assert_eq!(unstaged(half), (a(), a()));
        // And the other way round: the new half is a file git does not track.
        let other = |root: &Path| {
            std::fs::rename(root.join(".yidam/a.yml"), root.join(".yidam/z.yml")).unwrap();
            git::git(root, &["rm", "-q", "--cached", ".yidam/a.yml"]);
        };
        let z = vec![".yidam/z.yml".to_string()];
        assert_eq!(unstaged(other), (z, none()));
    }

    /// With no commit yet, a file is staged or it is not.
    #[test]
    fn a_repository_with_no_commit_has_unstaged_files() {
        let tmp = tempfile::tempdir().unwrap();
        git::init(tmp.path());
        std::fs::create_dir(tmp.path().join(".yidam")).unwrap();
        for f in [".yidam/a.yml", ".yidam/b.yml"] {
            std::fs::write(tmp.path().join(f), "a: 1\n").unwrap();
        }
        git::git(tmp.path(), &["add", ".yidam/a.yml"]);
        let before = Before::read(tmp.path(), []);
        let b = BTreeSet::from([".yidam/b.yml".to_string()]);
        assert_eq!((before.changed, before.gone), (b, BTreeSet::new()));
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
        let none = to_stage(tmp.path(), &Before::default(), ["a.md".to_string()]);
        assert_eq!(none, ToStage::default());
        assert_eq!(render(&none, "migrate: a"), "\ncommit: migrate: a");
        assert_eq!(serde_json::to_string(&none).unwrap(), "[]");
    }
}
