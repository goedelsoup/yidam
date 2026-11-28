//! `install.sh` picks the Linux build the host's glibc can load, or refuses (#1674).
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

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn install(os: &str, arch: &str, libc: Libc) -> Run {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let root = dir.path();
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("a stub directory");
    let curl_log = root.join("curl.log");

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

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .arg(script())
        .env("PATH", path)
        .env("HOME", root)
        .env("YIDAM_BIN_DIR", root.join("installed"))
        .env("YIDAM_VERSION", "cli/v9.9.9")
        .env_remove("YIDAM_REPO")
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .expect("sh runs install.sh");
    let fetched = std::fs::read_to_string(&curl_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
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
