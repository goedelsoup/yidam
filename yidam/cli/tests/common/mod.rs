//! The layout bootstrap installs, and how to build one.
//!
//! Shared by [`installed_layout_links`], which checks that every relative link resolves in
//! this layout, and [`derived_repo_smoke`], which materializes it and runs its gate. One
//! definition, because a test checking a layout nobody installs is worse than no test — and
//! two copies of the mapping is the shortest path to exactly that.

#![allow(dead_code)] // each test binary uses a different part of this

pub mod git;
pub mod golden;
pub mod journey;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A test knob read as the CLI reads a flag: `1` or `true`, `0` or `false`, blank is unset.
///
/// Anything else panics naming the variable, so `YIDAM_TEST_S3=0` is off rather than on for
/// being set (#2247). The caller passes `std::env::var(name).ok()` so the read stays where
/// the env reference gate can see it.
pub fn flag(name: &str, value: Option<String>) -> bool {
    match value.as_deref().map(str::trim) {
        None | Some("" | "0" | "false") => false,
        Some("1" | "true") => true,
        Some(other) => panic!("{name} is {other:?}; set it to 1, true, 0 or false, or unset it"),
    }
}

/// The cluster image at the version this tree declares, which is what the overlays name (#3352).
///
/// On `main` that is the last release's image: the manifest's version moves only in a release
/// pull request, and `cluster-image.yml` pushes `:<version>` for it once that is tagged.
pub const CLUSTER_IMAGE: &str = concat!("ghcr.io/rigpai/yidam-cluster:", env!("CARGO_PKG_VERSION"));

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// [`repo_root`] with the `..` resolved, for a test that hands the path to something that
/// compares or prints it (#1940).
pub fn canonical_repo_root() -> PathBuf {
    repo_root()
        .canonicalize()
        .expect("the repository root is two levels above the crate")
}

/// What one run of a program left behind: both streams, lossily decoded, and its exit code,
/// `-1` when a signal ended it (#1638).
///
/// One definition, so a file that asks for stderr, or for the two streams together, asks the
/// same way every other file does. `tests/suite/one_definitions.rs` holds every suite and
/// gates file to it.
#[derive(Debug, Clone)]
pub struct Run {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

impl Run {
    /// Start `cmd`, wait for it, and keep what it printed.
    pub fn of(cmd: &mut Command) -> Self {
        Self::from(cmd.output().expect("starting the program under test"))
    }

    /// Stdout, then stderr: what a reader of the terminal saw.
    pub fn said(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }

    /// Whether the program exited 0.
    pub fn success(&self) -> bool {
        self.code == 0
    }

    /// Assert the program exited 0, printing both streams if not.
    #[track_caller]
    pub fn ok(&self) -> &Self {
        assert_eq!(
            self.code, 0,
            "expected success\n{}{}",
            self.stdout, self.stderr
        );
        self
    }

    /// Assert the program exited nonzero, printing both streams if not.
    #[track_caller]
    pub fn failed(&self) -> &Self {
        assert_ne!(
            self.code, 0,
            "expected a nonzero exit\n{}{}",
            self.stdout, self.stderr
        );
        self
    }

    /// Assert the program exited 1: it ran and gave a verdict. [`Run::failed`] also takes the 2
    /// of a command that could not run (#2596), so it cannot tell the two apart.
    #[track_caller]
    pub fn refuted(&self) -> &Self {
        assert_eq!(
            self.code, 1,
            "expected a verdict of no\n{}{}",
            self.stdout, self.stderr
        );
        self
    }

    /// Stdout, parsed as JSON, printing it if it does not parse.
    #[track_caller]
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout is not JSON ({e}):\n{}", self.stdout))
    }
}

impl From<std::process::Output> for Run {
    /// What a program the caller started and waited on itself left behind.
    fn from(out: std::process::Output) -> Self {
        Self {
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status.code().unwrap_or(-1),
        }
    }
}

/// The built binary, run in `dir` with `args` and nothing else set.
pub fn run(dir: &Path, args: &[&str]) -> Run {
    Run::of(yidam().current_dir(dir).args(args))
}

/// Copy the tree at `src` into `dest`, which exists.
pub fn copy_tree(src: &Path, dest: &Path) {
    for entry in walkdir::WalkDir::new(src)
        .into_iter()
        .filter_map(Result::ok)
    {
        let to = dest.join(entry.path().strip_prefix(src).unwrap());
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&to).unwrap();
        } else {
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}

/// A repository holding a copy of `src`, committed once as `message` by the fixture identity
/// at [`git::FIXTURE_DATE`] (#1638).
pub fn stage(src: &Path, message: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    copy_tree(src, tmp.path());
    git::init(tmp.path(), "fixture@yidam.test", "Fixture");
    git::git_at(tmp.path(), &["add", "-A"], git::FIXTURE_DATE);
    git::git_at(
        tmp.path(),
        &["commit", "-q", "-m", message],
        git::FIXTURE_DATE,
    );
    tmp
}

/// The built binary, as every test starts it: in a cleared environment holding
/// [`PASSED_THROUGH`] and [`PINNED`], and nothing else the developer's shell exports (#1638).
///
/// Cleared rather than pruned, because a deny-list names only the variables that have
/// already bitten: the git identity (#1841), AWS credentials, a `YIDAM_ROOT` naming another
/// corpus, a hook's `GIT_INDEX_FILE`, and the next family nobody has listed yet. A test that
/// means to set any variable does so on the returned command, which wins.
pub fn yidam() -> Command {
    yidam_from(|k| std::env::var_os(k))
}

/// [`yidam`], reading the suite's environment through `ambient`.
///
/// Separate so a test can plant a variable in what the suite "exports" without
/// `std::env::set_var`, which would race every other test thread.
pub fn yidam_from(ambient: impl Fn(&str) -> Option<std::ffi::OsString>) -> Command {
    cleared_from(env!("CARGO_BIN_EXE_yidam"), ambient)
}

/// Copy the built binary to `<root>/.yidam/bin/yidam`, the pin a derived repository's `mise`
/// tasks resolve.
///
/// Here, so a test that installs the pin need not name the binary's path itself. Whatever then
/// reaches the copy — `mise`, the pin itself — starts through [`cleared`], for the reason
/// `binary_spawns` gives.
pub fn install_pin(root: &Path) {
    let bin = root.join(".yidam/bin");
    std::fs::create_dir_all(&bin).expect("creating .yidam/bin");
    std::fs::copy(env!("CARGO_BIN_EXE_yidam"), bin.join("yidam")).expect("installing the pin");
}

