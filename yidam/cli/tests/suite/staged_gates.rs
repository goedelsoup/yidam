//! `--staged` on the corpus gates (RFC-0070, #1519).
//!
//! A commit is made from the index, and without this flag every gate reads the working tree.
//! A pre-commit hook running a gate as written then answers about the wrong tree. Both arms are
//! asserted for every gate, because a flag that ignored the index would pass one of them:
//! - a staged break with an unstaged fix fails `--staged` and passes without it;
//! - an unstaged break over a clean index does the reverse.
//!
//! A staged run checks the index inside a scratch worktree, so the rest of this file asserts
//! that the scratch tree never shows: not in what is printed, and not in `git worktree list`
//! afterwards.

use std::path::{Path, PathBuf};

use crate::common;

/// The three gates `doctor` counts, as each is invoked.
const GATES: &[&[&str]] = &[&["graph-check"], &["lint"], &["regen", "--check"]];

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic/repo")
}

fn copy_fixture(to: &Path) {
    let src = fixture_dir();
    for entry in walkdir::WalkDir::new(&src)
        .into_iter()
        .filter_map(Result::ok)
    {
        let dest = to.join(entry.path().strip_prefix(&src).unwrap());
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

fn git(root: &Path, args: &[&str]) {
    common::git::git_at(root, args, common::git::FIXTURE_DATE);
}

/// The reports fixture with every gate passing: its broken link fixed, a lint baseline, and
/// its REGEN blocks refreshed, all committed.
fn clean() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    copy_fixture(root);
    let low_flow = root.join(".yidam/corpus/concept/low-flow.yml");
    let text = std::fs::read_to_string(&low_flow).unwrap();
    std::fs::write(
        &low_flow,
        text.replace("assimilative-capacit.yml", "tailwater.yml"),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "fixture@yidam.test"]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "genesis: staged fixture"]);
    assert_eq!(run(root, &["lint", "--init-baseline"]).code, 0);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "observe: lint baseline"]);
    let fresh = run(root, &["regen", "--commit"]);
    assert_eq!(fresh.code, 0, "{}{}", fresh.stdout, fresh.stderr);
    for gate in GATES {
        let r = run(root, gate);
        assert_eq!(r.code, 0, "{gate:?} must pass on the fixture: {}", r.stdout);
    }
    tmp
}

/// An instance every gate fails on: a broken link for `graph-check`, an introduced finding
/// for `lint`, and a count the `status` block has not caught up with for `regen --check`.
const BREAK: &str = ".yidam/corpus/concept/extra.yml";
const BROKEN: &str = "class: concept\nlabel: Extra\nlinks:\n  - target: ../concept/nowhere.yml\n    relationship: relates-to\n";

fn run(root: &Path, args: &[&str]) -> common::Run {
    run_env(root, args, &[])
}

/// [`run`] with environment variables set, as a hook's environment sets them.
fn run_env(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> common::Run {
    let mut cmd = crate::common::yidam();
    cmd.current_dir(root).args(args).env_remove("YIDAM_ROOT");
    for (k, v) in env {
        cmd.env(k, v);
    }
    common::Run::of(&mut cmd)
}

fn staged<'a>(gate: &[&'a str]) -> Vec<&'a str> {
    let mut v = gate.to_vec();
    v.push("--staged");
    v
}

fn worktrees(root: &Path) -> usize {
    common::git::out(root, &["worktree", "list", "--porcelain"])
        .lines()
        .filter(|l| l.starts_with("worktree "))
        .count()
}

#[test]
fn a_staged_break_fails_staged_though_the_working_tree_is_fixed() {
    let tmp = clean();
    let root = tmp.path();
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    git(root, &["add", BREAK]);
    std::fs::remove_file(root.join(BREAK)).unwrap();
    for gate in GATES {
        let plain = run(root, gate);
        assert_eq!(
            plain.code, 0,
            "{gate:?} reads the working tree: {}",
            plain.stdout
        );
        let s = run(root, &staged(gate));
        assert_eq!(
            s.code, 1,
            "{gate:?} --staged must read the index: {}{}",
            s.stdout, s.stderr
        );
    }
}

#[test]
fn an_unstaged_break_passes_staged() {
    let tmp = clean();
    let root = tmp.path();
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    for gate in GATES {
        assert_eq!(
            run(root, gate).code,
            1,
            "{gate:?} reads the untracked break"
        );
        let s = run(root, &staged(gate));
        assert_eq!(
            s.code, 0,
            "{gate:?} --staged must leave out what is not staged: {}{}",
            s.stdout, s.stderr
        );
    }
}

/// A failing staged run names the repository, in text and JSON, and leaves only the
/// repository's own worktree behind.
#[test]
fn a_staged_run_names_the_repository_and_leaves_no_worktree() {
    let tmp = clean();
    let root = tmp.path();
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    git(root, &["add", BREAK]);
    let canonical = root.canonicalize().unwrap();
    for gate in GATES {
        for format in ["text", "json"] {
            let mut args = staged(gate);
            args.extend(["--format", format]);
            let r = run(root, &args);
            assert_eq!(r.code, 1, "{args:?}: {}{}", r.stdout, r.stderr);
            let both = format!("{}{}", r.stdout, r.stderr);
            assert!(
                !both.contains("yidam-staged"),
                "{args:?} named the scratch tree:\n{both}"
            );
            if format == "json" {
                let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
                assert_eq!(
                    v["root"].as_str().map(PathBuf::from),
                    Some(canonical.clone()),
                    "{args:?}"
                );
            }
        }
    }
    let r = run(root, &["graph-check", "--staged"]);
    assert!(
        r.stdout.contains(BREAK),
        "the break is named by its path: {}",
        r.stdout
    );
    assert_eq!(worktrees(root), 1, "a staged run left a worktree behind");
}

/// The hook #1519 asked for. `git commit -a` makes the commit from a temporary index named by
/// `GIT_INDEX_FILE`, so this is also the case where reading `.git/index` would be wrong.
#[cfg(unix)]
#[test]
fn a_pre_commit_hook_gates_the_commit_it_is_run_for() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = clean();
    let root = tmp.path();
    let hook = root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nset -e\n'{}' graph-check --staged\n",
            env!("CARGO_BIN_EXE_yidam")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    // A tracked instance broken in the working tree, committed with `-a`: refused.
    let low_flow = ".yidam/corpus/concept/low-flow.yml";
    let text = std::fs::read_to_string(root.join(low_flow)).unwrap();
    std::fs::write(
        root.join(low_flow),
        text.replace("tailwater.yml", "nowhere.yml"),
    )
    .unwrap();
    let refused = hooked(root, &["commit", "-a", "-q", "-m", "observe: break"]);
    assert!(
        !refused.status.success(),
        "the hook let a broken commit through"
    );

    // The same break left unstaged while another file is committed: let through.
    std::fs::write(root.join("NOTES.md"), "notes\n").unwrap();
    git(root, &["add", "NOTES.md"]);
    let passed = hooked(root, &["commit", "-q", "-m", "observe: notes"]);
    assert!(
        passed.status.success(),
        "the hook refused a commit of a clean index: {}",
        String::from_utf8_lossy(&passed.stderr)
    );
    assert_eq!(worktrees(root), 1);
}

/// A commit whose pre-commit hook starts the built binary, with git (and so the hook) in the
/// environment `common::yidam()` gives the binary (#1638).
fn hooked(root: &Path, args: &[&str]) -> std::process::Output {
    common::git::hooked_at(root, args, common::git::FIXTURE_DATE)
}

/// The reports fixture with its corpus at `sub/`, below the repository's top level, its broken
/// link fixed and committed. Only `graph-check` is asked of it.
fn nested() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sub = root.join("sub");
    copy_fixture(&sub);
    let low_flow = sub.join(".yidam/corpus/concept/low-flow.yml");
    let text = std::fs::read_to_string(&low_flow).unwrap();
    std::fs::write(
        &low_flow,
        text.replace("assimilative-capacit.yml", "tailwater.yml"),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "fixture@yidam.test"]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "genesis: nested fixture"]);
    let r = run(root, &["graph-check", "--root", "sub"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    tmp
}

/// `git commit -a` from a hook with `--root` below the top level. The break reaches the commit
/// only through the temporary index git hands the hook, and a relative `GIT_INDEX_FILE` read
/// against the corpus root would miss it.
#[cfg(unix)]
#[test]
fn a_pre_commit_hook_gates_a_commit_with_a_root_below_the_top_level() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = nested();
    let root = tmp.path();
    let hook = root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\nset -e\n'{}' graph-check --staged --root sub\n",
            env!("CARGO_BIN_EXE_yidam")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let low_flow = root.join("sub/.yidam/corpus/concept/low-flow.yml");
    let text = std::fs::read_to_string(&low_flow).unwrap();
    std::fs::write(&low_flow, text.replace("tailwater.yml", "nowhere.yml")).unwrap();
    let refused = hooked(root, &["commit", "-a", "-q", "-m", "observe: break"]);
    assert!(
        !refused.status.success(),
        "the hook let a broken commit through"
    );
    std::fs::write(root.join("NOTES.md"), "notes\n").unwrap();
    git(root, &["add", "NOTES.md"]);
    let passed = hooked(root, &["commit", "-q", "-m", "observe: notes"]);
    assert!(
        passed.status.success(),
        "the hook refused a commit of a clean index: {}",
        String::from_utf8_lossy(&passed.stderr)
    );
    assert_eq!(worktrees(root), 1);
}

