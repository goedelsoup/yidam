//! A gate must not pass on a repository it cannot see.
//!
//! `repo_root()` falls back to the working directory when `git rev-parse` fails, so every
//! report would run anywhere. For a report that is tolerable — it prints that it found
//! nothing. For `graph-check` and `lint` it was not: from an empty directory that was not
//! even a git repository, `graph-check` printed "No corpus content found" and **exited 0**,
//! and `lint` reported "0 finding(s), no errors".
//!
//! That made a misconfigured repository and a clean one the same observation. A derived
//! repository whose CI ran the gate from the wrong directory — or which never had the
//! infrastructure at all — would go green forever, and nothing anywhere would say so.
//!
//! Each test below asserts on the **exit code**, never on the prose. A gate that says the
//! right words and returns 0 is still broken.

use std::path::Path;

use crate::common;
use crate::common::run;

/// A directory that is not a git repository at all.
fn bare() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// A git repository that yidam never bootstrapped: no `.yidam/`.
fn plain_git() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    common::git::git(tmp.path(), &["init", "-q"]);
    tmp
}

/// A derived repository an hour after genesis: `.yidam/` exists, the corpus is empty.
///
/// This is the case the check must NOT reject, and the reason it tests for `.yidam/`
/// rather than for corpus content. An empty corpus is a legitimate state; an absent
/// `.yidam/` is a repository yidam is not looking at.
fn bootstrapped_but_empty() -> tempfile::TempDir {
    let tmp = plain_git();
    std::fs::create_dir_all(tmp.path().join(".yidam").join("corpus")).unwrap();
    tmp
}

/// What `yidam clone` leaves behind: the pin, a `git init`, and nothing committed. The
/// corpus arrives at genesis, which is step 8 of the bootstrap dialogue.
fn fresh_clone() -> tempfile::TempDir {
    let tmp = plain_git();
    std::fs::write(
        tmp.path().join(".yidam.toml"),
        "[yidam]\ncommit = \"abc1234\"\n",
    )
    .unwrap();
    tmp
}

/// What a checkout of the template is: both marker directories, no `.yidam/`, no pin.
fn template() -> tempfile::TempDir {
    let tmp = plain_git();
    for marker in yidam::TEMPLATE_MARKERS {
        let dir = tmp.path().join(marker);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("keep.md"), "x\n").unwrap();
    }
    tmp
}

/// #1888: the refusal says what the directory is, and does not tell a contributor to write a
/// corpus into the repository they are working on.
#[test]
fn lint_in_the_template_names_it_and_does_not_suggest_init() {
    let d = template();
    let r = run(d.path(), &["lint"]);
    r.failed();
    assert!(r.stderr.contains("not a yidam repository"), "{}", r.stderr);
    assert!(r.stderr.contains("yidam template"), "{}", r.stderr);
    assert!(r.stderr.contains("yidam clone <target>"), "{}", r.stderr);
    assert!(
        !r.stderr.contains("with `yidam init`"),
        "the template was told to run `init`: {}",
        r.stderr
    );
}

/// #1888: `init` refuses the template and leaves the directory as it found it.
#[test]
fn init_in_the_template_is_refused_and_writes_nothing() {
    let d = template();
    let before = files(d.path());
    let r = run(d.path(), &["init"]);
    r.failed();
    assert!(r.stderr.contains("yidam template"), "{}", r.stderr);
    assert!(r.stderr.contains("yidam clone <target>"), "{}", r.stderr);
    assert_eq!(
        before,
        files(d.path()),
        "a refused `init` wrote into the template"
    );
    assert!(!d.path().join(".yidam").exists());
}

/// The case that must not change: an ordinary repository is still sent to `init`, and `init`
/// still writes its corpus there.
#[test]
fn an_ordinary_repository_is_still_sent_to_init_and_init_still_writes() {
    let d = plain_git();
    let r = run(d.path(), &["lint"]);
    r.failed();
    assert!(r.stderr.contains("with `yidam init`"), "{}", r.stderr);
    assert!(!r.stderr.contains("yidam template"), "{}", r.stderr);
    run(d.path(), &["init"]).ok();
    assert!(d.path().join(".yidam/corpus").is_dir());
}