/// Each heading on a page of upgrade notes, with its `#`s and the line it is on, from 1.
///
/// Asked of `scripts/upgrade_sections.py`, which is what the release and the filing read a page
/// with. A gate with a second opinion about code fences could pass a note the release cuts (#3079).
pub fn note_headings(text: &str) -> Vec<(usize, String)> {
    use std::io::Write;
    let mut child = cleared("python3")
        .arg(repo_root().join("scripts/upgrade_sections.py"))
        .args(["--headings", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("python3 runs scripts/upgrade_sections.py");
    let mut stdin = child.stdin.take().expect("stdin is piped");
    stdin
        .write_all(text.as_bytes())
        .expect("the script reads a page");
    drop(stdin);
    let out = child.wait_with_output().expect("the script ends");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "the page has no headings:\n{said}");
    String::from_utf8(out.stdout)
        .expect("the headings are text")
        .lines()
        .map(|l| {
            let (line, heading) = l.split_once('\t').expect("a line number and a heading");
            (line.parse().expect("a line number"), heading.to_string())
        })
        .collect()
}

/// Any program, started in the environment [`yidam`] gives the built binary.
///
/// For a program that is, or that goes on to start, a copy of the build which [`yidam`]
/// cannot start itself: the pin `derived_repo_smoke` installs at `.yidam/bin/yidam` and the
/// `mise` whose tasks resolve it, the shell `doctor` puts a link to the build on `PATH` for,
/// and the `git` whose pre-commit hook `staged_gates` writes the build's path into
/// ([`git::hooked_at`]). A child inherits its starter's environment, so started any other way
/// the binary sees whatever the developer's shell exports (#1638). Started this way it sees
/// [`PASSED_THROUGH`], [`PINNED`], and what the program in between adds of its own.
pub fn cleared(program: impl AsRef<std::ffi::OsStr>) -> Command {
    cleared_from(program, |k| std::env::var_os(k))
}

/// [`cleared`], reading the suite's environment through `ambient`, as [`yidam_from`] does.
pub fn cleared_from(
    program: impl AsRef<std::ffi::OsStr>,
    ambient: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Command {
    std::fs::create_dir_all(SUITE_HOME)
        .unwrap_or_else(|e| panic!("creating the suite's HOME at {SUITE_HOME}: {e}"));
    let mut cmd = Command::new(program);
    cmd.env_clear();
    for k in PASSED_THROUGH {
        if let Some(v) = ambient(k) {
            cmd.env(k, v);
        }
    }
    cmd.envs(PINNED.iter().copied());
    cmd
}

/// A released CLI that a mise task downloaded, and its version: for the tests that run one beside
/// this build. They are `#[ignore]`, and `task` is what runs them.
///
/// Missing, it is a failure and not a skip. A comparison that compared nothing would pass.
pub fn released_cli(task: &str) -> (PathBuf, String) {
    let bin = std::env::var_os("YIDAM_PREVIOUS_BIN").unwrap_or_else(|| {
        panic!(
            "YIDAM_PREVIOUS_BIN is not set. Run `mise run {task}`, which downloads a released CLI \
             and sets it; this test does not skip, because a compatibility check that compared \
             nothing would pass"
        )
    });
    let bin = PathBuf::from(bin);
    assert!(bin.is_file(), "{} is not a file", bin.display());
    let said = Run::of(cleared(&bin).arg("--version"));
    let version = said.stdout.split_whitespace().nth(1).unwrap_or_default();
    if let Ok(want) = std::env::var("YIDAM_PREVIOUS_VERSION") {
        // A tag or a bare version, as `scripts/released-cli.sh` takes it.
        let want = want.trim();
        let want = want.strip_prefix("cli/").unwrap_or(want);
        let want = want.strip_prefix('v').unwrap_or(want);
        assert_eq!(version, want, "YIDAM_PREVIOUS_BIN says {}", said.said());
    }
    (bin, version.to_string())
}

/// The variables [`yidam`] hands on from the suite's environment, unchanged.
///
/// Each says *where* something is or goes, not how anything behaves, and without it the binary
/// or a tool it starts either cannot run or writes into the tree the test is reading:
///
/// - `PATH`: the binary starts `git`, `python3`, `rustc`, `kubectl`, `ssh-keygen` and `mise`.
/// - `TMPDIR`: the scratch root the test's own temporary directories are made under (on macOS
///   a per-user directory, not `/tmp`), so the binary's scratch files land beside them.
/// - `RUSTUP_HOME`, `CARGO_HOME`, `RUSTUP_TOOLCHAIN`: a `rustc` on `PATH` is usually a rustup
///   proxy, which finds its toolchain through these, and through `HOME` only when they are
///   unset. `HOME` is [`SUITE_HOME`] here, so without them the proxy finds none.
/// - `ORT_DYLIB_PATH`: where an Intel Mac build loads ONNX Runtime from (`src/embedding.rs`).
/// - `LLVM_PROFILE_FILE`: where a binary built with `-C instrument-coverage` (the suite under
///   `cargo llvm-cov`, as `ci (cli)` runs it on a pull request) writes its coverage profile.
///   Unset, the profile lands in the binary's working directory, which is the tree the test is
///   reading, and every "writes nothing" test fails on a `default_*.profraw`.
///
/// - `SYSTEMROOT`, `TEMP`, `TMP`, `PATHEXT`: Windows only, and unset elsewhere. Without the
///   first no program there can open a socket or read random bytes, `git` among them.
pub const PASSED_THROUGH: &[&str] = &[
    "PATH",
    "TMPDIR",
    "RUSTUP_HOME",
    "CARGO_HOME",
    "RUSTUP_TOOLCHAIN",
    "ORT_DYLIB_PATH",
    "LLVM_PROFILE_FILE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "PATHEXT",
];

/// The `HOME` every binary a test starts is given: one directory per target dir, shared by
/// every test, and nobody's real home.
///
/// So `~/.gitconfig`, `~/.aws`, `~/.cache/yidam/vault` and `mise`'s trust list are the
/// suite's and not the developer's. Shared rather than one per test because nextest runs
/// each test in its own process, and a directory per process would be thousands of them.
pub const SUITE_HOME: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/home");

/// The variables [`yidam`] sets to the same value on every machine.
///
/// - `HOME`: [`SUITE_HOME`].
/// - `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`: git reads the repository's own
///   config and no machine's. `HOME` alone already hides `~/.gitconfig`; these say so, and
///   hide `/etc/gitconfig` and Xcode's system config as well.
/// - `user.useConfigOnly=true`, as `GIT_CONFIG_COUNT`: git refuses to invent an identity from
///   the account name and hostname. macOS invents one and the CI runner cannot, so without
///   this a commit in a repository that configures no identity passes here and fails in CI.
///   No identity is set: an exported `GIT_AUTHOR_*` outranks the `user.name` a fixture
///   configures (#1841), and the suite asserts the fixture's.
/// - `TZ=UTC`: the zone a commit the binary writes is stamped in, as on the runner.
/// - `LC_ALL=C`: the messages git and the binary print, in one language.
/// - `YIDAM_SERVE_ANNOUNCE=0`: a `serve --http` a test starts writes no announcement
///   (RFC-0104) and prints no line about one. `serve_announce.rs` removes it to test them.
pub const PINNED: &[(&str, &str)] = &[
    ("HOME", SUITE_HOME),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "user.useConfigOnly"),
    ("GIT_CONFIG_VALUE_0", "true"),
    ("TZ", "UTC"),
    ("LC_ALL", "C"),
    ("YIDAM_SERVE_ANNOUNCE", "0"),
];

/// The bootstrap skill, repo-relative.
pub const BOOTSTRAP_SKILL: &str = "yidam/prelude/skills/bootstrap.md";

/// Where the capability kinds are defined, repo-relative.
pub const MANIFEST_MODULE: &str = "yidam/cli/src/capabilities.rs";

/// The `kind` values a `.yidam/capabilities.toml` may declare, read out of the enum that
/// defines them.
///
/// Parsed from `Kind::as_str`'s match arms because `cmd` is a private module and no test can
/// name `Kind`. Shared by `capability_run` (which declares each one against the real binary)
/// and `run_route_claims` (which holds the documents to the same set), for the reason
/// [`step_one_read_list`] gives: two parsers of one list is how two gates come to disagree
/// about what the list says.
///
/// A literal list here would be the defect #1027 reported, one layer up. `Kind` had two arms
/// and the published taxonomy had three for as long as nothing compared them, and a gate over
/// three strings somebody typed would go quiet again at the fourth.
pub fn kind_spellings() -> Vec<String> {
    let path = repo_root().join(MANIFEST_MODULE);
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()));
    let at = src
        .find("pub fn as_str(self) -> &'static str {")
        .unwrap_or_else(|| {
            panic!("`Kind::as_str` is not in {MANIFEST_MODULE}; the definition this parse                     discovers moved, and every gate over it would otherwise go quiet")
        });
    let body = &src[at..at + src[at..].find("\n    }").expect("the end of `as_str`")];
    let kinds: Vec<String> = body
        .lines()
        .filter_map(|l| l.split_once("=> \"")?.1.split_once('"'))
        .map(|(k, _)| k.to_string())
        .collect();
    assert!(
        kinds.len() >= 3 && kinds.iter().any(|k| k == "calculator"),
        "the kinds were not discovered from {MANIFEST_MODULE}, so every gate over them          asserts nothing: {kinds:?}"
    );
    kinds
}

/// Every `[capability.<name>]` table in `text`, as `(step, kind)`.
///
/// Over documented examples as well as real manifests, because a fenced `toml` block showing a
/// `kind` the binary would refuse is a prediction that fails — and the one a corpus author
/// copies. Scoped to the table rather than to `kind = "..."` anywhere, because fifteen other
/// `kind` vocabularies in this repository spell their values the same way.
pub fn capability_kinds(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("[capability.") {
        let after = &rest[at + "[capability.".len()..];
        let Some((step, tail)) = after.split_once(']') else {
            break;
        };
        let table = &tail[..tail.find("\n[").unwrap_or(tail.len())];
        if let Some(kind) = table
            .lines()
            .filter_map(|l| l.split_once('=')?.0.trim().eq("kind").then_some(l))
            .filter_map(|l| l.split_once('"')?.1.split_once('"'))
            .map(|(k, _)| k.to_string())
            .next()
        {
            found.push((step.to_string(), kind));
        }
        rest = tail;
    }
    found
}

/// Step 1's numbered read list, in order, as repo-relative paths.
///
/// Parsed rather than listed, so every assertion over it is about the list the agent actually
/// follows. The section runs from its own heading to the next `###`. Shared by
/// `prelude_glossary` (which holds the list's order and count) and
/// `prelude_rules_and_evidence` (which charges its words to the bootstrap path), because two
/// parsers of one list is how the two gates come to disagree about what the list says.
pub fn step_one_read_list() -> Vec<String> {
    let path = repo_root().join(BOOTSTRAP_SKILL);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()));
    let (_, after) = text
        .split_once("### 1. Internalize the prelude")
        .expect("step 1's heading");
    let body = after.split("\n### ").next().unwrap_or(after);
    body.lines()
        .filter_map(|l| {
            let l = l.trim();
            // `1. \`yidam/prelude/IDENTITY.md\` — …`, and nothing else in the step is numbered.
            let (n, rest) = l.split_once(". `")?;
            n.parse::<usize>().ok()?;
            Some(rest.split('`').next()?.to_string())
        })
        .collect()
}

// ── the example corpora ───────────────────────────────────────────────────────
//
// Here rather than in one suite because two of them gate examples — `example_corpus` runs
// the corpus checks, `class_schemas` validates every instance against its compiled schema —
// and both were pinned to `examples/streamflow/` by name (#448). A second copy of the
// discovery rule is the same hole one file over.

/// Every example corpus, by directory name, from `git ls-files`.
///
/// An example is a directory directly under `examples/` that contains a `.yidam/`. Read from
/// git rather than from a directory walk for the reason [`Example::materialize`] gives about
/// its own copy: a walk picks up `.DS_Store` and local scratch, and this suite would then be
/// measuring the maintainer's working directory rather than the repository.
pub fn examples() -> Vec<String> {
    let mut names = BTreeSet::new();
    for path in tracked_under(&repo_root(), "examples/") {
        let mut parts = path.split('/');
        if parts.next() != Some("examples") {
            continue;
        }
        let Some(name) = parts.next() else { continue };
        if parts.next() != Some(".yidam") {
            continue;
        }
        names.insert(name.to_string());
    }
    names.into_iter().collect()
}

