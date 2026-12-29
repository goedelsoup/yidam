//! What `yidam init` writes has to survive `yidam init`'s own next step.
//!
//! The command's whole claim is that a person can run it in their own project and have a
//! corpus — and "have a corpus" means the gates pass. #1035's argument for the command was
//! that the three existing routes were two commands that only run inside a yidam checkout
//! and a documentation page; a fourth route that produces a tree failing `graph-check` on
//! the first run would be worse than all three, because it fails *after* the person has
//! committed to the tool.
//!
//! So this file is not a shape test. Every assertion here is the output of a command the
//! generated `Next steps:` block tells the reader to run, over the tree the command just
//! wrote. `tests/suite/first_corpus.rs` does the same thing for the page; this does it for the
//! command that replaced most of the page's job.
//!
//! **`graph-check` and `lint` are asserted on the exit code**, for `repo_detection.rs`'s
//! reason: a gate that says the right words and returns 0 is still broken.
//!
//! The class lists are varied deliberately. One class, two and three are three different
//! shapes of the instance ring — a doubled class, a mutual pair, and a cycle — and a
//! generator correct for the default and wrong for the others would pass a test that only
//! ran the default.

use crate::common;
use crate::common::run;

/// A git repository with nothing in it — the state `init` is for, and the only one.
///
/// The identity is configured here rather than inherited. A developer's machine has one and a
/// runner does not, so for as long as only the developer ran this, the fixture was reading the
/// host's `user.name` — and `the_catalog_directory_survives_a_commit`, the one test in this
/// file that commits, passed locally and failed on CI with *"Author identity unknown"*. Every
/// other committing fixture in this suite sets it the same way, and `src/git/fixture.rs` does
/// on the library side.
///
/// It is deliberately not set once in `common::git::spawn` as an environment variable, which
/// would close this for every fixture at once: `mcp_act_tier.rs` asserts that a commit's
/// author and committer *differ* — the split RFC-0029 §2.2 rests on — and an inherited
/// identity there would flatten the two into one name.
fn empty_repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.email", "example@yidam.test"],
        vec!["config", "user.name", "Example"],
    ] {
        common::git::git(tmp.path(), &args);
    }
    tmp
}

/// Run `init` with these `--class` names (none = the default) and return the tree.
fn initialised(classes: &[&str]) -> tempfile::TempDir {
    let tmp = empty_repo();
    let mut args = vec!["init"];
    for c in classes {
        args.push("--class");
        args.push(c);
    }
    let r = run(tmp.path(), &args);
    assert_eq!(
        r.code,
        0,
        "`yidam {}` failed\nstdout: {}\nstderr: {}",
        args.join(" "),
        r.stdout,
        r.stderr
    );
    tmp
}

/// The class lists every test below runs over. Named once, so adding a shape covers all of
/// them rather than one.
const SHAPES: &[&[&str]] = &[&[], &["thing"], &["reach", "gage"], &["a", "b", "c"]];

#[test]
fn the_shapes_cover_more_than_the_default() {
    assert!(
        SHAPES.len() >= 3,
        "one shape is the default, and a generator wrong for every other class count would \
         pass every test in this file"
    );
    assert!(
        SHAPES.iter().any(|s| s.len() == 1),
        "the single-class ring is the one case that is not a cycle over distinct classes"
    );
}

/// Slugs that YAML, or a label made from one, reads as something other than text (#2849).
const YAML_WORDS: &[&str] = &["null", "true", "123", "1e3", "no", "2026-01-01"];

