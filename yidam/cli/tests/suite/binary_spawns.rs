//! One place that knows how to start the built binary.
//!
//! #1841: a test that starts `yidam` inherits whatever the developer's shell exports, and the
//! commits the binary writes then carry the shell's committer. `common::yidam()` starts the
//! binary in a cleared environment holding only `common::PASSED_THROUGH` and `common::PINNED`,
//! and it only helps the tests that call it.
//! #1638: `notes_import.rs` started the binary beside the helper, the commit it made carried
//! the shell's committer, and no test noticed.
//!
//! ## The rule
//!
//! Three scans over every `.rs` under `tests/`, read from code (whole-line comments removed):
//!
//! 1. **The name.** `CARGO_BIN_EXE_yidam` appears in code in `tests/common/mod.rs` and in the
//!    files of [`MAY_NAME_THE_BINARY`], and nowhere else. Six files use it to copy or link
//!    the binary, to write it into a script, or to put its directory on `PATH`; one more
//!    names it only in a comment. None of them starts it, so each code use is listed with the
//!    reason it is not a spawn.
//! 2. **The spawn.** In every file but `tests/common/mod.rs`, no `Command::new(..)` takes the
//!    macro, or a name bound from it with `let`, as its program. No file is excused.
//! 3. **What a holder starts.** A file of [`MAY_NAME_THE_BINARY`] holds a copy, a link, a
//!    script or a hook of the build, and the program it then starts may reach that: a shell
//!    with the link on `PATH`, `mise` whose tasks resolve the pin, `git` running the hook. A
//!    scan cannot tell which program will, so such a file writes no `Command::new(..)` at
//!    all and starts everything through `common::cleared(..)`, which gives any program the
//!    environment `common::yidam()` gives the binary (#1638). The files that still do are
//!    listed in [`STILL_STARTS_BY_HAND`], with what they start, and the list is re-checked.
//!
//! The first scan is the one that holds. It forbids the *name*, as `git_spawns` forbids the
//! `"git"` literal, because resolving what an arbitrary expression evaluates to needs a
//! compiler, and the name closes `fn bin() -> PathBuf { env!(..).into() }` and a `const` as
//! well as the literal spawn. The second exists for the files the first excuses: an
//! exemption is for a file that *uses* the binary's path, and must not become a way to start
//! it by hand. The list is re-checked, so an entry whose file stopped needing it goes red.
//!
//! ## What it does not see
//!
//! - A file on the list that starts the binary through a second binding
//!   (`let b = bin.join(..); Command::new(b)`) or a helper of its own. The second scan
//!   follows one `let` and no further.
//! - The binary reached without its name: `std::env::current_exe()`, a path built from
//!   `CARGO_MANIFEST_DIR` and `target`, `which`. Nothing under `tests/` does this today.
//! - A `use std::process::Command as C` alias spelled `C::new(..)`.
//! - Any program that is not `yidam`: `YIDAM_PREVIOUS_BIN` in `receipt_compat`, the test
//!   binary itself in `git_hygiene`. They do not name `CARGO_BIN_EXE_yidam`, and this gate is
//!   about that one program.
//! - For the third scan, a hook started by a fixture `git` that is not
//!   `common::git::hooked_at`: `common::git::git(..)` is not a `Command::new(..)` in the file,
//!   so a commit in `staged_gates` that runs its hook through it is not seen. Nor is a holder
//!   that starts a program through a helper defined in another file.
//! - `assert_cmd`-style calls: the crate is not a dependency, so there is nothing to see. If
//!   it is added, `Command::cargo_bin("yidam")` is a spawn this gate reads as nothing.
//! - A trailing `// ..` comment naming the binary after code on the same line is read as
//!   code; that errs towards a false alarm, not a miss.

use std::path::PathBuf;

use crate::common;

const NAME: &str = "CARGO_BIN_EXE_yidam";

/// Files that name the binary's path in code without starting it, and why.
///
/// May only shrink. Each entry is re-checked by
/// [`every_exemption_is_still_describing_its_file`].
const MAY_NAME_THE_BINARY: &[(&str, &str)] = &[
    (
        "tests/suite/derived_repo_smoke.rs",
        "copies the binary to `.yidam/bin/yidam`, the pin the derived repo resolves",
    ),
    (
        "tests/suite/binary_pin.rs",
        "links and copies the binary as the pinned executable under test",
    ),
    (
        "tests/suite/doctor.rs",
        "links the binary into a directory that is then put on `PATH`",
    ),
    (
        "tests/suite/mcpb_bundle.rs",
        "copies the binary into the bundle being packed",
    ),
    (
        "tests/suite/staged_gates.rs",
        "writes it into a pre-commit hook script, which git starts",
    ),
    (
        "tests/suite/walkthrough_transcripts.rs",
        "puts its directory on `PATH` for a script that shells out to `yidam`",
    ),
];