/// The same set, read from the filesystem instead of from git.
///
/// Only used by [`every_example_on_disk_is_discovered`], and deliberately computed a
/// different way: two derivations of one set can disagree, and one computation compared
/// against itself cannot.
pub fn examples_on_disk() -> Vec<String> {
    let dir = repo_root().join("examples");
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{} is unreadable: {e}", dir.display()))
        .flatten()
    {
        if entry.path().join(".yidam").is_dir() {
            names.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.into_iter().collect()
}

/// One template path and where bootstrap puts it.
pub struct Install {
    /// Path in this repository, a file or a directory prefix.
    pub src: &'static str,
    /// Installed path in a derived repository. `None` means consumed at genesis — present
    /// here, absent in every derived repository.
    pub dst: Option<&'static str>,
    /// The bootstrap answer this row is contingent on, if any. `None` is unconditional:
    /// every derived repository has it.
    pub when: Option<&'static str>,
}

/// Governance mode `sadhana/sangha/` requires. The default is `single-elector`, which
/// installs no sangha at all.
pub const COLLECTIVE: &str = "governance: collective";

/// A step 5 calculator named a `yidam/domains/` library. The default is that none does,
/// and step 8 then vendors no `domains/` directory at all.
pub const DOMAIN_SELECTED: &str = "prelude_domains: non-empty";

/// Step 8 pinned a `yidam/sources/` pack in `prelude_sources`. The default is that none is,
/// and step 8 then vendors no `sources/` directory at all.
pub const SOURCE_SELECTED: &str = "prelude_sources: non-empty";

pub const MAPPING: &[Install] = &[
    // The source packs, beside the prelude for the same reason as the domains (#1320). Step 8
    // copies only the packs `prelude_sources` pins, and appends a `[vendored]` table to each
    // copy's `pack.toml`; the tree [`materialize`] builds models the copy, not the append.
    Install {
        src: "yidam/sources",
        dst: Some(".yidam/.vendor/sources"),
        when: Some(SOURCE_SELECTED),
    },
    // The domain libraries, beside the prelude rather than inside it (#934). Fifteen
    // libraries in three languages each, and step 8 copies only what a step 5 calculator
    // named. A derived repository has no task that builds them, no workspace that includes
    // them, and no CI job that runs them; `domain-parity` is yidam's gate and does not travel.
    Install {
        src: "yidam/domains",
        dst: Some(".yidam/.vendor/domains"),
        when: Some(DOMAIN_SELECTED),
    },
    // The bootstrap skill and its evidence: the procedure that made a repository, which a
    // made one never runs again. Step 8 drops them after vendoring and `yidam-vendor-update`
    // never brings them back, so nothing installed may link to them. Before the prelude row,
    // because the first matching row wins.
    row("yidam/prelude/skills", None),
    // The vendored prelude. One directory, deliberately: everything else under `yidam/`
    // is yidam's own machinery and does not survive the vendor step.
    row("yidam/prelude", Some(".yidam/.vendor/prelude")),
    // Root files. `sadhana/root/` is not a directory mirror — each file installs to a
    // specific path, overwriting yidam's own copy.
    row("sadhana/root/README.md", Some("README.md")),
    row("sadhana/root/AGENTS.md", Some("AGENTS.md")),
    row("sadhana/root/CLAUDE.md", Some(".claude/CLAUDE.md")),
    // The loop's two Claude Code hooks (#1444). A repository made before this adds
    // them by hand; a re-vendor never writes the file.
    row(
        "sadhana/root/claude-settings.json",
        Some(".claude/settings.json"),
    ),
    row("sadhana/root/mise.toml", Some("mise.toml")),
    // Installs new: yidam's own mise.toml includes no overrides file, and a vendor update
    // never writes one, so the repository's overrides of inherited tasks survive it (#1064).
    row(
        "sadhana/root/mise.overrides.toml",
        Some("mise.overrides.toml"),
    ),
    row("sadhana/root/gitattributes", Some(".gitattributes")),
    row("sadhana/root/gitignore", Some(".gitignore")),
    // The one root file yidam keeps no copy of: the template's own history is a CLI's, not
    // a corpus's, so there is nothing for a practice document to describe here (#287).
    row("sadhana/root/PRACTICE.md", Some("PRACTICE.md")),
    // A directory mirror, not two named files (#589). Step 3 used to name `ci.yml` and
    // `release.yml` and overwrite only those two, leaving the rest of yidam's own
    // `.github/workflows/` behind — `docs.yml`, `editor.yml`, `install-channels.yml`,
    // `publish-crates.yml`, `tap.yml` — each naming a layout that does not survive genesis,
    // and `index.yml` shipped in the scaffold with no row to install it at all. Whatever
    // `sadhana/github/workflows/` holds is what a derived repository's `.github/workflows/`
    // becomes, in full — enumerated by [`materialize`], never named here.
    row("sadhana/github/workflows", Some(".github/workflows")),
    // Directory mirrors.
    Install {
        src: "sadhana/sangha",
        dst: Some(".yidam/sangha"),
        when: Some(COLLECTIVE),
    },
    // Not a directory mirror and not a root file: one named file that installs under
    // `.yidam/`. It is the only member of that shape, and it exists because the file was
    // read, documented and never written — `config.rs` parses it, `sadhana/root/README.md`
    // tells readers the `due` intervals come from it, `index.yml` hard-errors when it holds
    // no `[vault.*]`, and nothing put one in a derived repository (#916).
    row("sadhana/config.toml", Some(".yidam/config.toml")),
    // Its JSON Schema, beside it, so the `#:schema ./config.schema.json` directive on the
    // template's first line resolves in a derived repository and an editor completes and
    // checks the keys offline (#2251).
    row(
        "sadhana/config.schema.json",
        Some(".yidam/config.schema.json"),
    ),
    row("sadhana/catalog", Some(".yidam/catalog")),
    row("sadhana/corpus", Some(".yidam/corpus")),
    row("sadhana/skills", Some(".yidam/skills")),
    row("sadhana/crates", Some("crates")),
    row("sadhana/web", Some("web")),
    // Created on first use rather than at genesis, but they install here when they are.
    row("sadhana/agents", Some("agents")),
    row("sadhana/packages", Some("packages")),
    row("sadhana/docs", Some("docs")),
    // Consumed.
    row("sadhana/README.md", None),
    row("samudaya", None),
];

/// An unconditional row — everything but the sangha.
const fn row(src: &'static str, dst: Option<&'static str>) -> Install {
    Install {
        src,
        dst,
        when: None,
    }
}

/// Files a derived repository keeps from the template root, unchanged.
///
/// The bootstrap skill names these explicitly: "Keep `LICENSE` and `mise.yidam.toml`".
/// `.gitattributes` and `.gitignore` are *not* among them — both arrive through [`MAPPING`],
/// overwritten in step 3 from `sadhana/root/`. `.gitignore` was on this list for as long as
/// bootstrap called it generic, which shipped yidam's own — including an ignore for a path
/// under `yidam/tests/` that the vendor step deletes.
pub const KEPT_AT_ROOT: &[&str] = &["LICENSE", "mise.yidam.toml"];

/// Directories bootstrap creates empty.
///
/// **One, and step 3's tree listing is the authority**: `.yidam/decisions/` — "new, empty;
/// written to in steps 2 and 5". `.yidam/embeddings/` and `.yidam/index/` were also here, and
/// were a fiction twice over. Bootstrap creates neither, and git carries no empty directory,
/// so no clone could have received them however genesis behaved. The cost was not cosmetic:
/// `yidam status` decided a committed cell by stat-ing `.yidam/index/`, and against a fixture
/// where that directory exists from genesis the cell reads `present` before anything is built
/// and `present` after — so the test that should have caught #895 watched a value that could
/// not vary.
pub const CREATED_EMPTY: &[&str] = &[".yidam/decisions"];

/// Paths a derived repository holds regardless of what any [`MAPPING`] row produces.
///
/// Mostly things no template file becomes — the provenance pin, the directories bootstrap
/// creates empty. `.gitattributes` and `.gitignore` are the exceptions and are redundant
/// here: both also arrive through [`MAPPING`], and the tree is a set, so naming them twice
/// costs nothing and asserts they are present however they got there.
pub const ALWAYS_PRESENT: &[&str] = &[
    "LICENSE",
    ".gitignore",
    ".gitattributes",
    "mise.yidam.toml",
    ".yidam.toml",
    ".yidam",
    ".yidam/decisions",
    ".yidam/private-paths",
];

/// The row covering `rel`, and where `rel` itself lands.
pub fn install_of(rel: &str) -> Option<(&'static Install, Option<String>)> {
    for e in MAPPING {
        if rel == e.src {
            return Some((e, e.dst.map(str::to_string)));
        }
        let prefix = format!("{}/", e.src);
        if let Some(tail) = rel.strip_prefix(&prefix) {
            return Some((e, e.dst.map(|d| format!("{d}/{tail}"))));
        }
    }
    None
}

/// Replace the contents of `` `…` `` spans with spaces, preserving byte offsets.
pub fn blank_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
            out.push(c);
        } else if in_code {
            for _ in 0..c.len_utf8() {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Resolve `target` from `from_dir` lexically. `None` if it climbs above the root.
pub fn resolve(from_dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = if from_dir.is_empty() {
        vec![]
    } else {
        from_dir.split('/').collect()
    };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// Files git tracks under `prefix`, repo-relative.
///
/// Tracked rather than walked, because the production vendor step copies out of a
/// `git clone` and therefore never sees `target/`, `__pycache__`, `.pytest_cache` or
/// `.DS_Store`. A directory walk of a working tree picks up ~38,000 files against the 495 a
/// derived repository actually receives, and would have this test measuring the maintainer's
/// build output.
///
/// `ls-files` and not `archive HEAD`, so an uncommitted edit is covered too — the point is
/// to test the tree about to be committed, not the one already was.
pub fn tracked_under(root: &Path, prefix: &str) -> Vec<String> {
    let out = git::raw(root, &["ls-files", "-z", "--", prefix]);
    assert!(out.status.success(), "git ls-files failed for {prefix}");
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Build the repository bootstrap produces, in `target`.
///
/// `conditions` is what the bootstrap dialogue answered yes to; an empty set is
/// single-elector, the documented default and the case the skill takes when the user is
/// unsure. Returns the number of files written.
pub fn materialize(root: &Path, target: &Path, conditions: &BTreeSet<&str>) -> usize {
    let mut written = 0;
    for e in MAPPING {
        if e.dst.is_none() {
            continue; // consumed at genesis
        }
        if e.when.is_some_and(|w| !conditions.contains(w)) {
            continue; // the answer this row needed was not given
        }
        for tracked in tracked_under(root, e.src) {
            let dest = match install_of(&tracked) {
                // The condition of the row that claims this path, not of the row being
                // walked — see `installed_tree` for what a nested conditional row does when
                // only the outer one is consulted.
                Some((owner, Some(d))) if owner.when.is_none_or(|w| conditions.contains(w)) => d,
                _ => continue,
            };
            let to = target.join(&dest);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(root.join(&tracked), &to)
                .unwrap_or_else(|e| panic!("copy {tracked} -> {dest}: {e}"));
            written += 1;
        }
    }
    for keep in KEPT_AT_ROOT {
        std::fs::copy(root.join(keep), target.join(keep)).unwrap_or_else(|e| panic!("{keep}: {e}"));
        written += 1;
    }
    for dir in CREATED_EMPTY {
        std::fs::create_dir_all(target.join(dir)).unwrap();
    }
    written
}

// ── the example corpora, materialized ─────────────────────────────────────────
//
// Moved here from `example_corpus` when a second suite needed a corpus it could run a
// command inside: `walkthrough_transcripts` re-runs what the walkthrough pages record, and
// a page's transcript is only evidence if it came from the same tree the example gate
// checks. Two materialisations would be two trees, and the pages would be pinned to the one
// nothing else looks at.

/// The examples an example declares a path dependency on.
///
/// `.yidam/tonpa.toml` is where a path dependency is declared, and its `path` is relative to
/// the repository root — so `../property` from `examples/journalism` names `examples/property`,
/// and that is the only form this reads. A fetched dependency needs a published bundle and a
/// network, which an example gate must not.
pub fn path_dependencies(corpus: &Path) -> Vec<String> {
    #[derive(serde::Deserialize, Default)]
    struct Dep {
        path: Option<String>,
    }
    #[derive(serde::Deserialize, Default)]
    struct Config {
        #[serde(default)]
        dependencies: std::collections::BTreeMap<String, Dep>,
    }
    let text = match std::fs::read_to_string(corpus.join(".yidam/tonpa.toml")) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let cfg: Config = toml::from_str(&text)
        .unwrap_or_else(|e| panic!("{}/.yidam/tonpa.toml is unusable: {e}", corpus.display()));
    cfg.dependencies
        .into_values()
        .filter_map(|d| d.path)
        .filter_map(|p| p.strip_prefix("../").map(str::to_string))
        .collect()
}

/// Name each of `names` in `root`'s `.yidam/tonpa/tonpa.lock`, keeping what it holds.
///
/// The graph reads a fetched copy only by a name the lock holds (#1995), so a fixture that
/// plants a copy by hand writes the lock `tonpa install` would have. The url and hash are
/// placeholders: nothing a fixture runs fetches or verifies them.
pub fn lock_names(root: &Path, names: &[&str]) {
    let path = root.join(".yidam/tonpa/tonpa.lock");
    let mut lock = yidam::deps::load_lock(&path).unwrap();
    for name in names {
        if lock.packages.iter().all(|p| p.name != *name) {
            lock.packages.push(yidam::deps::LockedPackage {
                name: (*name).to_string(),
                url: format!("http://127.0.0.1:1/{name}.yiz"),
                sha256: "00".to_string(),
                commit: None,
                uncommitted: false,
                genesis: None,
                model: None,
                dims: None,
                nodes: None,
                rev: None,
                export: None,
                export_sha256: None,
                roles: Default::default(),
                public_base: None,
            });
        }
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, toml::to_string(&lock).unwrap()).unwrap();
}

/// [`lock_names`] for one package at `commit`, with a `bundle.yiz` beside its copy that the
/// entry's hash matches, replacing any entry of that name.
///
/// The bundle archives the copy's `corpus/` and `roles/` as they are when this is called, so
/// call it after writing them: `verify_installed` holds the unpacked trees to the archive
/// (#2294), and a file written after this is an edit to the pinned copy.
///
/// For a reader that checks the bundle against the lock, as `gather` does for a local peer.
pub fn lock_bundle(root: &Path, name: &str, commit: &str) {
    let copy = root.join(".yidam/tonpa").join(name);
    std::fs::create_dir_all(&copy).unwrap();
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    let mut append = |rel: &str, bytes: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, rel, bytes).unwrap();
    };
    append("manifest.yml", format!("commit: \"{commit}\"\n").as_bytes());
    for tree in ["corpus", "roles"] {
        let dir = copy.join(tree);
        if dir.is_dir() {
            for (rel, bytes) in yidam::deps::tree_entries(&dir).unwrap() {
                append(&format!("{tree}/{rel}"), &bytes);
            }
        }
    }
    let bundle = tar.into_inner().unwrap().finish().unwrap();
    std::fs::write(copy.join("bundle.yiz"), &bundle).unwrap();
    let path = root.join(".yidam/tonpa/tonpa.lock");
    let mut lock = yidam::deps::load_lock(&path).unwrap();
    lock.packages.retain(|p| p.name != name);
    lock.packages.push(yidam::deps::LockedPackage {
        name: name.to_string(),
        url: format!("http://127.0.0.1:1/{name}.yiz"),
        sha256: yidam::deps::sha256_hex(&bundle),
        commit: Some(commit.to_string()),
        uncommitted: false,
        genesis: None,
        model: None,
        dims: None,
        nodes: None,
        rev: None,
        export: None,
        export_sha256: None,
        roles: Default::default(),
        public_base: None,
    });
    std::fs::write(&path, toml::to_string(&lock).unwrap()).unwrap();
}

/// The manifest naming the order an example was written in, if it ships one.
const HISTORY: &str = "history.toml";

/// One commit in that order: what it says, when, and which path prefixes it introduces.
///
/// `branch` and `merge` are for a history that is not a line, which a sangha's is (#2306).
/// `src/cmd/init_example.rs` reads the same manifest and says what each key means; the two
/// readers are held equal by `init_example_writes_the_corpus_this_gate_builds`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryCommit {
    message: String,
    date: Option<String>,
    branch: Option<String>,
    merge: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    author: Option<String>,
    commit: Vec<HistoryCommit>,
}

/// The order `examples/<name>` was written in, or `None` where it does not say.
///
/// `yidam replay` reconstructs corpus health at every commit that touched the corpus, so a
/// corpus materialised with one genesis commit gives it nothing to reconstruct, and a
/// walkthrough's replay section would be a description of the feature rather than a run of it
/// (#452). An example that ships a manifest gets that history; every other example gets the
/// single genesis commit it always had, which is why this returns an option rather than a
/// default.
fn history(root: &Path, name: &str) -> Option<History> {
    let p = root.join(format!("examples/{name}/{HISTORY}"));
    let text = std::fs::read_to_string(&p).ok()?;
    let parsed: History = toml::from_str(&text)
        .unwrap_or_else(|e| panic!("{} is not a usable history manifest: {e}", p.display()));
    assert!(
        !parsed.commit.is_empty(),
        "{} declares no commits; delete it rather than shipping an empty history",
        p.display()
    );
    Some(parsed)
}

fn git(dir: &Path, args: &[&str], name: &str) {
    let out = git::raw(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} failed for {name}: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
}

/// Build the repository one commit at a time, in the order the manifest gives.
///
/// Paths are **prefixes**, so a commit names a directory or a file and picks up whatever is
/// under it. A commit that stages nothing is a stale manifest entry and fails here rather than
/// producing an empty commit nobody would notice — that is the failure mode this whole file
/// exists to prevent, one layer down.
///
/// Whatever the manifest does not name is swept into a final commit rather than dropped: a
/// file added to an example without a thought about its history must still reach the corpus,
/// or the gate would be checking a subset of what ships and saying nothing.
///
/// `files` is each file's path in the corpus and where to copy it from. A file is written when
/// its commit stages it, because one held by a single branch would otherwise be an untracked
/// file git will not switch over.
fn replay_history(dir: &Path, name: &str, history: &History, files: &[(String, PathBuf)]) {
    // Given per command and not written to the repository's config, so a page that commits does
    // so as whoever `materialize` said the reader is.
    let author = history.author.as_deref().map(|a| {
        let (who, email) = a
            .split_once(" <")
            .unwrap_or_else(|| panic!("{name}: author {a:?} is not `Name <email>`"));
        [
            format!("user.name={who}"),
            format!("user.email={}", email.trim_end_matches('>')),
            "commit.gpgSign=false".to_string(),
        ]
    });
    let commit = |verb: &[&str], message: &str, date: Option<&str>| {
        let mut args: Vec<&str> = Vec::new();
        for c in author.iter().flatten() {
            args.extend(["-c", c]);
        }
        args.extend(verb);
        args.extend(["-m", message]);
        // `raw_at` rather than `raw`, because a reader comparing `replay` to this manifest
        // is comparing dates and git takes the author's and the committer's from different
        // places.
        let out = match date {
            Some(date) => git::raw_at(dir, &args, date),
            None => git::raw(dir, &args),
        };
        assert!(
            out.status.success(),
            "{name}: commit {message:?} failed: {}{}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    };
    let write = |rel: &str, from: &Path| {
        let to = dir.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, &to).unwrap_or_else(|e| panic!("copy {}: {e}", from.display()));
    };

    let mut committed: BTreeSet<&str> = BTreeSet::new();
    let mut on = "main";
    for c in &history.commit {
        let branch = c.branch.as_deref().unwrap_or("main");
        if branch != on {
            let exists = git::succeeded(
                dir,
                &[
                    "show-ref",
                    "--verify",
                    "-q",
                    &format!("refs/heads/{branch}"),
                ],
            );
            if exists {
                git(dir, &["checkout", "-q", branch], name);
            } else {
                git(dir, &["checkout", "-q", "-b", branch, "main"], name);
            }
            on = branch;
        }
        if let Some(from) = &c.merge {
            assert!(
                c.paths.is_empty(),
                "{name}: history entry {:?} merges and names paths; it can do one",
                c.message
            );
            let verb = ["merge", "-q", "--no-ff", "--no-log", from.as_str()];
            commit(&verb, &c.message, c.date.as_deref());
            continue;
        }
        let mut staged = false;
        for (rel, from) in files {
            if c.paths
                .iter()
                .any(|p| rel == p || rel.starts_with(&format!("{p}/")))
            {
                write(rel, from);
                git(dir, &["add", "--", rel], name);
                committed.insert(rel);
                staged = true;
            }
        }
        assert!(
            staged,
            "{name}: history entry {:?} names no file that exists — the manifest has drifted \
             from the corpus",
            c.message
        );
        // Already-committed files stage as no-ops, so an entry can still be empty here.
        let nothing_new = git::succeeded(dir, &["diff", "--cached", "--quiet"]);
        assert!(
            !nothing_new,
            "{name}: history entry {:?} adds nothing not already committed",
            c.message
        );
        commit(&["commit", "-q"], &c.message, c.date.as_deref());
    }

    if on != "main" {
        git(dir, &["checkout", "-q", "main"], name);
    }
    let rest: Vec<_> = files
        .iter()
        .filter(|(rel, _)| !committed.contains(rel.as_str()))
        .collect();
    if !rest.is_empty() {
        for (rel, from) in rest {
            write(rel, from);
            git(dir, &["add", "--", rel], name);
        }
        commit(
            &["commit", "-q"],
            "establish: the remainder of the corpus",
            None,
        );
    }
}

pub struct Example {
    /// A **workspace**, not the corpus. The corpus is at `dir/<name>`, and a path dependency
    /// is materialised beside it at `dir/<dep>` so that `path = "../dep"` resolves the way it
    /// does in this repository (#456).
    dir: tempfile::TempDir,
    name: String,
}

impl Example {
    /// Materialize `examples/<name>` as a standalone repository.
    ///
    /// From `git ls-files`, matching how every other suite here builds a tree: a directory
    /// walk would pick up `.DS_Store` and any local scratch, and this test would then be
    /// measuring the maintainer's working directory.
    pub fn materialize(name: &str) -> Self {
        let root = repo_root();
        let dir = tempfile::tempdir().unwrap();
        let prefix = format!("examples/{name}/");

        let files = tracked_under(&root, &prefix);
        assert!(
            !files.is_empty(),
            "no tracked files under {prefix} — `{name}` is missing or unstaged. An example \
             directory that git does not know about is invisible to every check here"
        );
        let here = dir.path().join(name);
        std::fs::create_dir_all(&here).unwrap();
        let mut corpus: Vec<(String, PathBuf)> = Vec::new();
        for tracked in &files {
            let rel = tracked.strip_prefix(&prefix).unwrap();
            // The manifest describes the repository being built; it is not part of it.
            if rel == HISTORY {
                continue;
            }
            corpus.push((rel.to_string(), root.join(tracked)));
        }

        // Anything this example declares a path dependency on is materialised beside it. No
        // git and no history: nothing runs a command inside a dependency, and `deps::resolved`
        // reads its `.yidam/corpus` off the filesystem.
        for dep in path_dependencies(&root.join(&prefix)) {
            let dep_prefix = format!("examples/{dep}/");
            let dep_files = tracked_under(&root, &dep_prefix);
            assert!(
                !dep_files.is_empty(),
                "{name} declares a path dependency on `{dep}`, which is not an example in \
                 this repository — the walkthrough it appears in cannot be reproduced"
            );
            for tracked in &dep_files {
                let rel = tracked.strip_prefix(&dep_prefix).unwrap();
                if rel == HISTORY {
                    continue;
                }
                let to = dir.path().join(&dep).join(rel);
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(root.join(tracked), &to).unwrap();
            }
        }

        // A real repository: `lint` reads history for `orphan-in` dating, and every path in
        // the corpus resolves from the toplevel. The branch is named: without `-b` it follows
        // `init.defaultBranch`, which is `master` on a runner with no config, and a test that
        // reads `main` (a round record is `.yidam/loop/<branch>.json`) passes only where the
        // machine's own config says `main`.
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec!["config", "user.email", "example@yidam.test"],
            vec!["config", "user.name", "Example"],
        ] {
            git(&here, &args, name);
        }

        match history(&root, name) {
            Some(history) => replay_history(&here, name, &history, &corpus),
            None => {
                for (rel, from) in &corpus {
                    let to = here.join(rel);
                    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                    std::fs::copy(from, &to)
                        .unwrap_or_else(|e| panic!("copy {}: {e}", from.display()));
                }
                let genesis = format!("genesis: the {name} example");
                git(&here, &["add", "-A"], name);
                git(&here, &["commit", "-q", "-m", &genesis], name);
            }
        }
        Self {
            dir,
            name: name.to_string(),
        }
    }

    /// A workspace a test built itself, holding a repository at `dir/<name>`: for a suite
    /// that drives an example's machinery over a fixture no example ships.
    pub fn adopt(dir: tempfile::TempDir, name: &str) -> Self {
        assert!(
            dir.path().join(name).join(".git").exists(),
            "{name} is not a repository"
        );
        Self {
            dir,
            name: name.to_string(),
        }
    }

    /// [`Example::materialize`], with every step this build cannot invoke struck from the manifest.
    ///
    /// **For the suites that run a whole plan.** `yidam run` with no step named resolves the
    /// entire manifest and refuses all of it if any one step is unrunnable, deliberately: a plan
    /// holding a step this binary declines is a plan that would half advance the corpus, so it is
    /// stopped before anything runs rather than skipped past. Since #1102 `examples/streamflow`
    /// ships RFC-0042's reference case — a calculator declared `run = { gluon = … }` — so a build
    /// without `calculators-gluon` cannot run that example's plan at all.
    ///
    /// So the plan those suites run is the runnable part of the manifest, and the amendment is a
    /// commit like any other: the corpus they measure is a real corpus and not a materialized tree
    /// with an uncommitted edit in it. In a build carrying the feature nothing is struck and
    /// nothing is committed, and `capability_run.rs`'s
    /// `a_typed_capability_is_shipped_and_is_run_in_one_build_and_declined_in_the_other` is what
    /// holds that to the build rather than to this function's discretion.
    ///
    /// By text surgery on the section rather than by re-serializing the TOML, because these
    /// manifests carry more prose than declaration and a round trip would drop all of it —
    /// including the comments saying why each step reads what it reads, which is the part a failure
    /// in one of these suites is read alongside.
    ///
    /// Typed-ness is read off the *shape* of `run` — a table rather than an array — which is the
    /// same distinction the CLI's own `Run` deserializer draws. Deserializing that type instead
    /// would skip exactly the declarations it got wrong, and it is `pub(crate)` to `yidam` anyway.
    pub fn materialize_runnable(name: &str) -> Self {
        Self::without_typed_steps(name, !cfg!(feature = "calculators-gluon"))
    }

    /// [`Example::materialize`], with every typed step struck from the manifest whatever this
    /// build can invoke.
    ///
    /// **For a plan a second binary runs too.** `receipt_compat` hands one corpus to this build
    /// and to a released CLI, and a release before `cli/v0.38.0` has no typed arm: it refuses a
    /// whole plan that holds a typed step. Since #2834 this build has the arm, so
    /// [`Example::materialize_runnable`] strikes nothing, and the plan must be cut to what the
    /// other binary can run.
    pub fn materialize_argv_only(name: &str) -> Self {
        Self::without_typed_steps(name, true)
    }

    /// [`Example::materialize`], with the typed steps struck and that committed where `strike`.
    fn without_typed_steps(name: &str, strike: bool) -> Self {
        #[derive(serde::Deserialize, Default)]
        struct Manifest {
            #[serde(default)]
            capability: BTreeMap<String, Declaration>,
        }
        #[derive(serde::Deserialize)]
        struct Declaration {
            run: toml::Value,
        }

        let e = Self::materialize(name);
        let manifest = e.path().join(".yidam/capabilities.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            return e;
        };
        let caps = toml::from_str::<Manifest>(&text)
            .unwrap_or_else(|x| panic!("{name}'s capability manifest does not parse: {x}"))
            .capability;

        let mut kept = text.clone();
        for (step, d) in &caps {
            let typed = matches!(d.run, toml::Value::Table(_));
            if !typed || !strike {
                continue;
            }
            let header = format!("[capability.{step}]");
            let at = kept.find(&header).unwrap_or_else(|| {
                panic!("`{step}` is declared in {name} and `{header}` is not in its manifest")
            });
            // To the next section header at column 0, or to the end. Searched from past this one,
            // so a manifest whose last entry is the struck one ends the slice at EOF.
            let end = kept[at + header.len()..]
                .find("\n[")
                .map(|i| at + header.len() + i + 1)
                .unwrap_or(kept.len());
            kept = format!("{}{}", &kept[..at], &kept[end..]);
        }
        if kept == text {
            return e;
        }
        std::fs::write(&manifest, kept).expect("striking the unrunnable steps");
        git::out(&e.path(), &["add", "-A"]);
        git::out(
            &e.path(),
            &["commit", "-m", "scaffold: the plan this build can run"],
        );
        e
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().join(&self.name)
    }

    pub fn run(&self, args: &[&str]) -> (String, String, i32) {
        self.run_with_env(args, &[])
    }

    /// The same, with variables the caller adds to the environment.
    ///
    /// `walkthrough_transcripts` needs it: a page that documents an `export` before a
    /// transcript is telling the reader what the command was run with, and re-running it
    /// with anything else would be checking a different command.
    pub fn run_with_env(&self, args: &[&str], env: &[(String, String)]) -> (String, String, i32) {
        let out = yidam()
            .current_dir(self.path())
            .args(args)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .output()
            .unwrap();
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status.code().unwrap_or(-1),
        )
    }
}

// ── walking the repository ────────────────────────────────────────────────────
//
// Every guard below that discovers its inputs by walking the working tree has to answer the
// same question first: which directories here are not authored? Seven of them answered it
// separately, with seven hand-written name lists, and the lists disagreed — `dist` in three,
// `.claude` in three, `results` in one, `.astro` in one, and `dist-*` in none of them.
//
// #900 is what that costs. `yidam/web/docs/test/quality-render.mjs` builds into
// `dist-quality-test` and removes it when the block ends, so an interrupted `npm test` leaves
// a Starlight build behind. `.gitignore` has declared `dist-*/` since #467, so `git status`
// shows nothing; the cargo scanners' lists said `dist` and not `dist-*`, so three
// `design_tokens` assertions failed on hundreds of Starlight's own compiled custom
// properties, during a gate that has nothing to do with the docs, naming files the developer
// did not write in a directory they cannot see.
//
// So the rule is git's, read from git, rather than a name list that has to be remembered
// twice. A build directory that `.gitignore` already covers is covered here the day it is
// added, and the next `dist-`-prefixed name needs no edit in this file.

/// The repository root, from `start`, as git computes it.
///
/// `start` may be a file — `prescribing_targets` walks `mise.yidam.toml` as one of its
/// targets, and `WalkDir` is happy to yield a single file — so git is run in the nearest
/// directory rather than in `start` itself.
fn git_toplevel(start: &Path) -> PathBuf {
    let anchor = if start.is_dir() {
        start
    } else {
        start.parent().unwrap_or(start)
    };
    let out = git::raw(anchor, &["rev-parse", "--show-toplevel"]);
    assert!(
        out.status.success(),
        "{} is not inside a git repository, so nothing here can tell authored files from \
         build output: {}",
        start.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let top = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim().to_string());
    top.canonicalize()
        .unwrap_or_else(|e| panic!("{} is unreadable: {e}", top.display()))
}

/// Every path under `top` that git ignores, relative to `top` and without a trailing slash.
///
/// `--directory` collapses a wholly-ignored directory to its own name, so the set stays at
/// 147 entries here rather than the 258,307 individual files inside them — and pruning at the
/// directory is what keeps the walk from descending into `target/` at all. An ignored *file*
/// inside a tracked directory (`yidam/tests/results/**/transcript.jsonl`) is listed
/// individually by the same call, which is why [`repo_walk_keeping`] checks files against
/// this set too and not only directories.
fn git_ignored(top: &Path) -> BTreeSet<String> {
    let out = git::raw(
        top,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "--no-empty-directory",
        ],
    );
    // A failure here must not degrade to "ignore nothing": that is the state #900 reports,
    // and it is silent.
    assert!(
        out.status.success(),
        "git could not list ignored paths in {}, so this walk would scan build output: {}",
        top.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .collect()
}

/// A walk of the tree under `start` with everything git ignores pruned away.
///
/// `start` may be any directory inside the repository; the ignore rules are always read at
/// the repository root, because that is where they are written.
pub fn repo_walk(start: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    repo_walk_keeping(start, |_| true)
}

/// The same walk, with an additional predicate for directories a caller excludes for reasons
/// of its own.
///
/// The split is deliberate. `keep` is for *semantic* exclusions — `parity_implementations`
/// does not consider `yidam/tests/results/` an implementation, and `install_channels` does
/// not consider a dot-directory documentation — which are judgements about what the guard is
/// asking, and belong with the question. Build output is not a judgement, and is not passed
/// here by anyone.
pub fn repo_walk_keeping<F>(start: &Path, keep: F) -> impl Iterator<Item = walkdir::DirEntry>
where
    F: Fn(&walkdir::DirEntry) -> bool,
{
    // Loud rather than empty. `WalkDir` on a path that does not exist yields one error and
    // then nothing, so a caller that filters errors away sees an empty walk and passes —
    // which is how a guard stops guarding without going red. A walk root that is not there
    // is a defect in the caller or a moved directory, and either is worth a panic.
    let canonical = start.canonicalize().unwrap_or_else(|e| {
        panic!(
            "cannot walk {}: {e}. A walk root that does not exist would otherwise scan \
             nothing and pass.",
            start.display()
        )
    });
    let top = git_toplevel(&canonical);
    let ignored = git_ignored(&top);

    // Where the walk begins, as a repo-relative prefix, so an entry's path can be named the
    // way `.gitignore` names it.
    //
    // Computed once from the canonical form and then applied to paths the walk builds from
    // `start` **as the caller gave it**, rather than canonicalizing the walk root. Every
    // caller here roots at `repo_root()`, which is `CARGO_MANIFEST_DIR/../..` — not a
    // canonical path — and then strips that same prefix off each entry to get the name it
    // reports. Handing walkdir the canonical root instead silently broke that strip: the
    // paths came back absolute, `rel.starts_with(DESIGN)` matched nothing, and
    // `system_surfaces` returned zero. The `only 0 …; the walk is looking at the wrong tree`
    // assertion is the only reason that was a failure and not a pass over an empty set.
    let prefix = canonical
        .strip_prefix(&top)
        .unwrap_or_else(|_| panic!("{} is not inside {}", canonical.display(), top.display()))
        .to_path_buf();
    let start = start.to_path_buf();

    walkdir::WalkDir::new(start.clone())
        .into_iter()
        .filter_entry(move |e| {
            if e.depth() == 0 {
                return true;
            }
            // By name and not by path: a `.git` at any depth is a repository, never
            // authored content, and the ignore list does not mention the one at the root.
            if e.file_name() == ".git" {
                return false;
            }
            // Cannot fail — walkdir builds every path by joining onto the root above.
            let under = e
                .path()
                .strip_prefix(&start)
                .expect("walkdir yields paths under its own root");
            let rel = prefix.join(under).to_string_lossy().replace('\\', "/");
            if ignored.contains(&rel) {
                return false;
            }
            keep(e)
        })
        .filter_map(Result::ok)
}

/// This build's command tree, as clap holds it (#2692).
///
/// The one source of every roster a test is built on. It is [`yidam::cli::command_with`], the
/// parser `main.rs` runs, linked from the library this test binary was built beside, so it has
/// the commands and flags of the binary under test and of no other build. Nothing here reads
/// `--help` text: a reader of that text narrows without failing when the text changes shape,
/// which eleven separate parsers once could.
pub fn command_tree() -> clap::Command {
    let mut tree = yidam::cli::command_with(yidam::help::render);
    // Built, so a flag a parent declares `global` is on each child, as a parse would have it.
    tree.build();
    tree
}

/// The command at `path` (`["vault", "push"]`), or `None` where this build has none there.
/// A hidden alias is found like any other name, since a caller may still type it.
pub fn command_at(path: &[&str]) -> Option<clap::Command> {
    let mut at = command_tree();
    for name in path {
        at = at.find_subcommand(name)?.clone();
    }
    Some(at)
}

/// The subcommands a reader is offered at `path`, in declaration order: not hidden ones, and
/// not clap's own `help`. Empty where `path` is no command or has none.
pub fn subcommands_of(path: &[&str]) -> Vec<String> {
    let Some(at) = command_at(path) else {
        return Vec::new();
    };
    at.get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
        .map(|c| c.get_name().to_string())
        .collect()
}

/// Whether the command at `path` declares `--<long>` itself. A flag only its subcommands take
/// is theirs, and one a parent marks `global` is the child's too, as clap propagates it.
pub fn takes_flag(path: &[&str], long: &str) -> bool {
    command_at(path).is_some_and(|c| c.get_arguments().any(|a| a.get_long() == Some(long)))
}

/// The values `--<long>` accepts on the command at `path`, hidden ones left out. Empty where
/// the flag is absent or takes any value.
pub fn possible_values(path: &[&str], long: &str) -> Vec<String> {
    let Some(at) = command_at(path) else {
        return Vec::new();
    };
    let values: Vec<String> = at
        .get_arguments()
        .find(|a| a.get_long() == Some(long))
        .map(|a| {
            a.get_possible_values()
                .iter()
                .filter(|v| !v.is_hide_set())
                .map(|v| v.get_name().to_string())
                .collect()
        })
        .unwrap_or_default();
    values
}

/// Every command a reader is offered at the top level.
///
/// The keys of [`writers`]; see there for the floor.
pub fn commands() -> BTreeSet<String> {
    writers().into_keys().collect()
}

/// Every top-level command, and whether [`yidam::help::GROUPS`] marks it as writing.
///
/// The names are clap's. The marker is the table's, which is the one place that judgment is
/// made: `--help-all` prints its `*` from the same entry. A command the table does not place
/// reads as a reader here, and `command_roster.rs` is what fails for it.
pub fn writers() -> BTreeMap<String, bool> {
    let marked: BTreeSet<&str> = yidam::help::GROUPS
        .iter()
        .flat_map(|g| g.commands)
        .filter(|e| e.writes)
        .map(|e| e.name)
        .collect();
    let found: BTreeMap<String, bool> = subcommands_of(&[])
        .into_iter()
        .map(|name| {
            let writes = marked.contains(name.as_str());
            (name, writes)
        })
        .collect();
    assert!(
        found.len() > 20,
        "clap holds only {} command(s), so this is not the tree the binary parses with: \
         {found:?}",
        found.len()
    );
    found
}

/// Every path a document actually carries a value at, in the schema's own notation.
pub fn paths_of(
    node: &serde_json::Value,
    path: &str,
    out: &mut std::collections::BTreeSet<String>,
) {
    match node {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let here = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                out.insert(here.clone());
                paths_of(child, &here, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                paths_of(item, &format!("{path}[]"), out);
            }
        }
        _ => {}
    }
}