/// Every file under `root`, `.git/index` included and the rest of `.git` left out, by content.
fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.path() != root.join(".git"))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).unwrap()))
        .collect();
    files.push((
        PathBuf::from(".git/index"),
        std::fs::read(root.join(".git/index")).unwrap(),
    ));
    files.sort();
    files
}

/// A staged run started with a hook's location variables set writes nothing of the person's:
/// not the commit's index, and not the working tree (RFC-0070 §2).
#[test]
fn a_staged_run_inside_a_hook_leaves_the_index_and_working_tree_alone() {
    let tmp = clean();
    let root = tmp.path();
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    git(root, &["add", BREAK]);
    std::fs::remove_file(root.join(BREAK)).unwrap();
    let before = snapshot(root);
    let git_dir = root.join(".git");
    for gate in GATES {
        let r = run_env(
            root,
            &staged(gate),
            &[
                ("GIT_DIR", &git_dir),
                ("GIT_INDEX_FILE", Path::new(".git/index")),
            ],
        );
        assert_eq!(r.code, 1, "{gate:?}: {}{}", r.stdout, r.stderr);
        let after = snapshot(root);
        let changed: Vec<_> = after
            .iter()
            .filter(|f| !before.contains(f))
            .chain(before.iter().filter(|f| !after.contains(f)))
            .map(|(p, _)| p.display().to_string())
            .collect();
        assert!(changed.is_empty(), "{gate:?} wrote {changed:?}");
    }
    assert_eq!(worktrees(root), 1);
}

/// The envelope's `root` is the one a working-tree run names, from a symlinked directory and
/// with `--root` below the top level.
#[test]
fn a_staged_run_names_the_root_a_working_tree_run_names() {
    fn json_root(r: &common::Run) -> String {
        let v: serde_json::Value = serde_json::from_str(&r.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", r.stdout, r.stderr));
        v["root"].as_str().unwrap().to_string()
    }
    let tmp = nested();
    let root = tmp.path();
    std::fs::write(root.join("sub").join(BREAK), BROKEN).unwrap();
    git(root, &["add", "-A"]);
    let args = ["graph-check", "--root", "sub", "--format", "json"];
    let plain = run(root, &args);
    let mut with = args.to_vec();
    with.push("--staged");
    let s = run(root, &with);
    assert_eq!(s.code, 1, "{}{}", s.stdout, s.stderr);
    assert!(!s.stdout.contains("yidam-staged"), "{}", s.stdout);
    assert_eq!(json_root(&s), json_root(&plain));

    #[cfg(unix)]
    {
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("link");
        std::os::unix::fs::symlink(root, &link).unwrap();
        let plain = run(&link, &args);
        let s = run(&link, &with);
        assert_eq!(s.code, 1, "{}{}", s.stdout, s.stderr);
        assert!(!s.stdout.contains("yidam-staged"), "{}", s.stdout);
        assert_eq!(json_root(&s), json_root(&plain));
    }
    assert_eq!(worktrees(root), 1);
}

/// A repository with an LFS filter and no LFS server. The smudge filter here fails unless git
/// is told to leave pointers alone, as `git-lfs` is by `GIT_LFS_SKIP_SMUDGE`, so the test
/// needs no `git-lfs` and no network.
#[test]
fn a_staged_run_does_not_smudge_lfs_files() {
    let tmp = clean();
    let root = tmp.path();
    git(root, &["config", "filter.lfs.clean", "cat"]);
    git(
        root,
        &[
            "config",
            "filter.lfs.smudge",
            "test \"$GIT_LFS_SKIP_SMUDGE\" = 1 && cat",
        ],
    );
    git(root, &["config", "filter.lfs.required", "true"]);
    std::fs::write(root.join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
    std::fs::write(root.join("data.bin"), "pointer\n").unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "observe: lfs file"]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    git(root, &["add", BREAK]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert_eq!(worktrees(root), 1);
}

#[test]
fn a_staged_run_refuses_an_unborn_head() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    copy_fixture(root);
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("nothing is committed yet"),
        "{}",
        r.stderr
    );
}

#[test]
fn a_staged_run_refuses_an_unmerged_index() {
    let tmp = clean();
    let root = tmp.path();
    git(root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(root.join("NOTES.md"), "side\n").unwrap();
    git(root, &["add", "NOTES.md"]);
    git(root, &["commit", "-q", "-m", "observe: side"]);
    git(root, &["checkout", "-q", "main"]);
    std::fs::write(root.join("NOTES.md"), "main\n").unwrap();
    git(root, &["add", "NOTES.md"]);
    git(root, &["commit", "-q", "-m", "observe: main"]);
    let merge = common::git::raw_at(root, &["merge", "-q", "side"], common::git::FIXTURE_DATE);
    assert!(!merge.status.success(), "the fixture needs a conflict");
    let r = run(root, &["lint", "--staged"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("unmerged paths"), "{}", r.stderr);
    assert_eq!(worktrees(root), 1);
}

/// `CI_GATES` in `doctor/scaffold.rs` and the commands that take `--staged` are one list (RFC-0070
/// §3). Read from the source, so the list is written once, and asked of the built binary in
/// both directions: a gate without the flag, and a flag on a command that is not a gate.
#[test]
fn the_corpus_gates_are_the_commands_that_take_staged() {
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/cmd/doctor/scaffold.rs"),
    )
    .unwrap();
    let start = src
        .find("const CI_GATES: &[&str] = &[")
        .expect("doctor/scaffold.rs declares CI_GATES");
    let list = &src[start..start + src[start..].find("];").unwrap()];
    let gates: std::collections::BTreeSet<String> = list
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|g| {
            g.split_whitespace()
                .nth(1)
                .expect("each gate is `yidam <command> …`")
                .to_string()
        })
        .collect();
    assert_eq!(gates.len(), 3, "read {gates:?} out of CI_GATES");

    let takes_staged: std::collections::BTreeSet<String> = common::commands()
        .into_iter()
        .filter(|cmd| common::takes_flag(&[cmd.as_str()], "staged"))
        .collect();
    assert_eq!(takes_staged, gates);
}