/// Each is a class name `init` accepts, so each has to reach the file as that text. Paired with
/// an ordinary class, so the word is written as a `class`, an edge `target` and a `label`.
#[test]
fn a_class_name_yaml_reads_as_something_else_passes_the_gates() {
    for word in YAML_WORDS {
        let d = initialised(&[word, "other"]);
        for gate in ["graph-check", "lint"] {
            let r = run(d.path(), &[gate]);
            assert_eq!(
                r.code, 0,
                "{gate} failed over `init --class {word}`\nstdout: {}\nstderr: {}",
                r.stdout, r.stderr
            );
            assert!(
                gate != "lint" || r.stdout.contains("0 finding(s)"),
                "lint reported findings over `init --class {word}`:\n{}",
                r.stdout
            );
        }
        // An ordinary name stays bare, so the quoting is only where it is needed.
        let other = std::fs::read_to_string(d.path().join(".yidam/corpus/other.ont.yml")).unwrap();
        assert!(other.contains("\nclass: other\nlabel: Other\n"), "{other}");
    }
}

/// The first command the generated `Next steps:` block names.
#[test]
fn graph_check_passes_over_what_init_wrote() {
    for classes in SHAPES {
        let d = initialised(classes);
        let r = run(d.path(), &["graph-check"]);
        assert_eq!(
            r.code,
            0,
            "graph-check failed over `init --class {}`\nstdout: {}\nstderr: {}",
            classes.join(" --class "),
            r.stdout,
            r.stderr
        );
    }
}

/// The second. Clean, not merely non-erroring: a corpus that greets its author with
/// warnings about the file the tool just wrote teaches them that findings are noise.
#[test]
fn lint_is_clean_over_what_init_wrote() {
    for classes in SHAPES {
        let d = initialised(classes);
        let r = run(d.path(), &["lint"]);
        assert_eq!(
            r.code,
            0,
            "lint failed over `init --class {}`\nstdout: {}\nstderr: {}",
            classes.join(" --class "),
            r.stdout,
            r.stderr
        );
        assert!(
            r.stdout.contains("0 finding(s)"),
            "lint reported findings against the tree `init` wrote — a first corpus that \
             arrives with warnings teaches that warnings are the normal state:\n{}",
            r.stdout
        );
    }
}

/// A skill added to that tree without a `status:` is reported, and the gate still passes (#1182).
///
/// `skill-status-unstated` is Info, because every skill written before #1063 is in its
/// population. Held here through the binary rather than only in the check's unit tests: the
/// reading of `.yidam/skills/` is `lint`'s own, and a check whose input never reaches it passes
/// its unit tests and reports nothing.
#[test]
fn a_skill_that_does_not_say_whether_it_is_built_is_reported_not_gated() {
    let d = initialised(&[]);
    let skills = d.path().join(".yidam/skills");
    std::fs::create_dir_all(&skills).unwrap();
    std::fs::write(skills.join("unstated.md"), "---\nname: unstated\n---\n").unwrap();
    std::fs::write(
        skills.join("stub.md"),
        "---\nname: stub\nstatus: stub\n---\n",
    )
    .unwrap();
    std::fs::write(skills.join("README.md"), "# skills\n").unwrap();

    let r = run(d.path(), &["lint"]);
    assert_eq!(
        r.code, 0,
        "an Info finding gated\n{}\n{}",
        r.stdout, r.stderr
    );
    assert!(
        r.stdout.contains("INFO [skill-status-unstated]")
            && r.stdout.contains(".yidam/skills/unstated.md")
            && !r.stdout.contains(".yidam/skills/stub.md")
            && !r.stdout.contains(".yidam/skills/README.md"),
        "{}",
        r.stdout
    );
}