/// The committed report contract.
pub fn report_schema() -> serde_json::Value {
    let path = repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?} is not JSON: {e}"))
}

/// Hold `x-commands` in the report contract to what `command` emitted: its fields at the top of
/// a report are exactly the ones the schema gives it (#2589).
///
/// The public-name roster reads `x-commands`, so this is what makes a field that leaves one
/// command's report leave the roster. `docs` are that command's reports, enough of them to
/// carry every field between them. `absent` names those they cannot carry, and one that turns
/// up is a stale excuse.
#[track_caller]
pub fn assert_emits<'a>(
    command: &str,
    docs: impl IntoIterator<Item = &'a serde_json::Value>,
    absent: &[&str],
) {
    use std::collections::BTreeSet;
    let schema = report_schema();
    let fields = |v: &serde_json::Value| -> BTreeSet<String> {
        v.as_object().expect("an object").keys().cloned().collect()
    };
    let envelope: BTreeSet<String> = schema["required"]
        .as_array()
        .expect("the envelope's fields")
        .iter()
        .map(|f| f.as_str().expect("a field name").to_string())
        .collect();
    let given: BTreeSet<String> = schema["properties"]
        .as_object()
        .expect("the contract's fields")
        .iter()
        .filter(|(_, field)| {
            let commands = field["x-commands"].as_array();
            commands.is_some_and(|c| c.iter().any(|c| c == command))
        })
        .map(|(name, _)| name.clone())
        .collect();
    let emitted: BTreeSet<String> = docs.into_iter().flat_map(fields).collect();
    let emitted: BTreeSet<String> = emitted.difference(&envelope).cloned().collect();
    let absent: BTreeSet<String> = absent.iter().map(|f| f.to_string()).collect();

    let unlisted: Vec<_> = emitted.difference(&given).collect();
    assert!(
        unlisted.is_empty(),
        "`yidam {command}` emits {unlisted:?}, and report.schema.json does not say so. Add \
         \"{command}\" to the field's `x-commands`, then regenerate the public-name roster."
    );
    let stale: Vec<_> = absent.intersection(&emitted).collect();
    assert!(
        stale.is_empty(),
        "`yidam {command}` emitted {stale:?}, excused here as absent. Remove the excuse."
    );
    let expected: BTreeSet<String> = emitted.union(&absent).cloned().collect();
    assert_eq!(
        expected, given,
        "report.schema.json's `x-commands` gives `{command}` the fields on the right, and its \
         reports here carry the ones on the left. If a field left the report, take the command \
         out of its `x-commands` and record the removal. If these reports only fail to reach \
         it, reach it."
    );
}

