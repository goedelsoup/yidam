//! `yidam vendor status`, held to the shell it stands beside (#2711).
//!
//! `mise run yidam-vendor-status` calls the command where the installed binary has it, and runs
//! its own shell where it does not. Three things are held here:
//!
//! - **The readers.** `.yidam.toml`, `prelude_sources`, a pack's version and a version range are
//!   each read by shell in `mise.yidam.toml` and by Rust. The scaffolded workflows read the pin too. Each table below runs the shipped shell
//!   and the Rust over the same spellings. Where they differ, the row holds what the shell says,
//!   and a test that finds the shell fixed fails until its row does too.
//! - **The fallback.** Which of the two answers, for a binary that has the command, one that is
//!   older, one that does not start, and none.
//! - **The report.** The same words from both, and the JSON's shape.
//!
//! `task_layer.rs` runs its own two tests of the task against both as well.

use crate::common::{self, git, Run};
use crate::task_layer::{init_fixture_repo, task_run, vendor_fragment};

use std::path::{Path, PathBuf};

use yidam::provenance::Pin;
use yidam::sources::pin;
use yidam::sources::version::{Range, Version};

/// Stdout of `script` under `sh` in `dir`, one entry per line, each as written.
fn sh(dir: &Path, script: &str) -> Vec<String> {
    let out = common::cleared("sh")
        .args(["-c", script])
        .current_dir(dir)
        .output()
        .expect("sh");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    String::from_utf8(out.stdout)
        .expect("text")
        .split_terminator('\n')
        .map(str::to_string)
        .collect()
}

/// `text` between `from` and `to`, `from` included.
fn between<'t>(text: &'t str, from: &str, to: &str) -> &'t str {
    let start = text.find(from).unwrap_or_else(|| panic!("no {from:?}"));
    let end = text[start..]
        .find(to)
        .unwrap_or_else(|| panic!("no {to:?}"));
    &text[start..start + end]
}

/// Which `yidam` a task finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Installed {
    /// This build, which has `vendor status`.
    Built,
    /// One from before the command: clap refuses the subcommand with a 2.
    Older,
    /// One that does not start.
    Broken,
    /// None on `PATH`.
    Absent,
}

/// `<task>` as mise runs it in `repo`, with that `yidam` first on `PATH`.
pub(crate) fn run_task(task: &str, repo: &Path, yidam: Installed, yidam_ref: Option<&str>) -> Run {
    let scratch = tempfile::tempdir().unwrap();
    let stub = match yidam {
        Installed::Built | Installed::Absent => None,
        Installed::Older => Some("echo \"error: unrecognized subcommand '$1'\" >&2; exit 2"),
        Installed::Broken => Some("kill -9 $$"),
    };
    if let Some(body) = stub {
        std::fs::write(scratch.path().join("yidam"), format!("#!/bin/sh\n{body}\n")).unwrap();
        sh(scratch.path(), "chmod +x yidam");
    }
    // The build where it is, not a copy: macOS checks a new executable for seconds.
    let build = common::yidam();
    let bin = match yidam {
        Installed::Built => Path::new(build.get_program())
            .parent()
            .expect("a directory"),
        _ => scratch.path(),
    };
    // A developer's own `yidam` must not answer for the one under test.
    let path = std::env::var_os("PATH").expect("PATH");
    let rest = std::env::split_paths(&path).filter(|d| !d.join("yidam").exists());
    let path = std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(rest)).expect("PATH");
    let mut cmd = common::cleared("sh");
    cmd.args(["-c", &task_run(task)])
        .current_dir(repo)
        .env("PATH", path);
    if let Some(name) = yidam_ref {
        cmd.env("YIDAM_REF", name);
    }
    Run::of(&mut cmd)
}

/// Each case's text is a file here, numbered, so one shell reads them all.
fn numbered<'c>(dir: &Path, texts: impl IntoIterator<Item = &'c str>) {
    for (i, text) in texts.into_iter().enumerate() {
        std::fs::write(dir.join(i.to_string()), text).unwrap();
    }
}

