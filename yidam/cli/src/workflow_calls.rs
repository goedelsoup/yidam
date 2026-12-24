//! The `yidam` commands a GitHub workflow calls, read against a command tree (#2601).
//!
//! The scaffold's workflows are installed at genesis and a re-vendor rewrites one marked
//! region of `ci.yml` and nothing else, so a command this binary removed stays in a derived
//! repository until the job that calls it fails. Two callers ask, through [`scan`]: a test in
//! the binary asks it of `sadhana/github/workflows/`, and `doctor` asks it of a repository's
//! `.github/workflows/`.
//!
//! # What is read, and what is left
//!
//! Each step's `run:` is parsed as YAML and then lexed as POSIX shell, so a comment, an
//! `echo` string or a heredoc that names a command is not a call. A call is a simple command
//! whose program is `yidam`, or a path ending in it, after assignments, shell keywords and
//! the wrappers in [`program`].
//!
//! **A false finding is worse than a missed one**, because the file it names is the owner's.
//! So what cannot be read is [`Skipped`] rather than judged: a subcommand held in a variable,
//! a program held in one, a string handed to `sh -c`, a step in another language. Values are
//! never judged, only the names of commands and flags.

use std::path::Path;

/// The commands this binary no longer has, and what each is now. `None` was removed with no
/// replacement. A name is added here when a command is renamed or removed; nothing requires
/// it, and a command missing from this list is still reported, without the new spelling.
pub const RENAMED: &[(&str, Option<&str>)] = &[
    ("index-build", Some("index build")),
    ("index-push", Some("index push")),
    ("index-verify", Some("index verify")),
    ("index-status", Some("index status")),
    ("catalog-audit", Some("catalog audit")),
    ("catalog-fetch", Some("catalog fetch")),
    ("catalog-extract", Some("catalog extract")),
    ("catalog-profile", Some("catalog profile")),
    ("catalog-reconcile", None),
];

/// A word of a shell command, as far as it can be read without running anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Word {
    /// The unquoted text. An expansion is kept as it was written.
    text: String,
    /// Holds an expansion, so `text` is not what the program would be handed.
    dynamic: bool,
    /// Lines below the first line of the script.
    line: usize,
}

/// Something that may be a call to `yidam` and could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// The workflow's file name.
    pub file: String,
    /// One-based, where the line could be found.
    pub line: Option<usize>,
    pub why: &'static str,
}

/// A call to a command or a flag the tree does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    /// The workflow's file name.
    pub file: String,
    /// One-based, where the line could be found.
    pub line: Option<usize>,
    /// The command as far as it went wrong, such as `yidam index-build`.
    pub called: String,
    /// The flag the command does not take, where the command itself is known.
    pub flag: Option<String>,
    /// What [`RENAMED`] says of a command: its new spelling, or that it has none.
    pub renamed: Option<Option<&'static str>>,
}

/// Every workflow under one directory, read against one tree.
#[derive(Debug, Default)]
pub struct Scan {
    /// The workflow files read.
    pub files: Vec<String>,
    /// How many calls were judged, known or not.
    pub calls: usize,
    pub unknown: Vec<Unknown>,
    pub skipped: Vec<Skipped>,
}

/// Read every `*.yml` and `*.yaml` in `dir` against `tree`. A directory that is not there
/// holds no workflows.
pub fn scan(dir: &Path, tree: &clap::Command) -> Scan {
    let mut tree = tree.clone();
    // `build` is what propagates global flags and adds `--help` and `help`.
    tree.build();
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml" || x == "yaml"))
        .collect();
    paths.sort();
    let mut scan = Scan::default();
    for path in paths {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let file = file.into_owned();
        match std::fs::read_to_string(&path) {
            Ok(text) => scan.read(&file, &text, &tree),
            Err(_) => scan.skipped.push(Skipped {
                file: file.clone(),
                line: None,
                why: "the file could not be read",
            }),
        }
        scan.files.push(file);
    }
    scan
}