/// #1035's second requirement: the first run of this report must not be empty.
///
/// It is a weak assertion on its own and is kept for what it is — the report the issue
/// names, run over the tree, exiting 0 with a row per node. It does **not** establish that
/// either tag `init` writes is load-bearing: the nodes carry the standing twice, once as
/// `[open]` in prose and once as a bare `claim_tag: open`, and `has_open_claim` is a
/// disjunction over both. Deleting either one alone leaves this passing.
///
/// [`the_open_tally_counts_both_forms_the_nodes_teach`] is the test that holds them.
#[test]
fn open_questions_answers_with_every_node_init_wrote() {
    for classes in SHAPES {
        let d = initialised(classes);
        let r = run(d.path(), &["open-questions"]);
        assert_eq!(r.code, 0, "stderr: {}", r.stderr);

        let listed = r.stdout.lines().filter(|l| l.starts_with("- [")).count();
        // One node per class, and never fewer than two: a single class gets a second
        // instance rather than a node linking to itself.
        let expected = std::cmp::max(classes.len(), 2);
        assert_eq!(
            listed,
            expected,
            "`open-questions` listed {listed} of {expected} node(s) after \
             `init --class {}`. Every node `init` writes carries an `[open]` claim, and a \
             first report that answers with nothing is a report a reader concludes is \
             broken.\n{}",
            classes.join(" --class "),
            r.stdout
        );
    }
}

/// `status` reads the same tree through a third path — the claim tally rather than the
/// question list — and it is what the README block of a derived corpus is built from.
#[test]
fn status_counts_the_nodes_and_the_open_claims() {
    for classes in SHAPES {
        let d = initialised(classes);
        let n = std::cmp::max(classes.len(), 2);
        let r = run(d.path(), &["status"]);
        assert_eq!(r.code, 0, "stderr: {}", r.stderr);
        assert!(
            r.stdout.contains(&format!("**{n} nodes**")) && r.stdout.contains(&format!("{n} open")),
            "status does not see the {n} nodes as open: {}",
            r.stdout
        );
    }
}

/// **The tally is exactly two open claims per node, and that is the assertion.**
///
/// Every node `init` writes states its standing twice: `[open]` at the end of the prose,
/// and a bare `claim_tag: open` under `properties:`. That is deliberate — the file is the
/// only worked example most readers will meet, and the two forms are not
/// interchangeable — but it makes every *weaker* check on this file a disjunction.
/// `open-questions` is satisfied by either; so is `status`'s `N open`; so is any assertion
/// that some claim was counted. Each of the three mutations below survived the rest of
/// this file:
///
/// - `type: claim` → `type: text` on the class, which stops the bare value being read
/// - the `[open]` deleted from the description, which stops the prose scan seeing one
/// - `claim_tag: open` → `claim_tag: verified`, caught only because it then trips `lint`
///
/// Two claims per node is the one statement that fails on all three, because it is the
/// only one that says *both* forms were counted rather than at least one. Measured, not
/// assumed: `count_in_node` adds the prose scan to the structural read and subtracts what
/// both saw, and a bare value is not bracketed, so the two do not collapse.
///
/// If a future `init` deliberately stops writing one of the forms, this test should be
/// changed to `1` in the same commit — not deleted. The number is the contract.
#[test]
fn the_open_tally_counts_both_forms_the_nodes_teach() {
    for classes in SHAPES {
        let d = initialised(classes);
        let n = std::cmp::max(classes.len(), 2);
        let r = run(d.path(), &["status"]);
        assert_eq!(r.code, 0, "stderr: {}", r.stderr);
        let want = format!("claims 0v / 0i / {}o", 2 * n);
        assert!(
            r.stdout.contains(&want),
            "expected `{want}` after `init --class {}` — {n} node(s), each tagged once in \
             prose and once as a typed property. A tally of {n} means one of the two forms \
             is no longer being read, and the example file is teaching a spelling the tool \
             ignores.\n{}",
            classes.join(" --class "),
            r.stdout
        );
    }
}

/// The catalog directory exists and is tracked, which is why it holds a file at all: git
/// stores no empty directory, so a corpus whose `.yidam/catalog/` was created empty arrives
/// at the other end of a clone without it.
#[test]
fn the_catalog_directory_survives_a_commit() {
    let d = initialised(&[]);
    common::git::git(d.path(), &["add", "-A"]);
    common::git::git_at(
        d.path(),
        &["commit", "-qm", "genesis: the example domain"],
        common::git::FIXTURE_DATE,
    );

    let tracked = common::git::out(d.path(), &["ls-files", ".yidam/catalog"]);
    assert!(
        !tracked.trim().is_empty(),
        "`.yidam/catalog/` tracks no file, so it does not survive a clone"
    );
}

