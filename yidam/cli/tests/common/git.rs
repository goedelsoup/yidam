//! The one place an integration test may spawn git.
//!
//! #929: thirty-eight test binaries under `tests/` wrote their own `Command::new("git")` —
//! seventy-six invocations, with no agreement on whether a failure reports git's stderr or
//! merely that a status was not zero. They are collapsed here so the gate in
//! `tests/suite/git_spawns.rs` can name three files and carry no allowlist beside them.
//!
//! **These are fixtures, not [`yidam::git::Git`].** A fixture writes to the repository, has
//! no revision to separate from a pathspec and no user config to defend against; and running
//! it through the thing under test would let a bug in the runner build a repository that
//! hides it. The library's own `#[cfg(test)]` modules have the same helpers in
//! `src/git/fixture.rs` — two copies, because a `#[cfg(test)]` module is unreachable from
//! across the crate boundary and there is no third option.
//!
//! Every helper here captures stderr rather than letting it through to the test's own, so a
//! failed fixture says *why* in its assertion instead of somewhere above it in the log.

#![allow(dead_code)] // each test binary uses a different part of this

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Output};

/// The date six of these fixtures already pinned, spelled once.
///
/// Fixed, because a commit stamped with the clock is a commit whose *shape* — its age, which
/// side of a TTL it falls on, how it sorts — differs between a developer's machine and a
/// runner in UTC. The library's fixtures use the same instant (`git::fixture::FIXTURE_DATE`),
/// so a golden recorded from either reads the same.
pub const FIXTURE_DATE: &str = "2026-01-01T00:00:00Z";

/// Run git in `dir` and hand back whatever it did — the terminal for a caller that reads a
/// failure rather than asserting past it.
pub fn raw(dir: &Path, args: &[&str]) -> Output {
    spawn(dir, args, None)
}

/// The same, with the author and committer dates pinned.
pub fn raw_at(dir: &Path, args: &[&str], date: &str) -> Output {
    spawn(dir, args, Some(date))
}

/// Run git in `dir` and assert it succeeded.
pub fn git(dir: &Path, args: &[&str]) {
    check(dir, args, spawn(dir, args, None));
}

/// The same, at a fixed date.
///
/// Both variables, because git takes the author's date and the committer's from different
/// places and a reader comparing a report to a fixture is comparing whichever one it prints.
pub fn git_at(dir: &Path, args: &[&str], date: &str) {
    check(dir, args, spawn(dir, args, Some(date)));
}

/// Stdout of a git command in `dir`, trimmed, asserting it succeeded.
pub fn out(dir: &Path, args: &[&str]) -> String {
    let o = spawn(dir, args, None);
    check(dir, args, o.clone());
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// The same, at a fixed date — for the fixtures whose committing helper also reads a hash back.
pub fn out_at(dir: &Path, args: &[&str], date: &str) -> String {
    let o = spawn(dir, args, Some(date));
    check(dir, args, o.clone());
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// Whether git succeeded, for the assertions that are *about* it failing.
pub fn succeeded(dir: &Path, args: &[&str]) -> bool {
    spawn(dir, args, None).status.success()
}

/// The same as [`git`], reading `input` as its standard input: for `fast-import`, which writes a
/// thousand commits in the time `commit` writes one.
pub fn git_from(dir: &Path, args: &[&str], input: &Path) {
    let file = std::fs::File::open(input).unwrap();
    check(
        dir,
        args,
        command(dir, args, None).stdin(file).output().unwrap(),
    );
}

/// A fresh repository in `dir` on `main`, committing as `name <email>` (#1638).
///
/// The branch is spelled, because git's default comes from the developer's
/// `init.defaultBranch`; the identity is written to the repository's own config, because a
/// fixture commit must not depend on a global one. No date: neither command records one.
pub fn init(dir: &Path, email: &str, name: &str) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", email]);
    git(dir, &["config", "user.name", name]);
    let config = dir.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    for (section, key, value) in NO_MAINTENANCE {
        writeln!(text, "[{section}]\n\t{key} = {value}").unwrap();
    }
    std::fs::write(&config, text).unwrap();
}

/// No background maintenance, which writes and removes files in `.git` while a test reads
/// (#2955). From git 2.54 on it also prunes worktrees, and so can remove the record that a
/// `git worktree add` has just begun (#3245).
///
/// In the repository's own config, so the git the code under test runs starts none either.
/// [`init`] writes it, and [`command`] gives it to every clone.
const NO_MAINTENANCE: &[(&str, &str, &str)] =
    &[("gc", "auto", "0"), ("maintenance", "auto", "false")];

/// The identity git reads from the environment ahead of the config a fixture writes
/// (#1841). Removed from every child a test starts through this module, and absent from one
/// started by [`super::yidam`], which clears the environment (#1638); not from the released
/// binary, which honours them on purpose.
///
/// The last two carry config rather than a name, and git ranks both above a repository's own
/// (#3133). Without the count, git reads none of the numbered `GIT_CONFIG_KEY_n`.
pub const INHERITED_IDENTITY: &[&str] = &[
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];

/// No config file but the repository's own (#3133), as [`super::PINNED`] says for the built
/// binary: a person's `commit.gpgsign` changes the hash of every commit a fixture makes.
const NO_CONFIG_FILES: &[(&str, &str)] = &[
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// Git started in the environment [`super::yidam`] gives the built binary, at a fixed date:
/// for a commit whose pre-commit hook starts the binary.
///
/// A hook inherits git's environment, so through [`raw`] the binary in it would see the
/// shell's `YIDAM_ROOT`, AWS credentials and the rest (#1638). What git sets for its hook
/// itself still reaches it, `GIT_INDEX_FILE` above all, which is what a hook test is about.
///
/// Only these commits, not every fixture: the rest start no binary, and [`super::PINNED`]'s
/// `user.useConfigOnly` would change what every fixture in the suite is built with, which is a
/// separate question from what reaches the binary.
pub fn hooked_at(dir: &Path, args: &[&str], date: &str) -> Output {
    super::cleared("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap_or_else(|e| panic!("spawning git {args:?} in {}: {e}", dir.display()))
}

fn command(dir: &Path, args: &[&str], date: Option<&str>) -> Command {
    let mut cmd = Command::new("git");
    for k in INHERITED_IDENTITY {
        cmd.env_remove(k);
    }
    cmd.envs(NO_CONFIG_FILES.iter().copied());
    cmd.current_dir(dir);
    let mut rest = args;
    if let ["clone", after @ ..] = args {
        // `clone -c`, and not `git -c`, writes the settings to the new repository, before the
        // first fetch.
        cmd.arg("clone");
        for (section, key, value) in NO_MAINTENANCE {
            cmd.arg("-c").arg(format!("{section}.{key}={value}"));
        }
        rest = after;
    }
    cmd.args(rest);
    if let Some(d) = date {
        cmd.env("GIT_AUTHOR_DATE", d).env("GIT_COMMITTER_DATE", d);
    }
    cmd
}

fn spawn(dir: &Path, args: &[&str], date: Option<&str>) -> Output {
    command(dir, args, date)
        .output()
        .unwrap_or_else(|e| panic!("spawning git {args:?} in {}: {e}", dir.display()))
}

fn check(dir: &Path, args: &[&str], out: Output) {
    assert!(
        out.status.success(),
        "git {args:?} failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
}