/// Whether `x-commands` gives `node` to `command`: a node that has none is every command's that
/// has the field it is in. The roster reads the same marks (#2789).
fn gives(node: &serde_json::Value, command: &str) -> bool {
    let marked = node["x-commands"].as_array();
    marked.is_none_or(|own| own.iter().any(|c| c == command))
}

/// The branches of a schema node that apply to `command`'s `value`: the node, what its `$ref`
/// names, and each `oneOf`, `anyOf` or `allOf` branch of this command's that the value validates
/// against.
fn applying<'s>(
    schema: &'s serde_json::Value,
    node: &'s serde_json::Value,
    command: &str,
    value: &serde_json::Value,
    out: &mut Vec<&'s serde_json::Value>,
) {
    out.push(node);
    if let Some(name) = node["$ref"].as_str() {
        let target = schema.pointer(name.trim_start_matches('#'));
        applying(
            schema,
            target.expect("a $ref that resolves"),
            command,
            value,
            out,
        );
    }
    for keyword in ["oneOf", "anyOf", "allOf"] {
        for branch in node[keyword].as_array().into_iter().flatten() {
            if gives(branch, command) && accepts(schema, branch, value) {
                applying(schema, branch, command, value, out);
            }
        }
    }
}

fn accepts(
    schema: &serde_json::Value,
    node: &serde_json::Value,
    value: &serde_json::Value,
) -> bool {
    let alone = serde_json::json!({ "$defs": schema["$defs"], "allOf": [node] });
    jsonschema::validator_for(&alone)
        .expect("a subschema of the contract compiles")
        .is_valid(value)
}