/// A fresh `yidam clone` carries both marker directories until genesis and keeps its message.
#[test]
fn a_fresh_clone_with_the_markers_keeps_its_own_refusal() {
    let d = template();
    std::fs::write(
        d.path().join(".yidam.toml"),
        "[yidam]\ncommit = \"abc1234\"\n",
    )
    .unwrap();
    let r = run(d.path(), &["lint"]);
    r.failed();
    assert!(r.stderr.contains("not bootstrapped yet"), "{}", r.stderr);
    assert!(!r.stderr.contains("yidam template"), "{}", r.stderr);
}

/// A clone with a history still carries the markers and the pin. It is not the template: the
/// ordinary refusal, and `init` writes.
#[test]
fn a_pinned_directory_with_a_history_is_not_the_template() {
    let d = template();
    std::fs::write(
        d.path().join(".yidam.toml"),
        "[yidam]\ncommit = \"abc1234\"\n",
    )
    .unwrap();
    common::git::git(d.path(), &["config", "user.email", "t@t.co"]);
    common::git::git(d.path(), &["config", "user.name", "T"]);
    common::git::git(d.path(), &["add", "-A"]);
    common::git::git(d.path(), &["commit", "-q", "-m", "one"]);
    std::fs::write(d.path().join("later"), "x").unwrap();
    common::git::git(d.path(), &["add", "-A"]);
    common::git::git(d.path(), &["commit", "-q", "-m", "two"]);
    let r = run(d.path(), &["lint"]);
    r.failed();
    assert!(r.stderr.contains("with `yidam init`"), "{}", r.stderr);
    assert!(!r.stderr.contains("yidam template"), "{}", r.stderr);
    run(d.path(), &["init"]).ok();
    assert!(d.path().join(".yidam/corpus").is_dir());
}

/// One marker is not the template: the ordinary message, and `init` is not refused.
#[test]
fn one_marker_alone_is_an_ordinary_repository() {
    let d = plain_git();
    std::fs::create_dir_all(d.path().join("sadhana")).unwrap();
    let r = run(d.path(), &["lint"]);
    r.failed();
    assert!(r.stderr.contains("with `yidam init`"), "{}", r.stderr);
    run(d.path(), &["init"]).ok();
}

#[test]
fn graph_check_fails_outside_a_git_repository() {
    let d = bare();
    let r = run(d.path(), &["graph-check"]);
    assert_ne!(
        r.code,
        0,
        "graph-check passed outside a repository: {r:?}",
        r = r.stdout
    );
    assert!(
        r.stderr.contains("not a yidam repository"),
        "unhelpful stderr: {}",
        r.stderr
    );
}

#[test]
fn graph_check_fails_in_a_git_repository_yidam_never_bootstrapped() {
    let d = plain_git();
    let r = run(d.path(), &["graph-check"]);
    assert_ne!(
        r.code, 0,
        "graph-check passed on a non-yidam repo: {}",
        r.stdout
    );
    assert!(
        r.stderr.contains(".yidam/"),
        "the message must name what is missing: {}",
        r.stderr
    );
}

#[test]
fn lint_fails_outside_a_yidam_repository() {
    let d = plain_git();
    let r = run(d.path(), &["lint"]);
    assert_ne!(
        r.code, 0,
        "lint reported clean on a non-yidam repo: {}",
        r.stdout
    );
}

/// The exemption is measured, not assumed: assert that the case being excused is real.
///
/// Without this, the check above could be satisfied by rejecting every repository, and a
/// freshly bootstrapped one — which has no nodes yet — would be unable to run its own gate.
#[test]
fn a_bootstrapped_repository_with_an_empty_corpus_still_passes() {
    let d = bootstrapped_but_empty();
    let r = run(d.path(), &["graph-check"]);
    assert_eq!(
        r.code, 0,
        "an empty corpus is a legitimate state and must pass\nstdout: {}\nstderr: {}",
        r.stdout, r.stderr
    );
    let l = run(d.path(), &["lint"]);
    assert_eq!(
        l.code, 0,
        "lint must run in a bootstrapped repo: {}",
        l.stderr
    );
}

