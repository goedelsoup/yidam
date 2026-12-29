//! `install.sh` picks the Linux build the host's glibc can load, or refuses (#1674), and
//! `[yidam-build]` in mise.yidam.toml makes the same choice for a derived repository (#1805).
//!
//! The default Linux release binary links ONNX Runtime's prebuilt and needs glibc 2.39. A
//! second build of each Linux target leaves `vector-read` out and needs 2.35. The script reads
//! the host's glibc and chooses: 2.39 or newer gets the default asset, 2.35 to 2.38 the
//! `-keyword` one with a sentence saying retrieval is keyword-only, and anything older a
//! refusal naming 2.35. A host where no probe names glibc, musl for one, is not judged.
//!
//! The script runs here under `sh` with `uname`, `getconf`, `ldd` and `curl` replaced by stubs
//! first on `PATH`, which is how the probe is injected: no variable of the script's own is
//! added for a test. `YIDAM_VERSION` skips the release lookup. The stub `curl` records the URL
//! it was asked for and then fails, so nothing is downloaded and nothing is installed. The
//! asserted facts are the asset name the script chose and what it told the reader.
//!
//! `[yidam-build]` is driven the same way, from the `run` string mise would execute, in a
//! scratch repository whose `.yidam.toml` pins a commit. The task's real `git ls-remote` reaches
//! a fixture upstream with that commit tagged as a release, through an `insteadOf` rewrite of
//! the GitHub origin, and a stub `mise` records the hand-off to the source build. Each script
//! holds its own copy of the probe and the band; the first #1805 test holds them equal.
//!
//! `[yidam-build-source]` (#1855) reads the host itself, with a third copy of the block, and
//! chooses the feature set it compiles. It is driven from its `run` string against a fixture
//! upstream that carries the real `yidam/cli/Cargo.toml`, with a stub `cargo` that records its
//! arguments and compiles nothing, so the set it derives is checked against the real `default`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common;

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../install.sh")
}

fn write_exe(path: &Path, body: &str) {
    std::fs::write(path, body).expect("a stub writes");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("a stub is made executable");
}