/// Every path of `command`'s `value` that no schema node applying to it declares, and every one
/// whose shapes are all other commands'.
fn undeclared(
    schema: &serde_json::Value,
    node: &serde_json::Value,
    command: &str,
    value: &serde_json::Value,
    path: &str,
    out: &mut std::collections::BTreeSet<String>,
) {
    let mut nodes = Vec::new();
    applying(schema, node, command, value, &mut nodes);
    for keyword in ["oneOf", "anyOf"] {
        for node in &nodes {
            let shapes = node[keyword].as_array().map_or(&[][..], Vec::as_slice);
            if !shapes.is_empty()
                && !shapes
                    .iter()
                    .any(|s| gives(s, command) && accepts(schema, s, value))
            {
                out.insert(format!("{path} (a shape of this command's)"));
            }
        }
    }
    for (name, child) in value.as_object().into_iter().flatten() {
        let here = format!("{path}.{name}");
        let named: Vec<_> = nodes.iter().map(|n| &n["properties"][name]).collect();
        let named: Vec<_> = named
            .into_iter()
            .filter(|n| n.is_object() && gives(n, command))
            .collect();
        let open = nodes.iter().map(|n| &n["additionalProperties"]);
        let of = match named.is_empty() {
            false => named,
            true => open.filter(|n| n.is_object()).collect(),
        };
        if of.is_empty() {
            out.insert(here);
            continue;
        }
        for n in of {
            undeclared(schema, n, command, child, &here, out);
        }
    }
    let of: Vec<_> = nodes
        .iter()
        .map(|n| &n["items"])
        .filter(|n| n.is_object() && gives(n, command))
        .collect();
    for item in value.as_array().into_iter().flatten() {
        if of.is_empty() {
            out.insert(format!("{path}[]"));
        }
        for n in &of {
            undeclared(schema, n, command, item, &format!("{path}[]"), out);
        }
    }
}

