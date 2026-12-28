//! A corpus a later release wrote names that release in every strict file (#2749, RFC-0099 D5).
//!
//! Each row of [`rows`] is one kind of file, holding a key this build does not know, and the
//! commands that read it. Under a pin on a later release the answer has the line that names it.
//! Under a pin this build has reached the answer has no line. It is the bytes a pin that names no
//! release gets.
//!
//! `kept_corpus.rs` holds the config, the manifest and `role.toml` to this, and `intersect.rs`
//! the fixtures, bindings and collations. A seat's declaration and an installed copy need a
//! branch and a dependency of their own, and are below.

use crate::common::{self, run, Run};
use crate::dispatch::write;
use crate::intersect::{pin_release, LATER};
use std::path::Path;

/// The refusal's own words, which follow the line.
const FAULT: &str = "a_later_key";

fn the_line() -> String {
    let version = env!("CARGO_PKG_VERSION");
    format!(
        "this corpus is pinned to {LATER}, newer than this binary (yidam {version}), \
         which may be why it is refused: install {LATER}"
    )
}

struct Row {
    /// The file under test, which the commands' answers name.
    file: &'static str,
    body: &'static str,
    /// What the corpus needs besides, for the file to be read.
    beside: &'static [(&'static str, &'static str)],
    commands: &'static [&'static [&'static str]],
}

const CLASS: &str = ".yidam/corpus/tenure.ont.yml";

const PROJECTION: (&str, &str) = (
    ".yidam/config.toml",
    "[corpus]\nmode = \"projection\"\ngenerated_by = \"mirror\"\n",
);

const FEED: &str = "feed: later\na_later_key: 1\nclasses: {}\n";

const PACK: &str = "a_later_key = 1\n[pack]\nname = \"later\"\nversion = \"0.1.0\"\n";

const HELD: (&str, &str) = (".yidam/decisions/kuten.yml", "kuten: later\nrevision: 1\n");

fn rows() -> Vec<Row> {
    let row = |file, body, commands| Row {
        file,
        body,
        beside: &[],
        commands,
    };
    vec![
        row(
            ".yidam/capabilities.toml",
            "a_later_key = 1\n",
            &[&["run", "--dry-run"]],
        ),
        // `run` is read by hand, and its two refusals of a name are not serde's.
        row(
            ".yidam/capabilities.toml",
            "[capability.c]\nkind = \"calculator\"\nreads = []\nwrites = []\nverb = \"compute\"\n\
             run = { gluon = \"c.glu\", a_later_key = 1 }\n",
            &[&["run", "--dry-run"]],
        ),
        row(
            ".yidam/capabilities.toml",
            "[capability.c]\nkind = \"calculator\"\nreads = []\nwrites = []\nverb = \"compute\"\n\
             run = { a_later_key = \"c.wasm\" }\n",
            &[&["run", "--dry-run"]],
        ),
        row(
            ".yidam/gathers/later.toml",
            "a_later_key = 1\nquestion = \"q\"\nquery = \"tenure\"\nanswer = \"a\"\n\
             lands_as = \"tenure\"\n",
            &[&["gather", "later", "--dry-run"]],
        ),
        Row {
            beside: &[PROJECTION],
            ..row(
                ".yidam/corpus/corpus.toml",
                "a_later_key = 1\nid = \"0123456789ab\"\n",
                &[&["export", "--format", "llms"]],
            )
        },
        row(
            ".yidam/sources/later/pack.toml",
            PACK,
            &[&["source", "check"]],
        ),
        row(
            ".yidam/.vendor/sources/later/pack.toml",
            PACK,
            &[&["source", "check"]],
        ),
        row(".yidam/authorship.yml", "a_later_key: 1\n", &[&["lint"]]),
        row(
            ".yidam/warehouse/feeds/later.yml",
            FEED,
            &[&["export", "--format", "warehouse"]],
        ),
        row(
            CLASS,
            "class: tenure\ninterval:\n  start: began\n  end: ended\n  a_later_key: 1\n",
            &[
                &["lint"],
                &["graph-check"],
                &["schema"],
                &["export", "--format", "warehouse"],
                &["migrate", "--dry-run", "remove-property", "tenure", "began"],
            ],
        ),
        row(
            ".yidam/corpus/universal.yml",
            "refusals:\n  a_later_key: true\n",
            &[&["lint"]],
        ),
        Row {
            beside: &[HELD],
            ..row(
                ".yidam/.vendor/prelude/kuten/later/kuten.yml",
                "kuten: later\nrevision: 1\npolicy:\n  a_later_key: 1\n",
                &[&["kuten", "check"], &["cycle"]],
            )
        },
        row(
            ".yidam/.vendor/prelude/routes.yml",
            "a_later_key: 1\n",
            &[&["routes"]],
        ),
        #[cfg(feature = "serve-http")]
        row(
            "oauth.toml",
            "a_later_key = 1\nresource = \"https://corpus.example/mcp\"\n",
            &[&[
                "serve",
                "--mcp",
                "--http",
                "--port",
                "0",
                "--oauth",
                "oauth.toml",
            ]],
        ),
    ]
}

/// A committed corpus of one class, which every row's commands read.
fn corpus(row: &Row) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    common::git::init(root, "fixture@yidam.test", "Fixture");
    write(root, CLASS, "class: tenure\nlabel: Tenure\n");
    write(
        root,
        ".yidam/corpus/tenure/first.yml",
        "class: tenure\nlabel: First\n",
    );
    for (file, body) in row.beside.iter().chain([&(row.file, row.body)]) {
        write(root, file, body);
    }
    common::git::git_at(root, &["add", "-A"], common::git::FIXTURE_DATE);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "genesis: one class"],
        common::git::FIXTURE_DATE,
    );
    tmp
}