impl Scan {
    fn read(&mut self, file: &str, text: &str, tree: &clap::Command) {
        let mut skip = |line, why| {
            self.skipped.push(Skipped {
                file: file.to_string(),
                line,
                why,
            });
        };
        let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
            skip(None, "the file is not YAML this can parse");
            return;
        };
        let mut sources = run_sources(text);
        let jobs = doc.get("jobs").and_then(|j| j.as_mapping());
        for (_, job) in jobs.into_iter().flatten() {
            let steps = job.get("steps").and_then(|s| s.as_sequence());
            for step in steps.into_iter().flatten() {
                let Some(script) = step.get("run").and_then(|r| r.as_str()) else {
                    continue;
                };
                let source = take_source(&mut sources, script);
                let at = |offset: usize| source.as_ref().map(|s| s.line_of(offset));
                let shell = step.get("shell").and_then(|s| s.as_str());
                if shell.is_some_and(|s| {
                    !matches!(s.split_whitespace().next(), Some("bash" | "sh" | "zsh"))
                }) {
                    if script.contains("yidam ") {
                        self.skipped.push(Skipped {
                            file: file.to_string(),
                            line: at(0),
                            why: "the step is not a shell script",
                        });
                    }
                    continue;
                }
                let lexed = Lexer::lex(script);
                if lexed.unterminated && script.contains("yidam") {
                    self.skipped.push(Skipped {
                        file: file.to_string(),
                        line: at(0),
                        why: "a quote, substitution or heredoc in the script does not close",
                    });
                    continue;
                }
                for command in &lexed.commands {
                    let line = at(command.first().map_or(0, |w| w.line));
                    let judged = match program(command) {
                        Program::Yidam(args) => judge(tree, args),
                        Program::Unreadable(why) => Judged::Unreadable(why),
                        Program::Other => continue,
                    };
                    match judged {
                        Judged::Known => self.calls += 1,
                        Judged::Unknown { called, flag } => {
                            self.calls += 1;
                            let renamed = match flag {
                                Some(_) => None,
                                None => RENAMED
                                    .iter()
                                    .find(|(old, _)| called == format!("yidam {old}"))
                                    .map(|(_, new)| *new),
                            };
                            self.unknown.push(Unknown {
                                file: file.to_string(),
                                line,
                                called,
                                flag,
                                renamed,
                            });
                        }
                        Judged::Unreadable(why) => self.skipped.push(Skipped {
                            file: file.to_string(),
                            line,
                            why,
                        }),
                    }
                }
            }
        }
    }
}

/// Where one `run:` is written in the file.
struct RunSource {
    /// The one-based line the `run:` key is on.
    key: usize,
    /// The lines of a `|` block, trimmed; `None` for any other style.
    block: Option<Vec<String>>,
    /// The lines of a `>` block joined, which is nearly the script it folds into.
    folded: String,
    /// What follows the key on its own line.
    inline: String,
}

impl RunSource {
    /// The file line holding the script's line `offset`. Only a `|` block keeps the script's
    /// lines as they are; for any other style the key's line is the honest answer.
    fn line_of(&self, offset: usize) -> usize {
        match self.block {
            Some(_) => self.key + 1 + offset,
            None => self.key,
        }
    }
}

/// Every `run:` key as written, with block scalars stepped over so a script that itself
/// prints `run:` is not read as one. The YAML parser keeps no positions, which is why the
/// text is walked a second time.
fn run_sources(text: &str) -> Vec<RunSource> {
    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut found = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let mut key = line.trim_start();
        let mut column = indent(line);
        if let Some(rest) = key.strip_prefix("- ") {
            column += key.len() - rest.trim_start().len();
            key = rest.trim_start();
        }
        i += 1;
        if key.starts_with('#') {
            continue;
        }
        let Some((name, value)) = key.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let literal = value.starts_with('|');
        let header = i;
        let mut block = Vec::new();
        if literal || value.starts_with('>') {
            while i < lines.len() && (lines[i].trim().is_empty() || indent(lines[i]) > column) {
                block.push(lines[i].trim().to_string());
                i += 1;
            }
        }
        if name == "run" {
            found.push(RunSource {
                key: header,
                folded: if literal {
                    String::new()
                } else {
                    block.join(" ")
                },
                block: literal.then_some(block),
                inline: value.to_string(),
            });
        }
    }
    found
}

