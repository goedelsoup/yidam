//! A detached linked worktree, which is what an agent harness makes for a task (#2563).
//!
//! Codex starts a task with `git worktree add --detach` at the tip of the branch a person
//! picked, in a directory of its own under `$CODEX_HOME/worktrees`. [`Desk`] is that, made with
//! plain git: `main` stays checked out in the first checkout, and the worktree is not beside it.
//! No Codex runs here, and nothing here knows Codex's own files.
//!
//! Three rules are held. A detached HEAD is never taken for a baseline. Setting a worktree up
//! moves no branch and starts no phase. A setup that did not finish says so.

// The setup is a POSIX shell task, and a blocked git directory is made with mode bits.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::common::{self, git, Run};

/// The first checkout, on `main`, and a worktree elsewhere on a detached HEAD.
struct Desk {
    dir: tempfile::TempDir,
}

const TONPA: &str = ".yidam/tonpa.toml";

impl Desk {
    /// `work/corpus` with an untracked pin and an installed pinned sibling, and the worktree.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let desk = Self { dir };
        let (local, sibling) = (desk.local(), desk.dir.path().join("work/sibling"));
        for root in [&sibling, &local] {
            std::fs::create_dir_all(root).unwrap();
            git::init(root, "t@yidam.test", "Tester");
            common::run(root, &["init"]).ok();
        }
        commit(&sibling, "genesis: the sibling");

        write(&local, ".gitignore", IGNORED);
        // The commit this build reports, so the copy of it below is the pin.
        let said = common::run(&local, &["--version"]).ok().said();
        let built = said
            .split(['(', ')'])
            .nth(1)
            .expect("a commit in --version");
        write(
            &local,
            ".yidam.toml",
            &format!("[yidam]\norigin = \"file:///nowhere/yidam.git\"\ncommit = \"{built}\"\n"),
        );
        let at = git::out(&sibling, &["rev-parse", "HEAD"]);
        let source = format!("../sibling@{at}");
        common::run(&local, &["tonpa", "add", &source, "--name", "upstream"]).ok();
        commit(&local, "genesis: the corpus");
        common::install_pin(&local);

        let linked = desk.linked();
        let to = linked.to_str().unwrap();
        git::git(&local, &["worktree", "add", "-q", "--detach", to, "main"]);
        desk
    }

    fn local(&self) -> PathBuf {
        self.dir.path().join("work/corpus")
    }

    fn linked(&self) -> PathBuf {
        self.dir.path().join("codex/worktrees/a1b2/corpus")
    }

    /// Everything a setup must not move: every ref, each worktree's HEAD, and the files of both.
    fn standing(&self) -> String {
        [
            git::out(&self.local(), &["for-each-ref"]),
            git::out(&self.local(), &["worktree", "list", "--porcelain"]),
            git::out(&self.local(), &["status", "--porcelain"]),
            git::out(&self.linked(), &["status", "--porcelain"]),
        ]
        .join("\n--\n")
    }

    /// `[worktree-setup]` as mise runs it: its script, in the worktree. The stub `mise` runs the
    /// real script of any task it is asked for, except that `yidam-build` cannot compile.
    fn setup(&self) -> Run {
        let bin = self.dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for task in ["worktree-setup", "yidam-build", "tonpa-install"] {
            write(&bin, &format!("{task}.sh"), &task_run(task));
        }
        write(&bin, "yidam-build-source.sh", "echo COMPILED >&2\nexit 1\n");
        let mise = bin.join("mise");
        let stub = format!("#!/bin/sh\nexec sh \"{}/$2.sh\"\n", bin.display());
        std::fs::write(&mise, stub).unwrap();
        chmod(&mise, 0o755);
        let path = std::env::var("PATH").unwrap_or_default();
        Run::of(
            common::cleared("sh")
                .arg(bin.join("worktree-setup.sh"))
                .current_dir(self.linked())
                .env("PATH", format!("{}:{path}", bin.display())),
        )
    }

    fn pin(&self) -> PathBuf {
        self.linked().join(".yidam/bin/yidam")
    }
}