/// #914: a clone that has not been bootstrapped still refuses — there is no corpus to check
/// — but the refusal named `yidam clone <target>`, which is the command the reader had just
/// run, and `yidam overlay .`, which would overlay the template onto a copy of the template.
///
/// Asserted on the prose here, unlike the tests above, because the prose *is* the defect: the
/// exit code was already right and telling someone to redo the step they had just done is the
/// whole of what went wrong.
#[test]
fn a_clone_nobody_bootstrapped_is_told_to_bootstrap_it() {
    let d = fresh_clone();
    for args in [&["graph-check"][..], &["lint"][..], &["schema"][..]] {
        let r = run(d.path(), args);
        assert_ne!(
            r.code,
            0,
            "`yidam {}` reported a corpus that does not exist yet as clean: {}",
            args.join(" "),
            r.stdout
        );
        assert!(
            r.stderr.contains("BOOTSTRAP.md"),
            "`yidam {}` must point at the dialogue: {}",
            args.join(" "),
            r.stderr
        );
        assert!(
            !r.stderr.contains("yidam clone <target>") && !r.stderr.contains("yidam overlay ."),
            "`yidam {}` recommended the command that produced this directory: {}",
            args.join(" "),
            r.stderr
        );
    }
}

/// `doctor` is the command whose whole job is to name the state, and the one a reader of the
/// quickstart runs first. A clone must not be a failing repository: nothing is wrong in it.
#[test]
fn doctor_reports_a_fresh_clone_as_a_state_rather_than_a_failure() {
    let d = fresh_clone();
    let r = run(d.path(), &["doctor"]);
    assert_eq!(
        r.code, 0,
        "doctor failed a repository whose only state is \"not started\"\nstdout: {}\nstderr: {}",
        r.stdout, r.stderr
    );
    assert!(
        r.stdout.contains("BOOTSTRAP.md"),
        "doctor must say what to do next: {}",
        r.stdout
    );
    // The other half: `--strict` is the reading a CI job wants, and an unbootstrapped clone
    // is not something CI should be green about.
    let strict = run(d.path(), &["doctor", "--strict"]);
    assert_ne!(
        strict.code, 0,
        "--strict must still refuse an unbootstrapped clone: {}",
        strict.stdout
    );
}

/// #1884: a git repository with no `.yidam/` and no pin fails `doctor`'s `repository` row, and
/// the remedy on that row must be one that works where it is printed. It was `yidam overlay .`,
/// which refuses in an ordinary project and, in a checkout of the template, is the destructive
/// case of #1880. The gates name `yidam init` for the same state, so the row names it too, and
/// this reads it in the text and in `--format json` beside what a gate prints.
#[test]
fn doctor_gives_a_git_repository_with_no_corpus_the_remedy_the_gates_give() {
    let d = plain_git();

    let gate = run(d.path(), &["lint"]);
    assert_ne!(gate.code, 0, "lint passed a repository with no corpus");
    assert!(
        gate.stderr.contains("`yidam init`"),
        "the gate no longer names `yidam init`, so this test's premise is gone: {}",
        gate.stderr
    );

    let text = run(d.path(), &["doctor"]);
    assert_ne!(text.code, 0, "doctor passed: {}", text.stdout);
    assert!(
        text.stdout.contains("→ yidam init"),
        "the repository row must give the remedy the gates give: {}",
        text.stdout
    );
    assert!(
        !text.stdout.contains("yidam overlay"),
        "the repository row sent the reader to `overlay`: {}",
        text.stdout
    );

    let json = run(d.path(), &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&json.stdout)
        .unwrap_or_else(|e| panic!("doctor --json is not JSON ({e}): {}", json.stdout));
    let row = report["checks"]
        .as_array()
        .and_then(|rows| rows.iter().find(|c| c["id"] == "repository"))
        .unwrap_or_else(|| panic!("no repository row: {}", json.stdout));
    assert_eq!(row["verdict"], "fail", "{row}");
    assert_eq!(row["remedy"], "yidam init", "{row}");
}

