//! Just enough shell to find the message a `git commit` is about to carry (#2555).
//!
//! A reader for one question, not a shell. It splits a command line into words, follows `cd`
//! and `git -C`, and reads `-m`, `-F` and a heredoc. Text only the shell knows (`$x`, a command
//! substitution other than `$(cat <<EOF …)`) is kept as written and marked, so the caller can
//! say it was not read rather than judge a guess.

use std::path::{Path, PathBuf};

/// A word, and the byte where the first text only the shell can know begins.
#[derive(Debug, Default, Clone)]
struct Word {
    text: String,
    unknown: Option<usize>,
}

impl Word {
    fn mark(&mut self) {
        self.unknown.get_or_insert(self.text.len());
    }
}

/// A simple command: its words, and the text a heredoc or here-string gives it.
#[derive(Debug, Default, Clone)]
struct Simple {
    words: Vec<Word>,
    stdin: Option<Word>,
}

#[derive(Debug)]
enum Step {
    Run(Simple),
    Open,
    Close,
}

/// A `git commit` a command line makes.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Commit {
    /// The directory git runs in, or `None` where only the shell knows it.
    pub dir: Option<PathBuf>,
    /// Its message, or `None` where the command line does not hold one this can read.
    pub message: Option<String>,
    /// Whether the line may change what is staged before the commit is made.
    pub stages: bool,
}

/// The heredocs announced on a line, read when the line ends: the tag, whether tabs are
/// stripped, whether its text is literal, and which command it feeds.
struct Pending {
    tag: String,
    tabs: bool,
    literal: bool,
}

