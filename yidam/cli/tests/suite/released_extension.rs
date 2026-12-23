//! The released VS Code extension can still run the CLI built here (#2594).
//!
//! The extension and the CLI version apart. `editor/v0.4.0` asks for `index-status` and
//! `catalog-audit`; `cli/v0.33.0` removed both, and two views in every installed copy went
//! unavailable. Nothing failed here, because the extension's source had moved with the CLI.
//!
//! So the commands are read from the source at the latest `editor/v*` tag, which is what
//! people have installed, and each is given to this build. The source in the working tree is
//! asked too: it is the next release.
//!
//! A command is run in an empty directory, so it parses and then finds no corpus. Only the
//! parse is judged. `--help` is not appended: it would hide an argument that became required.
//!
//! The reading fails closed. A call that starts a process with arguments this cannot read is
//! a failure, because a command that was silently skipped is one that is not checked.

use std::collections::BTreeSet;

use yidam::git::Git;

use crate::common::{canonical_repo_root, yidam};

const SRC: &str = "yidam/editors/vscode/src";

/// The one release known to ask for removed commands, and exactly what it asks for. It stops
/// applying when a later `editor/v*` tag exists, so tagging the fix turns nothing red.
/// Delete it then.
const KNOWN: (&str, &[&str]) = (
    "editor/v0.4.0",
    &["catalog-audit --format json", "index-status --format json"],
);

/// The functions the extension starts a process through. A new one must be added here, and
/// `the_next_release_runs_this_cli` notices the common case: the calls it expects vanish.
const SPAWNERS: &[&str] = &[
    "run",
    "spawn",
    "exec",
    "execFile",
    "fetchReport",
    "terminalCommand",
    "ShellExecution",
    "ProcessExecution",
    "sendText",
];

/// The names the extension holds the `yidam` binary in.
const BINARY: &[&str] = &["bin", "command", "state.resolution.command"];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The source without its comment lines, which mention commands they do not run.
fn code(source: &str) -> String {
    source
        .lines()
        .filter(|l| {
            let l = l.trim_start();
            !(l.starts_with("//") || l.starts_with("/*") || l.starts_with('*'))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The comma-separated parts of a bracketed list whose opening bracket has been consumed.
fn parts(rest: &str) -> Vec<String> {
    let (mut out, mut part) = (Vec::new(), String::new());
    let (mut depth, mut quote, mut escaped) = (0usize, None, false);
    for c in rest.chars() {
        if let Some(q) = quote {
            part.push(c);
            if !escaped && c == q {
                quote = None;
            }
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '\'' | '"' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => break,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut part).trim().to_string());
                continue;
            }
            _ => {}
        }
        part.push(c);
    }
    out.push(part.trim().to_string());
    out.retain(|p| !p.is_empty());
    out
}

fn literal(expr: &str) -> Option<&str> {
    let q = expr.chars().next().filter(|c| "'\"`".contains(*c))?;
    expr.strip_prefix(q)?.strip_suffix(q)
}

/// An argv written as an array. A value only known at run time is stood in for: the parser
/// takes any string there, and `1` where the source formats a number.
fn array(expr: &str) -> Option<Vec<String>> {
    let inner = expr.strip_prefix('[')?;
    parts(inner)
        .iter()
        .map(|e| match literal(e) {
            Some(s) => Some(s.to_string()),
            None if e.starts_with("String(") => Some("1".to_string()),
            None if e.chars().all(is_word) => Some("x".to_string()),
            None => None,
        })
        .collect()
}

/// Every argv declared by `const args = …` in this file: one array, or a choice of them.
/// `None` when the file declares no `args`, which makes it a parameter handed through.
fn declared_args(code: &str) -> Option<Vec<Option<Vec<String>>>> {
    let (_, rest) = code.split_once("const args = ")?;
    let line = rest.lines().next().unwrap_or("");
    let arrays: Vec<_> = line
        .match_indices('[')
        .map(|(at, _)| {
            let inner = parts(&line[at + 1..]).join(", ");
            array(&format!("[{inner}]"))
        })
        .collect();
    Some(if arrays.is_empty() {
        vec![None]
    } else {
        arrays
    })
}