/// What the host's C library says about itself.
#[derive(Clone, Copy)]
enum Libc {
    /// `getconf GNU_LIBC_VERSION` answers `glibc <v>`.
    Getconf(&'static str),
    /// `getconf` fails, and `ldd --version` names glibc, as a glibc without that variable does.
    LddOnly(&'static str),
    /// Neither names glibc: `getconf` fails and `ldd` is musl's, which exits 1.
    Musl,
}

struct Run {
    ok: bool,
    stdout: String,
    stderr: String,
    /// Every URL the stub `curl` was handed, in order.
    fetched: Vec<String>,
}

/// Writes the `uname`, `getconf`, `ldd` and `curl` stubs into `bin`. The stub `curl` appends
/// each URL it is handed to `curl_log`.
fn stub_host(bin: &Path, os: &str, arch: &str, libc: Libc, curl_log: &Path) {
    std::fs::create_dir_all(bin).expect("a stub directory");
    write_exe(
        &bin.join("uname"),
        &format!(
            "#!/bin/sh\ncase \"$1\" in -s) echo {os} ;; -m) echo {arch} ;; *) echo {os} ;; esac\n"
        ),
    );
    let (getconf, ldd) = match libc {
        Libc::Getconf(v) => (
            format!("#!/bin/sh\n[ \"$1\" = GNU_LIBC_VERSION ] || exit 1\necho 'glibc {v}'\n"),
            format!("#!/bin/sh\necho 'ldd (GNU libc) {v}'\n"),
        ),
        Libc::LddOnly(v) => (
            "#!/bin/sh\necho 'getconf: Unrecognized variable' >&2\nexit 1\n".to_string(),
            format!("#!/bin/sh\necho 'ldd (Ubuntu GLIBC {v}-0ubuntu3) {v}'\necho 'Copyright'\n"),
        ),
        Libc::Musl => (
            "#!/bin/sh\necho 'getconf: GNU_LIBC_VERSION: unknown variable' >&2\nexit 1\n"
                .to_string(),
            "#!/bin/sh\necho 'musl libc (x86_64)' >&2\necho 'Version 1.2.4' >&2\nexit 1\n"
                .to_string(),
        ),
    };
    write_exe(&bin.join("getconf"), &getconf);
    write_exe(&bin.join("ldd"), &ldd);
    // The URL is the last argument that does not follow `-o`. Recorded, then refused the way a
    // missing asset is, so the run ends at the download step with nothing on disk.
    write_exe(
        &bin.join("curl"),
        &format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in https://*) printf '%s\\n' \"$a\" >> '{}' ;; esac; done\n\
             echo 'curl: (22) The requested URL returned error: 404' >&2\nexit 22\n",
            curl_log.display()
        ),
    );
}

fn path_with(bin: &Path) -> String {
    format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// The lines a stub appended to `log`, or none when it was never called.
fn logged(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn install(os: &str, arch: &str, libc: Libc) -> Run {
    install_version(os, arch, libc, "cli/v9.9.9")
}

fn install_version(os: &str, arch: &str, libc: Libc, version: &str) -> Run {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let root = dir.path();
    let bin = root.join("bin");
    let curl_log = root.join("curl.log");
    stub_host(&bin, os, arch, libc, &curl_log);

    let path = path_with(&bin);
    let out = Command::new("sh")
        .arg(script())
        .env("PATH", path)
        .env("HOME", root)
        .env("YIDAM_BIN_DIR", root.join("installed"))
        .env("YIDAM_VERSION", version)
        .env_remove("YIDAM_REPO")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .expect("sh runs install.sh");
    let fetched = logged(&curl_log);
    assert!(
        !root.join("installed/yidam").exists(),
        "the stub curl fails every download, so nothing can have been installed"
    );
    Run {
        ok: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        fetched,
    }
}

const RELEASE: &str = "https://github.com/goedelsoup/yidam/releases/download/cli/v9.9.9";
const KEYWORD_SENTENCE: &str = "Retrieval is then keyword-only.";

fn asset(name: &str) -> String {
    format!("{RELEASE}/yidam-9.9.9-{name}.tar.gz")
}

/// The keyword build for a glibc in 2.35..=2.38, the default for 2.39 and later.
fn assert_picks(run: &Run, name: &str, keyword: bool, case: &str) {
    assert_eq!(
        run.fetched,
        vec![asset(name)],
        "{case}: the script fetches exactly the chosen asset\nstdout:\n{}\nstderr:\n{}",
        run.stdout,
        run.stderr
    );
    assert!(
        !run.ok,
        "{case}: the stub download fails, so the run does too"
    );
    assert_eq!(
        run.stdout.contains(KEYWORD_SENTENCE),
        keyword,
        "{case}: the keyword sentence is printed exactly when the keyword build is chosen\n{}",
        run.stdout
    );
    assert_eq!(
        run.stderr.contains("may predate the keyword build"),
        keyword,
        "{case}: a failed keyword download says an older release may not carry one\n{}",
        run.stderr
    );
}

#[test]
fn glibc_2_35_to_2_38_gets_the_keyword_build_and_is_told_so() {
    for (arch, target) in [
        ("x86_64", "x86_64-unknown-linux-gnu"),
        ("aarch64", "aarch64-unknown-linux-gnu"),
    ] {
        for v in ["2.35", "2.36", "2.38"] {
            let case = format!("{arch} glibc {v}");
            let run = install("Linux", arch, Libc::Getconf(v));
            assert_picks(&run, &format!("{target}-keyword"), true, &case);
            assert!(
                run.stdout
                    .contains(&format!("glibc {v} is older than the 2.39")),
                "{case}: the notice names the host's glibc and the default's floor\n{}",
                run.stdout
            );
            assert!(
                run.stdout.contains(&format!("({target}, keyword)")),
                "{case}: the header line names the variant\n{}",
                run.stdout
            );
        }
    }
}

/// `YIDAM_VERSION` takes a bare version as well as a tag, as `YIDAM_PREVIOUS_VERSION` does
/// (#2247).
#[test]
fn a_bare_version_names_the_same_release_as_its_tag() {
    for version in ["9.9.9", "v9.9.9"] {
        let run = install_version("Linux", "x86_64", Libc::Getconf("2.39"), version);
        assert_picks(&run, "x86_64-unknown-linux-gnu", false, version);
    }
}

#[test]
fn glibc_2_39_or_newer_gets_the_default_build_as_before() {
    for v in ["2.39", "2.41", "3.0"] {
        let run = install("Linux", "x86_64", Libc::Getconf(v));
        assert_picks(
            &run,
            "x86_64-unknown-linux-gnu",
            false,
            &format!("glibc {v}"),
        );
    }
    let run = install("Linux", "aarch64", Libc::Getconf("2.39"));
    assert_picks(
        &run,
        "aarch64-unknown-linux-gnu",
        false,
        "aarch64 glibc 2.39",
    );
}

#[test]
fn glibc_older_than_2_35_is_refused_and_told_the_floor() {
    for v in ["2.34", "2.31", "2.17", "1.9"] {
        let run = install("Linux", "x86_64", Libc::Getconf(v));
        assert!(!run.ok, "glibc {v}: the install refuses");
        assert!(
            run.fetched.is_empty(),
            "glibc {v}: the refusal comes before any download, got {:?}",
            run.fetched
        );
        assert!(
            run.stderr.contains(&format!("this machine has glibc {v}"))
                && run.stderr.contains("needs glibc 2.35"),
            "glibc {v}: the refusal names the host's glibc and the floor\n{}",
            run.stderr
        );
        assert!(
            run.stderr.contains("vector-read"),
            "glibc {v}: the refusal says which build to make from source\n{}",
            run.stderr
        );
    }
}

/// `getconf GNU_LIBC_VERSION` is glibc's, and the `ldd --version` first line is the fallback.
#[test]
fn ldd_answers_when_getconf_does_not() {
    let run = install("Linux", "x86_64", Libc::LddOnly("2.35"));
    assert_picks(
        &run,
        "x86_64-unknown-linux-gnu-keyword",
        true,
        "ldd-only glibc 2.35",
    );
    let run = install("Linux", "x86_64", Libc::LddOnly("2.39"));
    assert_picks(
        &run,
        "x86_64-unknown-linux-gnu",
        false,
        "ldd-only glibc 2.39",
    );
}

/// No probe names glibc, so the script does not judge, and fetches the default asset as it
/// did before #1674. That binary does not load on musl; this pins that the change neither
/// refuses such a host nor hands it the keyword build, which does not load there either.
#[test]
fn a_host_that_is_not_glibc_keeps_the_default_build() {
    let run = install("Linux", "x86_64", Libc::Musl);
    assert_picks(&run, "x86_64-unknown-linux-gnu", false, "musl");
}

/// macOS is never probed: a stub `getconf` claiming an old glibc changes nothing there.
#[test]
fn macos_is_not_probed() {
    let run = install("Darwin", "arm64", Libc::Getconf("2.17"));
    assert_picks(&run, "aarch64-apple-darwin", false, "Darwin arm64");
}

// ── the same choice in `[yidam-build]` (#1805) ─────────────────────────────────────────────

fn task_run(task: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mise.yidam.toml");
    let text =
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()));
    let tasks: toml::Value = toml::from_str(&text).expect("mise.yidam.toml parses");
    tasks[task]["run"]
        .as_str()
        .unwrap_or_else(|| panic!("[{task}] has a run string"))
        .to_string()
}

fn yidam_build_run() -> String {
    task_run("yidam-build")
}

/// The lines between the GLIBC BAND markers, exclusive.
fn band_block(text: &str, whence: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let at = |marker: &str| {
        lines
            .iter()
            .position(|l| l.trim() == marker)
            .unwrap_or_else(|| panic!("{whence} has no `{marker}` line"))
    };
    let (begin, end) = (at("# GLIBC BAND BEGIN"), at("# GLIBC BAND END"));
    assert!(begin < end, "{whence}: the band markers are out of order");
    lines[begin + 1..end]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

/// The probe and the band are one program in three files.
///
/// `install.sh` is fetched by `curl | sh`, and the two tasks run in a derived repository that
/// does not carry install.sh; one task cannot source another's body either. A floor moved in one
/// and not the rest sends a host an asset, or a feature set, the other channel knows it cannot
/// load. Compared on the tasks' parsed `run` strings, so TOML's doubled backslashes are not a
/// difference.
#[test]
fn install_sh_and_both_build_tasks_hold_the_same_glibc_band() {
    let installer = std::fs::read_to_string(script()).expect("install.sh reads");
    let ours = band_block(&installer, "install.sh");
    assert!(
        ours.iter().any(|l| l.contains("band=keyword"))
            && ours.iter().any(|l| l.contains("band=old")),
        "the band block no longer names both bands, so comparing it would prove nothing"
    );
    for task in ["yidam-build", "yidam-build-source"] {
        let theirs = band_block(&task_run(task), &format!("[{task}] run"));
        assert_eq!(
            ours, theirs,
            "install.sh and mise.yidam.toml's [{task}] differ between the GLIBC BAND markers; \
             change all three, or one channel picks an asset or a feature set the host cannot load"
        );
    }
}

const ORIGIN: &str = "https://github.com/goedelsoup/yidam";

struct Build {
    ok: bool,
    stderr: String,
    fetched: Vec<String>,
    /// What the stub `mise` was asked to run, one line per call, ending in the pin it was handed.
    handed_off: Vec<String>,
    /// The commit `.yidam.toml` pinned, which the fixture upstream released as `cli/v9.9.9`.
    pinned: String,
}

/// A fixture upstream whose one commit is released as `cli/v9.9.9`, under an annotated tag so
/// `ls-remote` lists the tag object and its peeled `^{}` line, as a real release does.
fn released_upstream(dir: &Path) -> String {
    let git = |args: &[&str]| common::git::git_at(dir, args, common::git::FIXTURE_DATE);
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "fixture@yidam.test"]);
    git(&["config", "user.name", "Fixture"]);
    git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "genesis: released upstream",
    ]);
    git(&["tag", "-a", "cli/v9.9.9", "-m", "cli/v9.9.9"]);
    common::git::out(dir, &["rev-parse", "HEAD"])
}