fn said(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}

#[test]
fn every_strict_file_a_later_release_wrote_names_the_release_to_install() {
    for row in rows() {
        let tmp = corpus(&row);
        let root = tmp.path();
        for command in row.commands {
            let at = format!("{} under `yidam {}`", row.file, command.join(" "));
            pin_release(root, LATER);
            let newer = run(root, command);
            let answer = said(&newer);
            assert!(answer.contains(&the_line()), "{at}: {answer}");
            assert!(answer.contains(FAULT), "{at}: {answer}");

            pin_release(root, concat!("cli/v", env!("CARGO_PKG_VERSION")));
            let older = run(root, command);
            pin_release(root, "unreleased");
            let unnamed = run(root, command);
            let answer = said(&older);
            assert!(answer.contains(FAULT), "{at}: {answer}");
            assert!(!answer.contains("is pinned to"), "{at}: {answer}");
            assert_eq!(answer, said(&unnamed), "{at}: the plain answer");
            assert_eq!(newer.code, older.code, "{at}: the line moves no exit code");
        }
    }
}

/// A value of the wrong type is no later release's, and neither is a file that is not the format.
#[test]
fn a_file_refused_for_another_reason_names_no_release() {
    let bodies: [(&str, &str, &[&str]); 5] = [
        (
            ".yidam/capabilities.toml",
            "capability = 3\n",
            &["run", "--dry-run"],
        ),
        (
            ".yidam/capabilities.toml",
            "[capability\n",
            &["run", "--dry-run"],
        ),
        (".yidam/authorship.yml", "generated: 3\n", &["lint"]),
        (".yidam/authorship.yml", "generated: [\n", &["lint"]),
        (CLASS, "class: tenure\ninterval: 3\n", &["lint"]),
    ];
    for (file, body, command) in bodies {
        let tmp = corpus(&Row {
            file,
            body,
            beside: &[],
            commands: &[],
        });
        pin_release(tmp.path(), LATER);
        let refused = run(tmp.path(), command);
        let answer = said(&refused);
        assert_ne!(refused.code, 0, "{file}: {answer}");
        assert!(!answer.contains("is pinned to"), "{file}: {answer}");
    }
}

/// A seat's declaration is read at its branch's tip, and so is the pin that explains it.
#[test]
fn a_seats_declaration_is_explained_by_the_pin_on_its_own_branch() {
    let tmp = crate::dispatch::repo_with("#!/bin/sh\n");
    let root = tmp.path();
    let git = |args: &[&str]| common::git::git_at(root, args, common::git::FIXTURE_DATE);
    let declared = ".yidam/sangha/dispatch/auditor.toml";
    let command = [
        "dispatch", "budget", "--seat", "auditor", "--format", "json",
    ];
    let reason = |release: &str| {
        git(&["switch", "-q", "ma/auditor"]);
        let text = std::fs::read_to_string(root.join(declared)).unwrap();
        let text = text.replace("a_later_key = 1\n", "");
        write(root, declared, &format!("a_later_key = 1\n{text}"));
        pin_release(root, release);
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "update: a later key"]);
        git(&["switch", "-q", "main"]);
        let seats = run(root, &command);
        let seats: serde_json::Value = serde_json::from_str(&seats.stdout).unwrap();
        seats["seats"][0]["reason"].as_str().unwrap().to_string()
    };
    let newer = reason(LATER);
    assert!(newer.starts_with(&the_line()), "{newer}");
    assert!(newer.contains(FAULT) && newer.contains(declared), "{newer}");
    let older = reason("cli/v0.9.0");
    assert!(
        older.starts_with(&format!("`{declared}` does not parse")),
        "{older}"
    );
    assert!(older.contains(FAULT), "{older}");
}

/// An installed copy carries no pin, and the host's says nothing of it. So the refusal says that
/// the question has no answer, and names no release to install.
#[test]
fn a_role_refused_in_an_installed_copy_says_no_release_is_recorded() {
    let tmp = crate::intersect::world();
    let rules = tmp.path().join("rules");
    let role = ".yidam/roles/evidence/role.toml";
    let text = std::fs::read_to_string(rules.join(role)).unwrap();
    write(&rules, role, &format!("a_later_key = 1\n{text}"));
    // The dependency's own pin stays behind: `tonpa install` copies the corpus and its roles.
    pin_release(&rules, LATER);
    let sha = crate::intersect::commit_rules(&rules);
    let host = tmp.path().join("host");
    crate::intersect::repin(&host, &sha);
    let line = format!(
        "Error: the installed copy of `rules` does not record the yidam release it was written \
         for, so this binary (yidam {}) cannot tell whether a later one added what it refuses",
        env!("CARGO_PKG_VERSION")
    );
    let mut answers = Vec::new();
    for release in [LATER, "cli/v0.9.0"] {
        pin_release(&host, release);
        let refused = run(&host, &["intersect", "run", "evidence"]);
        let answer = refused.stderr.clone();
        assert_eq!(refused.code, 2, "{answer}");
        assert_eq!(answer.lines().next(), Some(&*line), "{answer}");
        assert!(answer.contains(FAULT), "{answer}");
        assert!(!answer.contains("is pinned to"), "{answer}");
        answers.push(answer);
    }
    assert_eq!(answers[0], answers[1], "the host's pin decides nothing");
    assert!(Path::new(&host).join(".yidam/tonpa/rules").is_dir());
}