/// The rules of `sadhana/root/gitignore` this fixture's files meet.
const IGNORED: &str =
    ".yidam/bin/\n.yidam/tonpa/*/\n.yidam/index/\n.yidam/loop/\n.fastembed_cache/\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn commit(root: &Path, message: &str) {
    git::git(root, &["add", "-A"]);
    git::git(root, &["commit", "-q", "-m", message]);
}

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn task_run(task: &str) -> String {
    let text = std::fs::read_to_string(common::repo_root().join("mise.yidam.toml")).unwrap();
    let tasks: toml::Table = text.parse().expect("mise.yidam.toml parses");
    tasks[task]["run"].as_str().expect("a run string").into()
}

const START: &[&str] = &["phase", "start", "low-flow", "--type", "Investigation"];
const FROM_MAIN: &[&str] = &[
    "phase",
    "start",
    "low-flow",
    "--type",
    "Investigation",
    "--from",
    "main",
];

#[track_caller]
fn says(run: &Run, wanted: &[&str]) {
    let said = run.said();
    for w in wanted {
        assert!(said.contains(w), "missing {w:?} in:\n{said}");
    }
}

/// A git directory with no write permission, put back when dropped.
struct Blocked(Vec<(PathBuf, u32)>);

impl Blocked {
    /// `None` where the mode bits stop nothing, as for root.
    fn new(repo: &Path) -> Option<Self> {
        let mut was = Vec::new();
        for e in walkdir::WalkDir::new(repo.join(".git")) {
            let e = e.unwrap();
            if e.file_type().is_dir() {
                was.push((
                    e.path().to_path_buf(),
                    std::fs::metadata(e.path()).unwrap().permissions().mode(),
                ));
            }
        }
        for (dir, mode) in &was {
            chmod(dir, mode & !0o222);
        }
        let blocked = Self(was);
        std::fs::write(repo.join(".git/probe"), "")
            .is_err()
            .then_some(blocked)
    }
}

impl Drop for Blocked {
    fn drop(&mut self) {
        for (dir, mode) in &self.0 {
            chmod(dir, *mode);
        }
    }
}

// ── the baseline ─────────────────────────────────────────────────────────────

/// HEAD is `main`'s own commit, which is the case a tool would be tempted to read as `main`.
#[test]
fn a_detached_head_at_mains_commit_is_not_taken_for_main() {
    let desk = Desk::new();
    let before = desk.standing();
    let run = common::run(&desk.linked(), START);
    run.failed();
    says(
        &run,
        &[
            "HEAD is detached",
            "yidam phase start low-flow --type Investigation --from main",
        ],
    );
    assert_eq!(desk.standing(), before);
}