/// The place `script` is written, taken so two identical scripts are reported at two lines.
fn take_source(sources: &mut Vec<RunSource>, script: &str) -> Option<RunSource> {
    let mut wanted: Vec<&str> = script.lines().map(str::trim).collect();
    while wanted.last() == Some(&"") {
        wanted.pop();
    }
    let at = sources.iter().position(|s| match &s.block {
        Some(block) => {
            let mut held = block.len();
            while held > 0 && block[held - 1].is_empty() {
                held -= 1;
            }
            block[..held] == wanted[..]
        }
        None => wanted
            .first()
            .is_some_and(|w| s.inline.contains(w) || s.folded.contains(w)),
    })?;
    Some(sources.remove(at))
}

/// A script as simple commands, each a list of words.
#[derive(Default)]
struct Lexed {
    commands: Vec<Vec<Word>>,
    unterminated: bool,
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
    /// Heredocs whose bodies start at the next newline, and whether `<<-` strips tabs.
    heredocs: Vec<(String, bool)>,
    out: Lexed,
}

impl Lexer {
    fn lex(script: &str) -> Lexed {
        let mut lexer = Self {
            chars: script.chars().collect(),
            at: 0,
            line: 0,
            heredocs: Vec::new(),
            out: Lexed::default(),
        };
        lexer.list(None);
        lexer.out.unterminated |= !lexer.heredocs.is_empty();
        lexer.out
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    /// Lex commands until `close`, which is `)` for `$(…)` and a backtick for the old form.
    fn list(&mut self, close: Option<char>) {
        let mut command: Vec<Word> = Vec::new();
        let mut depth = 0usize;
        loop {
            let Some(c) = self.peek() else {
                self.out.unterminated |= close.is_some();
                break;
            };
            if Some(c) == close && depth == 0 {
                self.bump();
                break;
            }
            match c {
                ' ' | '\t' | '\r' => {
                    self.bump();
                }
                '\\' if self.peek_at(1) == Some('\n') => {
                    self.bump();
                    self.bump();
                }
                '#' => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.bump();
                    }
                }
                '\n' => {
                    self.bump();
                    self.end(&mut command);
                    self.heredoc_bodies();
                }
                '(' if self.peek_at(1) == Some('(') && command.is_empty() => {
                    self.balanced('(', ')');
                }
                '(' => {
                    self.bump();
                    depth += 1;
                    self.end(&mut command);
                }
                ')' => {
                    self.bump();
                    depth = depth.saturating_sub(1);
                    self.end(&mut command);
                }
                '&' if self.peek_at(1) == Some('>') => {
                    self.bump();
                    self.redirect();
                }
                ';' | '&' | '|' => {
                    self.bump();
                    self.end(&mut command);
                }
                '<' | '>' => self.redirect(),
                _ => {
                    let mut word = self.word(close);
                    // `args=(yidam x)` fills an array and runs nothing.
                    if word.text.ends_with('=') && self.peek() == Some('(') {
                        word.text.push_str(&self.balanced('(', ')'));
                        word.dynamic = true;
                    }
                    // `2>file`: the digits name a stream and are no argument.
                    let stream = matches!(self.peek(), Some('<' | '>'))
                        && !word.text.is_empty()
                        && word.text.chars().all(|c| c.is_ascii_digit());
                    if !stream {
                        command.push(word);
                    }
                }
            }
        }
        self.end(&mut command);
    }

    fn end(&mut self, command: &mut Vec<Word>) {
        if !command.is_empty() {
            self.out.commands.push(std::mem::take(command));
        }
    }

    fn blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    /// A redirection and its target, neither of which is an argument of the command.
    fn redirect(&mut self) {
        let here = self.peek() == Some('<') && self.peek_at(1) == Some('<');
        let here_string = here && self.peek_at(2) == Some('<');
        while matches!(self.peek(), Some('<' | '>' | '&' | '|')) {
            self.bump();
        }
        let strip = here && !here_string && self.peek() == Some('-');
        if strip {
            self.bump();
        }
        self.blanks();
        if self.peek().is_some_and(|c| !"\n;&|()<>".contains(c)) {
            let target = self.word(None);
            if here && !here_string {
                self.heredocs.push((target.text, strip));
            }
        }
    }

    fn heredoc_bodies(&mut self) {
        for (end, strip) in std::mem::take(&mut self.heredocs) {
            loop {
                let mut line = String::new();
                let mut newline = false;
                while let Some(c) = self.bump() {
                    if c == '\n' {
                        newline = true;
                        break;
                    }
                    line.push(c);
                }
                let held = if strip {
                    line.trim_start_matches('\t')
                } else {
                    &line
                };
                if held == end {
                    break;
                }
                if !newline {
                    self.out.unterminated = true;
                    break;
                }
            }
        }
    }

    fn word(&mut self, close: Option<char>) -> Word {
        let mut word = Word {
            line: self.line,
            ..Word::default()
        };
        while let Some(c) = self.peek() {
            if " \t\r\n;&|()<>".contains(c) || Some(c) == close {
                break;
            }
            match c {
                '\'' => {
                    self.bump();
                    loop {
                        match self.bump() {
                            Some('\'') => break,
                            Some(c) => word.text.push(c),
                            None => {
                                self.out.unterminated = true;
                                break;
                            }
                        }
                    }
                }
                '"' => self.double_quoted(&mut word),
                '\\' => {
                    self.bump();
                    if let Some(next) = self.bump().filter(|c| *c != '\n') {
                        word.text.push(next);
                    }
                }
                '$' => self.expansion(&mut word),
                '`' => self.substitution(&mut word, 1, '`'),
                _ => {
                    self.bump();
                    word.text.push(c);
                }
            }
        }
        word
    }

    fn double_quoted(&mut self, word: &mut Word) {
        self.bump();
        loop {
            match self.peek() {
                Some('"') => {
                    self.bump();
                    return;
                }
                Some('\\') => {
                    self.bump();
                    match self.bump() {
                        Some('\n') => {}
                        Some(c @ ('$' | '`' | '"' | '\\')) => word.text.push(c),
                        Some(c) => word.text.extend(['\\', c]),
                        None => {}
                    }
                }
                Some('$') => self.expansion(word),
                Some('`') => self.substitution(word, 1, '`'),
                Some(c) => {
                    self.bump();
                    word.text.push(c);
                }
                None => {
                    self.out.unterminated = true;
                    return;
                }
            }
        }
    }

    /// `$(…)` or a backtick pair: the commands inside run, so they are lexed as commands.
    fn substitution(&mut self, word: &mut Word, opening: usize, close: char) {
        for _ in 0..opening {
            self.bump();
        }
        self.list(Some(close));
        word.dynamic = true;
        word.text.push_str("$(…)");
    }

    /// Everything from the first `open` to the `close` that matches it, taken as one value.
    fn balanced(&mut self, open: char, close: char) -> String {
        let start = self.at;
        let mut depth = 0usize;
        loop {
            match self.bump() {
                Some(c) if c == open => depth += 1,
                Some(c) if c == close => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                Some(_) => {}
                None => {
                    self.out.unterminated = true;
                    break;
                }
            }
        }
        self.chars[start..self.at].iter().collect()
    }

    fn expansion(&mut self, word: &mut Word) {
        match self.peek_at(1) {
            Some('(') if self.peek_at(2) != Some('(') => self.substitution(word, 2, ')'),
            // `${{ … }}`, `${…}` and `$((…))`.
            Some(open @ ('{' | '(')) => {
                self.bump();
                let close = if open == '{' { '}' } else { ')' };
                word.text.push('$');
                word.text.push_str(&self.balanced(open, close));
                word.dynamic = true;
            }
            Some(c) if c.is_ascii_alphanumeric() || "_?#@*!$-".contains(c) => {
                self.bump();
                word.text.push('$');
                word.dynamic = true;
            }
            _ => {
                self.bump();
                word.text.push('$');
            }
        }
    }
}