/// Every path of `command`'s `doc` that `schema` does not declare for it.
pub fn undeclared_paths(
    schema: &serde_json::Value,
    command: &str,
    doc: &serde_json::Value,
) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    undeclared(schema, schema, command, doc, "", &mut paths);
    paths.iter().map(|p| p[1..].to_string()).collect()
}

/// Hold `command`'s reports to the contract: each validates, and each path in it is declared
/// (#2747).
///
/// A value is read against the shape it has, and that shape has to be this command's by its
/// `x-commands`. The roster gives a command the paths of its own shapes and no others (#2789).
#[track_caller]
pub fn assert_declared<'a>(command: &str, docs: impl IntoIterator<Item = &'a serde_json::Value>) {
    let schema = report_schema();
    let validator = jsonschema::validator_for(&schema).expect("the contract compiles");
    let mut wrong = std::collections::BTreeSet::new();
    for doc in docs {
        for e in validator.iter_errors(doc) {
            wrong.insert(format!("at `{}`: {e}", e.instance_path()));
        }
        wrong.extend(
            undeclared_paths(&schema, command, doc)
                .iter()
                .map(|p| format!("`{p}` is not declared")),
        );
    }
    assert!(
        wrong.is_empty(),
        "`yidam {command}` emits what report.schema.json does not describe: {wrong:#?}"
    );
}

/// [`assert_declared`], and the converse: every nested path the contract gives `command` is carried
/// by some report here (#2747).
///
/// [`assert_emits`] holds the names at the top. This is the rest, for a command whose report no
/// golden can hold: `docs` between them have to reach what the schema declares, so a declaration
/// that names a field the type does not have is red here, and so is a value of a closed set that
/// none of them holds. `unreached` names the ones they do not reach, each by itself, and one that
/// is reached is a stale excuse. A path inside a `$defs` entry is named from that entry as well as
/// from each place that uses it.
///
/// Where a field is one name with several shapes, each shape `x-commands` gives this command is
/// asked for, and no other command's is.
#[track_caller]
pub fn assert_shape<'a>(
    command: &str,
    docs: impl IntoIterator<Item = &'a serde_json::Value>,
    unreached: &[&str],
) {
    let docs: Vec<&serde_json::Value> = docs.into_iter().collect();
    assert_declared(command, docs.iter().copied());
    let mut names = shape_of(command, &docs).missing;
    names.extend(unprinted(command, &docs));
    assert_excused(command, &names, unreached);
}

/// The nested paths the contract gives a command, of the fields some report of it has.
pub struct Shape {
    /// Those no report carries, topmost only: what [`assert_shape`] refuses.
    pub missing: BTreeSet<String>,
    /// Those one does.
    pub reached: BTreeSet<String>,
}

/// Read `command`'s reports against the shapes the contract gives it.
pub fn shape_of(command: &str, docs: &[&serde_json::Value]) -> Shape {
    use serde_json::Value;

    struct Walk<'s> {
        schema: &'s Value,
        command: &'s str,
        missing: BTreeSet<String>,
        reached: BTreeSet<String>,
    }
    impl Walk<'_> {
        fn walk(&mut self, node: &Value, values: &[&Value], path: &str) {
            if let Some(name) = node["$ref"].as_str() {
                let target = self.schema.pointer(name.trim_start_matches('#'));
                let name = name.trim_start_matches("#/$defs/");
                self.walk(target.expect("a $ref that resolves"), values, name);
            }
            for keyword in ["oneOf", "anyOf", "allOf"] {
                for (i, branch) in node[keyword].as_array().into_iter().flatten().enumerate() {
                    if !gives(branch, self.command) {
                        continue;
                    }
                    let of: Vec<&Value> = values
                        .iter()
                        .filter(|v| accepts(self.schema, branch, v))
                        .copied()
                        .collect();
                    if !of.is_empty() {
                        self.walk(branch, &of, path);
                    } else if branch["type"] != "null" {
                        self.missing.insert(format!("{path}|{i}"));
                    }
                }
            }
            for (name, child) in node["properties"].as_object().into_iter().flatten() {
                if !gives(child, self.command) {
                    continue;
                }
                let here = format!("{path}.{name}");
                self.step(child, values.iter().filter_map(|v| v.get(name)), here);
            }
            if node["items"].is_object() && gives(&node["items"], self.command) {
                let items = values.iter().filter_map(|v| v.as_array()).flatten();
                self.step(&node["items"], items, format!("{path}[]"));
            }
            if node["additionalProperties"].is_object() {
                let held = values.iter().filter_map(|v| v.as_object());
                let held = held.flat_map(|o| o.values());
                let here = format!("{path}.*");
                self.step(&node["additionalProperties"], held, here);
            }
        }

        /// Descend where some report holds a value, and otherwise say that none does.
        fn step<'v>(
            &mut self,
            node: &Value,
            values: impl Iterator<Item = &'v Value>,
            path: String,
        ) {
            let values: Vec<&Value> = values.filter(|v| !v.is_null()).collect();
            if values.is_empty() {
                self.missing.insert(path);
            } else {
                self.reached.insert(path.clone());
                self.walk(node, &values, &path);
            }
        }
    }

    let schema = report_schema();
    let mut walk = Walk {
        schema: &schema,
        command,
        missing: BTreeSet::new(),
        reached: BTreeSet::new(),
    };
    for (name, node) in schema["properties"].as_object().expect("properties") {
        let commands = node["x-commands"].as_array();
        let commands = commands.map_or(&[][..], Vec::as_slice);
        let values: Vec<&Value> = docs
            .iter()
            .filter_map(|d| d.get(name))
            .filter(|v| !v.is_null())
            .collect();
        // A field no report here holds is `assert_emits`' to refuse or excuse.
        if commands.iter().any(|c| c == command) && !values.is_empty() {
            walk.walk(node, &values, name);
        }
    }
    Shape {
        missing: walk.missing.difference(&walk.reached).cloned().collect(),
        reached: walk.reached,
    }
}

/// Does a report schema declare `path`? Walks `properties` and `items` the way [`paths_of`] builds
/// them, so the two notations are the same notation.
///
/// At each step it carries every subschema that applies there — the node, and whatever a local
/// `$ref`, `oneOf`, `anyOf` or `allOf` folds into it — and a segment is declared when any of
/// them declares it. `report_goldens.rs`'s `applicable` says why a set and not a recursion:
/// `subject` is two shapes under one key, and `intersect`'s rows are `$defs` reached by `$ref`.
pub fn declares(schema: &serde_json::Value, path: &str) -> bool {
    fn expand<'a>(
        root: &'a serde_json::Value,
        node: &'a serde_json::Value,
        out: &mut Vec<&'a serde_json::Value>,
    ) {
        out.push(node);
        if let Some(target) = node
            .get("$ref")
            .and_then(|r| r.as_str())
            .and_then(|r| r.strip_prefix('#'))
            .and_then(|pointer| root.pointer(pointer))
        {
            expand(root, target, out);
        }
        for keyword in ["oneOf", "anyOf", "allOf"] {
            for branch in node
                .get(keyword)
                .and_then(|b| b.as_array())
                .into_iter()
                .flatten()
            {
                expand(root, branch, out);
            }
        }
    }
    fn step<'a>(
        root: &'a serde_json::Value,
        nodes: &[&'a serde_json::Value],
        child: impl Fn(&'a serde_json::Value) -> Option<&'a serde_json::Value>,
    ) -> Vec<&'a serde_json::Value> {
        let mut out = Vec::new();
        for node in nodes {
            if let Some(next) = child(node) {
                expand(root, next, &mut out);
            }
        }
        out
    }
    let mut nodes = Vec::new();
    expand(schema, schema, &mut nodes);
    for segment in path.split('.') {
        let (key, arrays) = match segment.split_once("[]") {
            Some((key, rest)) => (key, rest.matches("[]").count() + 1),
            None => (segment, 0),
        };
        nodes = step(schema, &nodes, |n| {
            n.get("properties").and_then(|p| p.get(key))
        });
        for _ in 0..arrays {
            nodes = step(schema, &nodes, |n| n.get("items"));
        }
        if nodes.is_empty() {
            return false;
        }
    }
    true
}

/// Whether the command at `args` declares `--format`.
pub fn advertises_format(args: &[&str]) -> bool {
    takes_flag(args, "format")
}

/// One row of the plugin hooks module's `COMMANDS` table: a `yidam` invocation it may make.
#[derive(Debug, Clone)]
pub struct PluginCommand {
    /// The row's key in the table.
    pub id: String,
    /// The subcommand, then its flags.
    pub argv: Vec<String>,
    /// The report fields the module reads, in [`paths_of`]'s notation.
    pub reads: Vec<String>,
}

/// Where the plugin's hooks module keeps every `yidam` invocation it can make.
pub const PLUGIN_COMMAND_TABLE: &str = "yidam/plugin/hooks/yidam.ts";