/// How the shell reads a spelling the Rust reads right.
enum Shell {
    Agrees,
    /// Known, and not fixed: what the shell says instead.
    Says(&'static str),
}
use Shell::{Agrees, Says};

fn hold(what: &str, spelling: &str, rust: &str, shell: &str, expected: &Shell) {
    match expected {
        Agrees => assert_eq!(
            shell, rust,
            "{what}, {spelling}: the shell and the Rust differ"
        ),
        Says(known) => {
            assert_eq!(
                shell, *known,
                "{what}, {spelling}: the shell's known answer moved"
            );
            assert_ne!(
                shell, rust,
                "{what}, {spelling}: the shell now agrees. Make this row `Agrees`."
            );
        }
    }
}

/// Every `sed` in the task layer that reads `key` out of `.yidam.toml` is this one program.
fn sed_for(key: &str) -> String {
    let layer = std::fs::read_to_string(common::repo_root().join("mise.yidam.toml")).unwrap();
    let layer: toml::Table = toml::from_str(&layer).expect("the task layer parses");
    let open = format!("sed -n 's/^ *{key} *=");
    let found: Vec<String> = layer
        .values()
        .filter_map(|task| task.get("run")?.as_str())
        .flat_map(str::lines)
        .filter_map(|l| Some(&l[l.find(&open)?..]))
        .map(|l| l[..l.find(".yidam.toml").expect("reads the pin")].to_string())
        .collect();
    assert!(!found.is_empty(), "no task reads `{key}`");
    assert!(
        found.iter().all(|l| *l == found[0]),
        "`{key}` is read in more than one way: {found:#?}"
    );
    found[0].clone()
}

/// A step of a scaffolded workflow that reads `.yidam.toml` into a variable.
struct WorkflowRead {
    /// The workflow, its job and the step.
    place: String,
    /// The variable, which is the key it is for.
    key: String,
    /// The command, without the file it reads.
    command: String,
}

/// Every `key=$(<command> .yidam.toml)` in the workflows a repository starts with (#3120).
fn workflow_reads() -> Vec<WorkflowRead> {
    let dir = common::repo_root().join("sadhana/github/workflows");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("the scaffolded workflows")
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let mut reads = Vec::new();
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file).unwrap();
        let workflow: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        for (job, body) in workflow["jobs"].as_mapping().expect("jobs") {
            for step in body["steps"].as_sequence().into_iter().flatten() {
                let place = format!(
                    "{name}, {}, {}",
                    job.as_str().unwrap_or("?"),
                    step["name"].as_str().unwrap_or("?")
                );
                let lines = step["run"].as_str().unwrap_or_default().lines();
                for line in lines.filter(|l| l.contains("$(") && l.contains(".yidam.toml")) {
                    let (key, command) = line
                        .trim()
                        .strip_suffix(" .yidam.toml)")
                        .and_then(|l| l.split_once("=$("))
                        .unwrap_or_else(|| panic!("{place} reads the pin another way: {line}"));
                    reads.push(WorkflowRead {
                        place: place.clone(),
                        key: key.to_string(),
                        command: command.to_string(),
                    });
                }
            }
        }
    }
    reads
}