/// The sweep before a staged run leaves another user's run alone (#1703). pid 1 always runs
/// and, unless the tests run as root, may not be signalled; an exited child's pid is swept.
#[cfg(unix)]
#[test]
fn a_staged_run_sweeps_an_exited_runs_files_and_not_a_running_ones() {
    let tmp = clean();
    let root = tmp.path();
    let mut child = common::cleared("true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    let git_dir = root.join(".git");
    let others = git_dir.join("yidam-staged-1-index");
    let exited = git_dir.join(format!("yidam-staged-{dead}-index"));
    std::fs::write(&others, "").unwrap();
    std::fs::write(&exited, "").unwrap();
    let r = run(root, &["regen", "--check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(others.exists(), "pid 1's file was swept");
    assert!(!exited.exists(), "an exited run's file was left");
}

/// `lint --staged --root <dir>`, run from outside `<dir>`, lints what is staged in `<dir>`.
///
/// The process stands in a directory that is no repository, so a `--staged` that dropped the
/// flag has no tree to read and refuses with no report, and a refusal exits 1 as a failed gate
/// does, so the exit code cannot tell the two apart. What only the right root produces is a JSON
/// envelope on stdout that names `<dir>` as its root and carries the staged break. The break is
/// staged and gone from the working tree, so the index is what was read.
#[test]
fn a_staged_lint_reads_the_index_of_the_root_it_is_given() {
    let tmp = clean();
    let root = tmp.path();
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    git(root, &["add", BREAK]);
    std::fs::remove_file(root.join(BREAK)).unwrap();

    let elsewhere = tempfile::tempdir().unwrap();
    let root_arg = root.display().to_string();
    let r = run(
        elsewhere.path(),
        &["lint", "--staged", "--root", &root_arg, "--format", "json"],
    );
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    let v: serde_json::Value =
        serde_json::from_str(&r.stdout).unwrap_or_else(|e| panic!("{e}: {}{}", r.stdout, r.stderr));
    assert_eq!(
        v["root"].as_str().map(Path::new),
        Some(root),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert!(
        r.stdout.contains("extra"),
        "the staged break is not reported: {}",
        r.stdout
    );
}

/// The index holds what a sparse checkout leaves out of the working tree, and a commit would too,
/// so the gates read it (#2919).
#[test]
fn a_staged_run_reads_what_a_sparse_checkout_leaves_out() {
    let tmp = clean();
    let root = tmp.path();
    git(root, &["sparse-checkout", "set", "--cone", "docs"]);
    assert!(!root.join(".yidam/corpus/concept/low-flow.yml").exists());
    for gate in GATES {
        let staged = [gate, &["--staged"][..]].concat();
        let r = run(root, &staged);
        assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
    }
}

const CHECK: &[&str] = &["regen", "--check"];
const HELD: &str = "crates/held";

fn write_crate(dir: &Path, description: &str) {
    let text = format!("[package]\nname = \"held\"\ndescription = \"{description}\"\n");
    std::fs::write(dir.join("Cargo.toml"), text).unwrap();
}

/// [`clean`], with a crate in a submodule that `crates-index` lists. The submodule's origin is
/// the second directory.
fn with_a_crate_in_a_submodule() -> (tempfile::TempDir, tempfile::TempDir) {
    let tmp = clean();
    let root = tmp.path();
    let origin = tempfile::tempdir().unwrap();
    common::git::init(origin.path(), "fixture@yidam.test", "Fixture");
    write_crate(origin.path(), "First");
    git(origin.path(), &["add", "."]);
    git(origin.path(), &["commit", "-q", "-m", "establish: a crate"]);
    std::fs::create_dir_all(root.join("crates")).unwrap();
    let block = "# crates\n\n<!-- REGEN: yidam crates-index -->\nx\n<!-- /REGEN -->\n";
    std::fs::write(root.join("crates/README.md"), block).unwrap();
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let from = ["add", origin.path().to_str().unwrap(), HELD];
    git(root, &[&add[..], &from].concat());
    let held = root.join(HELD);
    git(&held, &["config", "user.email", "fixture@yidam.test"]);
    git(&held, &["config", "user.name", "Fixture"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "scaffold: a submodule"]);
    let fresh = run(root, &["regen", "--commit"]);
    assert_eq!(fresh.code, 0, "{}{}", fresh.stdout, fresh.stderr);
    let index = std::fs::read_to_string(root.join("crates/README.md")).unwrap();
    assert!(index.contains("First"), "{index}");
    (tmp, origin)
}

/// `regen --check` and `regen --check --staged` exit with these codes. Answers the staged run.
#[track_caller]
fn checks(root: &Path, plain: i32, in_index: i32) -> common::Run {
    let r = run(root, CHECK);
    assert_eq!(r.code, plain, "plain: {}{}", r.stdout, r.stderr);
    let r = run(root, &staged(CHECK));
    assert_eq!(r.code, in_index, "staged: {}{}", r.stdout, r.stderr);
    assert_eq!(worktrees(root), 1);
    r
}

/// Every file of the repository, git's own and the submodule's included, by content.
fn everything(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).unwrap()))
        .collect()
}

/// A block that lists a manifest in a submodule is current in the index as it is in the working
/// tree, and the run writes nothing in the submodule or its repository (#2946).
#[test]
fn a_staged_run_reads_a_submodule_that_a_block_lists() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let held = everything(&root.join(HELD));
    let modules = everything(&root.join(".git/modules"));
    let index = std::fs::read(root.join(".git/index")).unwrap();
    let r = run(root, &staged(CHECK));
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert_eq!(r.stderr, "");
    assert!(held == everything(&root.join(HELD)));
    assert!(modules == everything(&root.join(".git/modules")));
    assert!(index == std::fs::read(root.join(".git/index")).unwrap());
    checks(root, 0, 0);
    // git would otherwise look for the submodule's repository under the scratch worktree.
    git(root, &["config", "submodule.recurse", "true"]);
    checks(root, 0, 0);
}

/// The commit in the index is read, and neither the submodule's `HEAD` nor its files (#2946).
#[test]
fn a_staged_run_reads_a_submodule_at_the_commit_in_the_index() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let held = root.join(HELD);
    write_crate(&held, "Second");
    checks(root, 1, 0);
    git(&held, &["commit", "-q", "-a", "-m", "refine: the crate"]);
    checks(root, 1, 0);
    git(root, &["add", HELD]);
    checks(root, 1, 1);
    assert_eq!(run(root, &["regen"]).code, 0);
    checks(root, 0, 1);
    git(root, &["add", "crates/README.md"]);
    checks(root, 0, 0);
    git(&held, &["checkout", "-q", "HEAD~1"]);
    checks(root, 1, 0);
}

/// Stage `commit` for the submodule at `path`, whatever is checked out there.
fn stage_link(root: &Path, commit: &str, path: &str) {
    let link = format!("160000,{commit},{path}");
    git(root, &["update-index", "--add", "--cacheinfo", &link]);
}

/// Write and stage a `crates-index` block that lists nothing.
fn stage_an_empty_block(root: &Path) {
    let block =
        "# crates\n\n<!-- REGEN: yidam crates-index -->\n_No crates yet._\n<!-- /REGEN -->\n";
    std::fs::write(root.join("crates/README.md"), block).unwrap();
    git(root, &["add", "crates/README.md"]);
}

/// The staged check is refused, naming the submodule and the block that reads it.
#[track_caller]
fn is_refused(r: &common::Run, path: &str) {
    assert_eq!(r.code, 2, "{}{}", r.stdout, r.stderr);
    let (submodule, block) = (
        format!("the submodule at {path} at "),
        "read by the `crates-index` block in crates/README.md",
    );
    assert!(r.stderr.contains(&submodule), "{}", r.stderr);
    assert!(r.stderr.contains(block), "{}", r.stderr);
    assert!(!r.stderr.contains("yidam-staged"), "{}", r.stderr);
    assert_eq!(r.stdout, "");
}

const WARNED: &str = "warning: not every file of the submodule at ";

const ABSENT: &str = "1111111111111111111111111111111111111111";

/// Where this clone lacks the commit, a block that reads there cannot be judged, whether or not
/// it lists the crate. A run that reads nothing there warns (#2946).
#[test]
fn a_staged_run_is_refused_where_a_block_reads_a_commit_that_is_not_here() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    stage_link(root, ABSENT, HELD);
    is_refused(&checks(root, 0, 2), HELD);
    stage_an_empty_block(root);
    is_refused(&checks(root, 1, 2), HELD);
    for gate in [
        &["lint"][..],
        &["graph-check"],
        &["regen", "status", "--check"],
    ] {
        let r = run(root, &staged(gate));
        assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
        let said = format!("{WARNED}{HELD} could be read at 11111111");
        assert!(r.stderr.contains(&said), "{gate:?}: {}", r.stderr);
    }
}

/// A submodule that no block reads does not stop a commit, wherever it is missing (#2946).
#[test]
fn a_staged_run_passes_where_no_block_reads_the_missing_submodule() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    for path in ["vendor/lib", "crates/deep/er"] {
        stage_link(root, ABSENT, path);
        let r = checks(root, 0, 0);
        assert!(
            r.stderr.contains(&format!("{WARNED}{path} ")),
            "{}",
            r.stderr
        );
    }
}

/// A submodule staged at a path with no checkout, and one whose `.git` leads nowhere (#2946).
#[test]
fn a_staged_run_is_refused_where_a_submodule_cannot_be_opened() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let commit = common::git::out(&root.join(HELD), &["rev-parse", "HEAD"]);
    stage_link(root, &commit, "crates/added");
    is_refused(&checks(root, 0, 2), "crates/added");
    git(root, &["rm", "-q", "--cached", "crates/added"]);
    checks(root, 0, 0);
    let link = root.join(HELD).join(".git");
    std::fs::write(&link, "gitdir: ../../nowhere\n").unwrap();
    is_refused(&run(root, &staged(CHECK)), HELD);
    std::fs::remove_file(&link).unwrap();
    is_refused(&run(root, &staged(CHECK)), HELD);
}

