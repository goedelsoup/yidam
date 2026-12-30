//! Building a git repository to test against.
//!
//! #929: twenty-two test modules under `src/` spawned git forty-three times to build the
//! repositories they test against — the same six lines rewritten, with no agreement on
//! whether a commit is signed, dated or quiet, or on whether a failure says why. They are collapsed here so the gate in
//! `tests/suite/git_spawns.rs` can name three files without an allowlist of twenty-two exemptions
//! standing beside it.
//!
//! **These are fixtures, not the runner.** They deliberately do not go through [`super::run`]:
//! a fixture needs to write to the repository, has no revision to separate and no user
//! config to defend against, and running it through the thing under test would mean a bug in
//! the runner could build a repository that hides it. [`git`] here spawns directly and
//! asserts, which is what a fixture owes.
//!
//! Integration tests under `tests/` cannot reach a `#[cfg(test)]` module of the library, so
//! they have the same helpers in `tests/common/git.rs`. Two copies, both named by the gate,
//! because the crate boundary leaves no third option.

use std::path::Path;
use std::process::Command;

/// The identity git reads from the environment ahead of any config (#1841).
///
/// [`init`] names the fixture's identity in local config, and an exported `GIT_AUTHOR_NAME`
/// outranks it — so a developer whose shell exports one saw fixture commits, and the commits
/// the code under test wrote, carry their name instead, and eleven assertions read that as a
/// defect. Removed from every spawn here, and from [`super::run`]'s in a test build only:
/// the released binary honours them on purpose (`cmd/cluster`'s `COMMITTER_NAME`).
///
/// The last two carry config rather than a name, and git ranks both above a repository's own
/// (#3133). Without the count, git reads none of the numbered `GIT_CONFIG_KEY_n`.
const INHERITED_IDENTITY: &[&str] = &[
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];

/// No config file but the repository's own (#3133): a person's `commit.gpgsign` changes the
/// hash of every commit a fixture makes. `tests/common/mod.rs` pins the same two for the
/// built binary.
const NO_CONFIG_FILES: &[(&str, &str)] = &[
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// Keep the shell's identity and config from a git this test build starts.
pub(crate) fn shield(cmd: &mut Command) {
    for k in INHERITED_IDENTITY {
        cmd.env_remove(k);
    }
    cmd.envs(NO_CONFIG_FILES.iter().copied());
}

fn command() -> Command {
    let mut cmd = Command::new("git");
    shield(&mut cmd);
    cmd
}

/// Run git in `dir` and assert it succeeded.
///
/// Dates are pinned by [`commit`] rather than here, so a caller reaching for this directly
/// gets the clock — which is right for `init` and `config` and wrong for a commit whose date
/// an assertion will read.
pub(crate) fn git(dir: &Path, args: &[&str]) {
    let out = command()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawning git {args:?}: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
}

/// Stdout of a git command in `dir`, trimmed. For a fixture that needs to read back a hash
/// it just created.
pub(crate) fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = command()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawning git {args:?}: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Take away the tree of `HEAD`, so that git still names the commit and cannot read what it
/// holds: a repository where git runs and fails, for the readers that used to take a failure
/// as an empty answer (#2703).
pub(crate) fn lose_head_tree(dir: &Path) {
    lose(dir, "HEAD^{tree}");
}

/// Take away the one object `rev` names, a commit, a tree or a blob, and leave the rest
/// (#3106).
pub(crate) fn lose(dir: &Path, rev: &str) {
    let oid = git_out(dir, &["rev-parse", "--verify", rev]);
    let object = dir.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    std::fs::remove_file(&object).unwrap_or_else(|e| panic!("{}: {e}", object.display()));
}

/// An initialized repository on `main` with an identity configured.
///
/// `-b main` rather than whatever `init.defaultBranch` says: half this suite asks about the
/// baseline by name, and a developer whose git defaults to `master` should not see different
/// failures from CI.
///
/// And no background maintenance, which writes and removes files in `.git` while a test reads
/// (#2955). In the repository's own config, so the git the code under test runs starts none.
pub(crate) fn init(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", FIXTURE_EMAIL]);
    git(dir, &["config", "user.name", FIXTURE_AUTHOR]);
    let config = dir.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n");
    std::fs::write(&config, text).unwrap();
}

/// The author every fixture commit carries. Named, because three tests assert who wrote a
/// commit, and an assertion against a bare `"T"` reads as a typo rather than as this.
pub(crate) const FIXTURE_AUTHOR: &str = "T";
pub(crate) const FIXTURE_EMAIL: &str = "t@t.co";

/// File names git writes as a C string unless it is asked with `-z`, and one a trim would change.
#[cfg(unix)]
pub(crate) const ODD: [&str; 6] = [
    "q\"uote",
    "back\\slash",
    "a\ttab",
    " lead",
    "x\u{1e}y",
    "z\u{1f}w",
];

/// The date every fixture commit carries unless one is given.
///
/// Fixed, because a commit stamped with the clock is a commit whose *shape* — its age, which
/// side of a TTL it falls on, how it sorts — changes between a developer's machine and a
/// runner in UTC.
pub(crate) const FIXTURE_DATE: &str = "2026-01-01T00:00:00Z";

/// Stage everything and commit at [`FIXTURE_DATE`].
pub(crate) fn commit(dir: &Path, msg: &str) {
    commit_at(dir, msg, FIXTURE_DATE);
}

/// Stage everything and commit at `date`, for the fixtures that assert about ordering or age.
pub(crate) fn commit_at(dir: &Path, msg: &str, date: &str) {
    git(dir, &["add", "-A"]);
    let out = command()
        .current_dir(dir)
        .args(["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", msg])
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap_or_else(|e| panic!("spawning git commit: {e}"));
    assert!(
        out.status.success(),
        "git commit -m {msg:?} failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
}

/// [`init`] plus one commit — the smallest repository that has a genesis.
pub(crate) fn repo(dir: &Path, genesis: &str) {
    init(dir);
    commit(dir, genesis);
}

/// Write a file, creating its parent directories.
pub(crate) fn write(dir: &Path, rel: &str, body: &str) {
    let p = dir.join(rel);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(p, body).unwrap();
}

/// Every setting git reads in a fixture is the repository's own, or one the runner passes it
/// with `-c`. [`an_exported_identity_does_not_reach_a_unit_test`] runs it where the shell has
/// more to give.
#[test]
fn a_fixture_reads_no_config_but_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path());
    const LIST: [&str; 3] = ["config", "--list", "--show-scope"];
    let built = git_out(tmp.path(), &LIST);
    let read = super::Git::new(tmp.path()).args(LIST).run().unwrap();
    let foreign = |said: &str, own: &[&str]| -> Vec<String> {
        said.lines()
            .filter(|l| !own.iter().any(|o| l.starts_with(o)))
            .map(str::to_string)
            .collect()
    };
    assert!(built.contains("local\tuser.name=T"), "{built}");
    assert_eq!(foreign(&built, &["local\t"]), [""; 0], "the fixture");
    let pinned = [
        "local\t",
        "command\tcore.quotepath=false",
        "command\tlog.showsignature=false",
    ];
    assert_eq!(foreign(&read, &pinned), [""; 0], "the runner");
}