#[test]
fn a_named_baseline_checked_out_elsewhere_starts_a_phase_and_nothing_moves() {
    let desk = Desk::new();
    let main = git::out(&desk.local(), &["rev-parse", "main"]);
    let run = common::run(&desk.linked(), FROM_MAIN);
    says(
        run.ok(),
        &["Branched from main", "git switch phase/low-flow"],
    );
    let linked = desk.linked();
    let parent = git::out(&linked, &["rev-parse", "phase/low-flow^"]);
    assert_eq!(parent, main, "the phase begins at the baseline's tip");
    assert_eq!(git::out(&desk.local(), &["rev-parse", "main"]), main);
    let on = |root: &Path| git::out(root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    assert_eq!(
        (on(&desk.local()), on(&linked)),
        ("main".into(), "HEAD".into())
    );

    // It is a phase like any other: the other checkout lists it, and this one takes it up.
    git::git(&linked, &["switch", "-q", "phase/low-flow"]);
    says(common::run(&desk.local(), &["phases"]).ok(), &["low-flow"]);
    // One branch is checked out in one place, so opening it again says where.
    let again = common::run(&desk.local(), START);
    again.failed();
    says(&again, &["already exists", "codex/worktrees/a1b2/corpus"]);
}

/// The snapshot digests this checkout's files, so they have to be the baseline's.
#[test]
fn a_baseline_that_moved_on_is_refused_with_the_commands_that_work() {
    let desk = Desk::new();
    write(&desk.local(), "later.md", "later\n");
    commit(&desk.local(), "scaffold: later");
    let run = common::run(&desk.linked(), FROM_MAIN);
    run.failed();
    says(&run, &["git switch --detach main"]);
    assert!(!git::succeeded(
        &desk.linked(),
        &["rev-parse", "--verify", "-q", "phase/low-flow"]
    ));
    git::git(&desk.linked(), &["switch", "-q", "--detach", "main"]);
    common::run(&desk.linked(), FROM_MAIN).ok();
}

#[test]
fn only_main_or_an_electors_position_is_a_baseline() {
    let desk = Desk::new();
    for branch in ["feature", "ma/alice"] {
        git::git(&desk.local(), &["branch", branch]);
    }
    let from = |branch: &str| {
        let mut args = START.to_vec();
        args.extend(["--from", branch]);
        common::run(&desk.linked(), &args)
    };
    for (branch, why) in [
        ("feature", "`feature` is not a baseline"),
        ("ma/nobody", "no local branch `ma/nobody`"),
    ] {
        let run = from(branch);
        run.failed();
        says(&run, &[why]);
    }
    says(from("ma/alice").ok(), &["Branched from ma/alice"]);
}

// ── what a refusal names ─────────────────────────────────────────────────────

#[test]
fn each_refusal_on_a_detached_head_names_the_next_command() {
    let desk = Desk::new();
    let linked = desk.linked();
    write(
        &linked,
        ".yidam/capabilities.toml",
        "[capability.first]\nkind = \"calculator\"\nrun = [\"true\"]\nreads = [\".yidam/corpus/**\"]\n\
         writes = [\".yidam/computed/**\"]\nverb = \"compute\"\n",
    );
    for args in [&["phase", "settle"][..], &["phase", "run"], &["run"]] {
        let run = common::run(&linked, args);
        run.failed();
        says(&run, &["git switch phase/<name>", "--from main"]);
    }
    let accept = common::run(&linked, &["propose", "accept", "abc1234"]);
    accept.failed();
    says(
        &accept,
        &["main is checked out at", "run `yidam propose accept` there"],
    );

    // The manifest holds a step nobody could plan, so the loop is not known to be quiet.
    for args in [&["cycle"][..], &["cycle", "--brief"]] {
        let run = common::run(&linked, args);
        says(run.ok(), &["--from main", "is unread"]);
        assert!(!run.said().contains("the loop is quiet"), "{}", run.said());
    }
}

/// The merge is written where the baseline is checked out, and the printed commands do it.
#[test]
fn settle_prints_a_merge_that_works_while_main_is_checked_out_elsewhere() {
    let desk = Desk::new();
    let (local, linked) = (desk.local(), desk.linked());
    common::run(&linked, FROM_MAIN).ok();
    git::git(&linked, &["switch", "-q", "phase/low-flow"]);
    write(
        &linked,
        ".yidam/corpus/concept/freshet.yml",
        "class: concept\nlabel: Freshet\n",
    );
    commit(&linked, "establish: freshet");

    let settled = common::run(&linked, &["phase", "settle"]);
    let commands = |said: &str| -> Vec<String> {
        said.lines()
            .filter_map(|l| l.strip_prefix("  "))
            .filter(|l| l.starts_with("git "))
            .map(str::to_string)
            .collect()
    };
    let printed = commands(&settled.ok().said());
    assert_eq!(printed.len(), 3, "{}", settled.said());

    let refused = common::run(&linked, &["phase", "settle", "--merge"]);
    refused.failed();
    says(&refused, &["Nothing was merged"]);
    assert_eq!(commands(&refused.said()), printed);

    let script = printed.join(" &&\n");
    Run::of(
        common::cleared("sh")
            .args(["-c", &script])
            .current_dir(&linked),
    )
    .ok();
    assert!(local.join(".yidam/corpus/concept/freshet.yml").is_file());
    assert_eq!(git::out(&local, &["status", "--porcelain"]), "");
    let subject = git::out(&local, &["log", "-1", "--format=%s", "main"]);
    assert!(subject.starts_with("phase: low-flow"), "{subject}");
    assert_eq!(git::out(&local, &["branch", "--list", "phase/*"]), "");
}

#[test]
fn a_blocked_git_write_is_reported_as_one() {
    let desk = Desk::new();
    let blocked = Blocked::new(&desk.local());
    if blocked.is_none() {
        return;
    }
    let run = common::run(&desk.linked(), FROM_MAIN);
    run.failed();
    says(&run, &["cannot write", "phase/low-flow was not written"]);
    assert!(!run.said().contains("moved while"), "{}", run.said());
    drop(blocked);
    common::run(&desk.linked(), FROM_MAIN).ok();
}

// ── reading ──────────────────────────────────────────────────────────────────

/// What a scheduled task may run with nobody watching: each answers and leaves no trace.
#[test]
fn inspection_answers_on_a_detached_head_and_writes_nothing() {
    let desk = Desk::new();
    let files = || {
        let listed = git::out(&desk.linked(), &["ls-files", "--others"]);
        format!("{}\n--\n{listed}", desk.standing())
    };
    let before = files();
    for args in [
        &["status"][..],
        &["lint"],
        &["graph-check"],
        &["regen", "--check"],
        &["phases"],
        &["due"],
        &["cycle"],
    ] {
        common::run(&desk.linked(), args).ok();
        assert_eq!(files(), before, "{args:?}");
    }
}

/// `../sibling` is beside the first checkout and not beside the worktree.
#[test]
fn a_sibling_dependency_is_found_beside_the_main_worktree() {
    let desk = Desk::new();
    let linked = desk.linked();
    common::run(&linked, &["tonpa", "install"]).ok();
    assert!(linked.join(".yidam/tonpa/upstream/corpus").is_dir());

    write(
        &linked,
        TONPA,
        "[dependencies.upstream]\npath = \"../sibling\"\n",
    );
    says(
        common::run(&linked, &["tonpa", "status"]).ok(),
        &["[linked]"],
    );
}

// ── the setup task ───────────────────────────────────────────────────────────

#[test]
fn setup_provides_what_git_does_not_and_moves_nothing() {
    let desk = Desk::new();
    let linked = desk.linked();
    let before = desk.standing();
    let first = desk.setup();
    says(
        first.ok(),
        &[
            "binary        copied from",
            "on a detached HEAD",
            "Ready. To start",
        ],
    );
    assert!(desk.pin().is_file());
    assert!(linked.join(".yidam/tonpa/upstream/corpus").is_dir());
    assert_eq!(desk.standing(), before, "setup moved something");

    let second = desk.setup();
    says(second.ok(), &["the pin is here", "Ready. To start"]);
    assert_eq!(desk.standing(), before, "a second setup moved something");
}

/// The origin does not answer and no other checkout has the pin.
#[test]
fn setup_without_a_network_says_so_and_does_not_look_finished() {
    let desk = Desk::new();
    std::fs::remove_file(desk.local().join(".yidam/bin/yidam")).unwrap();
    let run = desk.setup();
    run.failed();
    says(
        &run,
        &[
            "ERROR: file:///nowhere/yidam.git cannot be reached",
            "INCOMPLETE: no pinned yidam: file:///nowhere/yidam.git cannot be reached",
        ],
    );
    let said = run.said();
    assert!(!said.contains("Ready"), "{said}");
    assert!(!said.contains("COMPILED"), "it went on to compile:\n{said}");
    assert!(!desk.pin().exists());

    // The same command finishes it once the pin can be had.
    common::install_pin(&desk.local());
    says(desk.setup().ok(), &["Ready. To start"]);
}

/// What a kill partway leaves: a binary that does not run, and half a dependency.
#[test]
fn setup_does_not_trust_what_an_interrupted_one_left() {
    let desk = Desk::new();
    let linked = desk.linked();
    write(&linked, ".yidam/bin/yidam", "#!/bin/sh\nexit 0\n");
    chmod(&desk.pin(), 0o755);
    write(
        &linked,
        ".yidam/tonpa/upstream/manifest.yml",
        "instances: 1\n",
    );
    says(
        desk.setup().ok(),
        &["binary        copied from", "Ready. To start"],
    );
    common::run(&linked, &["tonpa", "verify"]).ok();
    let node = ".yidam/tonpa/upstream/corpus/concept/example.yml";
    assert!(linked.join(node).is_file());
}

/// A branch that commits `.yidam` or `.yidam/tonpa` as a link: named before anything is copied,
/// and what the link leads to is as it was.
#[test]
fn setup_copies_nothing_through_a_link() {
    for link in [".yidam", ".yidam/tonpa"] {
        let desk = Desk::new();
        let away = desk.dir.path().join("away");
        let at = desk.linked().join(link);
        std::fs::rename(&at, &away).unwrap();
        std::os::unix::fs::symlink(&away, &at).unwrap();
        let held = || -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
            walkdir::WalkDir::new(&away)
                .into_iter()
                .map(|e| e.unwrap().into_path())
                .map(|p| (p.clone(), std::fs::read(p).ok()))
                .collect()
        };
        let before = held();
        let run = desk.setup();
        run.failed();
        says(
            &run,
            &[&format!(
                "INCOMPLETE: {link} is a symlink, so nothing is installed"
            )],
        );
        assert!(!run.said().contains("Ready"), "{}", run.said());
        assert_eq!(held(), before, "{link}");

        std::fs::remove_file(&at).unwrap();
        std::fs::rename(&away, &at).unwrap();
        says(desk.setup().ok(), &["Ready. To start"]);
    }
}