/// `init` does not commit, and that is a decision rather than an omission: the first
/// commit's subject is a `genesis:` naming the domain, `export` and `bundle` read the domain
/// off it, and only the person knows what it is.
#[test]
fn init_leaves_the_genesis_commit_to_the_person() {
    let d = initialised(&[]);
    let count = common::git::out(d.path(), &["rev-list", "--count", "--all"]);
    assert_eq!(
        count, "0",
        "`init` committed. The first commit names the domain in its `genesis:` subject, \
         and a command that has never seen the domain cannot write that subject."
    );
}

/// Running it twice is the mistake somebody makes on their second day, and the answer has to
/// be a refusal rather than an overwrite: the second run's placeholders would replace a
/// class the person had spent the afternoon writing.
#[test]
fn a_second_run_refuses_rather_than_overwriting_the_first() {
    let d = initialised(&["reach", "gage"]);
    let edited = d.path().join(".yidam/corpus/reach.ont.yml");
    let before = std::fs::read_to_string(&edited).unwrap();
    let mine = before.replace("Rewrite this sentence.", "A length of river between two");
    assert_ne!(
        mine, before,
        "the placeholder sentence moved; fix this fixture"
    );
    std::fs::write(&edited, &mine).unwrap();

    let r = run(d.path(), &["init"]);
    assert_ne!(r.code, 0, "the second run succeeded: {}", r.stdout);
    assert_eq!(
        std::fs::read_to_string(&edited).unwrap(),
        mine,
        "the second run overwrote an edited class file"
    );
}

/// The `Next steps:` block is the only instruction most readers will see, so the commands it
/// names have to be ones the binary has. It is prose in a `println!` and nothing else checks
/// it — and it is the surface most likely to name a command by the name it had last quarter.
#[test]
fn the_next_steps_name_commands_the_binary_has() {
    let d = empty_repo();
    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);

    let commands = common::commands_from_help();

    // Discovered from the block rather than listed here, so a command added to it is
    // covered the day it is added.
    let words: Vec<&str> = r.stdout.split_whitespace().collect();
    let named: Vec<String> = words
        .windows(2)
        .filter(|w| w[0] == "yidam" || w[0] == "`yidam")
        .map(|w| w[1].trim_end_matches(['&', ';', '`', '.', ',']).to_string())
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .collect();

    for name in &named {
        assert!(
            commands.contains(name),
            "`init` tells the reader to run `yidam {name}`, which `--help-all` does not \
             list:\n{}",
            r.stdout
        );
    }

    // The floor, asserted per command rather than as a count: a scanner blind to the whole
    // block clears `named.len() >= 3` the moment anything else in stdout happens to read
    // as an instruction.
    for expected in ["graph-check", "lint", "schema"] {
        assert!(
            named.iter().any(|n| n == expected),
            "the next-steps block no longer names `yidam {expected}`, or the scanner \
             stopped seeing it. Found {named:?} in:\n{}",
            r.stdout
        );
    }
}