/// What a simple command runs, as far as `yidam` is concerned.
enum Program<'a> {
    /// `yidam`, with these arguments.
    Yidam(&'a [Word]),
    /// Possibly `yidam`, in a way that cannot be read.
    Unreadable(&'static str),
    Other,
}

/// Words that may stand in front of the program a command runs.
const KEYWORDS: &[&str] = &[
    "if", "then", "elif", "else", "while", "until", "do", "!", "{", "}", "time", "env", "sudo",
    "exec", "nohup", "command",
];

fn program(mut words: &[Word]) -> Program<'_> {
    loop {
        let Some(first) = words.first() else {
            return Program::Other;
        };
        let text = first.text.as_str();
        if KEYWORDS.contains(&text) || assigns(text) {
            words = &words[1..];
        } else if text == "mise"
            && words
                .get(1)
                .is_some_and(|w| w.text == "exec" || w.text == "x")
        {
            match words.iter().position(|w| w.text == "--") {
                Some(dashes) => words = &words[dashes + 1..],
                None => return mentioned(words, "`mise exec` without `--`"),
            }
        } else if text == "timeout" && words.len() > 2 && !words[1].text.starts_with('-') {
            words = &words[2..];
        } else if text.rsplit('/').next() == Some("yidam") {
            return Program::Yidam(&words[1..]);
        } else if first.dynamic && text.to_ascii_lowercase().contains("yidam") {
            return Program::Unreadable("the program is held in a variable");
        } else if matches!(
            text,
            "eval" | "sh" | "bash" | "zsh" | "xargs" | "timeout" | "mise" | "-v" | "-c"
        ) {
            // `command -v yidam` asks where it is and runs nothing.
            return match text {
                "-v" => Program::Other,
                _ => mentioned(words, "a command handed to another program as text"),
            };
        } else {
            return Program::Other;
        }
    }
}