#[test]
fn setup_with_a_dependency_it_cannot_get_names_it_and_exits_nonzero() {
    let desk = Desk::new();
    let unpacked = ".yidam/tonpa/upstream";
    // The source is gone and the first checkout has it unpacked, which is enough.
    std::fs::remove_dir_all(desk.dir.path().join("work/sibling")).unwrap();
    says(desk.setup().ok(), &["Ready. To start"]);
    for root in [desk.local(), desk.linked()] {
        std::fs::remove_dir_all(root.join(unpacked)).unwrap();
    }
    let run = desk.setup();
    run.failed();
    says(&run, &["FAIL upstream", "INCOMPLETE: a dependency"]);
    assert!(!run.said().contains("Ready"), "{}", run.said());
}

#[test]
fn setup_in_a_blocked_git_directory_is_ready_for_reading_only() {
    let desk = Desk::new();
    let blocked = Blocked::new(&desk.local());
    if blocked.is_none() {
        return;
    }
    let run = desk.setup();
    says(run.ok(), &["BLOCKED", "Ready for reading only"]);
    assert!(!run.said().contains("Ready. To start"), "{}", run.said());
}

/// A worktree reads the main worktree's index, and embeds with a model it does not have.
#[test]
fn setup_says_which_search_the_worktree_has() {
    let desk = Desk::new();
    says(
        desk.setup().ok(),
        &["search        by keyword: there is no index"],
    );

    let at = git::out(&desk.local(), &["rev-parse", "HEAD"]);
    write(&desk.local(), ".yidam/index/corpus.arrow", "");
    write(
        &desk.local(),
        ".yidam/index/meta.json",
        &format!(
            "{{\"model_name\":\"Xenova/all-MiniLM-L6-v2\",\"indexed_commit\":\"{at}\",\
             \"node_count\":1}}"
        ),
    );
    says(
        desk.setup().ok(),
        &["no model is cached under this repository"],
    );

    // A cache that does not hold the model: named, and still a worktree that works.
    write(&desk.local(), ".fastembed_cache/other/file", "x");
    says(
        desk.setup().ok(),
        &["by keyword: the model did not load", "Ready. To start"],
    );

    // What a copy killed partway leaves here: a cache directory, and no model in it.
    write(&desk.linked(), ".fastembed_cache/models--x/partial", "x");
    let run = desk.setup();
    says(run.ok(), &["by keyword: the model did not load"]);
    assert!(!run.said().contains("the model is here"), "{}", run.said());
}