/// `AGENTS.md` is what an agent opened in this repository reads first, and nothing was
/// vendored here — so every command it names has to be one the binary has (#2280). Scanned
/// the way the next-steps block is.
#[test]
fn the_agents_file_names_commands_the_binary_has() {
    let d = initialised(&[]);
    let text = std::fs::read_to_string(d.path().join("AGENTS.md"))
        .expect("`init` wrote no AGENTS.md into a repository that had none");

    let commands = common::commands_from_help();
    let words: Vec<&str> = text.split_whitespace().collect();
    let named: Vec<String> = words
        .windows(2)
        .filter(|w| w[0] == "yidam" || w[0] == "`yidam")
        .map(|w| w[1].trim_end_matches(['&', ';', '`', '.', ',']).to_string())
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .collect();
    for name in &named {
        assert!(
            commands.contains(name),
            "AGENTS.md tells the agent to run `yidam {name}`, which `--help-all` does not \
             list:\n{text}"
        );
    }
    for expected in ["graph-check", "lint", "vocabulary", "doctor"] {
        assert!(
            named.iter().any(|n| n == expected),
            "AGENTS.md no longer names `yidam {expected}`. Found {named:?} in:\n{text}"
        );
    }
}

/// A project's own `AGENTS.md` is the one its agents already read. `init` leaves it as it
/// was and prints the section to add, rather than writing over it (#2280).
#[test]
fn an_existing_agents_file_is_left_alone_and_the_section_printed() {
    let d = empty_repo();
    let ours = "# Our agents\n\nDo the thing.\n";
    std::fs::write(d.path().join("AGENTS.md"), ours).unwrap();
    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert_eq!(
        std::fs::read_to_string(d.path().join("AGENTS.md")).unwrap(),
        ours,
        "`init` changed the project's own AGENTS.md"
    );
    assert!(
        r.stdout.contains("yidam graph-check && yidam lint")
            && r.stdout.contains("yidam vocabulary"),
        "`init` left AGENTS.md alone and did not print the section to add:\n{}",
        r.stdout
    );
}

/// Every `doctor` remedy in a repository `init` wrote names something that is there (#2280).
///
/// The repository vendored nothing and has no `mise.toml`, so a remedy pointing into
/// `.yidam/.vendor/` or at a `mise run` task sends the reader nowhere. A path-shaped token is
/// one with a `/` or a file extension this repository uses, and a URL is not one.
#[test]
fn no_doctor_remedy_names_a_path_the_repository_lacks() {
    let d = initialised(&[]);
    common::git::git(d.path(), &["add", "-A"]);
    common::git::git_at(
        d.path(),
        &["commit", "-qm", "genesis: the example domain"],
        common::git::FIXTURE_DATE,
    );

    let r = run(d.path(), &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&r.stdout)
        .unwrap_or_else(|e| panic!("doctor --format json: {e}\n{}", r.stdout));
    let checks = report["checks"].as_array().expect("checks");
    assert!(!checks.is_empty());

    let mut absent = Vec::new();
    for check in checks {
        let Some(remedy) = check["remedy"].as_str() else {
            continue;
        };
        let id = check["id"].as_str().unwrap_or_default();
        if remedy.contains("mise run") {
            absent.push(format!(
                "{id}: `{remedy}` names a mise task; there is no mise.toml"
            ));
        }
        for token in remedy.split_whitespace() {
            let token = token.trim_matches(|c: char| "`'\"(),;:".contains(c));
            let token = token.trim_end_matches('.');
            if token.contains("://") || token.starts_with('<') {
                continue;
            }
            let path_shaped = token.contains('/')
                || [".md", ".yml", ".yaml", ".toml"]
                    .iter()
                    .any(|ext| token.ends_with(ext));
            if path_shaped && !d.path().join(token).exists() {
                absent.push(format!("{id}: `{remedy}` names `{token}`, which is absent"));
            }
        }
    }
    assert!(
        absent.is_empty(),
        "doctor remedies in an `init`ed repository name what it does not have:\n  {}",
        absent.join("\n  ")
    );
}