/// Runs `[yidam-build]` in a scratch repository whose pin is released as `cli/v9.9.9`.
fn yidam_build(os: &str, arch: &str, libc: Libc) -> Build {
    yidam_build_from(os, arch, libc, None)
}

/// [`yidam_build`], and with `local` the pin's origin is a checkout on this machine whose own
/// origin is that URL.
fn yidam_build_from(os: &str, arch: &str, libc: Libc, local: Option<&str>) -> Build {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let root = dir.path();
    let bin = root.join("bin");
    let curl_log = root.join("curl.log");
    let mise_log = root.join("mise.log");
    stub_host(&bin, os, arch, libc, &curl_log);
    let upstream = root.join("upstream");
    std::fs::create_dir_all(&upstream).expect("a fixture upstream");
    let pinned = released_upstream(&upstream);
    let origin = match local {
        Some(url) => {
            common::git::git(&upstream, &["remote", "add", "origin", url]);
            upstream.display().to_string()
        }
        None => ORIGIN.to_string(),
    };
    write_exe(
        &bin.join("mise"),
        &format!(
            "#!/bin/sh\nprintf '%s %s\\n' \"$*\" \"$YIDAM_SOURCE_COMMIT\" >> '{}'\n",
            mise_log.display()
        ),
    );
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).expect("a scratch repository");
    std::fs::write(
        repo.join(".yidam.toml"),
        format!("[upstream]\norigin = \"{origin}\"\ncommit = \"{pinned}\"\n"),
    )
    .expect(".yidam.toml writes");
    let task = root.join("yidam-build.sh");
    std::fs::write(&task, yidam_build_run()).expect("the task script writes");

    // The origin stays the GitHub URL, so the asset URL the task builds from it is the real
    // one; git alone is pointed at the fixture, and no system or user config is read. A local
    // origin needs no pointing, and `remote get-url` would answer with the rewritten address.
    let out = Command::new("sh")
        .arg(&task)
        .current_dir(&repo)
        .env("PATH", path_with(&bin))
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_COUNT", if local.is_some() { "0" } else { "1" })
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.file://{}.insteadOf", upstream.display()),
        )
        .env("GIT_CONFIG_VALUE_0", ORIGIN)
        .output()
        .expect("sh runs the [yidam-build] script");
    assert!(
        !repo.join(".yidam/bin/yidam").exists(),
        "the stub curl fails every download, so nothing can have been installed"
    );
    Build {
        ok: out.status.success(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        fetched: logged(&curl_log),
        handed_off: logged(&mise_log),
        pinned,
    }
}