/// #2270: the same pair, one state earlier. Outside any git repository the gates and
/// `doctor` both said to run from "a derived repository" — a term the reader has not met —
/// and named no command. Both now name `git init`, then `yidam init`, from one function in
/// `paths.rs`; this reads the gate, the text row and the JSON row side by side.
#[test]
fn doctor_gives_a_directory_outside_git_the_remedy_the_gates_give() {
    const REMEDY: &str = "git init, then yidam init";
    let d = bare();

    let gate = run(d.path(), &["lint"]);
    assert_ne!(gate.code, 0, "lint passed outside a git repository");
    assert!(
        gate.stderr.contains("is not inside a git repository"),
        "{}",
        gate.stderr
    );
    assert!(
        gate.stderr.contains(REMEDY),
        "the refusal must name `git init` then `yidam init`: {}",
        gate.stderr
    );

    let text = run(d.path(), &["doctor"]);
    assert_ne!(text.code, 0, "doctor passed: {}", text.stdout);
    assert!(
        text.stdout.contains(&format!("→ {REMEDY}")),
        "the repository row must give the remedy the gates give: {}",
        text.stdout
    );

    let json = run(d.path(), &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&json.stdout)
        .unwrap_or_else(|e| panic!("doctor --json is not JSON ({e}): {}", json.stdout));
    let row = report["checks"]
        .as_array()
        .and_then(|rows| rows.iter().find(|c| c["id"] == "repository"))
        .unwrap_or_else(|| panic!("no repository row: {}", json.stdout));
    assert_eq!(row["verdict"], "fail", "{row}");
    assert_eq!(row["remedy"], REMEDY, "{row}");
}

/// `--version` must answer, and must name the build — not just the crate version.
///
/// Every correctness story here rests on the binary matching the pin in `.yidam.toml`, and
/// `yidam --version` used to be refused as an unexpected argument. Asserting on the shape
/// keeps it from decaying back into a bare `0.1.0`, which cannot distinguish two builds.
#[test]
fn version_names_the_build_and_its_features() {
    let d = bare();
    let r = run(d.path(), &["--version"]);
    assert_eq!(r.code, 0, "--version failed: {}", r.stderr);
    assert!(
        r.stdout.contains('(') && r.stdout.contains('['),
        "--version must carry the build commit and feature set, got: {}",
        r.stdout.trim()
    );
    assert!(
        r.stdout.contains("reports"),
        "the light default feature must be named: {}",
        r.stdout.trim()
    );
}

/// The first line of `--version` keeps its form in every release (#2597).
///
/// It is the one line of text output that is a contract: all other text is for a person and may
/// change. `mise.yidam.toml` reads the version and commit from it in one task and the feature
/// list in another, each with `sed`.
#[test]
fn version_first_line_keeps_its_form() {
    let d = bare();
    let r = run(d.path(), &["--version"]);
    assert_eq!(r.code, 0, "--version failed: {}", r.stderr);
    let line = r.stdout.lines().next().unwrap_or_default();

    let parts = line
        .strip_prefix("yidam ")
        .and_then(|rest| rest.split_once(" ("))
        .and_then(|(version, rest)| Some((version, rest.split_once(") [")?)))
        .and_then(|(version, (commit, rest))| Some((version, commit, rest.strip_suffix(']')?)));
    let Some((version, commit, features)) = parts else {
        panic!("expected `yidam <version> (<commit>) [<features>]`, got: {line}");
    };

    assert_eq!(version, env!("CARGO_PKG_VERSION"), "{line}");
    assert!(!commit.is_empty() && !commit.contains([' ', ')']), "{line}");
    assert!(
        features
            .split(' ')
            .all(|f| { !f.is_empty() && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }),
        "features are space-separated names: {line}"
    );
}

// ── #793: a command that writes must not write into a directory that is not a corpus ────

