//! `.yidam.toml`'s `[build] features`, and the four shipped shell paths that read it.
//!
//! A derived repository that needs a feature the released binary was not built with had no
//! way to say so. Its build compiled with `--features …` by hand; the moment its pin reached
//! a `cli/v*` tag, both download paths would replace that binary with the released one and
//! every gated command would start answering "needs --features …". Commands do not *fail* on
//! that — they decline — so a test written to skip when a capability is absent goes on
//! passing while asserting nothing. #532, reported by a derived repository that spotted it
//! before adopting.
//!
//! One declaration, four readers, and they must agree:
//!
//! | Path | What it does with it |
//! |---|---|
//! | `yidam-build-source` | passes it to `cargo install --features` |
//! | `yidam-build` | asks the downloaded binary's `--version` and compiles instead if short |
//! | `worktree-setup` | takes a binary already built only if it has them |
//! | `yidam-vendor-update` | withholds the `[tools]` entry, so `mise install` cannot swap |
//!
//! **The shipped shell is what runs here.** These tests pull the exact lines out of
//! `mise.yidam.toml` and execute them under `sh` against fixtures. Restating the logic in
//! Rust would grade a second implementation and let the real one drift — and the real one is
//! three escaping layers deep (a TOML multi-line string, read back by a test, run through
//! sh), which is where the bugs this file found actually lived.
//!
//! That a re-vendor keeps the declaration is `re_vendor_pin.rs`'s.

use crate::common::{self, git, repo_root, Run};
use crate::task_layer::init_fixture_repo;

use std::path::{Path, PathBuf};
use std::process::Command;

/// One task's `run` body, out of the file that ships.
fn task_body(task: &str) -> String {
    let path = repo_root().join("mise.yidam.toml");
    let text = std::fs::read_to_string(&path).expect("mise.yidam.toml is readable");
    let doc: toml::Table = text.parse().expect("mise.yidam.toml parses");
    doc.get(task)
        .and_then(|t| t.get("run"))
        .and_then(|r| r.as_str())
        .unwrap_or_else(|| panic!("mise.yidam.toml has no [{task}] with a string `run`"))
        .to_string()
}