struct Reader<'a> {
    src: &'a str,
    at: usize,
    steps: Vec<Step>,
    now: Simple,
    word: Option<Word>,
    pending: Vec<Pending>,
    /// What the next word is, when it is not an argument.
    next: Next,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Argument,
    Redirect,
    HereString,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.src[self.at..].chars().next()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn word(&mut self) -> &mut Word {
        self.word.get_or_insert_with(Word::default)
    }

    fn end_word(&mut self) {
        let Some(word) = self.word.take() else { return };
        match std::mem::replace(&mut self.next, Next::Argument) {
            Next::Argument => self.now.words.push(word),
            Next::Redirect => {}
            Next::HereString => self.now.stdin = Some(word),
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        self.next = Next::Argument;
        let now = std::mem::take(&mut self.now);
        if !now.words.is_empty() {
            self.steps.push(Step::Run(now));
        }
    }

    /// Read the bodies of the heredocs the line just ended announced. The last one is stdin.
    fn heredocs(&mut self) {
        for p in std::mem::take(&mut self.pending) {
            let (body, next) = heredoc(self.src, self.at, &p.tag, p.tabs);
            self.at = next;
            let unknown = (!p.literal).then(|| body.find(['$', '`'])).flatten();
            self.now.stdin = Some(Word {
                text: body,
                unknown,
            });
        }
    }

    /// `<<TAG`, `<<-TAG` or `<<'TAG'`, with `at` past the `<<`.
    fn announce(&mut self) {
        let tabs = self.peek() == Some('-');
        if tabs {
            self.take();
        }
        while self.peek().is_some_and(|c| c == ' ' || c == '\t') {
            self.take();
        }
        let (mut tag, mut literal) = (String::new(), false);
        while let Some(c) = self.peek() {
            match c {
                '\'' | '"' | '\\' => literal = true,
                c if c.is_whitespace() || ";&|()<>".contains(c) => break,
                c => tag.push(c),
            }
            self.take();
        }
        if !tag.is_empty() {
            self.pending.push(Pending { tag, tabs, literal });
        }
    }

    fn single(&mut self) {
        while let Some(c) = self.take() {
            if c == '\'' {
                return;
            }
            self.word().text.push(c);
        }
    }

    /// `$'…'`, whose escapes the shell reads.
    fn ansi(&mut self) {
        while let Some(c) = self.take() {
            match c {
                '\'' => return,
                '\\' => match self.take() {
                    Some('n') => self.word().text.push('\n'),
                    Some('t') => self.word().text.push('\t'),
                    Some(c @ ('\'' | '"' | '\\')) => self.word().text.push(c),
                    Some(_) => self.word().mark(),
                    None => return,
                },
                c => self.word().text.push(c),
            }
        }
    }

    fn double(&mut self) {
        while let Some(c) = self.take() {
            match c {
                '"' => return,
                '\\' => match self.take() {
                    Some('\n') | None => {}
                    Some(c @ ('$' | '`' | '"' | '\\')) => self.word().text.push(c),
                    Some(c) => {
                        self.word().text.push('\\');
                        self.word().text.push(c);
                    }
                },
                '$' | '`' => self.expansion(c),
                c => self.word().text.push(c),
            }
        }
    }

    /// A `$` or a backtick, already taken. `$(cat <<'EOF' … EOF)` is read; the rest is marked.
    fn expansion(&mut self, c: char) {
        if c == '$' && self.peek() == Some('(') {
            if let Some((body, literal, next)) = cat_heredoc(self.src, self.at + 1) {
                self.at = next;
                let base = self.word().text.len();
                if let Some(at) = body.find(['$', '`']).filter(|_| !literal) {
                    self.word().unknown.get_or_insert(base + at);
                }
                // A substitution drops the newlines its output ends with.
                self.word().text.push_str(body.trim_end_matches('\n'));
                return;
            }
            self.word().mark();
            let from = self.at;
            let mut depth = 0usize;
            while let Some(c) = self.take() {
                match c {
                    '(' => depth += 1,
                    ')' if depth == 1 => break,
                    ')' => depth -= 1,
                    _ => {}
                }
            }
            let raw = self.src[from..self.at].to_string();
            self.word().text.push('$');
            self.word().text.push_str(&raw);
            return;
        }
        if c == '`' {
            self.word().mark();
            while self.take().is_some_and(|c| c != '`') {}
            return;
        }
        let expands = |c: char| c.is_ascii_alphanumeric() || "_{@*#?$!-".contains(c);
        if self.peek().is_some_and(expands) {
            self.word().mark();
        }
        self.word().text.push(c);
    }

    fn read(mut self) -> Vec<Step> {
        while let Some(c) = self.take() {
            match c {
                '\n' => {
                    // The bodies belong to the command the line held, so before it is ended.
                    self.end_word();
                    self.heredocs();
                    self.end_command();
                }
                c if c.is_whitespace() => self.end_word(),
                ';' | '|' => self.split(),
                '&' if self.peek() == Some('>') => {}
                '&' => self.split(),
                '(' | ')' => {
                    self.end_command();
                    self.steps
                        .push(if c == '(' { Step::Open } else { Step::Close });
                }
                '<' | '>' => self.redirect(c),
                '#' if self.word.is_none() => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.take();
                    }
                }
                '\'' => {
                    self.word();
                    self.single();
                }
                '"' => {
                    self.word();
                    self.double();
                }
                '\\' => match self.take() {
                    Some('\n') | None => {}
                    Some(c) => self.word().text.push(c),
                },
                '$' if self.peek() == Some('\'') => {
                    self.take();
                    self.word();
                    self.ansi();
                }
                '$' | '`' => self.expansion(c),
                c => self.word().text.push(c),
            }
        }
        self.end_command();
        self.steps
    }

    /// `;`, `&&`, `||`, `|`: the next command, unless a heredoc of this one is still to come.
    fn split(&mut self) {
        self.end_word();
        if !self.pending.is_empty() {
            // `git commit -F - <<EOF && next`: read the body where it stands, then come back.
            let line_end = self.src[self.at..].find('\n').map(|n| self.at + n + 1);
            if let Some(end) = line_end {
                let resume = self.at;
                self.at = end;
                self.heredocs();
                let rest = self.src[resume..end].to_string();
                let after = self.at;
                self.end_command();
                let tail = Reader::over(&rest).read();
                self.steps.extend(tail);
                self.at = after;
                return;
            }
        }
        self.end_command();
    }

    fn redirect(&mut self, c: char) {
        // `2>`: the digits name a descriptor, and are not an argument.
        if self
            .word
            .as_ref()
            .is_some_and(|w| w.text.chars().all(|c| c.is_ascii_digit()))
        {
            self.word = None;
        }
        self.end_word();
        if c == '<' && self.peek() == Some('<') {
            self.take();
            if self.peek() == Some('<') {
                self.take();
                self.next = Next::HereString;
            } else {
                self.announce();
            }
            return;
        }
        while self.peek().is_some_and(|c| ">&|".contains(c)) {
            self.take();
        }
        self.next = Next::Redirect;
    }

    fn over(src: &str) -> Reader<'_> {
        Reader {
            src,
            at: 0,
            steps: vec![],
            now: Simple::default(),
            word: None,
            pending: vec![],
            next: Next::Argument,
        }
    }
}

