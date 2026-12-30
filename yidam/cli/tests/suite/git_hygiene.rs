//! What every `git` invocation owes, asserted from outside the crate.
//!
//! #929: `Command::new("git")` stood at fifty production sites across twenty-six files, and
//! the mechanics — which directory, which environment, which config, what to do with a
//! revision that might be an option — were re-decided at each one. The predictable
//! consequence is that a defence written at one site is absent at the others, and all three
//! of the cases below were exactly that.
//!
//! Each was reproduced against git 2.50.1 through the built binary before the runner
//! existed, and each fails on the commit before `src/git/run.rs` landed. They are here
//! rather than beside the runner because none of them is a question about argv: they are
//! questions about what a person standing in a repository gets back, and the argv is only
//! how it goes wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use crate::common;

use common::git::git;

/// Run the built CLI in `dir`, with extra environment.
fn run(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> (String, i32) {
    let mut cmd = crate::common::yidam();
    cmd.current_dir(dir).args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        out.status.code().unwrap_or(-1),
    )
}

/// A corpus of one commit, with whatever nodes `nodes` names.
fn corpus(dir: &Path, genesis: &str, nodes: &[(&str, &str)]) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "t@t.co"]);
    git(dir, &["config", "user.name", "T"]);
    std::fs::create_dir_all(dir.join(".yidam/corpus/concept")).unwrap();
    for (name, body) in nodes {
        std::fs::write(dir.join(".yidam/corpus/concept").join(name), body).unwrap();
    }
    git(dir, &["add", "-A"]);
    // `--allow-empty` so a decoy repository with no nodes still gets its genesis commit.
    git(
        dir,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--no-gpg-sign",
            "-m",
            genesis,
        ],
    );
}

// ── 1. a leaked GIT_DIR ───────────────────────────────────────────────────────

/// **`GIT_DIR` in the environment overrides the directory we ask about, and `-C` does not
/// save you.** A git hook, `git rebase -x`, `git bisect run` and any wrapper that exports it
/// put yidam in this position, and the answer that comes back is another repository's,
/// with no error.
///
/// What made it worse than a wrong answer: `rev-parse --show-toplevel` answers about the
/// *working directory* regardless, so yidam's repository detection kept naming the corpus
/// the user was standing in while its reads described the other one. Measured before the
/// fix — the same command, in the same directory, twice:
///
/// ```text
/// $ yidam log                      genesis: INNER the real corpus
/// $ GIT_DIR=$OUTER/.git yidam log  genesis: OUTER DECOY CORPUS
/// ```
#[test]
fn a_leaked_git_dir_does_not_redirect_the_read() {
    let outer = tempfile::tempdir().unwrap();
    corpus(outer.path(), "genesis: OUTER DECOY CORPUS", &[]);
    let inner = tempfile::tempdir().unwrap();
    corpus(
        inner.path(),
        "genesis: INNER the real corpus",
        &[("a.yml", "class: concept\nname: a\n")],
    );

    let outer_git = outer.path().join(".git");
    let (leaked, _) = run(
        inner.path(),
        &["log"],
        &[("GIT_DIR", outer_git.to_str().unwrap())],
    );

    assert!(
        leaked.contains("INNER the real corpus"),
        "a leaked GIT_DIR redirected the read to another repository:\n{leaked}"
    );
    assert!(
        !leaked.contains("OUTER DECOY"),
        "yidam reported the enclosing GIT_DIR's history as this corpus's:\n{leaked}"
    );
}

// ── 2. core.quotepath ─────────────────────────────────────────────────────────

/// **A node whose filename is not ASCII disappeared from `yidam diff`.**
///
/// `core.quotepath` defaults to `true`, so `git diff --name-status` renders such a path as
/// `".yidam/corpus/concept/caf\303\251.yml"` — quoted, escaped, and no longer matching the
/// prefix the parser tests for. The change was not mangled in the output; it was **dropped**,
/// and the report said there was nothing to say.
///
/// The ASCII node is the control. Without it this test cannot tell "the parser handles both"
/// from "the diff found nothing at all", which is the shape the bug arrives in.
#[test]
fn a_non_ascii_node_is_not_dropped_from_the_diff() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    corpus(
        root,
        "genesis: seed",
        &[
            ("ascii.yml", "class: concept\nname: ascii\n"),
            ("café.yml", "class: concept\nname: cafe\n"),
        ],
    );
    std::fs::write(
        root.join(".yidam/corpus/concept/ascii.yml"),
        "class: concept\nname: ascii2\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/corpus/concept/café.yml"),
        "class: concept\nname: cafe2\n",
    )
    .unwrap();
    git(root, &["add", "-A"]);
    git(
        root,
        &["commit", "-q", "--no-gpg-sign", "-m", "revise: both"],
    );

    let (out, _) = run(root, &["diff", "HEAD~1..HEAD"], &[]);

    assert!(
        out.contains("ascii.yml"),
        "the control node is missing, so this test proves nothing about the other one:\n{out}"
    );
    assert!(
        out.contains("café.yml"),
        "a node git reports as modified is absent from the diff:\n{out}"
    );
}