/// Files of [`MAY_NAME_THE_BINARY`] that still start a program with `Command::new(..)`, and
/// what reaches the build through it.
///
/// May only shrink. Each entry is re-checked by
/// [`every_exemption_is_still_describing_its_file`], and moving one onto `common::cleared(..)`
/// means deleting it here.
const STILL_STARTS_BY_HAND: &[(&str, &str)] = &[
    (
        "tests/suite/mcpb_bundle.rs",
        "starts the copy packed into the bundle as the manifest's own command line, and \
         `render-manifest.sh`, both in the suite's inherited environment",
    ),
    (
        "tests/suite/walkthrough_transcripts.rs",
        "starts `sh` for a page's setup fence with the build's directory on `PATH`, and the \
         fence runs `yidam vault put` in the suite's inherited environment",
    ),
];

/// The only file that builds the command.
const HELPER: &str = "tests/common/mod.rs";

/// This file, which spells every shape it forbids inside string literals.
const THIS_FILE: &str = "tests/suite/binary_spawns.rs";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` under `tests/`, as a path relative to `yidam/cli/`.
fn test_sources() -> Vec<(String, String)> {
    let dir = crate_dir();
    let mut out: Vec<(String, String)> = common::repo_walk(&dir.join("tests"))
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .map(|e| {
            let rel = e
                .path()
                .strip_prefix(&dir)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/");
            (
                rel,
                std::fs::read_to_string(e.path()).expect("source is readable"),
            )
        })
        .collect();
    out.sort();
    out
}

/// Prose removed, so the rule is read from code and not from the paragraphs describing it.
fn code_of(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The names bound from the binary's path: `let [mut] NAME [: T] = ..CARGO_BIN_EXE_yidam..;`.
fn bound_names(code: &str) -> Vec<String> {
    code.split(';')
        .filter(|stmt| stmt.contains(NAME))
        .filter_map(|stmt| {
            // The last `let` before the name, so a block opening in the same chunk
            // (`fn f() {\n let bin = ..`) does not hide the binding.
            let before = &stmt[..stmt.find(NAME)?];
            let rest = &before[before.rfind("let ")? + 4..];
            let rest = rest.trim_start();
            let rest = rest.strip_prefix("mut ").unwrap_or(rest);
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| is_ident(*c))
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// Each `Command::new(` argument in `code`, up to its balanced close.
fn command_args(code: &str) -> Vec<String> {
    const OPEN: &str = "Command::new(";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find(OPEN) {
        let start = from + at + OPEN.len();
        let mut depth = 1;
        let mut end = code.len();
        for (i, c) in code[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = start + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push(code[start..end].to_string());
        from = start;
    }
    out
}

/// The `Command::new(..)` calls in `text` whose program is the binary's path, directly or
/// through one `let`.
fn direct_spawns(text: &str) -> Vec<String> {
    let code = code_of(text);
    let bound = bound_names(&code);
    command_args(&code)
        .into_iter()
        .filter(|arg| {
            // Words outside string literals: `Command::new("/bin/echo")` does not name `bin`.
            let outside: String = arg.split('"').step_by(2).collect::<Vec<_>>().join(" ");
            arg.contains(NAME)
                || outside
                    .split(|c: char| !is_ident(c))
                    .any(|word| bound.iter().any(|b| b == word))
        })
        .map(|arg| format!("Command::new({})", arg.trim()))
        .collect()
}

fn names_the_binary(text: &str) -> bool {
    code_of(text).contains(NAME)
}

/// Every `Command::new(..)` in `text`, whatever its program.
fn hand_starts(text: &str) -> Vec<String> {
    command_args(&code_of(text))
        .into_iter()
        .map(|arg| format!("Command::new({})", arg.trim()))
        .collect()
}

/// The scans read a planted shape, and a quiet one, and the walk read files at all.
#[test]
fn the_gate_sees_what_it_is_looking_for() {
    let sources = test_sources();
    assert!(
        sources.len() > 100,
        "only {} sources found under tests/; this crate has many more, so every assertion \
         below is scanning the wrong directory",
        sources.len()
    );
    let helper = sources
        .iter()
        .find(|(p, _)| p == HELPER)
        .unwrap_or_else(|| panic!("{HELPER} is the helper and is missing"));
    assert!(
        names_the_binary(&helper.1),
        "{HELPER} no longer names the binary, so nothing builds the command the suite uses"
    );

    // Each shape that starts the binary by hand, planted in text.
    for (shape, planted) in [
        (
            "the literal spawn",
            r#"let o = Command::new(env!("CARGO_BIN_EXE_yidam")).output();"#,
        ),
        (
            "the spawn, fully qualified",
            r#"std::process::Command::new(env!("CARGO_BIN_EXE_yidam"));"#,
        ),
        (
            "a wrapped path",
            r#"Command::new(Path::new(env!("CARGO_BIN_EXE_yidam")))"#,
        ),
        (
            "a binding",
            "let bin = env!(\"CARGO_BIN_EXE_yidam\");\nlet c = Command::new(bin);",
        ),
        (
            "a binding, borrowed",
            "let bin = PathBuf::from(env!(\"CARGO_BIN_EXE_yidam\"));\nCommand::new(&bin)",
        ),
        (
            "a typed mutable binding",
            "let mut bin: &str = env!(\"CARGO_BIN_EXE_yidam\");\nCommand::new(bin)",
        ),
        (
            "a binding first in its block",
            "fn t() {\n    let bin = PathBuf::from(env!(\"CARGO_BIN_EXE_yidam\"));\n    Command::new(&bin);\n}",
        ),
        (
            "a spawn split across lines",
            "Command::new(\n    env!(\"CARGO_BIN_EXE_yidam\"),\n)",
        ),
    ] {
        assert!(
            !direct_spawns(planted).is_empty(),
            "the spawn scan cannot see {shape}"
        );
        assert!(
            names_the_binary(planted),
            "the name scan cannot see {shape}"
        );
    }

    // A helper function returning the path is not a spawn the second scan can see; the
    // first scan is what holds it, because the name is in the file.
    let through_a_helper = "fn bin() -> PathBuf { env!(\"CARGO_BIN_EXE_yidam\").into() }\n\
                            fn run() { Command::new(bin()); }";
    assert!(
        direct_spawns(through_a_helper).is_empty(),
        "the spawn scan now follows a helper fn; update the module docs"
    );
    assert!(
        names_the_binary(through_a_helper),
        "the name scan misses a helper function returning the path"
    );

    // And the shapes that must stay quiet: the helper, other programs, uses of the path that
    // do not start it, and prose.
    for (shape, quiet) in [
        ("the helper", "let o = common::yidam().args(args).output();"),
        ("another program", r#"Command::new("/bin/sh").arg("-c");"#),
        (
            "a copy",
            r#"std::fs::copy(env!("CARGO_BIN_EXE_yidam"), bin.join("yidam"));"#,
        ),
        (
            "a link",
            r#"std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_yidam"), &pinned);"#,
        ),
        (
            "a script body",
            "let s = format!(\"'{}' graph-check\", env!(\"CARGO_BIN_EXE_yidam\"));\nstd::fs::write(&hook, s);",
        ),
        (
            "a literal that contains a bound name",
            "let bin = env!(\"CARGO_BIN_EXE_yidam\");\nstd::fs::copy(bin, to);\nCommand::new(\"/bin/echo\");",
        ),
        (
            "an unrelated binding",
            "let bin = env!(\"CARGO_BIN_EXE_yidam\");\nstd::fs::copy(bin, to);\nlet other = x();\nCommand::new(other);",
        ),
    ] {
        assert!(
            direct_spawns(quiet).is_empty(),
            "the spawn scan reads {shape} as a spawn"
        );
    }
    assert!(
        !names_the_binary(
            "// CARGO_BIN_EXE_yidam is the uplifted path\n/// and `CARGO_BIN_EXE_yidam`"
        ),
        "the name scan grades comments, so prose describing the rule reads as a breach of it"
    );
    assert!(
        direct_spawns("// Command::new(env!(\"CARGO_BIN_EXE_yidam\"))").is_empty(),
        "the spawn scan grades comments"
    );

    // The third scan: any program started by hand, and not one started through the helper.
    for (shape, planted) in [
        (
            "a shell",
            r#"let out = Command::new("/bin/sh").env("PATH", bin).output();"#,
        ),
        ("mise", "std::process::Command::new(\"mise\")\n.args(args)"),
        (
            "a copy",
            "Command::new(self.path().join(\".yidam/bin/yidam\"))",
        ),
    ] {
        assert_eq!(
            hand_starts(planted).len(),
            1,
            "the hand-start scan cannot see {shape}"
        );
    }
    for (shape, quiet) in [
        ("the helper", r#"common::cleared("/bin/sh").output();"#),
        ("the binary's helper", "crate::common::yidam().output();"),
        ("prose", "// Command::new(\"mise\") inherits the shell"),
    ] {
        assert!(
            hand_starts(quiet).is_empty(),
            "the hand-start scan reads {shape} as a start"
        );
    }
}

/// `common::cleared(..)` gives any program the environment `common::yidam()` gives the
/// binary: the same names, the same values, from a cleared start.
#[test]
fn the_cleared_helper_is_the_binary_s_environment() {
    let ambient = |k: &str| Some(format!("ambient {k}").into());
    let env = |cmd: &std::process::Command| -> Vec<(String, Option<String>)> {
        let mut v: Vec<_> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        v.sort();
        v
    };
    let binary = common::yidam_from(ambient);
    let other = common::cleared_from("/bin/sh", ambient);
    assert_eq!(other.get_program(), "/bin/sh");
    assert_eq!(env(&other), env(&binary));
    // `Debug` prints `env -i` for a cleared environment; std has no accessor for it.
    assert!(
        format!("{other:?}").starts_with("env -i "),
        "the program inherits this process's environment: {other:?}"
    );
    assert_eq!(
        env(&common::cleared("mise")),
        env(&common::yidam()),
        "the helper reads this process's environment differently from `common::yidam()`"
    );
}

/// A file that holds the binary's path starts nothing by hand: whatever it starts may reach
/// the copy, the link or the hook it made, and inherit the shell's environment (#1638).
#[test]
fn a_file_holding_the_binary_starts_everything_through_the_helper() {
    let excused: Vec<&str> = STILL_STARTS_BY_HAND.iter().map(|(f, _)| *f).collect();
    let mut offenders = Vec::new();
    for (path, text) in test_sources() {
        if path == THIS_FILE || path == HELPER || excused.contains(&path.as_str()) {
            continue;
        }
        if !names_the_binary(&text) {
            continue;
        }
        for s in hand_starts(&text) {
            offenders.push(format!("{path}: {s}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "these name the binary's path and start a program by hand:\n  {}\n\nThe program \
         inherits the developer's shell, and so does the copy, link or hook of the build it \
         reaches: an exported `YIDAM_ROOT`, AWS credentials, a git identity (#1638). Start it \
         with `common::cleared(..)`, or a hook's commit with `common::git::hooked_at`.",
        offenders.join("\n  ")
    );
}

/// Only the helper builds the command; the files that name the path do not start it.
#[test]
fn only_the_helper_starts_the_binary() {
    let named: Vec<&str> = MAY_NAME_THE_BINARY.iter().map(|(f, _)| *f).collect();
    let mut named_offenders = Vec::new();
    let mut spawn_offenders = Vec::new();

    for (path, text) in test_sources() {
        if path == THIS_FILE || path == HELPER {
            continue;
        }
        if names_the_binary(&text) && !named.contains(&path.as_str()) {
            named_offenders.push(path.clone());
        }
        for s in direct_spawns(&text) {
            spawn_offenders.push(format!("{path}: {s}"));
        }
    }

    assert!(
        spawn_offenders.is_empty(),
        "these start the built binary themselves:\n  {}\n\nThat skips what `common::yidam()` \
         strips from the environment (#1841): the commits the binary writes carry the shell's \
         identity, and no test notices (#1638). Start it with `common::yidam()`.",
        spawn_offenders.join("\n  ")
    );
    assert!(
        named_offenders.is_empty(),
        "these name `CARGO_BIN_EXE_yidam` in code:\n  {}\n\nTo start the binary, use \
         `common::yidam()`. If the file only copies, links or writes the path, this gate \
         cannot tell the difference from a spawn behind a binding: add it to \
         MAY_NAME_THE_BINARY with the reason, and know that it stops being watched for the \
         real thing.",
        named_offenders.join("\n  ")
    );
}

/// An exemption that has stopped describing its file is a hole, not an exemption.
#[test]
fn every_exemption_is_still_describing_its_file() {
    for (file, why) in MAY_NAME_THE_BINARY {
        let text = std::fs::read_to_string(crate_dir().join(file))
            .unwrap_or_else(|e| panic!("{file} is exempted and unreadable: {e} ({why})"));
        assert!(
            names_the_binary(&text),
            "{file} is exempted for naming the binary ({why}) and no longer names it. Delete \
             the entry."
        );
        assert!(
            direct_spawns(&text).is_empty(),
            "{file} is exempted as not starting the binary ({why}) and it does. Move it onto \
             `common::yidam()`; it does not belong on this list."
        );
    }
    let named: Vec<&str> = MAY_NAME_THE_BINARY.iter().map(|(f, _)| *f).collect();
    for (file, what) in STILL_STARTS_BY_HAND {
        assert!(
            named.contains(file),
            "{file} is excused for starting a program by hand ({what}) and is not on \
             MAY_NAME_THE_BINARY, so the rule it is excused from does not apply. Delete the entry."
        );
        let text = std::fs::read_to_string(crate_dir().join(file))
            .unwrap_or_else(|e| panic!("{file} is excused and unreadable: {e} ({what})"));
        assert!(
            !hand_starts(&text).is_empty(),
            "{file} is excused for starting a program by hand ({what}) and no longer does. \
             Delete the entry."
        );
    }
}