/// The `yidam` command lines one file of the extension runs, and the calls it could not read.
fn commands(file: &str, source: &str, found: &mut BTreeSet<Vec<String>>, unread: &mut Vec<String>) {
    let code = code(source);
    for name in SPAWNERS {
        for (at, _) in code.match_indices(name) {
            let before = &code[..at];
            let mut after = &code[at + name.len()..];
            if before.chars().next_back().is_some_and(is_word) || before.ends_with("function ") {
                continue;
            }
            // `pattern.exec(…)` and `runner.run(…)` are methods, not the wrappers.
            let method = before.ends_with('.');
            if method && !matches!(*name, "sendText" | "ShellExecution" | "ProcessExecution") {
                continue;
            }
            if after.starts_with('<') {
                after = after.find('(').map_or("", |open| &after[open..]);
            }
            let Some(rest) = after.strip_prefix('(') else {
                continue;
            };
            let call = parts(rest);
            let mut fail = || unread.push(format!("{file}: {name}({})", call.join(", ")));
            let Some(program) = call.first() else {
                fail();
                continue;
            };

            if *name == "sendText" {
                match literal(program) {
                    Some(line) if line.starts_with("yidam ") => {
                        found.insert(
                            line.split_whitespace()
                                .skip(1)
                                .map(str::to_string)
                                .collect(),
                        );
                    }
                    Some(line) if line.starts_with("mise ") || line.starts_with("git ") => {}
                    // Built by `terminalCommand`, whose own call is read.
                    None if code.contains(&format!("const {program} = terminalCommand(")) => {}
                    _ => fail(),
                }
                continue;
            }

            match literal(program) {
                Some("yidam") => {}
                Some(_) => continue,
                None if BINARY.contains(&program.as_str()) => {}
                // `which` or `where`, to find a binary.
                None if program.starts_with("process.platform") => continue,
                None => {
                    fail();
                    continue;
                }
            }
            let argvs = match call.get(1).map(String::as_str) {
                // `fetchReport` adding the format to what its callers passed.
                Some(a) if a.starts_with("[...args,") => continue,
                Some("args") => match declared_args(&code) {
                    Some(argvs) => argvs,
                    None => continue,
                },
                Some(a) => vec![array(a)],
                None => vec![None],
            };
            for argv in argvs {
                let Some(mut argv) = argv else {
                    fail();
                    continue;
                };
                if *name == "fetchReport" {
                    argv.extend(["--format".to_string(), "json".to_string()]);
                }
                found.insert(argv);
            }
        }
    }
}

/// Whether this build's parser turns the command away.
fn refused(argv: &[String]) -> bool {
    let empty = tempfile::tempdir().expect("a temporary directory");
    let out = yidam()
        .args(argv)
        .current_dir(empty.path())
        .output()
        .expect("yidam runs");
    out.status.code() == Some(2)
        && String::from_utf8_lossy(&out.stderr).contains("For more information, try '--help'")
}

/// The command lines of a whole source tree, as `(refused, all)`.
fn judge(files: Vec<(String, String)>) -> (Vec<String>, Vec<String>) {
    let (mut found, mut unread) = (BTreeSet::new(), Vec::new());
    for (file, source) in &files {
        commands(file, source, &mut found, &mut unread);
    }
    assert!(
        unread.is_empty(),
        "these calls start a process with arguments this gate cannot read, so it cannot say \
         whether the CLI accepts them. Write the arguments as an array at the call, or teach \
         {} to read this form:\n  {}",
        file!(),
        unread.join("\n  ")
    );
    let refused = found
        .iter()
        .filter(|a| refused(a))
        .map(|a| a.join(" "))
        .collect();
    (refused, found.iter().map(|a| a.join(" ")).collect())
}

fn version(tag: &str) -> Option<(u32, u32, u32)> {
    let mut n = tag.strip_prefix("editor/v")?.split('.').map(str::parse);
    Some((n.next()?.ok()?, n.next()?.ok()?, n.next()?.ok()?))
}