/// Every file under `dir`, excluding `.git/`, so a run's effect on the tree is decidable.
fn files(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.filter_map(Result::ok) {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                out.push(p.strip_prefix(base).unwrap_or(&p).display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// The commands `yidam --help-all` marks with `*`, which its own legend defines as those that
/// "rewrite files in the repository it is run against".
///
/// **Discovered, not listed.** A hardcoded roster stops covering whatever is added next
/// without ever going red, and the help text is where this repository already declares which
/// commands write — so a new writer joins this population by being documented as one.
///
/// The long listing, since #921 split the two: `--help` marks five writers and `--help-all`
/// marks all thirty-two. The tests below assert a property of *every* writing command, and
/// reading the short one would have quietly narrowed that to five.
fn writing_commands() -> Vec<String> {
    common::writers_from_help()
        .into_iter()
        .filter_map(|(name, writes)| writes.then_some(name))
        .collect()
}

/// The floor under the two tests below. A parser that stops recognising the `*` legend would
/// leave both of them iterating an empty set and passing over nothing.
#[test]
fn the_writing_commands_are_discovered_from_the_help_legend() {
    let names = writing_commands();
    assert!(
        names.len() > 10,
        "only {} writing command(s) found — the `*` legend parser is looking at nothing: {names:?}",
        names.len()
    );
    for expected in ["export", "schema", "bundle", "regen"] {
        assert!(
            names.iter().any(|n| n == expected),
            "`{expected}` writes and must be in the discovered set: {names:?}"
        );
    }
}

/// The writers whose whole job is to write where no corpus is.
///
/// One entry, and it earns its exemption rather than inheriting it. Every other `*` command
/// reads a corpus and writes into it, so "wrote something outside one" is unambiguously the
/// #1035-era defect [`no_writing_command_creates_a_file_outside_a_corpus`] exists to catch.
/// `yidam init` is the inverse: a directory with no `.yidam/` is the only place it will run,
/// and refusing to write there would be refusing to do anything at all.
///
/// **An exemption list is a hole, and this one is held shut from two sides**, both derived
/// from the list itself rather than restated beside it. Every name on it is asserted to be a
/// discovered `*` writer, so an entry that stops writing — or is renamed — fails rather than
/// lingering. And every name is run in a plain git repository and asserted to write
/// something, so a command that regressed into writing nothing anywhere is not covered by
/// its own exemption.
///
/// It is deliberately *not* asserted non-empty. An empty list exempts nothing and the main
/// guard then covers every writer, which is the safe state rather than the vacuous one —
/// and clippy is right that the assert could never have fired.
const WRITES_WHERE_NO_CORPUS_IS: &[&str] = &["init"];

#[test]
fn the_exemption_names_commands_that_exist_and_write() {
    let writers = writing_commands();
    for name in WRITES_WHERE_NO_CORPUS_IS {
        assert!(
            writers.iter().any(|n| n == name),
            "`{name}` is exempted from the no-write guard and is not a `*` command: \
             {writers:?}. Either it stopped writing — in which case delete the exemption — \
             or it was renamed and the exemption now covers nothing while reading as though \
             it covers something."
        );
    }
}

/// The positive half of the exemption, **derived from the list** so it cannot fall behind it.
///
/// Without this, removing every `std::fs::write` from an exempted command would leave the
/// suite green — the guard skips it, and nothing else asserts a file appears. It is the same
/// shape as `a_bootstrapped_repository_with_an_empty_corpus_can_still_export`: a gate that
/// refuses everything satisfies a guard written only as "wrote nothing".
///
/// Looping over the constant rather than naming `init` is what makes the pairing structural.
/// A textual check — "this file contains a test whose name mentions the command" — is
/// satisfied by [`init_writes_nothing_outside_a_git_repository`], which asserts the
/// opposite; a second exempted command would inherit that false pairing on the day it was
/// added.
#[test]
fn every_exempted_writer_writes_where_the_guard_stopped_looking() {
    for name in WRITES_WHERE_NO_CORPUS_IS {
        let d = plain_git();
        let before = files(d.path());
        let r = run(d.path(), &[name]);
        assert_eq!(
            r.code, 0,
            "`yidam {name}` is exempted from the no-write guard because it writes outside a \
             corpus, and it failed in a plain git repository\nstdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        assert_ne!(
            before,
            files(d.path()),
            "`yidam {name}` is exempted from the no-write guard and wrote nothing: {}",
            r.stdout
        );
    }
}

/// And what `init` in particular writes. The loop above only asserts that *a* file appeared;
/// a corpus is the thing #1035 asked for.
///
/// **Measured, and it runs the other way too.** Deleting the `std::fs::write` from
/// `init_into` fails the loop above and leaves *this* test green: `create_dir_all` still
/// runs, so `.yidam/corpus` is a directory holding nothing. Neither test subsumes the
/// other, which is why both are here.
#[test]
fn init_writes_a_corpus_into_a_git_repository_that_has_none() {
    let d = plain_git();
    let before = files(d.path());
    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let after = files(d.path());
    assert!(
        d.path().join(".yidam/corpus").is_dir(),
        "`yidam init` wrote {} file(s) and no corpus directory",
        after.len().saturating_sub(before.len())
    );
}

/// And the half of the guard that still covers it. `init` asks for a repository rather than
/// creating one: a corpus is a git history with a gate over it — `lint` dates a finding
/// against that history and `export` reads the domain off the genesis subject — and running
/// `git init` in a directory somebody is standing in is a larger thing to do unasked than to
/// name in one line of a refusal.
#[test]
fn init_writes_nothing_outside_a_git_repository() {
    let d = bare();
    let before = files(d.path());
    let r = run(d.path(), &["init"]);
    let after = files(d.path());
    assert_eq!(before, after, "`yidam init` wrote outside a repository");
    assert_ne!(r.code, 0, "stdout: {}", r.stdout);
    assert!(
        r.stderr.contains("git init"),
        "the refusal names no remedy: {}",
        r.stderr
    );
}

/// The defect: `export` and `schema` skipped `require_yidam_repo`, so in a directory that was
/// not a corpus every export format wrote an artefact and exited 0.
///
/// Worse than an empty artefact, `schema` and `export --format bundle`/`--format web` created
/// `.yidam/` on the way — **manufacturing the one marker every gate tests for**, so a single
/// wrong-directory run left a tree that every later check would accept.
///
/// Asserted as "wrote nothing", not as an exit code, because that is the property that was
/// violated and it holds for a command refused on its arguments as much as one refused on its
/// directory.
#[test]
fn no_writing_command_creates_a_file_outside_a_corpus() {
    // Bare, with no extra arguments. An earlier version of this test passed `--format bundle`
    // to every command so that `export` would run, and that made the whole loop vacuous: every
    // other command refused the unknown argument, wrote nothing for that reason, and satisfied
    // the assertion without its gate being exercised at all. Mutating away `schema`'s gate left
    // this test green, which is how the flaw showed. `export` gets its own loop below.
    //
    // `WRITES_WHERE_NO_CORPUS_IS` comes out here and nowhere else. See its docstring for why
    // the hole that opens is held shut from three directions rather than one.
    let mut invocations: Vec<Vec<String>> = writing_commands()
        .into_iter()
        .filter(|n| !WRITES_WHERE_NO_CORPUS_IS.contains(&n.as_str()))
        .map(|n| vec![n])
        .collect();
    for format in ["bundle", "rdf", "graphml", "llms", "web"] {
        invocations.push(vec!["export".into(), "--format".into(), format.into()]);
    }

    for (label, dir) in [
        ("no git repository", bare()),
        ("git, no .yidam/", plain_git()),
    ] {
        for args in &invocations {
            let argv: Vec<&str> = args.iter().map(String::as_str).collect();
            let before = files(dir.path());
            let r = run(dir.path(), &argv);
            let after = files(dir.path());
            assert_eq!(
                before,
                after,
                "`yidam {}` wrote into a directory that is not a corpus ({label})\n\
                 exit: {}\nstdout: {}\nstderr: {}",
                args.join(" "),
                r.code,
                r.stdout,
                r.stderr
            );
        }
    }
}

/// The three that were violating it, held to the exit code and to naming the reason. A gate
/// that writes nothing because it crashed is not the same as one that refuses.
///
/// `bundle` is here because it and `export --format bundle` are one operation reached by two
/// names, and they disagreed: `export` wrote an empty bundle and exited 0, while `bundle`
/// exited 1 with `No such file or directory (os error 2)` — the write failing for want of a
/// parent directory, naming neither the path nor the cause.
#[test]
fn export_bundle_and_schema_refuse_outside_a_corpus_and_say_why() {
    let d = plain_git();
    for args in [
        &["export", "--format", "bundle"][..],
        &["export", "--format", "rdf"][..],
        &["export", "--format", "llms"][..],
        &["export", "--format", "web"][..],
        &["export", "--format", "graphml"][..],
        &["bundle"][..],
        &["schema"][..],
    ] {
        let r = run(d.path(), args);
        assert_ne!(
            r.code,
            0,
            "`yidam {}` succeeded outside a corpus\nstdout: {}",
            args.join(" "),
            r.stdout
        );
        assert!(
            r.stderr.contains("not a yidam repository"),
            "`yidam {}` refused without saying why: {}",
            args.join(" "),
            r.stderr
        );
    }
}

/// The other half, without which the gate could be satisfied by refusing everything: a
/// bootstrapped repository with no nodes yet must still be able to export and to compile its
/// schemas. An empty corpus is a legitimate corpus.
#[test]
fn a_bootstrapped_repository_with_an_empty_corpus_can_still_export() {
    let d = bootstrapped_but_empty();
    for args in [&["export", "--format", "llms"][..], &["schema"][..]] {
        let r = run(d.path(), args);
        assert_eq!(
            r.code,
            0,
            "`yidam {}` must run in a bootstrapped repo\nstdout: {}\nstderr: {}",
            args.join(" "),
            r.stdout,
            r.stderr
        );
    }
}

/// #919: `export --format llms` is how an agent reads a corpus, and with no `--out` it used to
/// leave an untracked `llms.txt` at the root. It prints the pack instead, and the tree it read is
/// the tree it leaves.
#[test]
fn export_llms_without_out_prints_and_writes_nothing() {
    let d = bootstrapped_but_empty();
    let before = files(d.path());
    let r = run(d.path(), &["export", "--format", "llms"]);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(
        before,
        files(d.path()),
        "export --format llms wrote into the corpus"
    );
    assert!(
        r.stdout.contains("Nodes: 0"),
        "no pack on stdout: {}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("llms.txt written"),
        "the report landed in the pack: {}",
        r.stdout
    );
    assert!(r.stderr.contains("→ stdout"), "{}", r.stderr);
}

/// `schema --settings` prints a compiled-in editor configuration and reads nothing from disk,
/// so it has no corpus to refuse over. Gating the command rather than its writing branch would
/// have taken that away, which is why the gate sits after the early return.
#[test]
fn schema_settings_still_answers_outside_a_repository() {
    let r = run(bare().path(), &["schema", "--settings"]);
    assert_eq!(r.code, 0, "schema --settings failed: {}", r.stderr);
    assert!(
        r.stdout.trim_start().starts_with('{'),
        "expected a JSON object: {}",
        r.stdout
    );
}

/// A repository in a directory whose name ends in a space is found from inside it, by the
/// commands that ask git where its top is (#2952).
#[cfg(unix)]
#[test]
fn a_repository_whose_name_ends_in_a_space_is_found() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("corpus ");
    let below = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&below).unwrap();
    common::git::init(&root, "t@t.co", "T");
    std::fs::write(
        root.join(".yidam/corpus/concept.ont.yml"),
        "class: concept\n",
    )
    .unwrap();
    for (node, other) in [("a", "b"), ("b", "a")] {
        let text = format!(
            "class: concept\nlabel: {node}\nlinks:\n  - target: {other}.yml\n    \
             relationship: near\n"
        );
        std::fs::write(below.join(format!("{node}.yml")), text).unwrap();
    }
    common::git::git(&root, &["add", "-A"]);
    common::git::git(&root, &["commit", "-qm", "genesis: seed"]);
    for dir in [&root, &below] {
        for args in [&["graph-check"][..], &["graph-check", "--staged"]] {
            let r = run(dir, args);
            assert_eq!(r.code, 0, "{args:?} in {}: {}", dir.display(), r.said());
            assert!(!r.said().contains("not a yidam repository"), "{}", r.said());
        }
        let graph = run(dir, &["graph"]).ok().stdout.clone();
        assert!(graph.contains("concept/a.yml"), "{graph}");
    }
}