/// Before the first commit, `doctor`'s remedy is the commit line `init` printed (#2275).
///
/// A reader who started with `init` has run no bootstrap and has no step 8, so the row names
/// the command rather than a step in a skill. Compared against `init`'s own output, so the
/// two cannot drift apart.
#[test]
fn doctor_before_the_genesis_commit_gives_the_line_init_printed() {
    let d = empty_repo();
    let init = run(d.path(), &["init"]);
    assert_eq!(init.code, 0, "stderr: {}", init.stderr);
    let printed = init
        .stdout
        .lines()
        .find_map(|l| l.trim().strip_prefix("4. "))
        .unwrap_or_else(|| panic!("`init` printed no step 4:\n{}", init.stdout));
    assert!(
        printed.contains("git commit"),
        "step 4 is not a commit: {printed}"
    );

    let r = run(d.path(), &["doctor", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&r.stdout)
        .unwrap_or_else(|e| panic!("doctor --format json: {e}\n{}", r.stdout));
    let repository = report["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|c| c["id"] == "repository")
        .unwrap_or_else(|| panic!("no repository check in:\n{}", r.stdout));
    assert!(
        repository["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("never committed"),
        "not the state under test: {repository}"
    );
    assert_eq!(
        repository["remedy"].as_str(),
        Some(printed),
        "doctor's remedy is not the commit line `init` printed"
    );
}

/// #2869: under an exclude rule that covers one of an example's files, `git add` failed after
/// every file was written, and left some staged in a directory a second run refused.
#[test]
fn an_example_a_rule_ignores_is_refused_before_anything_is_written() {
    let d = empty_repo();
    let rules = tempfile::tempdir().unwrap();
    let excludes = rules.path().join("excl");
    std::fs::write(&excludes, "README.md\n").unwrap();
    let excludes = excludes.to_str().unwrap();
    common::git::git(d.path(), &["config", "core.excludesFile", excludes]);

    let r = run(d.path(), &["init", "--example", "rulebook"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stderr.contains("git ignores") && r.stderr.contains("by `README.md` at"),
        "the refusal does not name the rule:\n{}",
        r.stderr
    );
    let status = common::git::out(d.path(), &["status", "--porcelain", "--ignored"]);
    assert_eq!(status, "", "the refused run left something behind");

    // The remedy the refusal prints for a global rule, after which the same directory works.
    assert!(r.stderr.contains("git config core.excludesFile /dev/null"));
    common::git::git(d.path(), &["config", "core.excludesFile", "/dev/null"]);
    let r = run(d.path(), &["init", "--example", "rulebook"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// #3027: `init` leaves the commit to the person, and `git add -A` leaves an ignored file out
/// without a word, so a clone of the genesis commit held no corpus.
#[test]
fn a_corpus_a_rule_ignores_is_refused_before_anything_is_written() {
    let d = empty_repo();
    let rules = tempfile::tempdir().unwrap();
    let excludes = rules.path().join("excl");
    std::fs::write(&excludes, "*.yml\n").unwrap();
    let excludes = excludes.to_str().unwrap();
    common::git::git(d.path(), &["config", "core.excludesFile", excludes]);

    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("git ignores 4 file(s) `init` writes")
            && r.stderr
                .contains(".yidam/corpus/concept.ont.yml  by `*.yml` at"),
        "the refusal does not name the files and the rule:\n{}",
        r.stderr
    );
    assert!(!d.path().join(".yidam").exists(), "something was written");
    assert!(!d.path().join("AGENTS.md").exists());

    // The remedy the refusal prints for a global rule, after which the same directory works.
    assert!(r.stderr.contains("git config core.excludesFile /dev/null"));
    common::git::git(d.path(), &["config", "core.excludesFile", "/dev/null"]);
    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// Only a file `init` would write is asked about: a project's own `AGENTS.md` is left alone,
/// so a rule covering that name takes nothing out of the commit `init` asks for.
#[test]
fn a_rule_over_a_file_init_leaves_alone_is_not_refused() {
    let d = empty_repo();
    std::fs::write(d.path().join("AGENTS.md"), "# Ours\n").unwrap();
    std::fs::write(d.path().join(".git/info/exclude"), "AGENTS.md\n").unwrap();
    let r = run(d.path(), &["init"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}