/// The tests #1841 found, run again in a child of this test binary: with an identity exported,
/// and with one in every kind of config that outranks or joins a fixture's own (#3133).
///
/// A child process, because the condition is the *inherited* environment and setting it on
/// this process would race every other test thread. Each of these asserts who wrote or
/// committed a commit, or what config git read, so each fails if either call of [`shield`]
/// is undone.
#[test]
fn an_exported_identity_does_not_reach_a_unit_test() {
    const TESTS: &[&str] = &[
        "cmd::operational::tests::a_detached_writer_chains_commits_and_moves_no_ref",
        "cmd::operational::tests::an_operational_subject_writes_a_commit_authored_by_the_tool",
        "cmd::phases::tests::collect_phases_finds_a_remote_only_phase",
        "cmd::phases::tests::collect_phases_reports_unique_commits",
        "cmd::propose::write::tests::the_tool_authors_and_the_person_who_ran_it_commits",
        "git::fixture::a_fixture_reads_no_config_but_its_own",
    ];
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("gitconfig");
    std::fs::write(&file, "[user]\n\tname = Env Author\n").unwrap();
    let file = file.to_str().unwrap();
    let names = [
        ("GIT_AUTHOR_NAME", "Env Author"),
        ("GIT_AUTHOR_EMAIL", "author@env.invalid"),
        ("GIT_COMMITTER_NAME", "Env Committer"),
        ("GIT_COMMITTER_EMAIL", "committer@env.invalid"),
    ];
    let config = [
        ("GIT_CONFIG_COUNT", "2"),
        ("GIT_CONFIG_KEY_0", "user.name"),
        ("GIT_CONFIG_VALUE_0", "Env Author"),
        ("GIT_CONFIG_KEY_1", "include.path"),
        ("GIT_CONFIG_VALUE_1", file),
        ("GIT_CONFIG_PARAMETERS", "'user.email'='author@env.invalid'"),
        ("GIT_CONFIG_GLOBAL", file),
        ("GIT_CONFIG_NOSYSTEM", "0"),
        ("GIT_CONFIG_SYSTEM", file),
    ];
    let exe = std::env::current_exe().expect("this test binary");
    for (shell, env) in [("an identity", &names[..]), ("config", &config[..])] {
        let out = Command::new(&exe)
            .args(TESTS)
            .arg("--exact")
            .envs(env.iter().copied())
            .output()
            .expect("running this test binary again");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains(&format!(" {} passed;", TESTS.len())),
            "with {shell} exported:\n{stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