/// Skipped where there is no release to read: a released crate, a shallow clone, or a fork
/// without the tags. `ci (cli)` checks out with `fetch-depth: 0`, which brings them.
#[test]
fn the_released_extension_runs_this_cli() {
    let root = canonical_repo_root();
    let tags = Git::new(&root)
        .args(["tag", "--list", "editor/v*"])
        .lines()
        .unwrap_or_default();
    let Some(tag) = tags
        .into_iter()
        .filter(|t| version(t).is_some())
        .max_by_key(|t| version(t))
    else {
        ci_report::skipped(
            "run `git fetch --tags` first: the released extension is read from the latest \
             `editor/v*` tag, and there is none here",
        );
        return;
    };

    let files = Git::new(&root)
        .args(["ls-tree", "-r", "--name-only"])
        .rev(&tag)
        .paths([SRC])
        .lines()
        .expect("the tag's tree is readable")
        .into_iter()
        .filter(|p| p.ends_with(".ts") && !p.ends_with(".d.ts"))
        .map(|p| {
            let source = Git::new(&root)
                .arg("show")
                .rev(format!("{tag}:{p}"))
                .run()
                .expect("a file the tag lists is readable");
            (p, source)
        })
        .collect();
    let (refused, all) = judge(files);
    assert!(
        all.iter().any(|a| a.starts_with("lint ")),
        "{tag} was read and no `lint` was found in it, so its commands are not being read: {all:?}"
    );

    let expected: &[&str] = if tag == KNOWN.0 { KNOWN.1 } else { &[] };
    assert_eq!(
        refused, expected,
        "the commands {tag} runs that this CLI refuses differ from what is expected. That is \
         the extension people have installed. Keep the old name working until an extension \
         that no longer asks for it has been released."
    );
}

#[test]
fn the_next_release_runs_this_cli() {
    let mut dirs = vec![canonical_repo_root().join(SRC)];
    let mut files = Vec::new();
    // Absent from a released crate, which has no editor beside it.
    if !dirs[0].is_dir() {
        ci_report::skipped("the extension's source is not beside this crate");
        return;
    }
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).expect("the source directory is readable") {
            let path = entry.expect("a directory entry").path();
            let name = path.to_string_lossy().into_owned();
            if path.is_dir() {
                dirs.push(path);
            } else if name.ends_with(".ts") && !name.ends_with(".d.ts") {
                let source = std::fs::read_to_string(&path).expect("a source file is readable");
                files.push((name, source));
            }
        }
    }
    let (refused, all) = judge(files);
    assert_eq!(refused, Vec::<String>::new(), "of {all:?}");

    // One of each form the reader knows, so a reader gone blind to a form is noticed.
    for seen in [
        "lint --format json",
        "lint --bless",
        "schema --settings",
        "index status --format json",
        "vocabulary --check x --format json",
        "neighbors x --depth 1 --format json",
    ] {
        assert!(all.iter().any(|a| a == seen), "`{seen}` not read: {all:?}");
    }
}

/// The shape of the failure: the two names `cli/v0.33.0` removed, written as 0.4.0 wrote them.
#[test]
fn a_removed_command_is_refused() {
    let source = "
        // run(bin, ['not-run'])
        fetchReport<IndexStatusReport>(bin, ['index-status'], cwd, run),
        fetchReport<CatalogAuditReport>(bin, ['catalog', 'audit'], cwd, run),
        term.sendText('yidam lint --no-such-flag')
    ";
    let (refused, all) = judge(vec![("report-run.ts".into(), source.into())]);
    assert_eq!(
        refused,
        ["index-status --format json", "lint --no-such-flag"],
        "of {all:?}"
    );
    assert_eq!(all.len(), 3, "{all:?}");
}

#[test]
fn an_unreadable_call_is_reported() {
    for source in [
        "run(bin, argv, cwd)",
        "run(binaryPath, ['lint'])",
        "spawn(command, ['lint', ...extra], cwd)",
        "term.sendText(line)",
    ] {
        let (mut found, mut unread) = (BTreeSet::new(), Vec::new());
        commands("x.ts", source, &mut found, &mut unread);
        assert_eq!(unread.len(), 1, "{source}: {unread:?} {found:?}");
    }
}