/// Every run here ends in the source build, because the stub download fails or is skipped.
fn assert_compiles(run: &Build, case: &str) {
    assert!(
        run.ok,
        "{case}: the task falls through to the source build\n{}",
        run.stderr
    );
    assert_eq!(
        run.handed_off,
        vec![format!("run yidam-build-source {}", run.pinned)],
        "{case}: the source build is handed the pin\n{}",
        run.stderr
    );
}

#[test]
fn yidam_build_asks_for_the_keyword_build_on_glibc_2_35_to_2_38() {
    for (arch, target) in [
        ("x86_64", "x86_64-unknown-linux-gnu"),
        ("aarch64", "aarch64-unknown-linux-gnu"),
    ] {
        for (libc, probe) in [
            (Libc::Getconf("2.35"), "getconf 2.35"),
            (Libc::Getconf("2.38"), "getconf 2.38"),
            (Libc::LddOnly("2.36"), "ldd 2.36"),
        ] {
            let case = format!("{arch} {probe}");
            let run = yidam_build("Linux", arch, libc);
            assert_eq!(
                run.fetched,
                vec![asset(&format!("{target}-keyword"))],
                "{case}: the task asks for the keyword asset\n{}",
                run.stderr
            );
            assert!(
                run.stderr.contains("asks for the keyword build"),
                "{case}: the task says why it chose the keyword build\n{}",
                run.stderr
            );
            assert_compiles(&run, &case);
        }
    }
}