/// [`Program::Unreadable`] when a later word looks like a `yidam` call.
fn mentioned<'a>(words: &[Word], why: &'static str) -> Program<'a> {
    let named = words
        .iter()
        .skip(1)
        .any(|w| w.text.contains("yidam ") || (w.text == "yidam" && words.first() != Some(w)));
    let shell_string = words.iter().any(|w| w.text.contains("yidam "));
    match words.first().map(|w| w.text.as_str()) {
        // `mise run …`, `mise use …`: only a string that spells a call counts.
        Some("mise") if !shell_string => Program::Other,
        _ if named => Program::Unreadable(why),
        _ => Program::Other,
    }
}

fn assigns(text: &str) -> bool {
    text.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

enum Judged {
    Known,
    Unknown {
        called: String,
        flag: Option<String>,
    },
    Unreadable(&'static str),
}

/// Walk `args` down `tree`, holding each command and flag name to it.
fn judge(tree: &clap::Command, args: &[Word]) -> Judged {
    let mut command = tree;
    let mut called = String::from("yidam");
    let mut args = args.iter();
    let mut positional = false;
    while let Some(word) = args.next() {
        let text = word.text.as_str();
        if text == "--" {
            break;
        }
        if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            if name.contains('$') {
                return Judged::Unreadable("a flag's name is held in a variable");
            }
            let Some(arg) = command.get_arguments().find(|a| {
                a.get_long() == Some(name)
                    || a.get_all_aliases().is_some_and(|all| all.contains(&name))
            }) else {
                return Judged::Unknown {
                    called,
                    flag: Some(format!("--{name}")),
                };
            };
            if value.is_none() && needs_value(arg) {
                args.next();
            }
        } else if let Some(shorts) = text.strip_prefix('-').filter(|s| !s.is_empty()) {
            for (at, short) in shorts.char_indices() {
                if short == '$' {
                    return Judged::Unreadable("a flag's name is held in a variable");
                }
                let Some(arg) = command.get_arguments().find(|a| {
                    a.get_short() == Some(short)
                        || a.get_all_short_aliases()
                            .is_some_and(|all| all.contains(&short))
                }) else {
                    return Judged::Unknown {
                        called,
                        flag: Some(format!("-{short}")),
                    };
                };
                if arg.get_action().takes_values() {
                    if at + 1 == shorts.len() && needs_value(arg) {
                        args.next();
                    }
                    break;
                }
            }
        } else if !positional && command.get_subcommands().next().is_some() {
            if let Some(sub) = command.find_subcommand(text) {
                command = sub;
                called.push(' ');
                called.push_str(text);
            } else if word.dynamic {
                return Judged::Unreadable("a subcommand is held in a variable");
            } else if command.get_positionals().next().is_some()
                || command.is_allow_external_subcommands_set()
            {
                positional = true;
            } else {
                return Judged::Unknown {
                    called: format!("{called} {text}"),
                    flag: None,
                };
            }
        }
    }
    Judged::Known
}

fn needs_value(arg: &clap::Arg) -> bool {
    arg.get_action().takes_values()
        && !arg.is_require_equals_set()
        && arg.get_num_args().is_none_or(|n| n.min_values() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{Arg, ArgAction, Command};

    fn tree() -> Command {
        Command::new("yidam")
            .version("0")
            .subcommand(Command::new("embed"))
            .subcommand(
                Command::new("index")
                    .subcommand(
                        Command::new("build").alias("make").arg(
                            Arg::new("kind")
                                .long("kind")
                                .short('k')
                                .action(ArgAction::Set),
                        ),
                    )
                    .arg(Arg::new("root").long("root").global(true)),
            )
            .subcommand(
                Command::new("regen")
                    .arg(Arg::new("name"))
                    .arg(Arg::new("check").long("check").action(ArgAction::SetTrue)),
            )
    }

    fn read(script: &str) -> Scan {
        let body: String = script.lines().map(|l| format!("          {l}\n")).collect();
        let text = format!("jobs:\n  a:\n    steps:\n      - run: |\n{body}");
        let mut tree = tree();
        tree.build();
        let mut scan = Scan::default();
        scan.read("w.yml", &text, &tree);
        scan
    }

    fn unknown(script: &str) -> Vec<String> {
        read(script)
            .unknown
            .into_iter()
            .map(|u| match u.flag {
                Some(flag) => format!("{} {flag}", u.called),
                None => u.called,
            })
            .collect()
    }

    #[test]
    fn a_call_is_found_wherever_a_script_runs_one() {
        for script in [
            "yidam gone",
            "  yidam gone --kind x",
            "set -eu; yidam gone",
            "true && yidam gone || exit 1",
            "yidam gone | tee log",
            "if ! yidam gone; then exit 1; fi",
            "for f in a b; do yidam gone \"$f\"; done",
            "case $x in a) yidam gone ;; esac",
            "( cd sub && yidam gone )",
            "out=$(yidam gone)",
            "echo \"saw $(yidam gone)\"",
            "echo `yidam gone`",
            "RUST_LOG=debug yidam gone",
            "mise exec -- yidam gone",
            "mise exec rust@1 -- yidam gone",
            "\"$HOME/.local/bin/yidam\" gone",
            ".yidam/bin/yidam gone 2>&1 >out",
            "timeout 5m yidam gone",
            "yidam \\\n  gone",
            "cat <<EOF\nyidam other\nEOF\nyidam gone",
        ] {
            assert_eq!(unknown(script), ["yidam gone"], "{script:?}");
        }
    }

    #[test]
    fn text_that_only_names_a_command_is_not_a_call() {
        for script in [
            "# yidam gone",
            "true # yidam gone",
            "echo \"run yidam gone\"",
            "echo 'run:\nyidam gone\n'",
            "echo \"::error::see \\`yidam gone\\`\"",
            "cat <<-'END' >>x\n\tyidam gone\n\tEND",
            "printf %s yidam gone",
            "command -v yidam gone",
            "git clone x /tmp/yidam",
            "cargo install --path /tmp/yidam/cli",
            "name=\"yidam-${tag}-x\"",
            "mise run yidam-vendor-update",
            "echo $((1<<2))",
            "args=(yidam gone)",
        ] {
            let scan = read(script);
            assert_eq!((scan.calls, scan.skipped.len()), (0, 0), "{script:?}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_skipped_and_counted_rather_than_judged() {
        for script in [
            "yidam $cmd",
            "yidam index ${{ inputs.what }}",
            "$YIDAM gone",
            "\"${yidam_bin}\" gone",
            "bash -c \"yidam gone\"",
            "eval 'yidam gone'",
            "echo x | xargs -n1 yidam gone",
            "yidam gone \"unclosed",
            "yidam embed --$flag",
        ] {
            let scan = read(script);
            assert!(scan.unknown.is_empty(), "{script:?}: {:?}", scan.unknown);
            assert_eq!(scan.skipped.len(), 1, "{script:?}");
        }
    }

    #[test]
    fn a_step_in_another_language_is_skipped() {
        let mut tree = tree();
        tree.build();
        let mut scan = Scan::default();
        let text = "jobs:\n  a:\n    steps:\n      - shell: python\n        run: yidam gone\n";
        scan.read("w.yml", text, &tree);
        assert!(scan.unknown.is_empty());
        assert_eq!(scan.skipped.len(), 1);
    }

    #[test]
    fn flags_are_held_to_the_command_that_takes_them() {
        for known in [
            "yidam --version",
            "yidam --help",
            "yidam help index",
            "yidam index --root . build",
            "yidam index build --root=. --kind $k",
            "yidam index make -k bundle",
            "yidam index build -kbundle",
            "yidam regen --check status",
            "yidam regen status --check",
            "yidam index build ${public:+--public}",
            "yidam embed -- --anything",
        ] {
            assert_eq!(unknown(known), Vec::<String>::new(), "{known:?}");
        }
        assert_eq!(unknown("yidam embed --check"), ["yidam embed --check"]);
        assert_eq!(unknown("yidam index build -q"), ["yidam index build -q"]);
        assert_eq!(unknown("yidam index gone"), ["yidam index gone"]);
    }

    #[test]
    fn a_renamed_command_carries_its_new_spelling() {
        let found = read("yidam index-build\nyidam catalog-reconcile\nyidam never-was").unknown;
        let renamed: Vec<_> = found.iter().map(|u| u.renamed).collect();
        assert_eq!(renamed, [Some(Some("index build")), Some(None), None]);
    }

    #[test]
    fn a_finding_names_the_line_it_is_written_on() {
        let text = "\
jobs:
  a:
    env:
      X: |
        run: yidam gone
    steps:
      - name: one
        run: yidam gone
      - run: |
          set -eu
          echo 'run: |'
          yidam gone
      - name: two
        run: yidam gone
      - run: >
          yidam
          gone
";
        let mut tree = tree();
        tree.build();
        let mut scan = Scan::default();
        scan.read("w.yml", text, &tree);
        let lines: Vec<_> = scan.unknown.iter().map(|u| u.line).collect();
        assert_eq!(lines, [Some(8), Some(12), Some(14), Some(15)]);
    }
}