/// `crates` is itself a submodule, and the crate its block lists is in another inside it. The
/// inner one is left empty, so the block cannot be judged (#2946).
#[test]
fn a_staged_run_is_refused_where_a_block_reads_an_inner_submodule() {
    let (tmp, origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let outer = tempfile::tempdir().unwrap();
    common::git::init(outer.path(), "fixture@yidam.test", "Fixture");
    let readme = "crates/README.md";
    std::fs::copy(root.join(readme), outer.path().join("README.md")).unwrap();
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let held = ["add", origin.path().to_str().unwrap(), "held"];
    git(outer.path(), &[&add[..], &held].concat());
    git(outer.path(), &["add", "-A"]);
    git(outer.path(), &["commit", "-q", "-m", "scaffold: crates"]);
    git(root, &["rm", "-q", "-r", "-f", "crates"]);
    let _ = std::fs::remove_dir_all(root.join("crates"));
    git(root, &["commit", "-q", "-m", "refine: crates move"]);
    let from = outer.path().to_str().unwrap();
    let crates = ["add", "--name", "outer", from, "crates"];
    git(root, &[&add[..], &crates].concat());
    let inner = ["update", "--init", "--recursive"];
    git(root, &[&add[..], &inner].concat());
    is_refused(&checks(root, 0, 2), HELD);
    // The block is in the submodule that is missing, and is read where it is.
    stage_link(root, ABSENT, "crates");
    is_refused(&checks(root, 0, 2), "crates");
}

/// A submodule that is not checked out here is empty for both forms, and they agree (#2946).
#[test]
fn a_staged_run_agrees_where_a_submodule_is_not_checked_out() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    git(root, &["submodule", "--quiet", "deinit", "-f", HELD]);
    let r = checks(root, 1, 1);
    assert!(!r.stderr.contains("warning"), "{}", r.stderr);
    stage_an_empty_block(root);
    let r = checks(root, 0, 0);
    assert!(!r.stderr.contains("warning"), "{}", r.stderr);
}

/// The next commit holds no submodule that is staged for removal, though its files are still
/// here (#2946).
#[test]
fn a_staged_run_leaves_out_a_submodule_staged_for_removal() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    git(root, &["rm", "-q", "--cached", HELD]);
    assert!(root.join(HELD).join("Cargo.toml").exists());
    checks(root, 0, 1);
}

/// A submodule inside a submodule stays empty. Below where the block reads, that is a warning
/// and the outer one is still read (#2946).
#[test]
fn a_staged_run_reads_a_submodule_that_holds_another() {
    let (tmp, origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let held = root.join(HELD);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let from = ["add", origin.path().to_str().unwrap(), "inner"];
    git(&held, &[&add[..], &from].concat());
    git(&held, &["commit", "-q", "-m", "scaffold: an inner one"]);
    git(root, &["add", HELD]);
    for recurse in ["false", "true"] {
        for dir in [root, held.as_path()] {
            git(dir, &["config", "submodule.recurse", recurse]);
        }
        let r = checks(root, 0, 0);
        assert!(
            r.stderr.contains(&format!("{WARNED}{HELD}/inner ")),
            "{}",
            r.stderr
        );
    }
}

/// A submodule that is a partial clone is read without a fetch, so a hook works offline. A file
/// it lacks stops the run where a block reads that file, and nowhere else (#2946).
#[test]
fn a_staged_run_fetches_nothing_into_a_partial_submodule() {
    let (tmp, origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let held = root.join(HELD);
    write_crate(origin.path(), "Second");
    git(origin.path(), &["commit", "-q", "-a", "-m", "refine: it"]);
    let second = common::git::out(origin.path(), &["rev-parse", "HEAD"]);
    write_crate(origin.path(), "First");
    std::fs::write(origin.path().join("notes.txt"), "Not a manifest.\n").unwrap();
    git(origin.path(), &["add", "."]);
    git(origin.path(), &["commit", "-q", "-m", "refine: back"]);
    let third = common::git::out(origin.path(), &["rev-parse", "HEAD"]);
    git(origin.path(), &["config", "uploadpack.allowFilter", "true"]);
    git(&held, &["config", "remote.origin.promisor", "true"]);
    let filter = ["config", "remote.origin.partialclonefilter", "blob:none"];
    git(&held, &filter);
    git(&held, &["fetch", "-q", "--filter=blob:none", "origin"]);
    let missing = || {
        let args = ["rev-list", "--objects", "--missing=print", &third];
        let all = common::git::out(&held, &args);
        all.lines().filter(|l| l.starts_with('?')).count()
    };
    assert_eq!(missing(), 2, "the fixture needs blobs that are not here");
    stage_link(root, &second, HELD);
    is_refused(&checks(root, 0, 2), HELD);
    stage_link(root, &third, HELD);
    let r = checks(root, 0, 0);
    assert!(r.stderr.contains(WARNED), "{}", r.stderr);
    assert_eq!(missing(), 2, "a staged run fetched a blob");
}

/// A path that leaves the scratch checkout is skipped (#2946).
#[cfg(unix)]
#[test]
fn a_path_that_leaves_the_scratch_checkout_is_skipped() {
    let (tmp, origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let probe = tempfile::tempdir_in(root.parent().unwrap()).unwrap();
    std::fs::write(probe.path().join("case"), "").unwrap();
    let one_place = probe.path().join("CASE").exists();

    let start = ["phase", "start", "look", "--type", "inquiry"];
    let r = run(root, &start);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    git(root, &["switch", "-q", "phase/look"]);

    let elsewhere = tempfile::tempdir().unwrap();
    let target = probe.path().join("target");
    std::fs::write(&target, elsewhere.path().to_str().unwrap()).unwrap();
    let blob = common::git::out(root, &["hash-object", "-w", target.to_str().unwrap()]);
    let commit = common::git::out(origin.path(), &["rev-parse", "HEAD"]);
    stage_link(root, &commit, "Zed/b");
    let link = format!("120000,{blob},zed");
    git(root, &["update-index", "--add", "--cacheinfo", &link]);
    git(root, &["commit", "-q", "-m", "scaffold: two names"]);
    std::fs::create_dir(root.join("Zed")).unwrap();
    let from = origin.path().to_str().unwrap();
    git(root, &["clone", "-q", from, "Zed/b"]);

    let r = run(root, &["phase", "settle"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let r = run(root, &staged(CHECK));
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let warned = r.stderr.contains(&format!("{WARNED}Zed/b "));
    assert_eq!(warned, one_place, "{}", r.stderr);
    let made: Vec<_> = std::fs::read_dir(elsewhere.path()).unwrap().collect();
    assert!(made.is_empty(), "{made:?}");
    assert_eq!(worktrees(root), 1);
}

/// Each gate, run with `--staged` and `args`, is refused with every one of `says`. It prints no
/// report, and leaves `left` worktrees.
fn each_is_refused(root: &Path, args: &[&str], says: &[&str], left: usize) {
    for gate in GATES {
        let r = run(root, &[&staged(gate), args].concat());
        assert_eq!(r.code, 2, "{gate:?}: {}{}", r.stdout, r.stderr);
        assert_eq!(r.stdout, "", "{gate:?}");
        for text in says {
            assert!(r.stderr.contains(text), "{gate:?}, {text}: {}", r.stderr);
        }
        assert!(!r.stderr.contains("yidam-staged"), "{}", r.stderr);
        assert_eq!(worktrees(root), left);
    }
}

/// [`each_is_refused`] because the corpus at `at` is in the working tree and not in the index.
fn is_not_staged(root: &Path, args: &[&str], at: &Path) {
    let at = format!("{} is not staged", at.canonicalize().unwrap().display());
    each_is_refused(root, args, &[&at, "git add .yidam"], 1);
}

/// A repository with one commit, which holds no corpus.
fn without_a_corpus(root: &Path) {
    common::git::init(root, "fixture@yidam.test", "Fixture");
    std::fs::write(root.join("NOTES.md"), "notes\n").unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "genesis: no corpus"]);
}

/// A corpus at the top of a repository and not in the index is not read (#2957). The scratch tree
/// is under `.git`, so the nearest corpus above it is the working tree's.
#[test]
fn a_staged_run_is_refused_where_the_corpus_is_not_staged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    without_a_corpus(root);
    copy_fixture(root);
    is_not_staged(root, &[], root);
    is_not_staged(root, &["--root", "."], root);
    // An index git has not written yet is empty.
    std::fs::remove_file(root.join(".git/index")).unwrap();
    is_not_staged(root, &[], root);
}

/// Nor is one that is staged for deletion, with its files still here (#2957).
#[test]
fn a_staged_run_is_refused_where_the_corpus_is_staged_for_deletion() {
    let tmp = clean();
    let root = tmp.path();
    git(root, &["rm", "-r", "-q", "--cached", ".yidam"]);
    is_not_staged(root, &[], root);
    // The whole index, so it is empty.
    git(root, &["rm", "-r", "-q", "--cached", "."]);
    is_not_staged(root, &[], root);
}

/// A corpus in `sub/` that is not in the index is said to be that, and not to be outside a
/// repository (#2957).
#[test]
fn a_staged_run_is_refused_where_a_corpus_below_the_top_level_is_not_staged() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    without_a_corpus(root);
    let sub = root.join("sub");
    copy_fixture(&sub);
    is_not_staged(root, &["--root", "sub"], &sub);

    let tmp = nested();
    let root = tmp.path();
    git(root, &["rm", "-r", "-q", "--cached", "sub"]);
    is_not_staged(root, &["--root", "sub"], &root.join("sub"));
}

/// A `.yidam` that is a link out of the repository is read by no staged run, for the commit holds
/// the link alone. One that leads to a directory of the repository is read (#2957).
#[cfg(unix)]
#[test]
fn a_staged_run_is_refused_where_a_link_leads_to_the_corpus() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let root = &dir.join("repo");
    std::fs::create_dir(root).unwrap();
    without_a_corpus(root);
    copy_fixture(&dir.join("shared"));
    let link = root.join(".yidam");
    let shared = dir.join("shared/.yidam");
    for to in [shared.as_path(), Path::new("../shared/.yidam")] {
        std::os::unix::fs::symlink(to, &link).unwrap();
        git(root, &["add", ".yidam"]);
        let to = format!(".yidam leads to {}", shared.display());
        each_is_refused(root, &[], &[LEADS_OUT, &to], 1);
        std::fs::remove_file(&link).unwrap();
    }
    copy_fixture(&root.join("inside"));
    std::os::unix::fs::symlink("inside/.yidam", &link).unwrap();
    git(root, &["add", "-A"]);
    let r = run(root, &["graph-check", "--staged"]);
    assert!(r.stdout.contains("Checked 4 instances"), "{}", r.stderr);
}