/// A pin whose origin is a checkout on this machine is downloaded from where that checkout came
/// from. The directory was put in the asset's address, which no download answers, and a released
/// pin compiled.
#[test]
fn yidam_build_downloads_a_release_when_the_origin_is_a_local_checkout() {
    for url in [ORIGIN, "git@github.com:goedelsoup/yidam.git"] {
        let run = yidam_build_from("Darwin", "arm64", Libc::Getconf("2.17"), Some(url));
        assert_eq!(
            run.fetched,
            vec![asset("aarch64-apple-darwin")],
            "{url}\n{}",
            run.stderr
        );
        assert_compiles(&run, url);
    }
}

/// The default asset, as before #1805, wherever the band does not move the choice.
#[test]
fn yidam_build_keeps_the_default_build_on_2_39_musl_and_macos() {
    for (os, arch, libc, target) in [
        (
            "Linux",
            "x86_64",
            Libc::Getconf("2.39"),
            "x86_64-unknown-linux-gnu",
        ),
        (
            "Linux",
            "aarch64",
            Libc::Getconf("2.41"),
            "aarch64-unknown-linux-gnu",
        ),
        ("Linux", "x86_64", Libc::Musl, "x86_64-unknown-linux-gnu"),
        (
            "Darwin",
            "arm64",
            Libc::Getconf("2.17"),
            "aarch64-apple-darwin",
        ),
    ] {
        let case = format!("{os} {arch} {target}");
        let run = yidam_build(os, arch, libc);
        assert_eq!(
            run.fetched,
            vec![asset(target)],
            "{case}: the task asks for the default asset\n{}",
            run.stderr
        );
        assert!(
            !run.stderr.contains("keyword"),
            "{case}: nothing is said about the keyword build\n{}",
            run.stderr
        );
        assert_compiles(&run, &case);
    }
}

