//! The exit-code table in `docs/cli-reference.md`, held to the binary (#2596).
//!
//! RFC-0001 said a file would freeze the codes and no file was written, so 1 came to mean both
//! "the gate ran and the corpus failed it" and "the command could not run". The table is written
//! once now. The first test reads it and runs a command per row. The second is the audit behind
//! it: for each gate, a failing corpus exits 1 and an input that cannot be read exits 2.

use crate::common::{self, repo_root, run, Example, Run};

use std::collections::BTreeMap;
use std::path::Path;

/// The rows of the `## Exit codes` table: code, then what it is said to mean.
fn table() -> BTreeMap<i32, String> {
    let page = std::fs::read_to_string(repo_root().join("docs/cli-reference.md")).unwrap();
    let (_, section) = page
        .split_once("\n## Exit codes\n")
        .expect("docs/cli-reference.md has an `## Exit codes` section");
    let section = section.split("\n## ").next().unwrap_or_default();
    section
        .lines()
        .filter_map(|l| {
            let mut cells = l.trim().strip_prefix('|')?.split('|').map(str::trim);
            let code = cells.next()?.trim_matches('`').parse().ok()?;
            Some((code, cells.next()?.to_string()))
        })
        .collect()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `streamflow`, after `change` and with the result staged.
fn corpus(change: impl Fn(&Path)) -> Example {
    let example = Example::materialize("streamflow");
    change(&example.path());
    common::git::git(&example.path(), &["add", "-A"]);
    example
}

/// A node three others link to is gone, so `lint` and `graph-check` both fail.
fn broken(root: &Path) {
    std::fs::remove_file(root.join(".yidam/corpus/reach/tailwater.yml")).unwrap();
}

/// A config that does not load.
fn unloadable(root: &Path) {
    write(root, ".yidam/config.toml", "nope = [\n");
}

#[track_caller]
fn exits(code: i32, dir: &Path, args: &[&str]) -> Run {
    let r = run(dir, args);
    assert_eq!(r.code, code, "`yidam {}`\n{}", args.join(" "), r.said());
    r
}

#[test]
fn a_command_per_row_exits_with_the_code_the_table_gives() {
    let sound = corpus(|_| ());
    let broken = corpus(broken);
    let unloadable = corpus(unloadable);
    // Each code, and one command for each thing its row names.
    let commands: BTreeMap<i32, Vec<(&Example, Vec<&str>)>> = BTreeMap::from([
        (
            0,
            vec![(&sound, vec!["graph-check"]), (&sound, vec!["status"])],
        ),
        (1, vec![(&broken, vec!["graph-check"])]),
        (
            2,
            vec![
                (&sound, vec!["graph-check", "--no-such-flag"]),
                (&unloadable, vec!["lint"]),
                (&sound, vec!["vault", "pull"]),
            ],
        ),
    ]);

    let table = table();
    assert_eq!(
        table.keys().collect::<Vec<_>>(),
        commands.keys().collect::<Vec<_>>(),
        "a row was added or removed in docs/cli-reference.md; give each code a command here"
    );
    for (code, says) in &table {
        // The words the row is distinguished by, so a table with two rows swapped fails too.
        let word = [
            "any gate passed",
            "the repository failed it",
            "could not run",
        ][*code as usize];
        assert!(says.contains(word), "row {code} reads {says:?}");
        for (example, args) in &commands[code] {
            exits(*code, &example.path(), args);
        }
    }
}

/// The formats a gate renders in, which decide nothing about its code.
const FORMATS: [&str; 4] = ["text", "json", "github", "sarif"];

#[test]
fn a_corpus_gate_tells_a_failing_corpus_from_one_it_cannot_read() {
    let sound = corpus(|_| ());
    let broken = corpus(broken);
    let unloadable = corpus(unloadable);
    let bare = tempfile::tempdir().unwrap();

    for format in FORMATS {
        for gate in ["lint", "graph-check"] {
            let args = [gate, "--format", format];
            exits(0, &sound.path(), &args);
            exits(1, &broken.path(), &args);
            exits(2, bare.path(), &args);
        }
        exits(2, &unloadable.path(), &["lint", "--format", format]);
    }
    // The child's code comes through the scratch checkout, annotated or not.
    for format in ["text", "github"] {
        let args = ["lint", "--staged", "--format", format];
        exits(1, &broken.path(), &args);
        exits(2, &unloadable.path(), &args);
    }

    // One gate that could not run outranks a verdict on the rest, and both are named.
    exits(1, &broken.path(), &["gates", "run", "graph-check"]);
    let mixed = corpus(|root| {
        self::broken(root);
        self::unloadable(root);
    });
    let r = exits(2, &mixed.path(), &["gates", "run", "graph-check", "lint"]);
    assert!(
        r.stdout.contains("1 of 2 failed: graph-check"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("1 of 2 could not run: lint"),
        "{}",
        r.stdout
    );
}

#[test]
fn a_block_gate_tells_a_stale_block_from_a_directory_with_no_corpus() {
    let bare = tempfile::tempdir().unwrap();
    let notes = |body: &'static str| {
        corpus(move |root| write(root, "NOTES.md", &format!("Here: {body}<!-- /REGEN -->.\n")))
    };
    let current = notes("<!-- REGEN: yidam count reach -->2");
    let stale = notes("<!-- REGEN: yidam count reach -->99");
    // The document names a class that is not there: the repository's to fix, so a verdict.
    let refused = notes("<!-- REGEN: yidam count gauge -->2");
    for format in ["text", "json"] {
        let args = ["regen", "count", "--check", "--format", format];
        exits(0, &current.path(), &args);
        exits(1, &stale.path(), &args);
        exits(1, &refused.path(), &args);
        exits(2, bare.path(), &args);
    }
}

#[test]
fn a_policy_gate_tells_a_refusal_from_a_question_it_cannot_ask() {
    let sound = corpus(|_| ());
    let private = corpus(|root| {
        write(
            root,
            ".yidam/private-paths",
            ".yidam/corpus/reach/tailwater.yml\n",
        );
    });
    let failing = corpus(|root| {
        write(
            root,
            ".yidam/policy/mine_test.rego",
            "package yidam.mine_test\n\ntest_something if { false }\n",
        );
    });
    let impure = corpus(|root| {
        write(
            root,
            ".yidam/policy/record.rego",
            "package yidam.disclose.record\n\ndecision := {\"allow\": true, \"deny\": [], \
             \"x\": http.send({})}\n",
        );
    });
    let unparsed = corpus(|root| write(root, ".yidam/policy/record.rego", "package {\n"));

    for format in ["text", "json"] {
        let with = |args: &[&'static str]| [args, &["--format", format]].concat();
        let public = with(&["policy", "gate", "disclose/at_rest", "--public"]);
        exits(0, &sound.path(), &public);
        exits(1, &private.path(), &public);
        exits(2, &sound.path(), &with(&["policy", "gate", "no/such"]));

        exits(0, &sound.path(), &with(&["policy", "test"]));
        exits(1, &failing.path(), &with(&["policy", "test"]));
        exits(2, &unparsed.path(), &with(&["policy", "test"]));

        exits(0, &sound.path(), &with(&["policy", "check"]));
        exits(1, &impure.path(), &with(&["policy", "check"]));
        exits(2, &unparsed.path(), &with(&["policy", "check"]));
    }
    // `gates run` explains a refusal by the repository being public, and only a refusal.
    let gate = ["gates", "run", "private-paths"];
    let hint = "taken to be public";
    assert!(exits(1, &private.path(), &gate).stdout.contains(hint));
    let r = exits(2, &unparsed.path(), &gate);
    assert!(!r.stdout.contains(hint), "{}", r.stdout);

    // A publishing command asks the same rule and gives the same code.
    exits(1, &private.path(), &["export", "--format", "graphml"]);
}

#[test]
fn the_other_checks_tell_a_verdict_from_an_input_they_cannot_read() {
    let sound = corpus(|_| ());
    let unloadable = corpus(unloadable);
    let bare = tempfile::tempdir().unwrap();
    let here = sound.path();

    exits(0, &here, &["vocabulary", "--check", "establish: a node"]);
    exits(1, &here, &["vocabulary", "--check", "did stuff"]);
    exits(2, &here, &["vocabulary", "--check"]);

    exits(0, &here, &["derive", "check"]);
    exits(2, &unloadable.path(), &["derive", "check"]);
    for check in [["source", "check"], ["intersect", "check"]] {
        exits(0, &here, &check);
        exits(2, bare.path(), &check);
    }
    exits(2, &here, &["index", "verify"]);

    // What `doctor` is asked about is the setup, so a config that does not load is its finding.
    exits(1, &unloadable.path(), &["doctor", "--only", "config"]);
    exits(2, &unloadable.path(), &["due", "--strict"]);
    exits(2, bare.path(), &["cycle", "--strict"]);

    // So is a pack that does not parse, which is what `source check` reads.
    let pack = corpus(|root| write(root, ".yidam/sources/mine/pack.toml", "[pack\n"));
    exits(1, &pack.path(), &["source", "check"]);
    // The report is what tells a refused question from a plain error.
    exits(1, &here, &["neighbors", "reach/nowhere"]);
    exits(2, &here, &["show", "reach/nowhere"]);
    exits(2, &here, &["signal", "reach/nowhere", "status"]);
}

/// The audit prints what it found and used to exit 0, under a help group that says it gates (#2727).
#[test]
fn the_seed_audit_tells_a_sound_set_from_one_with_a_problem() {
    let audit = ["samudaya-audit"];
    let seed = "samudaya/axiom-reach.md";

    exits(0, &corpus(|_| ()).path(), &audit);
    let sound = corpus(|root| write(root, seed, "---\nkind: axiom\n---\n# Reach\n\nA reach.\n"));
    let r = exits(0, &sound.path(), &audit);
    assert!(r.stdout.contains("Seeds found: 1"), "{}", r.said());

    for (text, says) in [
        ("---\nkind: axoim\n---\n# Reach\n", "unknown kind 'axoim'"),
        ("# Reach\n", "missing 'kind:' field"),
        ("---\nkind: axiom\n---\nA reach.\n", "missing title"),
        (
            "---\nkind: augmentation\n---\n# Reach\n",
            "augmentation missing 'constitutional: true|false'",
        ),
        (
            "---\nkind: \"axiom\n---\n# Reach\n",
            "frontmatter does not parse",
        ),
    ] {
        let bad = corpus(|root| write(root, seed, text));
        let r = exits(1, &bad.path(), &audit);
        assert!(r.stderr.contains(says), "{}", r.said());
        assert!(r.stderr.contains("1 issue(s) found"), "{}", r.said());
        // The summary is still printed: a finding does not cut the report short.
        assert!(r.stdout.contains("Seeds found: 1"), "{}", r.said());
    }

    // An article with no rule, or a rule with no cases, is noted and fails nothing. Beside a
    // real issue it is not counted.
    let article = "---\nkind: augmentation\nconstitutional: true\n---\n# Reach\n\nA norm.\n";
    let rule = "samudaya/axiom-reach.rego";
    let bare = corpus(|root| write(root, seed, article));
    let untried = corpus(|root| {
        write(root, seed, article);
        write(root, rule, "package yidam.norm\n");
    });
    for (set, says) in [
        (&bare, "note: samudaya/axiom-reach.md: constitutional"),
        (&untried, "has no axiom-reach_test.rego beside it"),
    ] {
        let r = exits(0, &set.path(), &audit);
        assert!(r.stderr.contains(says), "{}", r.said());
        assert!(r.stderr.contains("does not fail"), "{}", r.said());
        assert!(!r.stderr.contains("issue(s)"), "{}", r.said());
    }
    write(&bare.path(), "samudaya/hint-x.md", "# X\n");
    let r = exits(1, &bare.path(), &audit);
    assert!(r.stderr.contains("1 issue(s) found"), "{}", r.said());

    // Only `samudaya/examples/` is skipped, not every seed of a repository that is itself under
    // a directory named `examples`.
    let tmp = tempfile::tempdir().unwrap();
    let nested = tmp.path().join("examples/mine");
    std::fs::create_dir_all(nested.join(".git")).unwrap();
    write(&nested, "samudaya/examples/stub.md", "no header\n");
    let r = exits(0, &nested, &audit);
    assert!(r.stdout.contains("no seed files"), "{}", r.said());
    write(&nested, seed, "# Reach\n");
    let r = exits(1, &nested, &audit);
    assert!(r.stderr.contains("1 issue(s) found"), "{}", r.said());

    exits(2, &sound.path(), &["samudaya-audit", "--no-such-flag"]);
}