/// Each gate is refused with every one of `says`. Then run, in `dir`, the first git command that the
/// refusal names, and each gate passes (#2995).
#[track_caller]
fn the_step_helps(root: &Path, dir: &Path, args: &[&str], says: &[&str]) {
    each_is_refused(root, args, says, 1);
    let said = run(root, &[&staged(GATES[0]), args].concat()).stderr;
    let (_, step) = said.split_once("`git ").expect(&said);
    let (step, _) = step.split_once('`').unwrap();
    let step: Vec<&str> = step.split(' ').collect();
    git(
        dir,
        &[&["-c", "protocol.file.allow=always"], &step[..]].concat(),
    );
    for gate in GATES {
        let r = run(root, &[&staged(gate), args].concat());
        assert_eq!(
            r.code, 0,
            "{gate:?} after {step:?}: {}{}",
            r.stdout, r.stderr
        );
    }
}

/// A corpus that git ignores is staged only with `-f`. One that is deleted has nothing to stage, and
/// is restored from `HEAD`, whether or not an ignored file is left where it was (#2995).
#[test]
fn journey_smoke_a_staged_run_names_a_step_for_a_corpus_ignored_or_deleted() {
    let tmp = clean();
    let root = tmp.path();
    let deleted = ["is staged for deletion", "`git commit --no-verify`"];
    git(root, &["rm", "-r", "-q", ".yidam"]);
    the_step_helps(root, root, &[], &deleted);
    std::fs::write(root.join(".git/info/exclude"), ".yidam/cache/\n").unwrap();
    git(root, &["rm", "-r", "-q", ".yidam"]);
    std::fs::create_dir_all(root.join(".yidam/cache")).unwrap();
    std::fs::write(root.join(".yidam/cache/x"), "x\n").unwrap();
    the_step_helps(root, root, &[], &deleted);

    std::fs::write(root.join(".git/info/exclude"), ".yidam\n").unwrap();
    // Its files are still here, so it is not deleted, though `HEAD` has it and the index does not.
    for commit in [false, true] {
        git(root, &["rm", "-r", "-q", "--cached", ".yidam"]);
        if commit {
            git(root, &["commit", "-q", "-m", "retire: the corpus"]);
        }
        the_step_helps(root, root, &[], &["is not staged", "git ignores it"]);
    }
    std::fs::remove_dir_all(root.join(".yidam")).unwrap();
    git(root, &["rm", "-r", "-q", "--cached", ".yidam"]);
    std::fs::create_dir(root.join(".yidam")).unwrap();
    each_is_refused(root, &[], &["There is no file in .yidam to stage"], 1);
}