/// Nothing prebuilt loads below 2.35, so the task skips the download and compiles.
#[test]
fn yidam_build_skips_the_download_below_glibc_2_35() {
    for v in ["2.34", "2.17"] {
        let run = yidam_build("Linux", "x86_64", Libc::Getconf(v));
        assert!(
            run.fetched.is_empty(),
            "glibc {v}: nothing is fetched, got {:?}",
            run.fetched
        );
        assert!(
            run.stderr.contains(&format!("this machine has glibc {v}"))
                && run.stderr.contains("needs 2.35"),
            "glibc {v}: the task names the host's glibc and the floor\n{}",
            run.stderr
        );
        assert_compiles(&run, &format!("glibc {v}"));
    }
}

// ── the feature set `[yidam-build-source]` compiles (#1855) ────────────────────────────────

/// What `cargo install` was handed and what the task printed.
struct Source {
    ok: bool,
    stdout: String,
    stderr: String,
    /// The arguments of the one `cargo` call, with the two paths replaced by placeholders.
    cargo: Vec<String>,
}

fn real_manifest() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("the real manifest reads")
}

/// A fixture upstream whose one commit carries the real `yidam/cli/Cargo.toml`.
fn upstream_with_real_manifest(dir: &Path) -> String {
    let git = |args: &[&str]| common::git::git_at(dir, args, common::git::FIXTURE_DATE);
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "fixture@yidam.test"]);
    git(&["config", "user.name", "Fixture"]);
    // The clone filters blobs, which a server must allow; unallowed, git warns on stderr.
    git(&["config", "uploadpack.allowFilter", "true"]);
    let cli = dir.join("yidam/cli");
    std::fs::create_dir_all(&cli).expect("the fixture's cli directory");
    std::fs::write(cli.join("Cargo.toml"), real_manifest()).expect("the fixture's manifest writes");
    git(&["add", "-A"]);
    git(&[
        "commit",
        "-q",
        "-m",
        "genesis: upstream with the real manifest",
    ]);
    common::git::out(dir, &["rev-parse", "HEAD"])
}