/// The shell reads a scalar of `.yidam.toml` as TOML does, but for the spellings named here.
///
/// The file's two writers emit none of them. A person who edits it by hand may. The task layer
/// and the scaffolded workflows each read it, so the commands of both are run here.
#[test]
fn the_shell_reads_the_pin_as_toml_does() {
    let cases: &[(&str, &str, Shell)] = &[
        ("as written", "[yidam]\ncommit    = \"a1\"\n", Agrees),
        ("no space", "[yidam]\ncommit=\"a1\"\n", Agrees),
        ("indented", "[yidam]\n  commit = \"a1\"\n", Agrees),
        (
            "a comment after",
            "[yidam]\ncommit = \"a1\" # note\n",
            Agrees,
        ),
        (
            "a quoted comment after",
            "[yidam]\ncommit = \"a1\" # was \"b2\"\n",
            Agrees,
        ),
        ("CRLF", "[yidam]\r\ncommit = \"a1\"\r\n", Agrees),
        (
            "a commented-out line",
            "[yidam]\n# commit = \"b2\"\ncommit = \"a1\"\n",
            Agrees,
        ),
        ("a literal string", "[yidam]\ncommit = 'a1'\n", Says("")),
        ("a quoted key", "[yidam]\n\"commit\" = \"a1\"\n", Says("")),
        ("tabs", "[yidam]\n\tcommit\t=\t\"a1\"\n", Says("")),
        ("an inline table", "yidam = { commit = \"a1\" }\n", Says("")),
        ("a dotted key", "yidam.commit = \"a1\"\n", Says("")),
        (
            "an escape",
            "[yidam]\ncommit = \"\\u00611\"\n",
            Says("\\u00611"),
        ),
        (
            "a multi-line string",
            "[yidam]\ncommit = \"\"\"a1\"\"\"\n",
            Says(""),
        ),
        (
            "the key in another table",
            "[yidam]\ncommit = \"a1\"\n[mine]\ncommit = \"b2\"\n",
            Says("a1 b2"),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let keys = ["origin", "commit", "committed", "release"];
    let workflows = workflow_reads();
    for file in ["ci.yml", "index.yml", "release.yml"] {
        for key in ["commit", "origin"] {
            assert!(
                workflows
                    .iter()
                    .any(|r| r.place.starts_with(file) && r.key == key),
                "{file} no longer reads `{key}` where this test looks"
            );
        }
    }
    for read in &workflows {
        assert!(
            keys.contains(&read.key.as_str()),
            "{} reads `{}`, which no row covers",
            read.place,
            read.key
        );
    }
    for key in keys {
        let texts: Vec<String> = cases.iter().map(|c| c.1.replace("commit", key)).collect();
        numbered(dir.path(), texts.iter().map(String::as_str));
        let layer = ("the task layer".to_string(), sed_for(key));
        let reads: Vec<(String, String)> = std::iter::once(layer)
            .chain(
                workflows
                    .iter()
                    .filter(|r| r.key == key)
                    .map(|r| (r.place.clone(), r.command.clone())),
            )
            .collect();
        let shells: Vec<Vec<String>> = reads
            .iter()
            .map(|(_, command)| {
                let script: String = (0..cases.len())
                    .map(|i| format!("v=$({command} {i}); echo $v\n"))
                    .collect();
                sh(dir.path(), &script)
            })
            .collect();
        for (i, (spelling, _, expected)) in cases.iter().enumerate() {
            let pin = Pin::parse(&texts[i]).expect(spelling);
            let rust = match key {
                "origin" => pin.origin,
                "commit" => pin.commit,
                "committed" => pin.committed,
                _ => pin.release,
            };
            assert_eq!(rust.as_deref(), Some("a1"), "{key}, {spelling}");
            for ((place, _), shell) in reads.iter().zip(&shells) {
                let what = format!("{key} in {place}");
                hold(&what, spelling, "a1", &shell[i], expected);
            }
        }
    }
}

/// What the tasks' `PIN-FILE` program answers for `name`, over each text. `REFUSED` where it stops.
fn pin_program_reads(name: &str, texts: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for (i, text) in texts.iter().enumerate() {
        let at = dir.path().join(i.to_string());
        std::fs::create_dir(&at).unwrap();
        std::fs::write(at.join(".yidam.toml"), text).unwrap();
    }
    let fragment = vendor_fragment("PIN-FILE");
    let key = if name == "features" { "" } else { name };
    let read = format!("pin_keys=\"{key}\"\n{fragment}\necho $(pin_value {name})");
    let script = format!(
        "for i in $(seq 0 {}); do\n( cd \"$i\"\n{read}\n) 2>/dev/null || echo REFUSED\ndone\n",
        texts.len() - 1
    );
    sh(dir.path(), &script)
}

/// The tasks that build read the pin as TOML does, or stop. They never read something else.
#[test]
fn the_pin_program_reads_the_pin_as_toml_does_or_refuses() {
    let cases: &[(&str, &str, &str)] = &[
        ("as written", "[yidam]\ncommit    = \"a1\"\n", "a1"),
        ("CRLF", "[yidam]\r\ncommit = \"a1\"\r\n", "a1"),
        ("a comment", "[yidam]\ncommit = \"a1\" # was \"b2\"\n", "a1"),
        ("a literal string", "[yidam]\ncommit = 'a1'\n", "a1"),
        ("a quoted key", "[yidam]\n\"commit\" = \"a1\"\n", "a1"),
        ("tabs", "[yidam]\n\tcommit\t=\t\"a1\"\n", "a1"),
        (
            "the key in another table",
            "[yidam]\ncommit = \"a1\"\n[mine]\ncommit = \"b2\"\n",
            "a1",
        ),
        (
            "a key the task does not use, of another type",
            "[yidam]\ncommit = \"a1\"\nmine = 2026-01-02\n",
            "a1",
        ),
        (
            "an inline table",
            "yidam = { commit = \"a1\" }\n",
            "REFUSED",
        ),
        ("a dotted key", "yidam.commit = \"a1\"\n", "REFUSED"),
        ("an escape", "[yidam]\ncommit = \"\\u00611\"\n", "REFUSED"),
        (
            "a multi-line string",
            "[yidam]\ncommit = \"\"\"a1\"\"\"\n",
            "REFUSED",
        ),
    ];
    for key in ["origin", "commit"] {
        let texts: Vec<String> = cases.iter().map(|c| c.1.replace("commit", key)).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let shell = pin_program_reads(key, &texts);
        assert_eq!(shell.len(), cases.len());
        for (i, (spelling, _, want)) in cases.iter().enumerate() {
            let pin = Pin::parse(texts[i]).expect(spelling);
            let rust = if key == "origin" {
                pin.origin
            } else {
                pin.commit
            };
            assert_eq!(rust.as_deref(), Some("a1"), "{key}, {spelling}");
            assert_eq!(shell[i], *want, "{key}, {spelling}");
        }
    }
}

/// The same, of `[build] features`. Here a misread is not only a wrong word on a screen: a build
/// takes a release without a feature it did not read (#3132).
///
/// `REFUSED` is where the task stops. The Rust reads some of those, and is not asked to agree. No
/// row holds a third answer.
#[test]
fn the_shell_reads_the_declared_features_as_toml_does() {
    let cases: &[(&str, &str, &str)] = &[
        ("one", "[build]\nfeatures = [\"index\"]\n", "index"),
        ("none", "[build]\nfeatures = []\n", ""),
        ("absent", "[yidam]\ncommit = \"a1\"\n", ""),
        ("two", "[build]\nfeatures = [\"a\", \"b\"]\n", "a b"),
        ("a last comma", "[build]\nfeatures = [\"a\",]\n", "a"),
        ("CRLF", "[build]\r\nfeatures = [\"a\"]\r\n", "a"),
        ("no last newline", "[build]\nfeatures = [\"a\"]", "a"),
        (
            "a comment with brackets",
            "[build]\nfeatures = [\"a\"] # not [\"b\"]\n",
            "a",
        ),
        (
            "over several lines",
            "[build]\nfeatures = [\n  \"a\", # ] \"c\"\n  \"b\",\n]\n",
            "a b",
        ),
        (
            "over several lines, CRLF",
            "[build]\r\nfeatures = [\r\n  \"a\",\r\n  \"b\"\r\n]\r\n",
            "a b",
        ),
        ("literal strings", "[build]\nfeatures = ['a']\n", "a"),
        ("a quoted key", "[\"build\"]\n'features' = [\"a\"]\n", "a"),
        ("an inline table", "build = { features = [\"a\"] }\n", "a"),
        (
            "an inline table with more in it",
            "build = { x = { features = [\"b\"] }, features = [\"a\"], y = \"features\" }\n",
            "a",
        ),
        ("a dotted key", "build.features = [\"a\"]\n", "a"),
        (
            "the key in another table",
            "[mine]\nfeatures = [\"b\"]\n",
            "",
        ),
        ("the key in no table", "features = [\"b\"]\n", ""),
        (
            "a table under another",
            "[mine.build]\nfeatures = [\"b\"]\n[build.mine]\nfeatures = [\"b\"]\n",
            "",
        ),
        (
            "the text of a string",
            "a = \"\"\"\n[build]\nfeatures = [\"b\"]\n\"\"\"\n",
            "",
        ),
        (
            "an escape",
            "[build]\nfeatures = [\"\\u0061\"]\n",
            "REFUSED",
        ),
        (
            "a multi-line string",
            "[build]\nfeatures = [\"\"\"a\"\"\"]\n",
            "REFUSED",
        ),
        ("a number", "[build]\nfeatures = [\"a\", 1]\n", "REFUSED"),
        ("a list in it", "[build]\nfeatures = [[\"a\"]]\n", "REFUSED"),
        ("a space", "[build]\nfeatures = [\"a b\"]\n", "REFUSED"),
        ("a string", "[build]\nfeatures = \"a\"\n", "REFUSED"),
        ("a table", "[build.features]\na = true\n", "REFUSED"),
        ("a dotted table", "build.features.a = true\n", "REFUSED"),
        (
            "an escaped key",
            "[build]\n\"f\\u0065atures\" = [\"a\"]\n",
            "REFUSED",
        ),
        (
            "an escaped key in an inline table",
            "build = { \"f\\u0065atures\" = [\"a\"] }\n",
            "REFUSED",
        ),
        (
            "a list of tables",
            "[[build]]\nfeatures = [\"a\"]\n",
            "REFUSED",
        ),
    ];
    let texts: Vec<&str> = cases.iter().map(|c| c.1).collect();
    let shell = pin_program_reads("features", &texts);
    assert_eq!(shell.len(), cases.len());
    for (i, (spelling, text, want)) in cases.iter().enumerate() {
        let rust = Pin::parse(text).expect(spelling).features.join(" ");
        if *want != "REFUSED" {
            assert_eq!(rust, *want, "{spelling}");
        }
        assert_eq!(shell[i], *want, "{spelling}");
    }
}

/// The versions and ranges the shell and the Rust are crossed over: the grammar's own forms at the
/// numbers where a bound moves, and what neither may read.
fn versions_and_ranges() -> (Vec<String>, Vec<String>) {
    let own = |s: &&str| s.to_string();
    let mut versions: Vec<String> = [
        "0.0.0", "0.0.3", "0.0.4", "0.2.9", "0.3.0", "0.10.0", "1.0.0", "1.2.3", "1.2.4", "1.3.0",
        "2.0.0", "10.0.0",
    ]
    .iter()
    .map(own)
    .collect();
    versions.extend(
        [
            "01.2.3",
            "1.2.3-rc.1",
            "1.2.3+build.5",
            "1.2",
            "v1.2.3",
            "1.2.3.4",
            "1..3",
            " 1.2.3",
            "",
            "x",
        ]
        .iter()
        .map(own),
    );
    let mut ranges = Vec::new();
    for op in ["^", "~", "=", ""] {
        for v in [
            "0", "1", "0.0", "0.2", "1.2", "0.0.3", "0.2.9", "1.2.3", "01.2",
        ] {
            ranges.push(format!("{op}{v}"));
        }
    }
    ranges.extend(
        [
            "*",
            "1.*",
            "1.x",
            ">=1.2",
            ">=1.2, <2",
            "<2",
            ">=0.0.0 <9",
            "^1.2.3-rc.1",
            "^1.2+b",
            "^",
            "~",
            "=",
            "",
            "^^1",
            "^ 1.2",
            "1.2 ",
            "^1.",
            "^.1",
            "^1.2.3.4",
            "==1.2",
            "^v1",
            "^-1",
            // Awk's own escapes for a digit and a dot, which `-v` once expanded.
            r"^\061",
            r"^1\0562",
        ]
        .iter()
        .map(own),
    );
    (versions, ranges)
}

/// The awk `satisfies` and [`Range::admits`] give one answer to every pair (RFC-0048 §3).
///
/// `task_layer.rs` runs a table of 32 pairs through both. This crosses the forms with each other,
/// malformed ones included, because a hand-written table holds the pairs somebody thought of.
#[test]
fn the_shell_admits_the_versions_the_rust_does() {
    let satisfies = vendor_fragment("SATISFIES");
    let (versions, ranges) = versions_and_ranges();
    let dir = tempfile::tempdir().unwrap();
    let words = |of: &[String]| -> String { of.iter().map(|w| format!(" '{w}'")).collect() };
    // Four shells, since each pair is an awk of its own.
    let shell: Vec<String> = std::thread::scope(|s| {
        let parts: Vec<_> = versions
            .chunks(versions.len().div_ceil(4))
            .map(|part| {
                let script = format!(
                    "{satisfies}for v in{}; do for r in{}; do\n\
                     if satisfies \"$v\" \"$r\"; then echo y; else echo n; fi\ndone; done\n",
                    words(part),
                    words(&ranges)
                );
                let dir = dir.path();
                s.spawn(move || sh(dir, &script))
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    let mut admitted = 0;
    let mut differ = Vec::new();
    for (i, v) in versions.iter().enumerate() {
        for (j, r) in ranges.iter().enumerate() {
            let both = Version::parse(v).zip(Range::parse(r));
            let rust = both.is_some_and(|(v, r)| r.admits(v));
            admitted += usize::from(rust);
            if (shell[i * ranges.len() + j] == "y") != rust {
                differ.push(format!("{v:?} against {r:?}: the Rust says {rust}"));
            }
        }
    }
    assert_eq!(shell.len(), versions.len() * ranges.len());
    assert!(admitted > 50, "only {admitted} pairs are admitted at all");
    assert!(differ.is_empty(), "{differ:#?}");
}

/// Where awk's numbers and `u64` part: awk counts in doubles, so past 2^53 two versions are one.
/// Known, and not worth a shell that adds by hand.
#[test]
fn past_two_to_the_fifty_third_awk_cannot_tell_two_versions_apart() {
    let satisfies = vendor_fragment("SATISFIES");
    let (v, r) = ("9007199254740993.0.0", "=9007199254740992.0.0");
    let dir = tempfile::tempdir().unwrap();
    let ask = format!("{satisfies}if satisfies {v} {r}; then echo y; else echo n; fi");
    assert_eq!(sh(dir.path(), &ask), ["y"]);
    assert!(!Range::parse(r).unwrap().admits(Version::parse(v).unwrap()));
    // The largest `u64` has no successor, so it can bound no range. It overflowed.
    assert_eq!(Range::parse(&format!("^{}", u64::MAX)), None);
}

/// The awk that lists `prelude_sources` reads the YAML that [`pin::declared`] does, but for the
/// spellings named here.
#[test]
fn the_shell_reads_the_declared_packs_as_yaml_does() {
    let cases: &[(&str, &str, Shell)] = &[
        (
            "a block",
            "prelude_sources:\n  - a@^0.1\n  - b@^1\n",
            Agrees,
        ),
        ("a flow list", "prelude_sources: [a@^0.1, b@^1]\n", Agrees),
        (
            "quoted",
            "prelude_sources:\n  - \"a@^0.1\"\n  - 'b@^1'\n",
            Agrees,
        ),
        (
            "comments",
            "prelude_sources: # why\n  - a@^0.1 # one\n  # two\n  - b@^1\n",
            Agrees,
        ),
        (
            "not indented",
            "prelude_sources:\n- a@^0.1\n- b@^1\nid: x\n",
            Agrees,
        ),
        (
            "CRLF",
            "prelude_sources:\r\n  - a@^0.1\r\n  - b@^1\r\n",
            Says(""),
        ),
        (
            "a flow list over lines",
            "prelude_sources: [\n  a@^0.1,\n  b@^1,\n]\n",
            Says(""),
        ),
        (
            "a quoted key",
            "\"prelude_sources\":\n  - a@^0.1\n  - b@^1\n",
            Says(""),
        ),
        (
            "a space before the colon",
            "prelude_sources :\n  - a@^0.1\n  - b@^1\n",
            Says(""),
        ),
    ];
    let run = task_run("yidam-vendor-update");
    let lister = between(&run, "pins=\"\"\nif [ -f \"$proposals\" ]", "staged=");
    let dir = tempfile::tempdir().unwrap();
    numbered(dir.path(), cases.iter().map(|c| c.1));
    let script: String = (0..cases.len())
        .map(|i| format!("proposals={i}\n{lister}\necho $pins\n"))
        .collect();
    let shell = sh(dir.path(), &script);
    for (i, (spelling, text, expected)) in cases.iter().enumerate() {
        let declared = pin::declared(text).expect(spelling).expect(spelling);
        let rust: Vec<String> = declared
            .iter()
            .map(|p| p.as_ref().unwrap().to_string())
            .collect();
        let rust = rust.join(" ");
        assert_eq!(rust, "a@^0.1 b@^1", "{spelling}");
        hold("prelude_sources", spelling, &rust, &shell[i], expected);
    }
}

/// A pack's `version`, which the shell reads out of `pack.toml` and the Rust with a TOML parser.
#[test]
fn the_shell_reads_a_packs_version_as_toml_does() {
    let cases: &[(&str, &str, Shell)] = &[
        ("as written", "[pack]\nversion = \"0.1.0\" # why\n", Agrees),
        ("a literal string", "[pack]\nversion = '0.1.0'\n", Agrees),
        (
            "after another table",
            "[scheme.x]\nversion = \"9.9.9\"\n[pack]\nversion = \"0.1.0\"\n",
            Agrees,
        ),
        ("CRLF", "[pack]\r\nversion = \"0.1.0\"\r\n", Says("")),
        (
            "an indented table",
            "  [pack]\nversion = \"0.1.0\"\n",
            Says(""),
        ),
        ("a dotted key", "pack.version = \"0.1.0\"\n", Says("")),
        (
            "an inline table",
            "pack = { version = \"0.1.0\" }\n",
            Says(""),
        ),
    ];
    let run = task_run("yidam-vendor-update");
    let reader = between(&run, "pack_version() {", "proposals=");
    let dir = tempfile::tempdir().unwrap();
    numbered(dir.path(), cases.iter().map(|c| c.1));
    let script: String = (0..cases.len())
        .map(|i| format!("v=$(pack_version {i}); echo $v\n"))
        .collect();
    let shell = sh(dir.path(), &format!("{reader}{script}"));
    for (i, (spelling, text, expected)) in cases.iter().enumerate() {
        let rust: toml::Table = toml::from_str(text).expect(spelling);
        assert_eq!(
            rust["pack"]["version"].as_str(),
            Some("0.1.0"),
            "{spelling}"
        );
        hold("version", spelling, "0.1.0", &shell[i], expected);
    }
}

// ── the report ────────────────────────────────────────────────────────────────

/// An origin with a release, a line that left it, and `main` ahead of it.
struct Origin {
    dir: tempfile::TempDir,
    base: String,
    released: String,
    side: String,
    main: String,
}

impl Origin {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("origin");
        std::fs::create_dir_all(at.join("yidam/prelude")).unwrap();
        init_fixture_repo(&at);
        let commit = |verbs: &[&str]| -> String {
            let rows: String = verbs
                .iter()
                .map(|v| format!("| `{v}` | when it is |\n"))
                .collect();
            let graph = format!("| Verb | When |\n|---|---|\n{rows}");
            std::fs::write(at.join("yidam/prelude/GRAPH.md"), graph).unwrap();
            git::git(&at, &["add", "."]);
            git::git(&at, &["commit", "--quiet", "-m", "c"]);
            git::out(&at, &["rev-parse", "HEAD"])
        };
        let base = commit(&["add", "drop"]);
        let released = commit(&["add", "graft"]);
        git::git(&at, &["tag", "-a", "-m", "r", "cli/v0.10.0"]);
        let main = commit(&["add", "graft", "prune"]);
        git::git(&at, &["checkout", "--quiet", "-b", "side", &base]);
        let side = commit(&["add", "drop", "fork"]);
        git::git(&at, &["checkout", "--quiet", "main"]);
        Self {
            dir,
            base,
            released,
            side,
            main,
        }
    }

    fn url(&self) -> String {
        let at = self.dir.path().join("origin");
        at.display().to_string().replace('\\', "/")
    }

    /// A repository whose `.yidam.toml` is `text`.
    fn repo(&self, text: &str) -> PathBuf {
        let repo = self.dir.path().join("repo");
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir(&repo).unwrap();
        std::fs::write(repo.join(".yidam.toml"), text).unwrap();
        repo
    }

    /// One pinned at `commit` of `url`, as the update task writes it.
    fn pinned(&self, url: &str, commit: &str) -> PathBuf {
        self.repo(&format!(
            "[yidam]\norigin    = \"{url}\"\ncommit    = \"{commit}\"\n\
             committed = \"2026-01-02\"\nrelease   = \"cli/v0.9.0\"\n"
        ))
    }
}

/// In each state the command prints what the task's shell does, and its JSON names the state.
#[test]
fn the_command_and_the_shell_print_one_report() {
    let o = Origin::new();
    let url = o.url();
    let gone = format!("{url}-gone");
    let zeros = "0".repeat(40);
    let shallow = o.dir.path().join("shallow");
    git::git(
        o.dir.path(),
        &[
            "clone",
            "--quiet",
            "--depth=1",
            &format!("file://{url}"),
            &shallow.display().to_string(),
        ],
    );
    let shallow = shallow.display().to_string().replace('\\', "/");
    let short = &o.base[..12];
    let mut docs = Vec::new();
    for (from, pin, asked, state, line) in [
        (&url, &o.released, None, "up-to-date", "up to date"),
        (
            &url,
            &o.base,
            None,
            "newer",
            "cli/v0.10.0 is newer than the pin",
        ),
        (
            &url,
            &o.base,
            Some("main"),
            "newer",
            "YIDAM_REF=main mise run",
        ),
        (&url, &o.main, None, "ahead", "pinned ahead of cli/v0.10.0"),
        (&url, &o.main, Some(short), "ahead", "pinned ahead of"),
        (
            &url,
            &o.side,
            None,
            "diverged",
            "update task refuses this move",
        ),
        (
            &url,
            &o.released,
            Some("side"),
            "diverged",
            "side has diverged",
        ),
        (
            &url,
            &zeros,
            None,
            "pin-not-held",
            "does not hold the pinned",
        ),
        (
            &shallow,
            &zeros,
            Some("HEAD"),
            "not-fetched",
            "HEAD is not the pin",
        ),
        (&shallow, &zeros, Some(short), "not-fetched", "to resolve"),
        (&gone, &o.base, None, "unreachable", "remote    unreachable"),
        (
            &gone,
            &o.base,
            Some("main"),
            "unreachable",
            "remote    unreachable",
        ),
    ] {
        let repo = o.pinned(from, pin);
        let task = |yidam| run_task("yidam-vendor-status", &repo, yidam, asked);
        let (built, older) = (task(Installed::Built), task(Installed::Older));
        assert!(
            built.ok().stdout.contains(line),
            "{state}:\n{}",
            built.stdout
        );
        assert_eq!(built.stdout, older.ok().stdout, "{state}, {asked:?}");

        let mut args = vec!["vendor", "status", "--format", "json"];
        args.extend(asked.iter().flat_map(|name| ["--ref", name]));
        let doc = common::run(&repo, &args).ok().json();
        assert_eq!(doc["vendor"]["state"], state, "{doc:#}");
        docs.push(doc);
    }
    common::assert_emits("vendor status", &docs, &[]);
    common::assert_shape("vendor status", &docs, &[]);

    let moved = &docs[1]["vendor"];
    assert_eq!(moved["behind"], 1);
    assert_eq!(moved["prelude_files"], 1);
    assert_eq!(moved["verbs"]["added"], serde_json::json!(["graft"]));
    assert_eq!(moved["verbs"]["removed"], serde_json::json!(["drop"]));
    assert_eq!(moved["adopt"], "mise run yidam-vendor-update");
    assert_eq!(docs[5]["vendor"]["left_behind"], 1);
}

/// A repository runs the binary it pinned. One that has the command answers; one that is older,
/// that does not start or that is absent leaves the task's own shell to.
///
/// The two are told apart by a spelling only the TOML parser reads.
#[test]
fn the_task_falls_back_to_its_shell_without_the_command() {
    let o = Origin::new();
    let (url, pin) = (o.url(), &o.released);
    let repo = o.repo(&format!(
        "yidam = {{ origin = '{url}', commit = '{pin}' }}\n"
    ));
    for (yidam, parsed) in [
        (Installed::Built, true),
        (Installed::Older, false),
        (Installed::Broken, false),
        (Installed::Absent, false),
    ] {
        let run = run_task("yidam-vendor-status", &repo, yidam, None);
        run.ok();
        let origin = if parsed { &url } else { "unrecorded" };
        let first = format!("origin    {origin}\n");
        assert!(run.stdout.starts_with(&first), "{yidam:?}:\n{}", run.said());
        // Asking the binary for the command says nothing of its own.
        assert!(
            !run.said().contains("unrecognized"),
            "{yidam:?}: {}",
            run.said()
        );
    }
}

/// The pin read is the named root's, or else the nearest one above, and one that cannot be read
/// is an error.
#[test]
fn the_command_reads_the_named_root_and_refuses_a_pin_it_cannot_read() {
    let o = Origin::new();
    let repo = o.pinned(&o.url(), &o.released);
    std::fs::create_dir(repo.join("notes")).unwrap();
    let below = common::run(&repo.join("notes"), &["vendor", "status"]);
    assert!(below.ok().stdout.ends_with("up to date\n"));

    // A named root has to be a corpus, as it has for every command.
    let elsewhere = tempfile::tempdir().unwrap();
    for corpus in [repo.as_path(), elsewhere.path()] {
        std::fs::create_dir_all(corpus.join(".yidam/corpus")).unwrap();
    }
    let root = repo.display().to_string();
    let named = common::run(elsewhere.path(), &["vendor", "status", "--root", &root]);
    assert_eq!(named.ok().stdout, below.stdout);

    let refused = |repo: &Path, args: &[&str], why: &str| {
        let run = common::run(repo, &[&["vendor", "status"], args].concat());
        assert_eq!((run.code, run.stdout.as_str()), (2, ""), "{}", run.said());
        assert!(run.stderr.contains(why), "{}", run.stderr);
    };
    refused(
        &repo,
        &["--ref", "nope"],
        "has no branch, tag or commit named nope.",
    );
    refused(&o.repo("[yidam\n"), &[], "does not parse");
    refused(elsewhere.path(), &[], "no .yidam.toml in");
}