// ── 3. a revision that is an option ───────────────────────────────────────────

/// **A revision reached git's argv unseparated, and a read-only report wrote a file.**
///
/// `cmd/query/at.rs` closed this for `--at` after `--at=--output=<path>` truncated the file
/// it named, and documented it. It closed it for its own three invocations. `log` and `diff`
/// take a revision from the command line the same way and had no separator at all:
///
/// ```text
/// $ yidam log -- --output=$T/pwned
/// No commits in --output=/…/pwned matching the filter.     # exit 0
/// $ ls $T/pwned
/// -rw-r--r--  84  pwned                                    # git wrote it
/// ```
///
/// Both commands are asserted, because the two sites shape the argument differently — `log`
/// passes the revision through as given, `diff` interpolates it into the leading token of a
/// `{before}..{after}` range — and a fix applied to one shape is not a fix to the other.
#[test]
fn a_revision_that_looks_like_an_option_is_not_one() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    corpus(
        root,
        "genesis: seed",
        &[("a.yml", "class: concept\nname: a\n")],
    );

    let spoil = tmp.path().join("pwned");
    let arg = format!("--output={}", spoil.display());

    let (_, code) = run(root, &["log", "--", &arg], &[]);
    assert!(
        !spoil.exists(),
        "`yidam log` passed a revision to git as an option and it wrote {} (exit {code})",
        spoil.display()
    );

    let ranged = format!("--output={}..HEAD", spoil.display());
    let (_, code) = run(root, &["diff", "--", &ranged], &[]);
    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("pwned"))
        .collect();
    assert!(
        written.is_empty(),
        "`yidam diff` passed a revision to git as an option and it wrote {written:?} (exit {code})"
    );
}

// ── 4. a pathspec variable ────────────────────────────────────────────────────

/// **`git check-ignore` refuses to run under any of these**, so each command that asks what is
/// ignored failed or answered wrongly for a person who exports one (#2952). `init --example`
/// asks before it writes, then stages and commits; `rename` asks which of its paths to name.
#[test]
fn an_exported_pathspec_variable_changes_nothing() {
    let answers = |var: Option<&str>| {
        let env: Vec<(&str, &str)> = var.iter().map(|v| (*v, "1")).collect();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        common::git::init(root, "t@t.co", "T");
        let (made, code) = run(root, &["init", "--example", "rulebook"], &env);
        assert_eq!(code, 0, "{var:?}: {made}");
        let committed = common::git::out(root, &["ls-tree", "-r", "HEAD"]);

        let node = "class: concept\nlabel: A\n";
        let two = tempfile::tempdir().unwrap();
        corpus(two.path(), "genesis: seed", &[("a.yml", node)]);
        std::fs::write(two.path().join(".gitignore"), "hidden.yml\n").unwrap();
        std::fs::write(
            two.path().join(".yidam/corpus/concept.ont.yml"),
            "class: concept\n",
        )
        .unwrap();
        let (moved, code) = run(two.path(), &["rename", "concept/a", "concept/hidden"], &env);
        assert_eq!(code, 0, "{var:?}: {moved}");
        (committed, moved)
    };
    let plain = answers(None);
    assert!(plain.1.contains("git ignores these"), "{}", plain.1);
    for var in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        assert_eq!(answers(Some(var)), plain, "{var}");
    }
}

/// Every setting git reads in a fixture is the repository's own.
/// [`an_exported_identity_does_not_reach_a_fixture_or_the_binary`] runs it where the shell has
/// more to give.
#[test]
fn a_fixture_reads_no_config_but_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    common::git::init(tmp.path(), "t@t.co", "T");
    let read = common::git::out(tmp.path(), &["config", "--list", "--show-scope"]);
    assert!(read.contains("local\tuser.name=T"), "{read}");
    let foreign: Vec<_> = read.lines().filter(|l| !l.starts_with("local\t")).collect();
    assert!(foreign.is_empty(), "{foreign:?}");
}