/// The directory that `--root` names can go with its corpus (#2995).
#[test]
fn a_staged_run_says_that_a_corpus_below_the_top_level_is_deleted() {
    let tmp = nested();
    let root = tmp.path();
    git(root, &["rm", "-r", "-q", "sub"]);
    assert!(!root.join("sub").exists());
    let says = ["is staged for deletion", "--worktree sub/.yidam`"];
    each_is_refused(root, &["--root", "sub"], &says, 1);
    git(
        root,
        &[
            "restore",
            "--source=HEAD",
            "--staged",
            "--worktree",
            "sub/.yidam",
        ],
    );
    let r = run(root, &["graph-check", "--staged", "--root", "sub"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// A link whose end is here and not in the index stays in the commit, so what it leads to is what has
/// to be staged. The gates passed on a `.yidam/corpus` like that (#2995).
#[cfg(unix)]
#[test]
fn a_staged_run_says_to_stage_what_the_corpus_link_leads_to() {
    for (link, text) in [(".yidam", "kb/held"), (".yidam/corpus", "../kb/held")] {
        let tmp = clean();
        let root = tmp.path();
        let held = root.join("kb/held");
        std::fs::create_dir(root.join("kb")).unwrap();
        let link_at = root.join(link);
        std::fs::rename(&link_at, &held).unwrap();
        relink(text, &link_at);
        git(root, &["rm", "-r", "-q", "--cached", ".yidam"]);
        git(root, &["add", ".yidam"]);
        let what = format!("is not staged whole: {link} is a link to kb/held, and the index");
        the_step_helps(root, root, &[], &[&what, "`git add kb/held`"]);
        git(root, &["rm", "-r", "-q", "--cached", "kb"]);
        std::fs::write(root.join(".git/info/exclude"), "kb/\n").unwrap();
        the_step_helps(root, root, &[], &[&what, "`git add -f kb/held`"]);
        git(root, &["rm", "-r", "-q", "--cached", "kb"]);
        common::git::init(&root.join("kb"), "fixture@yidam.test", "Fixture");
        let other = "kb/held is in another git repository";
        each_is_refused(root, &[], &[&what, other], 1);
    }
}

/// Two names in a submodule that differ in case are one file on some disks, and git then fails with
/// nothing missing. The corpus beside them was refused (#2995).
#[test]
fn a_staged_run_reads_a_submodule_with_two_names_that_differ_in_case() {
    let (tmp, _origin) = with_a_submodule_at(".yidam");
    let root = tmp.path();
    let held = root.join(".yidam");
    for name in ["docs/Read", "docs/read"] {
        let text = tmp.path().join(".git/text");
        std::fs::write(&text, name).unwrap();
        let blob = common::git::out(&held, &["hash-object", "-w", text.to_str().unwrap()]);
        let file = format!("100644,{blob},{name}");
        git(&held, &["update-index", "--add", "--cacheinfo", &file]);
    }
    git(&held, &["commit", "-q", "-m", "observe: two names"]);
    git(root, &["add", ".yidam"]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert_eq!(r.stderr, "");
}

/// git does not check a submodule out again where its `.git` leads nowhere, so the refusal says to
/// move it first (#2995).
#[test]
fn a_staged_run_says_to_move_a_submodule_whose_git_file_leads_nowhere() {
    let (tmp, origin) = with_a_submodule_at(".yidam");
    let root = tmp.path();
    let held = root.join(".yidam");
    std::fs::write(held.join(".git"), "gitdir: ../nowhere\n").unwrap();
    let says = [
        UNREAD_CORPUS,
        "The .git in .yidam leads nowhere. Move .yidam out",
    ];
    each_is_refused(root, &[], &says, 1);
    std::fs::rename(&held, origin.path().join("aside")).unwrap();
    let update = ["submodule", "--quiet", "update", "--init", ".yidam"];
    git(
        root,
        &[&["-c", "protocol.file.allow=always"], &update[..]].concat(),
    );
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// What is said of a corpus with a link that leads out of the commit.
#[cfg(unix)]
const LEADS_OUT: &str = "is not all in the commit, for a link leads out of it:";

/// Make `link` a link that holds `text`, in the place of what is there.
#[cfg(unix)]
fn relink(text: impl AsRef<Path>, link: &Path) {
    if link.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        std::fs::remove_dir_all(link).unwrap();
    } else {
        let _ = std::fs::remove_file(link);
    }
    std::os::unix::fs::symlink(text, link).unwrap();
}

/// Put `root` back as `HEAD` has it.
#[cfg(unix)]
fn put_back(root: &Path) {
    git(root, &["reset", "-q", "--hard"]);
    git(root, &["clean", "-q", "-f", "-d"]);
}

/// No gate reads through a link of the corpus that leads out of the commit, whatever it leads to
/// and however it is written. Each is refused, and the link and its end are named (#2985).
#[cfg(unix)]
#[test]
fn a_staged_run_is_refused_where_a_link_in_the_corpus_leads_out() {
    let tmp = clean();
    let root = &tmp.path().canonicalize().unwrap();
    let away = tempfile::tempdir_in(root.parent().unwrap()).unwrap();
    let away = &away.path().canonicalize().unwrap();
    copy_fixture(away);
    let corpus = away.join(".yidam/corpus");
    let beside = Path::new("../..").join(away.file_name().unwrap());
    let refuses = |links: &[(&str, &Path)], says: &[&str]| {
        for (link, text) in links {
            relink(text, &root.join(link));
        }
        git(root, &["add", "-A"]);
        each_is_refused(root, &[], &[&[LEADS_OUT], says].concat(), 1);
        put_back(root);
    };
    let at = |link: &str, to: &Path| format!("\n    {link} leads to {}", to.display());

    // A directory and one file, by an absolute link and by a relative one.
    let baseline = ".yidam/lint-baseline.yml";
    for (link, to) in [
        (".yidam/corpus", ".yidam/corpus"),
        (baseline, "docs/plan.md"),
    ] {
        let there = away.join(to);
        std::fs::create_dir_all(there.parent().unwrap()).unwrap();
        refuses(&[(link, &there)], &[&at(link, &there)]);
        refuses(&[(link, &beside.join(to))], &[&at(link, &there)]);
    }
    // From the scratch tree, which is deeper, this leads back into the working tree.
    let over = root.parent().unwrap().parent().unwrap().join("docs");
    let text = Path::new("../../../docs");
    refuses(&[(".yidam/corpus", text)], &[&at(".yidam/corpus", &over)]);
    // Through another link, and in a directory that a link of the corpus leads to.
    let through = at(".yidam/corpus", &corpus) + ", through hop";
    let links = [(".yidam/corpus", Path::new("../hop")), ("hop", &corpus)];
    refuses(&links, &[&through]);
    std::fs::create_dir(root.join("kb")).unwrap();
    let links = [(".yidam/corpus", Path::new("../kb")), ("kb/gauge", &corpus)];
    refuses(&links, &[&at("kb/gauge", &corpus)]);
    // It leads out whether or not something is there, and git's own directory is no part of it.
    let nowhere = Path::new("/nowhere/at/all");
    refuses(&[(".yidam/old", nowhere)], &[&at(".yidam/old", nowhere)]);
    let head = Path::new("../.git/HEAD");
    let to = at(".yidam/old", &root.join(".git/HEAD"));
    refuses(&[(".yidam/old", head)], &[&to]);
}

/// Each step that the refusal names makes the gates run (#2985).
#[cfg(unix)]
#[test]
fn a_link_out_of_the_commit_is_put_right_by_the_step_that_is_named() {
    let tmp = clean();
    let root = &tmp.path().canonicalize().unwrap();
    let (link, kb) = (root.join(".yidam/corpus"), root.join("kb"));
    let passes = || {
        for gate in GATES {
            let r = run(root, &staged(gate));
            assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
        }
    };
    // An absolute link into this working tree reads what is not staged.
    std::fs::rename(&link, &kb).unwrap();
    relink(&kb, &link);
    git(root, &["add", "-A"]);
    std::fs::write(kb.join("concept/extra.yml"), BROKEN).unwrap();
    let step = "Write .yidam/corpus as a link to ../kb, and stage it";
    each_is_refused(root, &[], &[LEADS_OUT, step], 1);
    relink("../kb", &link);
    git(root, &["add", ".yidam/corpus"]);
    passes();
    // Through a second link that stays in the commit, and with the unstaged break still there.
    relink("../hop", &link);
    relink("kb", &root.join("hop"));
    git(root, &["add", ".yidam/corpus", "hop"]);
    passes();

    put_back(root);
    let away = tempfile::tempdir().unwrap();
    let moved = away.path().join("plan.yml");
    let baseline = root.join(".yidam/lint-baseline.yml");
    std::fs::rename(&baseline, &moved).unwrap();
    relink(&moved, &baseline);
    git(root, &["add", "-A"]);
    let step = "Put a copy of what a link leads to in its place and stage that";
    each_is_refused(root, &[], &[LEADS_OUT, step], 1);
    std::fs::remove_file(&baseline).unwrap();
    std::fs::copy(&moved, &baseline).unwrap();
    git(root, &["add", "-A"]);
    passes();
}

/// A link that leads out of the commit from beside the corpus is left out of what a gate reads.
/// That stops the run where a block reads it, and is a warning elsewhere (#2985).
#[cfg(unix)]
#[test]
fn a_staged_run_reads_nothing_through_a_link_beside_the_corpus() {
    let tmp = clean();
    let root = &tmp.path().canonicalize().unwrap();
    let away = tempfile::tempdir().unwrap();
    let away = &away.path().canonicalize().unwrap();
    let said = |link: &str, to: &Path| format!("the link at {link} to {}", to.display());

    // A block that is stale where the link leads. The commit holds no block.
    let readme = away.join("README.md");
    let text = std::fs::read_to_string(root.join("README.md")).unwrap();
    std::fs::write(&readme, text.replace("nodes", "knots")).unwrap();
    relink(&readme, &root.join("README.md"));
    git(root, &["add", "-A"]);
    assert_eq!(run(root, CHECK).code, 1);
    let warning = format!("warning: {} leads out", said("README.md", &readme));
    for gate in GATES {
        let r = run(root, &staged(gate));
        assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(&warning), "{gate:?}: {}", r.stderr);
        assert!(!r.stderr.contains("yidam-staged"), "{}", r.stderr);
    }
    put_back(root);

    // A prose link is good where the file is here, and a clone has no such file.
    std::fs::write(away.join("plan.md"), "# Plan\n").unwrap();
    relink(away, &root.join("notes"));
    let low_flow = root.join(".yidam/catalog/stage-discharge.md");
    let text = std::fs::read_to_string(&low_flow).unwrap();
    std::fs::write(&low_flow, text + "\nSee [the plan](../../notes/plan.md).\n").unwrap();
    git(root, &["add", "-A"]);
    assert_eq!(run(root, &["lint"]).code, 0);
    let r = run(root, &["lint", "--staged"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("notes/plan.md"), "{}", r.stdout);
    assert!(r.stderr.contains(&said("notes", away)), "{}", r.stderr);
    put_back(root);

    // A crate behind a link to its directory, and behind one to its manifest.
    write_crate(away, "First");
    std::fs::create_dir_all(root.join(HELD)).unwrap();
    let (held, manifest) = (root.join(HELD), away.join("Cargo.toml"));
    for (link, to) in [(&held, away), (&held.join("Cargo.toml"), &manifest)] {
        if link != &held {
            std::fs::remove_file(&held).unwrap();
            std::fs::create_dir(&held).unwrap();
        }
        relink(to, link);
        stage_an_empty_block(root);
        assert_eq!(run(root, &["regen"]).code, 0);
        git(root, &["add", "-A"]);
        let r = checks(root, 0, 2);
        let named = said(link.strip_prefix(root).unwrap().to_str().unwrap(), to);
        let read = format!("{named}, read by the `crates-index` block in crates/README.md");
        assert!(r.stderr.contains(&read), "{}", r.stderr);
        for gate in [
            &["lint"][..],
            &["graph-check"],
            &["regen", "status", "--check"],
        ] {
            let r = run(root, &staged(gate));
            assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
            assert!(r.stderr.contains(&named), "{gate:?}: {}", r.stderr);
        }
    }
    put_back(root);

    // Nothing is read through one that leads nowhere, by either form.
    relink("/nowhere/at/all", &root.join("notes"));
    git(root, &["add", "-A"]);
    assert_eq!(run(root, &staged(CHECK)).stderr, "");
}

/// The links of a submodule are the corpus's too, once its files are written out (#2985).
#[cfg(unix)]
#[test]
fn a_staged_run_is_refused_where_a_link_in_a_submodule_leads_out() {
    let (tmp, _origin) = with_a_submodule_at(".yidam");
    let root = tmp.path();
    let held = root.join(".yidam");
    let away = tempfile::tempdir().unwrap();
    let away = away.path().canonicalize().unwrap().join("old.md");
    std::fs::write(&away, "old\n").unwrap();
    relink(&away, &held.join("old.md"));
    git(&held, &["add", "-A"]);
    git(&held, &["commit", "-q", "-m", "observe: a link"]);
    git(root, &["add", ".yidam"]);
    let named = format!(".yidam/old.md leads to {}", away.display());
    each_is_refused(root, &[], &[LEADS_OUT, &named], 1);
    // One that leaves the submodule and stays in the commit is read.
    relink("../docs", &held.join("old.md"));
    git(&held, &["commit", "-q", "-a", "-m", "refine: the link"]);
    git(root, &["add", ".yidam"]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// The refusal stops a commit from a hook, which git runs with its own index and directory set. No
/// scratch tree and no index copy is left (#2985).
#[cfg(unix)]
#[test]
fn a_hook_refuses_a_commit_with_a_link_that_leads_out() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = clean();
    let root = tmp.path();
    let hook = root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let yidam = env!("CARGO_BIN_EXE_yidam");
    std::fs::write(
        &hook,
        format!("#!/bin/sh\n'{yidam}' graph-check --staged\n"),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let away = tempfile::tempdir().unwrap();
    let corpus = root.join(".yidam/corpus");
    std::fs::rename(&corpus, away.path().join("corpus")).unwrap();
    relink(away.path().join("corpus"), &corpus);
    git(root, &["add", "-A"]);
    let refused = hooked(root, &["commit", "-q", "-m", "observe: a link"]);
    assert!(!refused.status.success());
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains(LEADS_OUT), "{said}");
    assert!(!said.contains("yidam-staged"), "{said}");
    assert_eq!(worktrees(root), 1);
    let left = std::fs::read_dir(root.join(".git")).unwrap();
    let names = left.map(|e| e.unwrap().file_name().into_string().unwrap());
    let left: Vec<_> = names.filter(|n| n.starts_with("yidam-")).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Git writes a link as a plain file where `core.symlinks` is off, which is the default on
/// Windows. Nothing is behind that, so the gate runs (#2985).
#[test]
fn journey_smoke_a_link_that_git_writes_as_a_file_leads_nowhere() {
    let tmp = clean();
    let root = tmp.path();
    git(root, &["config", "core.symlinks", "false"]);
    let away = tempfile::tempdir().unwrap();
    let text = away.path().join("text");
    std::fs::write(&text, "../../elsewhere").unwrap();
    let blob = common::git::out(root, &["hash-object", "-w", text.to_str().unwrap()]);
    let link = format!("120000,{blob},.yidam/old");
    git(root, &["update-index", "--add", "--cacheinfo", &link]);
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// The refusal of a repository with no corpus, with one above its scratch tree.
const NO_CORPUS: &str = "has no .yidam/ directory";

/// A repository with no corpus, nested in one that has one, does not have that one read (#2953).
#[test]
fn a_staged_run_does_not_read_the_corpus_around_the_repository() {
    let tmp = clean();
    let inner = tmp.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    without_a_corpus(&inner);
    let at = inner.canonicalize().unwrap();
    each_is_refused(&inner, &[], &[&format!("{} {NO_CORPUS}", at.display())], 1);
}

/// A linked worktree's scratch tree is under the main checkout's git directory. Where the worktree
/// has no corpus, the main checkout's is not read (#2953).
#[test]
fn a_staged_run_does_not_read_the_main_checkouts_corpus() {
    let tmp = clean();
    let root = tmp.path();
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().join("linked");
    let add = ["worktree", "add", "-q", "--detach"];
    git(root, &[&add[..], &[linked.to_str().unwrap()]].concat());
    git(&linked, &["rm", "-r", "-q", "."]);
    git(&linked, &["commit", "-q", "--allow-empty", "-m", "retire"]);
    let at = linked.canonicalize().unwrap();
    each_is_refused(&linked, &[], &[&format!("{} {NO_CORPUS}", at.display())], 2);
}

/// A corpus of which some files are staged is read as they are staged, at the top level and below
/// it (#2957).
#[test]
fn a_staged_run_reads_a_corpus_that_is_staged_in_part() {
    for at in ["", "sub"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        without_a_corpus(root);
        let corpus = root.join(at);
        copy_fixture(&corpus);
        std::fs::write(corpus.join(BREAK), BROKEN).unwrap();
        let fixture_node = corpus.join(".yidam/corpus/concept/low-flow.yml");
        git(root, &["add", fixture_node.to_str().unwrap()]);
        let args: &[&str] = if at.is_empty() { &[] } else { &["--root", at] };
        for gate in GATES {
            let r = run(root, &[&staged(gate), args].concat());
            assert_ne!(r.code, 2, "{gate:?}: {}{}", r.stdout, r.stderr);
            assert!(!r.stdout.contains("extra.yml"), "{gate:?}: {}", r.stdout);
        }
        let check = [&["graph-check", "--staged"], args].concat();
        let r = run(root, &check);
        assert!(r.stdout.contains("Checked 1 instances"), "{}", r.stdout);
        git(root, &["add", corpus.join(BREAK).to_str().unwrap()]);
        let r = run(root, &check);
        assert!(r.stdout.contains("extra.yml"), "{}", r.stdout);
    }
}

/// [`clean`], or [`nested`] for a path under `sub/`, with what is at `path` moved into a submodule
/// there. The submodule's origin is the second directory.
fn with_a_submodule_at(path: &str) -> (tempfile::TempDir, tempfile::TempDir) {
    let tmp = match path.starts_with("sub/") {
        true => nested(),
        false => clean(),
    };
    let root = tmp.path();
    let origin = tempfile::tempdir().unwrap();
    let from = origin.path().join("held");
    git(root, &["rm", "-r", "-q", "--cached", path]);
    std::fs::rename(root.join(path), &from).unwrap();
    common::git::init(&from, "fixture@yidam.test", "Fixture");
    git(&from, &["add", "-A"]);
    git(&from, &["commit", "-q", "-m", "genesis: what was here"]);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let held = ["add", "--force", from.to_str().unwrap(), path];
    git(root, &[&add[..], &held].concat());
    git(root, &["commit", "-q", "-m", "scaffold: a submodule"]);
    let held = root.join(path);
    git(&held, &["config", "user.email", "fixture@yidam.test"]);
    git(&held, &["config", "user.name", "Fixture"]);
    (tmp, origin)
}

/// The start of what is said of a corpus that is in a submodule and could not be read.
const UNREAD_CORPUS: &str = "is in a submodule that could not be read whole: ";

/// A corpus in a submodule at a commit that is not here is an empty directory in the scratch
/// tree, and each gate passed on it. So does each where it is the instances alone (#2995).
#[test]
fn a_staged_run_is_refused_where_the_corpus_is_a_submodule_it_cannot_read() {
    for (path, args) in [
        (".yidam", &[][..]),
        (".yidam/corpus", &[]),
        ("sub/.yidam", &["--root", "sub"]),
    ] {
        let (tmp, _origin) = with_a_submodule_at(path);
        let root = tmp.path();
        stage_link(root, ABSENT, path);
        let which = format!("{UNREAD_CORPUS}{path} at 11111111");
        let step = format!("`git submodule update --init {path}`");
        let says = [which.as_str(), &step, "without --staged"];
        each_is_refused(root, args, &says, 1);
    }
}

/// Nor is one read that was never checked out here, though the commit does not change it (#2995).
#[test]
fn a_staged_run_is_refused_where_the_corpus_is_a_submodule_not_checked_out() {
    for path in [".yidam", ".yidam/corpus"] {
        let (tmp, _origin) = with_a_submodule_at(path);
        let root = tmp.path();
        git(root, &["submodule", "--quiet", "deinit", "-f", path]);
        each_is_refused(root, &[], &[UNREAD_CORPUS, "submodule update --init"], 1);
    }
}

/// A corpus in a submodule is read at the commit in the index, and neither at the submodule's
/// `HEAD` nor from its files (#2995).
#[test]
fn a_staged_run_reads_a_corpus_in_a_submodule_at_the_commit_in_the_index() {
    let (tmp, _origin) = with_a_submodule_at(".yidam");
    let root = tmp.path();
    let held = root.join(".yidam");
    let check = |args: &[&str], code: i32| {
        let r = run(root, &[&["graph-check"], args].concat());
        assert_eq!(r.code, code, "{args:?}: {}{}", r.stdout, r.stderr);
        assert_eq!(r.stdout.contains("extra.yml"), code == 1, "{}", r.stdout);
        r.stdout
    };
    assert!(check(&["--staged"], 0).contains("Checked 4 instances"));
    std::fs::write(root.join(BREAK), BROKEN).unwrap();
    check(&[], 1);
    check(&["--staged"], 0);
    git(&held, &["add", "-A"]);
    git(&held, &["commit", "-q", "-m", "observe: a break"]);
    check(&["--staged"], 0);
    git(root, &["add", ".yidam"]);
    check(&["--staged"], 1);
    git(&held, &["checkout", "-q", "HEAD~1"]);
    check(&[], 0);
    check(&["--staged"], 1);
}

/// A corpus of which a partial clone lacks one file is not read whole. A file missing beside it is
/// only warned of (#2995).
#[cfg(unix)]
#[test]
fn a_staged_run_is_refused_where_part_of_the_corpus_is_missing() {
    let tmp = clean();
    let root = tmp.path();
    let origin = tempfile::tempdir().unwrap();
    let from = origin.path();
    std::fs::rename(root.join(".yidam"), from.join(".yidam")).unwrap();
    common::git::init(from, "fixture@yidam.test", "Fixture");
    git(from, &["add", "-A"]);
    git(from, &["commit", "-q", "-m", "genesis: a corpus"]);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    git(root, &["rm", "-r", "-q", "--cached", ".yidam"]);
    let kb = ["add", from.to_str().unwrap(), "kb"];
    git(root, &[&add[..], &kb].concat());
    std::os::unix::fs::symlink("kb/.yidam", root.join(".yidam")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "scaffold: a linked corpus"]);

    let held = root.join("kb");
    git(from, &["config", "uploadpack.allowFilter", "true"]);
    git(&held, &["config", "remote.origin.promisor", "true"]);
    let filter = ["config", "remote.origin.partialclonefilter", "blob:none"];
    git(&held, &filter);
    // Each commit adds one file that the clone does not get.
    let without = |file: &str| {
        std::fs::write(from.join(file), format!("# {file}\n")).unwrap();
        git(from, &["add", "-A"]);
        git(from, &["commit", "-q", "-m", "observe: a file"]);
        git(&held, &["fetch", "-q", "--filter=blob:none", "origin"]);
        stage_link(root, &common::git::out(from, &["rev-parse", "HEAD"]), "kb");
    };
    without("notes.md");
    let r = run(root, &["graph-check", "--staged"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("Checked 4 instances"), "{}", r.stdout);
    assert!(r.stderr.contains(&format!("{WARNED}kb ")), "{}", r.stderr);
    without(".yidam/catalog/more.md");
    let says = [&format!("{UNREAD_CORPUS}kb at ")[..], "without --staged"];
    each_is_refused(root, &[], &says, 1);
    // None of it is there, so the link leads nowhere in the staged tree.
    stage_link(root, ABSENT, "kb");
    each_is_refused(root, &[], &says, 1);
}

/// A submodule under `.yidam` that could not be read stops each gate that reads what it would hold,
/// and is a warning to the others (#2995, #2974).
#[test]
fn a_staged_run_judges_a_missing_submodule_by_what_the_gate_reads() {
    let tmp = clean();
    let root = tmp.path();
    for (path, readers) in [
        (".yidam/corpus/inner", &["graph-check", "lint", "regen"][..]),
        // No generator reads the catalog below its own directory.
        (".yidam/catalog/inner", &["lint"]),
        (".yidam/decisions/inner", &["lint"]),
        (".yidam/vendor/lib", &[]),
    ] {
        stage_link(root, ABSENT, path);
        for gate in GATES {
            let r = run(root, &staged(gate));
            let (code, said) = match (readers.contains(&gate[0]), gate[0]) {
                (true, "regen") => (2, format!("{path} at 11111111, read by the `status` block")),
                (true, name) => (2, format!("{path} at 11111111, read by `yidam {name}`")),
                (false, _) => (0, format!("{WARNED}{path} could be read")),
            };
            assert_eq!(r.code, code, "{gate:?}, {path}: {}{}", r.stdout, r.stderr);
            assert!(r.stderr.contains(&said), "{gate:?}: {}", r.stderr);
            assert!(!r.stderr.contains(UNREAD_CORPUS), "{}", r.stderr);
        }
        git(root, &["rm", "-q", "--cached", path]);
    }
}

/// A part of the corpus that a link puts in a submodule is missing where the submodule is (#2974).
#[cfg(unix)]
#[test]
fn a_staged_run_follows_a_corpus_link_into_a_missing_submodule() {
    let (tmp, _origin) = with_a_submodule_at(".yidam/catalog");
    let root = tmp.path();
    git(root, &["mv", ".yidam/catalog", "kb"]);
    relink("../kb", &root.join(".yidam/catalog"));
    git(root, &["add", "-A"]);
    for gate in GATES {
        let r = run(root, &staged(gate));
        assert_eq!(r.code, 0, "{gate:?}: {}{}", r.stdout, r.stderr);
    }
    stage_link(root, ABSENT, "kb");
    for (gate, code) in GATES.iter().zip([0, 2, 2]) {
        let r = run(root, &staged(gate));
        assert_eq!(r.code, code, "{gate:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains("the submodule at kb"), "{}", r.stderr);
    }
}

/// `count` reads the instances and not the computed files, so a submodule of those that is missing
/// does not stop a commit. `signal` reads them (#2974).
#[test]
fn a_staged_run_passes_where_only_computed_files_are_missing() {
    let tmp = clean();
    let root = tmp.path();
    let block = "There are <!-- REGEN: yidam count concept -->0<!-- /REGEN --> concepts.\n";
    std::fs::write(root.join("NOTES.md"), block).unwrap();
    git(root, &["add", "-A"]);
    assert_eq!(run(root, &["regen"]).code, 0);
    let written = std::fs::read_to_string(root.join("NOTES.md")).unwrap();
    assert!(written.contains("-->3<!--"), "{written}");
    git(root, &["add", "-A"]);
    stage_link(root, ABSENT, ".yidam/computed");
    let r = checks(root, 0, 0);
    let warned = format!("{WARNED}.yidam/computed ");
    assert!(r.stderr.contains(&warned), "{}", r.stderr);
}

/// What a submodule's `.gitattributes` does to a file is the commit's to say. One that is not
/// committed there ran its filter over the staged copy (#2974).
#[test]
fn a_staged_run_reads_no_uncommitted_attributes_in_a_submodule() {
    let (tmp, _origin) = with_a_crate_in_a_submodule();
    let root = tmp.path();
    let held = root.join(HELD);
    git(
        &held,
        &["config", "filter.up.smudge", "sed s/First/Filtered/"],
    );
    std::fs::write(held.join(".gitattributes"), "*.toml filter=up\n").unwrap();
    checks(root, 0, 0);
    // A committed one is what any checkout of the commit would apply.
    git(&held, &["add", ".gitattributes"]);
    git(&held, &["commit", "-q", "-m", "scaffold: attributes"]);
    git(root, &["add", HELD]);
    checks(root, 0, 1);
}

/// A submodule inside another is never read for a staged run, so a step that checks it out would
/// not help and is not named (#2995).
#[test]
fn a_staged_run_is_refused_where_the_corpus_is_an_inner_submodule() {
    let (tmp, origin) = with_a_submodule_at(".yidam");
    let root = tmp.path();
    let held = root.join(".yidam");
    let instances = origin.path().join("instances");
    git(&held, &["rm", "-r", "-q", "--cached", "corpus"]);
    std::fs::rename(held.join("corpus"), &instances).unwrap();
    common::git::init(&instances, "fixture@yidam.test", "Fixture");
    git(&instances, &["add", "-A"]);
    git(&instances, &["commit", "-q", "-m", "genesis: instances"]);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let inner = ["add", instances.to_str().unwrap(), "corpus"];
    git(&held, &[&add[..], &inner].concat());
    git(&held, &["commit", "-q", "-m", "scaffold: instances"]);
    git(root, &["add", ".yidam"]);
    let r = run(root, &["graph-check"]);
    assert!(r.stdout.contains("Checked 4 instances"), "{}", r.stderr);
    let which = format!("{UNREAD_CORPUS}.yidam/corpus at ");
    each_is_refused(root, &[], &[&which, "inside another"], 1);
    let r = run(root, &["lint", "--staged"]);
    assert!(!r.stderr.contains("submodule update"), "{}", r.stderr);
}