/// The block of `task`'s body from the line containing `start` through the next line whose
/// trimmed content is `end`, inclusive.
///
/// The first version of the shortfall test below did not have this and inlined the loop into
/// the Rust instead — which this file's own header forbids, and which mutation testing caught:
/// breaking the shipped loop left the test green.
fn block_of(task: &str, start: &str, end: &str) -> String {
    let body = task_body(task);
    let lines: Vec<&str> = body.lines().collect();
    let from = lines
        .iter()
        .position(|l| l.contains(start))
        .unwrap_or_else(|| panic!("[{task}] has no line containing {start:?}"));
    let to = lines[from..]
        .iter()
        .position(|l| l.trim() == end)
        .unwrap_or_else(|| panic!("[{task}] has no {end:?} after {start:?}"))
        + from;
    lines[from..=to]
        .iter()
        .map(|l| l.trim_start())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run a script in a scratch directory, returning its stdout.
fn sh(dir: &std::path::Path, script: &str) -> String {
    let out = Command::new("sh")
        .arg("-c")
        .arg(script)
        .current_dir(dir)
        .output()
        .expect("sh");
    assert!(
        out.status.success(),
        "script failed ({}):\n{script}\n--- stderr ---\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

// ── the whole tasks, over each spelling (#3132) ─────────────────────────────

/// What a declaration means to a task, and what TOML says it is.
enum Declares {
    /// `a` and `b`, which the release here does not carry.
    AandB,
    /// Nothing, so the release will do.
    Nothing,
    /// Something the shell cannot read safely, so no task goes on.
    Unreadable,
}
use Declares::{AandB, Nothing, Unreadable};

/// Each spelling of the declaration, with where the pin goes in it as `PIN`.
const SPELLINGS: &[(&str, &str, Declares)] = &[
    ("one line", "PIN[build]\nfeatures = [\"a\", \"b\"]\n", AandB),
    (
        "over several lines",
        "PIN[build]\nfeatures = [\n  \"a\", # why\n  \"b\",\n]\n",
        AandB,
    ),
    (
        "an inline table",
        "build = { jobs = [1], features = [\"a\", \"b\"] }\nPIN",
        AandB,
    ),
    (
        "a dotted key",
        "build.features = [\"a\", \"b\"]\nPIN",
        AandB,
    ),
    (
        "literal strings",
        "PIN[build]\nfeatures = ['a', 'b']\n",
        AandB,
    ),
    ("no declaration", "PIN", Nothing),
    ("an empty list", "PIN[build]\nfeatures = [ ]\n", Nothing),
    (
        "the key in another table",
        "PIN[mine]\nfeatures = [\"a\", \"b\"]\n",
        Nothing,
    ),
    (
        "the key under another name",
        "build = { mine.features = [\"a\", \"b\"] }\nPIN",
        Nothing,
    ),
    (
        "an escape",
        "PIN[build]\nfeatures = [\"\\u0061\", \"b\"]\n",
        Unreadable,
    ),
    (
        "a multi-line string",
        "PIN[build]\nfeatures = [\"\"\"a\"\"\", \"b\"]\n",
        Unreadable,
    ),
    (
        "an escaped key",
        "PIN[build]\n\"f\\u0065atures\" = [\"a\", \"b\"]\n",
        Unreadable,
    ),
    (
        "an escaped key in an inline table",
        "build = { \"f\\u0065atures\" = [\"a\", \"b\"] }\nPIN",
        Unreadable,
    ),
    ("a string", "PIN[build]\nfeatures = \"a\"\n", Unreadable),
    ("a table", "PIN[build.features]\na = true\n", Unreadable),
    (
        "a list of build tables",
        "PIN[[build]]\nfeatures = [\"a\"]\n",
        Unreadable,
    ),
    (
        "two words in one name",
        "PIN[build]\nfeatures = [\"a --config x\"]\n",
        Unreadable,
    ),
    (
        "a missing comma",
        "PIN[build]\nfeatures = [\"a\" \"b\"]\n",
        Unreadable,
    ),
    (
        "a list nothing closes",
        "PIN[build]\nfeatures = [\"a\",\n",
        Unreadable,
    ),
    (
        "two lists",
        "PIN[build]\nfeatures = [\"a\"]\nfeatures = [\"b\"]\n",
        Unreadable,
    ),
];

/// An origin with one release, whose binary was built with `index` alone. `curl` downloads that
/// release; `mise` and `cargo` record what they were asked and do nothing.
struct Bench {
    dir: tempfile::TempDir,
    pin: String,
    commit: String,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let at = |sub: &str| dir.path().join(sub);
        let origin = at("origin");
        std::fs::create_dir(&origin).unwrap();
        init_fixture_repo(&origin);
        git::git(
            &origin,
            &["commit", "--quiet", "--allow-empty", "-m", "genesis: r"],
        );
        git::git(&origin, &["tag", "-a", "-m", "r", "cli/v9.9.9"]);
        let commit = git::out(&origin, &["rev-parse", "HEAD"]);
        let url = origin.display().to_string().replace('\\', "/");

        std::fs::create_dir(at("bin")).unwrap();
        let log = |who: &str| format!("echo \"$*\" >> '{}'\n", at(&format!("{who}.log")).display());
        let carried = format!("echo 'yidam 9.9.9 ({}) [index]'\n", &commit[..12]);
        std::fs::write(at("release"), format!("#!/bin/sh\n{carried}")).unwrap();
        // The asset is named by the task, so the archive is made for the name it asks for.
        let curl = format!(
            "{}while [ $# -gt 0 ]; do [ \"$1\" = -o ] && out=$2; shift; done\n\
             cd \"$(dirname \"$out\")\"\n\
             f=$(basename \"$out\")\n\
             case \"$f\" in\n\
             *.sha256) shasum -a 256 \"${{f%.sha256}}\" > \"$f\" ;;\n\
             *) mkdir \"${{f%.tar.gz}}\"; cp '{}' \"${{f%.tar.gz}}/yidam\"\n\
             tar -czf \"$f\" \"${{f%.tar.gz}}\" ;;\n\
             esac\n",
            log("curl"),
            at("release").display()
        );
        let uname = "case \"$1\" in -m) echo arm64 ;; *) echo Darwin ;; esac\n";
        for (name, body) in [
            ("curl", curl.as_str()),
            ("mise", &log("mise")),
            ("cargo", &log("cargo")),
            ("uname", uname),
        ] {
            std::fs::write(at("bin").join(name), format!("#!/bin/sh\n{body}")).unwrap();
        }
        sh(dir.path(), "chmod +x bin/* release");
        let pin = format!("[yidam]\norigin = \"{url}\"\ncommit = \"{commit}\"\n");
        Self { dir, pin, commit }
    }

    /// `task` over a new repository whose `.yidam.toml` is `spelling`, and that repository.
    /// `prepare` runs in it first.
    fn run(&self, task: &str, spelling: &str, prepare: &str) -> (Run, PathBuf) {
        for who in ["curl", "mise", "cargo"] {
            let _ = std::fs::remove_file(self.dir.path().join(format!("{who}.log")));
        }
        let repo = self.dir.path().join("repo");
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir(&repo).unwrap();
        let text = spelling.replace("PIN", &self.pin);
        std::fs::write(repo.join(".yidam.toml"), text).unwrap();
        sh(&repo, prepare);
        let path = std::env::var_os("PATH").expect("PATH");
        let bin = std::iter::once(self.dir.path().join("bin"));
        let path = std::env::join_paths(bin.chain(std::env::split_paths(&path))).expect("PATH");
        let origin = self.dir.path().join("origin");
        let run = Run::of(
            common::cleared("sh")
                .args(["-c", &task_body(task)])
                .current_dir(&repo)
                .env("PATH", path)
                .env("YIDAM_SOURCE_ORIGIN", origin)
                .env("YIDAM_SOURCE_COMMIT", &self.commit),
        );
        (run, repo)
    }

    /// What `who` was asked to do, one call to a line.
    fn asked(&self, who: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(format!("{who}.log"))).unwrap_or_default()
    }

    /// `task` stopped over an unreadable declaration, named the file, and did nothing at all.
    fn refused(&self, what: &str, run: &Run, repo: &Path) {
        assert_ne!(run.code, 0, "{what}: {}", run.said());
        assert!(
            run.stderr.contains("ERROR: .yidam.toml: "),
            "{what}: {}",
            run.stderr
        );
        for who in ["curl", "mise", "cargo"] {
            assert_eq!(self.asked(who), "", "{what}: {who} was run");
        }
        assert!(!repo.join(".yidam").exists(), "{what}: something was made");
    }
}

/// A release without what was declared is not installed, however the declaration is spelled. One
/// that another table asks for is not declared, so the release is.
#[test]
fn yidam_build_takes_the_release_only_when_nothing_more_is_declared() {
    let bench = Bench::new();
    for (what, spelling, declares) in SPELLINGS {
        let (run, repo) = bench.run("yidam-build", spelling, "");
        let installed = repo.join(".yidam/bin/yidam").exists();
        match declares {
            AandB => {
                run.ok();
                assert!(!installed, "{what}: the release was installed");
                assert_eq!(bench.asked("mise"), "run yidam-build-source\n", "{what}");
                let short = "release cli/v9.9.9 was built without: a b\n";
                assert!(run.stderr.contains(short), "{what}: {}", run.stderr);
            }
            Nothing => {
                run.ok();
                assert!(installed, "{what}: {}", run.said());
                assert_eq!(bench.asked("mise"), "", "{what}");
            }
            Unreadable => bench.refused(what, &run, &repo),
        }
    }
}

/// The source build hands cargo the declaration, and no other table's list.
#[test]
fn yidam_build_source_compiles_what_is_declared() {
    let bench = Bench::new();
    for (what, spelling, declares) in SPELLINGS {
        let (run, repo) = bench.run("yidam-build-source", spelling, "");
        let asked = bench.asked("cargo");
        match declares {
            AandB => {
                run.ok();
                assert!(
                    asked.ends_with("--locked --features a,b\n"),
                    "{what}: {asked}"
                );
            }
            Nothing => {
                run.ok();
                assert!(asked.ends_with("--locked\n"), "{what}: {asked}");
            }
            Unreadable => bench.refused(what, &run, &repo),
        }
    }
}

/// A worktree's binary is the pin's only if it has the declared features.
#[test]
fn worktree_setup_takes_a_binary_only_with_what_is_declared() {
    let bench = Bench::new();
    // Not put there for a refusal, so that one can be seen to make nothing.
    let here = "mkdir -p .yidam/bin && cp ../release .yidam/bin/yidam";
    for (what, spelling, declares) in SPELLINGS {
        let prepare = if matches!(declares, Unreadable) {
            ""
        } else {
            here
        };
        let (run, repo) = bench.run("worktree-setup", spelling, prepare);
        let taken = run.stdout.contains("binary        the pin is here");
        match declares {
            // The build is a stub, so the setup then stops.
            AandB => {
                run.failed();
                assert!(!taken, "{what}: {}", run.said());
                assert!(
                    bench.asked("mise").starts_with("run yidam-build\n"),
                    "{what}"
                );
            }
            Nothing => assert!(taken, "{what}: {}", run.said()),
            Unreadable => bench.refused(what, &run, &repo),
        }
    }
}

/// The comparison a refusal runs on: what the release carries, against what is required.
///
/// The loop is **lifted out of the task**, not written here. `haystack` is the variable that
/// task matches against — `released` for the pinned tree's default set, `have` for the
/// downloaded binary's own report — and the two loops are otherwise the same shape.
///
/// Returned trimmed by `sh`, so the leading space the shell accumulator carries is not part
/// of what is asserted; the message the tasks print pads it back.
fn shortfall(task: &str, haystack: &str, required: &str, carried: &str) -> String {
    let loop_body = block_of(task, "for f in $required; do", "done");
    let dir = tempfile::tempdir().expect("tempdir");
    sh(
        dir.path(),
        &format!(
            "required='{required}'\n{haystack}=' {carried} '\nshort=''\n{loop_body}\n\
             printf '%s' \"$short\""
        ),
    )
}

/// A release short of a required feature is refused; one that carries them is adopted.
///
/// The loop here is the shape both refusals use. `export-graph` is the case #532 was reported
/// on and the case this repository fixed by moving it into `default` — so with the current
/// default set that repository is adopted, and the mechanism is what protects the next one.
#[test]
fn a_release_is_adopted_only_when_it_carries_what_was_asked_for() {
    let default_now = "reports tonpa vault-s3 export-graph";
    // Both refusals, because they are two separate loops in two tasks: `mise install` reaches
    // only the vendor-update one, `mise run yidam-build` only the other.
    for (task, haystack) in [("yidam-vendor-update", "released"), ("yidam-build", "have")] {
        assert_eq!(
            shortfall(task, haystack, "export-graph", default_now),
            "",
            "export-graph is in the default set now; a repository needing it takes the download"
        );
        assert_eq!(
            shortfall(task, haystack, "export-sqlite index", default_now),
            "export-sqlite index",
            "a release without them must be refused, and must name what is missing"
        );
        assert_eq!(
            shortfall(task, haystack, "export-graph export-sqlite", default_now),
            "export-sqlite",
            "one missing feature is enough, and only the missing one is named"
        );
        // The pre-#532 default set: the exact situation the derived repository reported.
        assert_eq!(
            shortfall(task, haystack, "export-graph", "reports tonpa vault-s3"),
            "export-graph",
            "this is the swap that would have deleted a conformance gate"
        );
    }
}
