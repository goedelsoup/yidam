//! A path as an argument of a git command that a person is told to run.
//!
//! The command is pasted into a shell, so the path has to be one word there and has to be read by
//! git as the file it names.

/// `path`, which is from the top of the repository, as git reads it from the top or from below.
///
/// Git reads `[1]`, `*` and `?` in a pathspec as a pattern, so a name that holds one is marked
/// literal. The short form is kept for every other, because a reader has to recognize it.
pub(crate) fn pathspec(path: &str, at_top: bool) -> String {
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
pub(crate) enum Platform {
    Posix,
    /// `cmd`, PowerShell and Git Bash, any of which may be the one it is pasted into (#2888).
    Windows,
}

impl Platform {
    pub(crate) const HERE: Self = match cfg!(windows) {
        true => Self::Windows,
        false => Self::Posix,
    };
}

/// `path`, from the top of the repository, as one argument of a git command that a person runs
/// there. Unquoted where no one quoting works in every shell.
pub(crate) fn at_top(path: &str) -> String {
    let spec = pathspec(path, true);
    quoted(&spec, Platform::HERE).unwrap_or(spec)
}

/// `path` as one word of a shell command, or none where no one spelling is that word in every
/// shell of the platform.
///
/// The three shells of Windows agree only on double quotes. Between them, `cmd` replaces `%x%`,
/// PowerShell and Git Bash read `$` and a backtick, an interactive Git Bash reads `!`, and
/// PowerShell ends the string at a typographic double quote as at a plain one. PowerShell also
/// reads a bare `,` or `@` as syntax, so a name with one is quoted there.
pub(crate) fn quoted(path: &str, platform: Platform) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_name_that_reads_as_a_pattern_is_marked_literal() {
        assert_eq!(pathspec("a/b.yml", true), "a/b.yml");
        assert_eq!(pathspec("a/b.yml", false), ":/a/b.yml");
        assert_eq!(pathspec("a/b[1].yml", true), ":(literal)a/b[1].yml");
        assert_eq!(pathspec("a/b*.yml", false), ":(top,literal)a/b*.yml");
    }
}