/// Runs `[yidam-build-source]` in a scratch repository, with `[build] features` as given.
///
/// The stub `cargo` records its arguments and compiles nothing. The clone reaches the fixture
/// through an `insteadOf` rewrite and `GIT_ALLOW_PROTOCOL` admits only `file`, so a rewrite that
/// failed would be refused rather than reach the network. A stub `mise` fails if anything calls it.
fn yidam_build_source(os: &str, arch: &str, libc: Libc, features: Option<&[&str]>) -> Source {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let root = dir.path();
    let bin = root.join("bin");
    stub_host(&bin, os, arch, libc, &root.join("curl.log"));
    let cargo_log = root.join("cargo.log");
    write_exe(
        &bin.join("cargo"),
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
            cargo_log.display()
        ),
    );
    write_exe(
        &bin.join("mise"),
        "#!/bin/sh\necho 'mise must not run' >&2\nexit 99\n",
    );
    let upstream = root.join("upstream");
    std::fs::create_dir_all(&upstream).expect("a fixture upstream");
    let pinned = upstream_with_real_manifest(&upstream);
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).expect("a scratch repository");
    let mut declared = format!("[upstream]\norigin = \"{ORIGIN}\"\ncommit = \"{pinned}\"\n");
    if let Some(list) = features {
        let quoted: Vec<String> = list.iter().map(|f| format!("\"{f}\"")).collect();
        declared = format!("{declared}\n[build]\nfeatures = [{}]\n", quoted.join(", "));
    }
    std::fs::write(repo.join(".yidam.toml"), declared).expect(".yidam.toml writes");
    let task = root.join("yidam-build-source.sh");
    std::fs::write(&task, task_run("yidam-build-source")).expect("the task script writes");
    let scratch = root.join("tmp");
    std::fs::create_dir_all(&scratch).expect("a temp directory");

    let out = Command::new("sh")
        .arg(&task)
        .current_dir(&repo)
        .env("PATH", path_with(&bin))
        .env("HOME", root)
        .env("TMPDIR", &scratch)
        .env("YIDAM_SOURCE_ORIGIN", ORIGIN)
        .env("YIDAM_SOURCE_COMMIT", &pinned)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.file://{}.insteadOf", upstream.display()),
        )
        .env("GIT_CONFIG_VALUE_0", ORIGIN)
        .output()
        .expect("sh runs the [yidam-build-source] script");
    let calls = logged(&cargo_log);
    assert!(
        calls.len() <= 1,
        "the task calls cargo at most once, got {calls:?}"
    );
    let mut cargo: Vec<String> = calls
        .first()
        .map(|l| l.split(' ').map(str::to_string).collect())
        .unwrap_or_default();
    for (flag, tail) in [("--root", "/.yidam"), ("--path", "/yidam/yidam/cli")] {
        if let Some(i) = cargo.iter().position(|a| a == flag) {
            assert!(
                cargo[i + 1].ends_with(tail),
                "{flag} points at {tail}: {}",
                cargo[i + 1]
            );
            cargo[i + 1] = format!("<{}>", flag.trim_start_matches('-'));
        }
    }
    Source {
        ok: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        cargo,
    }
}

/// The `cargo install` line every host ran before #1855, for a given `[build] features`.
fn install_line(features: &[&str]) -> Vec<String> {
    let mut line: Vec<String> = [
        "install", "--force", "--root", "<root>", "--path", "<path>", "--locked",
    ]
    .map(str::to_string)
    .to_vec();
    if !features.is_empty() {
        line.push("--features".into());
        line.push(features.join(","));
    }
    line
}

/// The real manifest's `default`, minus `vector-read`: computed here with a TOML parser, not by
/// the task's `sed`, so the two are independent answers to one question.
fn keyword_set() -> Vec<String> {
    let parsed: toml::Value = toml::from_str(&real_manifest()).expect("the manifest parses");
    let default: Vec<String> = parsed["features"]["default"]
        .as_array()
        .expect("a default set")
        .iter()
        .map(|v| v.as_str().expect("a feature name").to_string())
        .collect();
    assert!(
        default.iter().any(|f| f == "vector-read") && default.len() > 3,
        "the default set no longer holds vector-read, so these tests prove nothing: {default:?}"
    );
    default.into_iter().filter(|f| f != "vector-read").collect()
}

/// `--no-default-features --features <keyword set>[,<declared>...]`.
fn keyword_line(declared: &[&str]) -> Vec<String> {
    let mut set = keyword_set();
    set.extend(declared.iter().map(|f| f.to_string()));
    let mut line = install_line(&[]);
    line.push("--no-default-features".into());
    line.push("--features".into());
    line.push(set.join(","));
    line
}