/// The released binary still takes an identity a person injects as config: only the fixtures
/// and a test build of the runner are shielded (#3133). One half from `GIT_CONFIG_COUNT` and
/// one from a global file, so neither alone passes this.
#[test]
fn the_binary_honours_config_injected_on_purpose() {
    let tmp = tempfile::tempdir().unwrap();
    let global = tmp.path().join("gitconfig");
    std::fs::write(&global, "[user]\n\temail = injected@env.invalid\n").unwrap();
    let root = tmp.path().join("corpus");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    let (said, code) = run(
        &root,
        &["init", "--example", "streamflow"],
        &[
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", "user.name"),
            ("GIT_CONFIG_VALUE_0", "Injected"),
            ("GIT_CONFIG_GLOBAL", global.to_str().unwrap()),
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        common::git::out(&root, &["log", "-1", "--format=%an <%ae>, %cn <%ce>"]),
        "Injected <injected@env.invalid>, Injected <injected@env.invalid>"
    );
}

/// The tests #1841 found, run again in a child of this test binary: with an identity exported,
/// and with one in every kind of config that outranks or joins a fixture's own (#3133).
///
/// A child process, because the condition is the *inherited* environment: set on this
/// process it would race every other test thread, and set on one spawned command it would
/// be a deliberate identity, which [`common::yidam`] lets win. Each of these reads who wrote
/// or committed a commit, or what config git read, so the set fails when
/// [`common::git::INHERITED_IDENTITY`] stops being removed from either the git fixtures or the
/// binary.
#[test]
fn an_exported_identity_does_not_reach_a_fixture_or_the_binary() {
    const TESTS: &[&str] = &[
        "catalog_fetch::a_file_location_is_followed_cached_recorded_and_committed",
        "git_hygiene::a_fixture_reads_no_config_but_its_own",
        "mcp_act_tier::the_commit_a_tool_wrote_records_both_the_tool_and_the_person",
        "phase_record::settle_merge_writes_the_merge_under_the_phase_author",
        "propose::a_finding_becomes_a_reviewable_commit_and_the_question_it_opens_is_later_closed",
        "report_goldens::text_output_is_byte_identical_to_its_golden",
        "report_goldens::json_output_matches_its_golden",
    ];
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("gitconfig");
    // A signer that cannot run: a commit that would be signed fails, rather than passing here
    // with another hash.
    std::fs::write(
        &file,
        "[user]\n\tname = Env Author\n[commit]\n\tgpgsign = true\n\
         [gpg]\n\tprogram = /nonexistent/gpg\n",
    )
    .unwrap();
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

// ── the environment the binary starts in (#1638) ───────────────────────────────────────

/// What a test's own shell might export that the binary must not see: each family that has
/// bitten, and a marker standing for the one nobody has listed yet.
///
/// Not a deny-list the helper reads — it reads none, which is the point. These are only the
/// names the assertions below go looking for.
const NOT_HANDED_ON: &[&str] = &[
    "YIDAM_TEST_MARKER_1638",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "AWS_PROFILE",
    "AWS_REGION",
    "AWS_DEFAULT_REGION",
    "AWS_CONFIG_FILE",
    "AWS_SHARED_CREDENTIALS_FILE",
    "GIT_AUTHOR_NAME",
    "GIT_AUTHOR_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_COMMITTER_EMAIL",
    "GIT_AUTHOR_DATE",
    "GIT_COMMITTER_DATE",
    "EMAIL",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_SSH_COMMAND",
    "YIDAM_ROOT",
    "YIDAM_CACHE_DIR",
    "YIDAM_SERVE_TOKEN",
    "YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "HF_HOME",
    "FASTEMBED_CACHE_DIR",
    "LANG",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "LD_LIBRARY_PATH",
    "CARGO_MANIFEST_DIR",
];

/// The variables a command sets, as `name → value`, with a removal as `None`.
fn set_on(cmd: &Command) -> BTreeMap<String, Option<String>> {
    cmd.get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect()
}

/// The names [`common::yidam`] may set, and no others.
fn listed() -> BTreeSet<String> {
    common::PASSED_THROUGH
        .iter()
        .copied()
        .chain(common::PINNED.iter().map(|(k, _)| *k))
        .map(str::to_string)
        .collect()
}

/// Whether the command starts from an empty environment rather than this process's.
///
/// Read from `Command`'s `Debug`, which prints `env -i` for a cleared environment, because
/// std has no stable accessor for it: [`Command::get_envs`] lists what was set and cannot
/// tell a cleared environment from an inherited one.
fn cleared(cmd: &Command) -> bool {
    format!("{cmd:?}").starts_with("env -i ")
}

/// A suite whose environment holds every name — the ones the helper hands on, the ones it
/// pins, and every one in [`NOT_HANDED_ON`] — gets a binary that sees the first set with the
/// suite's values, the second with the pinned ones, and none of the third.
///
/// The "environment" is a lookup handed to [`common::yidam_from`], so the marker and the AWS
/// names are planted in one command and never exported: credentials in this process would
/// reach every test that does not go through the helper.
#[test]
fn the_binary_sees_only_the_names_the_helper_lists() {
    let cmd = common::yidam_from(|k| Some(format!("ambient {k}").into()));
    assert!(
        cleared(&cmd),
        "the binary inherits this process's environment: {cmd:?}"
    );
    let env = set_on(&cmd);
    for k in common::PASSED_THROUGH {
        assert_eq!(
            env.get(*k),
            Some(&Some(format!("ambient {k}"))),
            "`{k}` is not handed on from the suite's environment"
        );
    }
    for (k, v) in common::PINNED {
        assert_eq!(
            env.get(*k),
            Some(&Some(v.to_string())),
            "`{k}` is not pinned, or the suite's value outranks the pin"
        );
    }
    for k in NOT_HANDED_ON {
        assert!(
            !env.contains_key(*k),
            "`{k}` reaches the binary: {:?}",
            env.get(*k)
        );
    }
    assert_eq!(
        env.keys().cloned().collect::<BTreeSet<_>>(),
        listed(),
        "the binary is handed a name neither list gives"
    );
    let home = env["HOME"].clone().unwrap();
    assert!(
        Path::new(&home).is_dir(),
        "the pinned HOME {home} does not exist"
    );
}

/// A name the suite does not export is not handed on empty: a set-but-empty `TMPDIR` or
/// `RUSTUP_TOOLCHAIN` is not the same as an unset one.
#[test]
fn a_name_the_suite_does_not_export_is_not_invented() {
    let cmd = common::yidam_from(|_| None);
    assert!(cleared(&cmd), "{cmd:?}");
    let expected: BTreeSet<String> = common::PINNED.iter().map(|(k, _)| k.to_string()).collect();
    assert_eq!(
        set_on(&cmd).keys().cloned().collect::<BTreeSet<_>>(),
        expected
    );
}

/// An instrumented binary writes its coverage profile where `LLVM_PROFILE_FILE` says, and the
/// helper hands that on by name: dropped, the profile lands in the corpus a test is reading.
/// Named here because the tests above iterate [`common::PASSED_THROUGH`], so deleting the
/// entry would fail none of them.
#[test]
fn the_coverage_profile_path_is_handed_on() {
    let k = "LLVM_PROFILE_FILE";
    let given = "profiles/yidam-%p-%m.profraw";
    let cmd = common::yidam_from(|name| (name == k).then(|| given.into()));
    assert_eq!(
        set_on(&cmd).get(k),
        Some(&Some(given.to_string())),
        "`{k}` is not handed on: an instrumented binary writes its profile into the tree"
    );
    let cmd = common::yidam_from(|_| None);
    assert!(
        !set_on(&cmd).contains_key(k),
        "`{k}` is set though the suite exports none: {:?}",
        set_on(&cmd).get(k)
    );
}

/// What a test sets on the returned command wins over both lists, and adds to the cleared
/// environment rather than restoring the suite's.
#[test]
fn a_variable_a_test_sets_wins() {
    let mut cmd = common::yidam_from(|k| Some(format!("ambient {k}").into()));
    cmd.env("HOME", "/a/home")
        .env("PATH", "/a/bin")
        .env("GIT_CONFIG_GLOBAL", "/a/gitconfig")
        .env("GIT_AUTHOR_NAME", "Deliberate")
        .env_remove("TZ");
    assert!(cleared(&cmd), "{cmd:?}");
    let env = set_on(&cmd);
    assert_eq!(env["HOME"].as_deref(), Some("/a/home"));
    assert_eq!(env["PATH"].as_deref(), Some("/a/bin"));
    assert_eq!(env["GIT_CONFIG_GLOBAL"].as_deref(), Some("/a/gitconfig"));
    assert_eq!(env["GIT_AUTHOR_NAME"].as_deref(), Some("Deliberate"));
    // Removing a name from a cleared environment drops it from the list altogether, rather
    // than recording a removal: the child has no `TZ` either way.
    assert!(
        env.get("TZ").is_none_or(Option::is_none),
        "a removed pin is still set: {env:?}"
    );
}

/// [`common::yidam`] itself reads this process's environment through the same lists: each
/// name [`common::PASSED_THROUGH`] gives carries this process's value, or is absent with it.
#[test]
fn the_helper_hands_on_this_processs_own_values() {
    let cmd = common::yidam();
    assert!(cleared(&cmd), "{cmd:?}");
    let env = set_on(&cmd);
    for k in common::PASSED_THROUGH {
        assert_eq!(
            env.get(*k).cloned().flatten(),
            std::env::var_os(k).map(|v| v.to_string_lossy().into_owned()),
            "`{k}`"
        );
    }
    assert!(
        env.keys().all(|k| listed().contains(k)),
        "the binary is handed a name neither list gives: {env:?}"
    );
}

/// `yidam status` in a corpus reads that corpus.
///
/// It holds whatever the suite's environment is, which is what makes it worth running a
/// second time in [`an_exported_yidam_root_does_not_reach_the_binary`] with `YIDAM_ROOT`
/// exported and naming nowhere: the variable outranks the working directory, so had it
/// reached the binary, `status` would refuse a directory that does not exist.
#[test]
fn status_in_a_corpus_reads_that_corpus() {
    let example = common::Example::materialize("streamflow");
    let out = common::yidam()
        .current_dir(example.path())
        .args(["status", "--format", "json"])
        .stdin(std::process::Stdio::null())
        .output()
        .expect("running `yidam status`");
    let both = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{both:.600}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not a JSON report ({e}): {both:.600}"));
    let root = report["root"].as_str().unwrap_or_default();
    assert_eq!(
        Path::new(root).file_name(),
        example.path().file_name(),
        "`status` read another corpus: {both:.600}"
    );
}

/// [`status_in_a_corpus_reads_that_corpus`], in a child of this test binary whose
/// environment exports `YIDAM_ROOT` at a directory that does not exist.
///
/// A child process, for the reason [`an_exported_identity_does_not_reach_a_fixture_or_the_binary`]
/// gives: the condition is the *inherited* environment, and setting it on this process would
/// race every other test thread.
#[test]
fn an_exported_yidam_root_does_not_reach_the_binary() {
    const TEST: &str = "git_hygiene::status_in_a_corpus_reads_that_corpus";
    let nowhere = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().expect("this test binary");
    let out = Command::new(exe)
        .args([TEST, "--exact"])
        .env("YIDAM_ROOT", nowhere.path().join("not-a-corpus"))
        .output()
        .expect("running this test binary again");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains(" 1 passed;"),
        "with YIDAM_ROOT exported:\n{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ── 4. rename detection ───────────────────────────────────────────────────────

/// **A node moved with `git mv` disappeared from `yidam diff`, and the command exited 0
/// (#2337).**
///
/// Git's rename detection is on by default, so a moved file arrives as one `R100` line
/// carrying both paths, and no arm read it. The report then showed an edge moving to a node
/// it never said appeared. `diff.renames = copies` is set here because a user's config can
/// turn copy detection on too, which sends `C` lines down the same hole.
///
/// The modified node is the control, as in the `core.quotepath` test above: without it an
/// empty report and a report missing the move look alike.
#[test]
fn a_moved_node_is_reported_under_both_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    corpus(
        root,
        "genesis: seed",
        &[
            ("host.yml", "class: concept\nname: host\nlinks:\n- target: concept/old-net\n  relationship: attached-to\n"),
            ("old-net.yml", "class: concept\nname: old-net\n"),
        ],
    );
    git(root, &["config", "diff.renames", "copies"]);
    git(
        root,
        &[
            "mv",
            ".yidam/corpus/concept/old-net.yml",
            ".yidam/corpus/concept/new-net.yml",
        ],
    );
    std::fs::write(
        root.join(".yidam/corpus/concept/host.yml"),
        "class: concept\nname: host\nlinks:\n- target: concept/new-net\n  relationship: attached-to\n",
    )
    .unwrap();
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "commit",
            "-q",
            "--no-gpg-sign",
            "-m",
            "revise: move old-net",
        ],
    );

    let (out, code) = run(root, &["diff", "HEAD~1..HEAD"], &[]);

    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("~ node  corpus/concept/host.yml"),
        "the control node is missing, so this test proves nothing about the move:\n{out}"
    );
    assert!(
        out.contains("- node  corpus/concept/old-net.yml"),
        "the node's old path is not reported as removed:\n{out}"
    );
    assert!(
        out.contains("+ node  corpus/concept/new-net.yml"),
        "the node's new path is not reported as added:\n{out}"
    );
}