/// The `COMMANDS` table of [`PLUGIN_COMMAND_TABLE`], read as text.
///
/// No TypeScript toolchain is installed for the plugin (its types are generated by Claude Code
/// when it loads the plugin), so the table is written to be read without one: one row per
/// line, `argv` and `reads` as arrays of single-quoted literals. **Every line of the block
/// must parse.** A row in another shape is a row no check here would see, so it panics
/// instead of being skipped. Comment lines and blank lines are the only ones passed over.
pub fn plugin_commands() -> Vec<PluginCommand> {
    fn literals(row: &str, field: &str) -> Vec<String> {
        let open = format!("{field}: [");
        let from = row
            .find(&open)
            .unwrap_or_else(|| panic!("a COMMANDS row with no `{open}...]`: {row}"))
            + open.len();
        // The closing bracket, not one inside a literal: `'entries[].short'` holds a `]` too. A
        // literal cannot hold a quote, so the array's own bracket is the first that follows one,
        // or that opens the tail (an empty array).
        let tail = &row[from..];
        let len = tail
            .match_indices(']')
            .map(|(at, _)| at)
            .find(|at| {
                let before = tail[..*at].trim_end();
                before.is_empty() || before.ends_with('\'') || before.ends_with(',')
            })
            .unwrap_or_else(|| panic!("`{field}` does not close on its own line: {row}"));
        row[from..from + len]
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| {
                item.strip_prefix('\'')
                    .and_then(|i| i.strip_suffix('\''))
                    .filter(|i| !i.is_empty() && !i.contains(['\'', '"', '`', '$']))
                    .unwrap_or_else(|| {
                        panic!("`{field}` holds `{item}`, which is not a string literal: {row}")
                    })
                    .to_string()
            })
            .collect()
    }

    let source = std::fs::read_to_string(repo_root().join(PLUGIN_COMMAND_TABLE))
        .unwrap_or_else(|e| panic!("reading {PLUGIN_COMMAND_TABLE}: {e}"));
    let mut rows = Vec::new();
    let mut inside = false;
    let mut closed = false;
    for line in source.lines() {
        if !inside {
            inside = line.starts_with("export const COMMANDS = {");
            continue;
        }
        if line.starts_with('}') {
            closed = true;
            break;
        }
        let row = line.trim();
        if row.is_empty() || row.starts_with("//") {
            continue;
        }
        let id = row
            .split_once(": {")
            .map(|(id, _)| id)
            .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| panic!("a COMMANDS line that is not `<id>: {{ ... }},`: {row}"));
        assert!(
            row.ends_with("},"),
            "a COMMANDS row that does not end on its own line: {row}"
        );
        let argv = literals(row, "argv");
        assert!(!argv.is_empty(), "the `{id}` row runs nothing: {row}");
        rows.push(PluginCommand {
            id: id.to_string(),
            argv,
            reads: literals(row, "reads"),
        });
    }
    assert!(
        inside && closed,
        "{PLUGIN_COMMAND_TABLE} has no `export const COMMANDS = {{ ... }}` block this can read"
    );
    assert!(
        rows.len() >= 3,
        "parsed only {} row(s) from COMMANDS; the table's shape changed and this is no longer \
         reading it: {rows:?}",
        rows.len()
    );
    rows
}

/// The values `doc` prints at `path`, written as the roster writes it: `rows[].by_class.*.nodes`.
fn printed_at<'v>(doc: &'v serde_json::Value, path: &str, out: &mut Vec<&'v serde_json::Value>) {
    if path.is_empty() {
        out.push(doc);
        return;
    }
    if let Some(rest) = path.strip_prefix("[]") {
        for row in doc.as_array().into_iter().flatten() {
            printed_at(row, rest, out);
        }
        return;
    }
    let path = path.strip_prefix('.').unwrap_or(path);
    let (key, rest) = path.split_at(path.find(['.', '[']).unwrap_or(path.len()));
    let Some(map) = doc.as_object() else {
        return;
    };
    match key {
        "*" => map.values().for_each(|value| printed_at(value, rest, out)),
        _ => map
            .get(key)
            .into_iter()
            .for_each(|value| printed_at(value, rest, out)),
    }
}

/// Whether `path` is `above`, or below it.
pub fn is_within(path: &str, above: &str) -> bool {
    path.strip_prefix(above)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

/// What `promised` lists for `command` and none of `docs` prints: each path, and each value of a
/// closed set, written `path = value` (#2809).
///
/// Every one by itself. A path below another that is not printed is listed beside it, so an excuse
/// for the one above says nothing about it, and a path nobody has looked at cannot stand behind
/// one that somebody has.
pub fn silent(
    roster: &serde_json::Value,
    command: &str,
    docs: &[&serde_json::Value],
) -> BTreeSet<String> {
    let names = roster["report"].as_array().expect("a report section");
    let mut out = BTreeSet::new();
    for entry in names {
        let name = entry["name"].as_str().expect("a name");
        let Some((_, path)) = name.split_once(": ").filter(|(of, _)| *of == command) else {
            continue;
        };
        let mut printed = Vec::new();
        for doc in docs {
            printed_at(doc, path, &mut printed);
        }
        if printed.is_empty() {
            out.insert(path.to_string());
        }
        // The roster writes a value that is no string as JSON: `null`.
        let printed: BTreeSet<String> = printed
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), String::from))
            .collect();
        for value in entry["values"].as_array().into_iter().flatten() {
            let value = value.as_str().expect("a value");
            if !printed.contains(value) {
                out.insert(format!("{path} = {value}"));
            }
        }
    }
    out
}

/// The committed public-name roster.
pub fn roster() -> serde_json::Value {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("surface/roster.json");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
    serde_json::from_str(&text).expect("the roster is JSON")
}

/// [`silent`], of the committed roster and of the fields some report has. A field that no report
/// has is `assert_emits`' to refuse, and where one call excuses it, [`assert_field_printed`] holds
/// it and what is below it.
///
/// [`shape_of`] knows a shape by its name in the schema, so one that is reached in one place is
/// reached in every place that shares it. This reads each place by itself, so a path that only
/// some of those places have cannot be promised for the others (#2789).
pub fn unprinted(command: &str, docs: &[&serde_json::Value]) -> BTreeSet<String> {
    let mut names = silent(&roster(), command, docs);
    let absent = |name: &String| {
        let field = name.split(['.', '[', ' ']).next().unwrap_or_default();
        docs.iter().all(|doc| doc.get(field).is_none())
    };
    names.retain(|name| !absent(name));
    names
}

/// What this build cannot print of a measured norm, whose object is at `at`: each path by name.
///
/// A build with the Gluon engine runs the measure and prints `quantities` and `summary`. One
/// without it prints `declined` instead. So each build excuses the other's side exactly, and a path
/// below `quantities` that no build prints is refused by both (#2809).
///
/// `preempted` where the shape at `at` can say that another norm outranks a quantity.
pub fn unmeasured(at: &str, preempted: bool) -> Vec<String> {
    let names: &[&str] = match cfg!(feature = "calculators-gluon") {
        true => &["declined"],
        false => &[
            "quantities",
            "quantities[].name",
            "quantities[].node",
            "quantities[].value",
            "summary",
            "summary[].name",
            "summary[].value",
            // What follows is `preempted`'s.
            "quantities[].preempted_by",
            "quantities[].preempted_by[].because",
            "quantities[].preempted_by[].layer",
            "quantities[].preempted_by[].norm",
        ],
    };
    names
        .iter()
        .filter(|name| preempted || !name.contains("preempted_by"))
        .map(|name| format!("{at}.{name}"))
        .collect()
}

/// `names`, borrowed as the checks below take them.
pub fn borrowed(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

/// Hold `silent` to `excused`, each a path or a `path = value`, and each covering only itself.
fn assert_excused(command: &str, silent: &BTreeSet<String>, excused: &[&str]) {
    let excused = excused.iter().map(|name| name.to_string());
    let excused: BTreeSet<String> = excused.collect();
    let owed: Vec<&String> = silent.difference(&excused).collect();
    assert!(
        owed.is_empty(),
        "the roster promises these of `{command}`, and no report here prints them. Print one, or \
         take it out of report.schema.json if the command cannot print it. Failing both, excuse \
         it by its own name and say why: {owed:#?}"
    );
    let stale: Vec<&String> = excused.difference(silent).collect();
    assert!(
        stale.is_empty(),
        "`{command}` prints what these excuse, or the roster does not promise it: {stale:#?}"
    );
}

/// `docs` print the top-level `field` of `command`'s report and every path and value the roster
/// lists below it, but those in `excused`. For a field that another call, or `report_goldens`,
/// does not hold.
pub fn assert_field_printed<'a>(
    command: &str,
    field: &str,
    docs: impl IntoIterator<Item = &'a serde_json::Value>,
    excused: &[&str],
) {
    let docs: Vec<&serde_json::Value> = docs.into_iter().collect();
    let mut silent = silent(&roster(), command, &docs);
    silent.retain(|name| is_within(name.split(" = ").next().unwrap_or(name), field));
    assert_excused(command, &silent, excused);
}

/// [`assert_declared`], and `docs` print each of `names`, written as the roster writes it for
/// `command`: a path, or a `path = value` of a closed set.
///
/// For a name `report_goldens` cannot print. It reads these calls, so one is what lets a name stay
/// out of its list of excuses.
pub fn assert_prints<'a>(
    command: &str,
    docs: impl IntoIterator<Item = &'a serde_json::Value>,
    names: &[&str],
) {
    let docs: Vec<&serde_json::Value> = docs.into_iter().collect();
    assert_declared(command, docs.iter().copied());
    let roster = roster();
    // With no report at all, every name the roster has is unprinted.
    let promised = silent(&roster, command, &[]);
    let unprinted = silent(&roster, command, &docs);
    for name in names {
        assert!(
            promised.contains(*name),
            "the roster does not promise `{name}` of `{command}`"
        );
        assert!(
            !unprinted.contains(*name),
            "no report of `{command}` here prints `{name}`"
        );
    }
}

/// [`assert_declared`], and the converse place by place: `docs` print every path and every value
/// of a closed set that the roster lists for `command`, of the fields they have, but those in
/// `excused`.
///
/// An excuse covers the one name it gives, so the path above it, the paths below it and the
/// values it may hold are each asked for by themselves (#2809).
pub fn assert_printed<'a>(
    command: &str,
    docs: impl IntoIterator<Item = &'a serde_json::Value>,
    excused: &[&str],
) {
    let docs: Vec<&serde_json::Value> = docs.into_iter().collect();
    assert_declared(command, docs.iter().copied());
    assert_excused(command, &unprinted(command, &docs), excused);
}