/// The heredoc body starting at `at`, and where the line after its tag begins.
fn heredoc(src: &str, at: usize, tag: &str, tabs: bool) -> (String, usize) {
    let mut body = String::new();
    let mut next = at;
    for line in src[at..].split_inclusive('\n') {
        next += line.len();
        let held = if tabs {
            line.trim_start_matches('\t')
        } else {
            line
        };
        if held.trim_end_matches(['\n', '\r']) == tag {
            return (body, next);
        }
        body.push_str(held);
    }
    (body, next)
}

/// `cat <<'EOF' … EOF )` from `at`: the body, whether it is literal, and the byte past the `)`.
fn cat_heredoc(src: &str, at: usize) -> Option<(String, bool, usize)> {
    let rest = src[at..].trim_start().strip_prefix("cat")?.trim_start();
    let rest = rest.strip_prefix("<<").filter(|r| !r.starts_with('<'))?;
    let tabs = rest.starts_with('-');
    let (tag, _) = rest.trim_start_matches('-').split_once('\n')?;
    let literal = tag.contains(['\'', '"', '\\']);
    let tag: String = tag
        .trim()
        .chars()
        .filter(|c| !"'\"\\".contains(*c))
        .collect();
    if tag.is_empty() || tag.contains(char::is_whitespace) {
        return None;
    }
    let start = src.len() - rest.len() + rest.find('\n')? + 1;
    let (body, end) = heredoc(src, start, &tag, tabs);
    let close = src[end..]
        .find(')')
        .filter(|n| src[end..end + n].trim().is_empty())?;
    Some((body, literal, end + close + 1))
}

/// Every `git commit` in `command`, run from `cwd`.
pub(super) fn commits(command: &str, cwd: &Path) -> Vec<Commit> {
    let mut found = vec![];
    let mut dir = Some(cwd.to_path_buf());
    let mut outer = vec![];
    let mut stages = false;
    // Something that may have written the file a `-F` names, after this reads it.
    let mut wrote = false;
    for step in Reader::over(command).read() {
        let simple = match step {
            Step::Open => {
                outer.push(dir.clone());
                continue;
            }
            Step::Close => {
                dir = outer.pop().unwrap_or(dir);
                continue;
            }
            Step::Run(simple) => simple,
        };
        let words = after_prefixes(&simple.words);
        let Some(first) = words.first() else { continue };
        match first.text.rsplit('/').next().unwrap_or_default() {
            "cd" | "pushd" => {
                let to = words[1..].iter().find(|w| w.text != "--");
                dir = match (dir, to) {
                    (Some(d), Some(w))
                        if w.unknown.is_none() && !w.text.starts_with(['-', '~']) =>
                    {
                        Some(d.join(&w.text))
                    }
                    _ => None,
                };
            }
            "popd" => dir = None,
            "git" => match git_commit(&words[1..], simple.stdin.as_ref(), dir.as_deref(), wrote) {
                Some(mut commit) => {
                    commit.stages |= stages;
                    found.push(commit);
                }
                None => stages = true,
            },
            // Anything else might run git: a script, a task, a formatter that stages.
            _ => {
                stages = true;
                wrote = true;
            }
        }
    }
    found
}

/// The words with `VAR=value`, `env`, `then` and the like taken off the front.
fn after_prefixes(words: &[Word]) -> &[Word] {
    const PREFIXES: [&str; 12] = [
        "if", "then", "else", "elif", "while", "do", "!", "{", "time", "command", "env", "exec",
    ];
    let assigns = |w: &str| {
        w.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    };
    let skip = words
        .iter()
        .take_while(|w| PREFIXES.contains(&w.text.as_str()) || assigns(&w.text))
        .count();
    &words[skip..]
}