#[test]
fn source_build_below_glibc_2_39_drops_vector_read_and_says_so() {
    for libc in [
        Libc::Getconf("2.36"),
        Libc::Getconf("2.34"),
        Libc::LddOnly("2.36"),
    ] {
        let v = match libc {
            Libc::Getconf(v) | Libc::LddOnly(v) => v,
            Libc::Musl => unreachable!(),
        };
        let run = yidam_build_source("Linux", "x86_64", libc, None);
        assert!(run.ok, "glibc {v}: the task finishes\n{}", run.stderr);
        assert_eq!(run.cargo, keyword_line(&[]), "glibc {v}: the keyword set");
        assert!(
            run.stderr
                .contains(&format!("glibc {v} is older than 2.39"))
                && run.stderr.contains("without vector-read"),
            "glibc {v}: the notice names the host's glibc and the omission\n{}",
            run.stderr
        );
        assert!(
            run.stderr.lines().count() <= 3,
            "glibc {v}: the notice is a line or two\n{}",
            run.stderr
        );
    }
}

#[test]
fn source_build_below_glibc_2_39_adds_declared_features_that_do_not_need_vector_read() {
    for features in [&["symbol-pins"][..], &["symbol-pins", "export-sqlite"][..]] {
        let run = yidam_build_source("Linux", "aarch64", Libc::Getconf("2.36"), Some(features));
        assert!(run.ok, "{features:?}: the task finishes\n{}", run.stderr);
        assert_eq!(run.cargo, keyword_line(features), "{features:?}");
        assert!(
            run.stderr.contains("without vector-read") && !run.stderr.contains("warning"),
            "{features:?}: the notice, and no warning\n{}",
            run.stderr
        );
    }
}

#[test]
fn source_build_below_glibc_2_39_warns_then_compiles_what_a_declared_feature_asks_for() {
    // `index` is an alias of `vector-read`, and `full` reaches it through `index`.
    for (features, asked) in [
        (&["vector-read"][..], "vector-read"),
        (&["index"][..], "index"),
        (&["full"][..], "full"),
        (&["symbol-pins", "index"][..], "index"),
    ] {
        for v in ["2.36", "2.34"] {
            let case = format!("{features:?} on glibc {v}");
            let run = yidam_build_source("Linux", "x86_64", Libc::Getconf(v), Some(features));
            assert!(run.ok, "{case}: warned, not refused\n{}", run.stderr);
            assert_eq!(
                run.cargo,
                install_line(features),
                "{case}: compiled exactly as asked, with the default set"
            );
            assert!(
                run.stderr.contains(&format!("glibc {v}"))
                    && run.stderr.contains("vector-read needs glibc 2.39")
                    && run.stderr.contains("ONNX Runtime's prebuilt")
                    && run.stderr.contains(&format!("declares {asked},")),
                "{case}: the warning names the glibc, the floor and the declared feature\n{}",
                run.stderr
            );
            assert!(
                !run.stderr.contains("without vector-read"),
                "{case}: it does not also say it left vector-read out\n{}",
                run.stderr
            );
        }
    }
}

/// Every other host runs the command line it ran before #1855, and prints nothing new.
#[test]
fn source_build_elsewhere_is_unchanged() {
    for (os, arch, libc, case) in [
        ("Linux", "x86_64", Libc::Getconf("2.39"), "glibc 2.39"),
        ("Linux", "aarch64", Libc::Getconf("2.41"), "glibc 2.41"),
        ("Linux", "x86_64", Libc::LddOnly("2.39"), "ldd glibc 2.39"),
        ("Linux", "x86_64", Libc::Musl, "musl"),
        ("Darwin", "arm64", Libc::Getconf("2.17"), "macOS"),
    ] {
        for features in [None, Some(&["symbol-pins"][..]), Some(&["full"][..])] {
            let case = format!("{case}, features {features:?}");
            let run = yidam_build_source(os, arch, libc, features);
            assert!(run.ok, "{case}: the task finishes\n{}", run.stderr);
            assert_eq!(
                run.cargo,
                install_line(features.unwrap_or(&[])),
                "{case}: the command line of before"
            );
            assert_eq!(run.stderr, "", "{case}: nothing on stderr");
            assert!(
                !run.stdout.contains("glibc") && !run.stdout.contains("vector-read"),
                "{case}: nothing new on stdout\n{}",
                run.stdout
            );
        }
    }
}