/// The commit `git <args>` makes, or `None` for any other git command. `wrote` says a file it
/// takes its message from may not hold that message yet.
fn git_commit(
    args: &[Word],
    stdin: Option<&Word>,
    dir: Option<&Path>,
    wrote: bool,
) -> Option<Commit> {
    let mut dir = dir.map(Path::to_path_buf);
    let mut args = args.iter();
    loop {
        let arg = args.next()?;
        match arg.text.as_str() {
            "commit" => break,
            "-C" => {
                let to = args.next()?;
                dir = dir
                    .filter(|_| to.unknown.is_none())
                    .map(|d| d.join(&to.text));
            }
            "-c" | "--namespace" | "--config-env" => {
                args.next()?;
            }
            // Another repository than the directory says.
            "--git-dir" | "--work-tree" => {
                args.next()?;
                dir = None;
            }
            a if a.starts_with("--git-dir=") || a.starts_with("--work-tree=") => dir = None,
            a if a.starts_with('-') => {}
            _ => return None,
        }
    }

    // The first `-m`, or the file, and whether git writes the subject itself.
    let mut message: Option<Word> = None;
    let mut file: Option<Word> = None;
    let mut wrapped = false;
    let mut stages = false;
    while let Some(arg) = args.next() {
        let a = arg.text.as_str();
        // An attached value starts `cut` bytes in, and so does what is unknown in it.
        let attached = |cut: usize| Word {
            text: arg.text[cut..].to_string(),
            unknown: arg.unknown.map(|u| u.saturating_sub(cut)),
        };
        if a == "--" {
            stages |= args.next().is_some();
            break;
        } else if let Some(long) = a.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, _)) => (name, Some(attached(a.len() - long.len() + name.len() + 1))),
                None => (long, None),
            };
            let mut value = || value.clone().or_else(|| args.next().cloned());
            match name {
                // Git takes any unambiguous start of a long option.
                "m" | "me" | "mes" | "mess" | "messa" | "messag" | "message" => {
                    let value = value();
                    message = message.or(value);
                }
                "fil" | "file" => file = value(),
                "fixup" | "squash" => {
                    value();
                    wrapped = true;
                }
                "all" | "include" | "only" | "patch" | "interactive" | "pathspec-from-file" => {
                    stages = true;
                }
                "author" | "date" | "trailer" | "cleanup" | "template" | "reuse-message"
                | "reedit-message" => {
                    value();
                }
                _ => {}
            }
        } else if let Some(short) = a.strip_prefix('-').filter(|s| !s.is_empty()) {
            for (i, c) in short.char_indices() {
                let cut = 1 + i + c.len_utf8();
                let rest = (cut < a.len()).then(|| attached(cut));
                match c {
                    'm' => {
                        let value = rest.or_else(|| args.next().cloned());
                        message = message.or(value);
                        break;
                    }
                    'F' => {
                        file = rest.or_else(|| args.next().cloned());
                        break;
                    }
                    'C' | 'c' | 't' => {
                        if rest.is_none() {
                            args.next();
                        }
                        break;
                    }
                    // Their value is optional, and only ever attached.
                    'S' | 'u' => break,
                    'a' | 'i' | 'o' | 'p' => stages = true,
                    _ => {}
                }
            }
        } else {
            stages = true;
        }
    }

    let from_file = |f: Word| {
        if f.text == "-" {
            return stdin.cloned();
        }
        let path = dir
            .as_ref()
            .filter(|_| f.unknown.is_none() && !wrote)?
            .join(&f.text);
        let text = std::fs::read_to_string(path).ok()?;
        Some(Word {
            text,
            unknown: None,
        })
    };
    let message = if wrapped {
        None
    } else {
        message.or_else(|| file.and_then(from_file)).and_then(known)
    };
    Some(Commit {
        dir,
        message,
        stages,
    })
}

/// The message without its leading blank lines, which git drops. `None` where its verb is one
/// only the shell knows.
fn known(word: Word) -> Option<String> {
    let text = word.text.trim_start();
    let cut = word.text.len() - text.len();
    let subject = text.lines().next().unwrap_or_default();
    let needed = subject.find(": ").unwrap_or(subject.len());
    match word.unknown {
        Some(at) if at <= cut + needed => None,
        _ => Some(text.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(command: &str) -> Vec<(Option<String>, Option<String>)> {
        commits(command, Path::new("/r"))
            .into_iter()
            .map(|c| (c.dir.map(|d| d.display().to_string()), c.message))
            .collect()
    }

    /// Each line, the directory its commit is made in, and its message.
    #[test]
    fn a_commit_is_read_from_the_lines_agents_write() {
        let heredoc = "git commit -m \"$(cat <<'EOF'\nfix(x): it's (a) $5\n\nBody.\nEOF\n)\"";
        for (command, dir, message) in [
            ("git commit -m 'edit: a b'", "/r", "edit: a b"),
            (
                "git commit -m \"edit: a \\\"b\\\"\" -m body",
                "/r",
                "edit: a \"b\"",
            ),
            ("git commit -am edit:\\ a", "/r", "edit: a"),
            ("git commit -m'edit: a' --author 'A <a@b>'", "/r", "edit: a"),
            ("git commit --author x -m 'edit: a'", "/r", "edit: a"),
            ("git commit --message='edit: a'", "/r", "edit: a"),
            ("git commit --mess 'edit: a'", "/r", "edit: a"),
            ("git commit -m $'edit: a\\n\\nb'", "/r", "edit: a\n\nb"),
            (
                "git add -A && git commit -qm 'edit: a' 2>&1 | tail -1",
                "/r",
                "edit: a",
            ),
            (
                "cd sub && git -c user.name='a b' commit -m 'edit: a'",
                "/r/sub",
                "edit: a",
            ),
            ("(cd sub; ls) ; git commit -m 'edit: a'", "/r", "edit: a"),
            ("git -C ../s commit -m 'edit: a'", "/r/../s", "edit: a"),
            ("GIT_X=1 /usr/bin/git commit -m 'edit: a'", "/r", "edit: a"),
            ("git commit -F - <<EOF\n\nedit: a\nEOF\n", "/r", "edit: a\n"),
            (
                "git commit -F - <<-'E' && ls\n\tedit: a\n\tE\n",
                "/r",
                "edit: a\n",
            ),
            ("git commit -F- <<< 'edit: a'", "/r", "edit: a"),
            ("# note\ngit commit \\\n  -m 'edit: a'", "/r", "edit: a"),
            ("git commit -m \"edit: $x\"", "/r", "edit: $x"),
            (heredoc, "/r", "fix(x): it's (a) $5\n\nBody."),
        ] {
            assert_eq!(
                read(command),
                [(Some(dir.to_string()), Some(message.to_string()))],
                "{command}"
            );
        }
    }

    /// A verb only the shell knows, a message git writes and one an editor will hold.
    #[test]
    fn a_message_that_cannot_be_read_is_said_to_be_unread() {
        for command in [
            "git commit",
            "git commit --amend --no-edit",
            "git commit -m \"$MSG\"",
            "git commit -m \"$(date): a\"",
            "git commit -m \"`v`: a\"",
            "git commit --fixup HEAD~1",
            "git commit -F missing.txt",
            "git commit -C HEAD",
        ] {
            assert_eq!(read(command), [(Some("/r".into()), None)], "{command}");
        }
        for command in [
            "cd \"$D\" && git commit -m 'edit: a'",
            "cd - && git commit -m 'edit: a'",
            "git --git-dir=/x commit -m 'edit: a'",
        ] {
            assert_eq!(read(command)[0].0, None, "{command}");
        }
    }

    /// A message file is read as it is now, so not where the line may write it first.
    #[test]
    fn a_message_file_is_read_unless_the_line_may_write_it() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("msg"), "edit: a\n").unwrap();
        for (command, message) in [
            ("git commit -F msg", Some("edit: a\n")),
            ("git add -A && git commit --file=msg", Some("edit: a\n")),
            ("echo 'edit: b' > msg && git commit -F msg", None),
        ] {
            let read = commits(command, tmp.path());
            assert_eq!(read[0].message.as_deref(), message, "{command}");
        }
    }

    #[test]
    fn what_only_looks_like_a_commit_is_not_one() {
        for command in [
            "echo git commit -m 'x'",
            "git log --grep commit",
            "git show commit -m x",
            "echo 'git commit -m x'",
            "cat <<EOF\ngit commit -m x\nEOF",
            "",
            "git",
        ] {
            assert_eq!(read(command), [], "{command}");
        }
        // Unfinished text is read to its end and does not panic.
        for command in [
            "\"",
            "$(",
            "git commit -m \"$(cat <<'EOF'\né",
            "a <<E | b\né",
        ] {
            let _ = read(command);
        }
    }

    #[test]
    fn a_line_that_may_stage_says_so() {
        for (command, stages) in [
            ("git commit -m 'edit: a'", false),
            ("cd s && git commit -m 'edit: a'", false),
            ("git add x && git commit -m 'edit: a'", true),
            ("git commit -am 'edit: a'", true),
            ("git commit -m 'edit: a' x.yml", true),
            ("git commit -m 'edit: a' -- x.yml", true),
        ] {
            assert_eq!(
                commits(command, Path::new("/r"))[0].stages,
                stages,
                "{command}"
            );
        }
    }
}
