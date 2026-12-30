//! A git call that failed is not an empty answer, through the real binary (#3138).
//!
//! Each command here reads history or refs, and each used to print what it prints for a
//! repository that holds none: no branch in flight, no article sealed, no commit in the range.
//! One corpus carries something for each of them to find. Git is then made to fail, either by
//! refusing the whole repository, as it does to a container whose user does not own the
//! checkout, or by losing the one object a reader needs.

use crate::common;

use std::path::Path;

use common::git::{git, git_at, out, FIXTURE_DATE};
use common::Run;

/// Git refuses every command in the repository: `detected dubious ownership`.
const REFUSED: &[(&str, &str)] = &[("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")];
const ANSWERS: &[(&str, &str)] = &[];

fn write(root: &Path, rel: &str, text: &str) {
    let at = root.join(rel);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn commit(root: &Path, subject: &str) {
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "--allow-empty", "-m", subject],
        FIXTURE_DATE,
    );
}

/// Delete the loose object `rev` names.
fn lose(root: &Path, rev: &str) {
    let oid = out(root, &["rev-parse", "--verify", rev]);
    let object = format!(".git/objects/{}/{}", &oid[..2], &oid[2..]);
    std::fs::remove_file(root.join(object)).unwrap();
}

/// A corpus with something under every reader: an article the genesis commit seals, a source
/// dated only by its commit, a pinned read, a declared table, a commit named in prose, a verb
/// outside the vocabulary, a seat, and a phase in flight.
fn corpus() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    common::git::init(root, "t@example.invalid", "T");
    let node = |label: &str, rest: &str| {
        format!("class: concept\nlabel: {label}\ndescription: {label}.\n{rest}")
    };
    let entry = |name: &str, rest: &str| {
        format!("---\nname: {name}\ndescription: D.\nobtained: true\n{rest}---\n\n# {name}\n")
    };
    write(root, ".yidam/corpus/concept.ont.yml", "class: concept\n");
    let link = "links:\n  - target: b.yml\n    relationship: rests-on\n";
    write(root, ".yidam/corpus/concept/a.yml", &node("A", link));
    let read = "notes: Read at 0123abc4567.\n";
    write(root, ".yidam/corpus/concept/b.yml", &node("B", read));
    write(
        root,
        ".yidam/config.toml",
        "[due]\nphases_after = 1\nontology_after = 1\n",
    );
    write(root, ".yidam/constitution/an-article.md", "# An article\n");
    write(root, "data/r.tsv", "reading\tgage\nR1\tx\n");
    let columns =
        "columns:\n  - { name: reading, type: string }\n  - { name: gage, type: string }\n\
                   key: reading\n";
    let table =
        format!("type: dataset\nlocation:\n  - kind: file\n    value: data/r.tsv\n{columns}");
    write(
        root,
        ".yidam/catalog/readings.md",
        &entry("readings", &table),
    );
    write(
        root,
        ".yidam/catalog/aged.md",
        &entry("aged", "type: paper\nttl_days: 1\n"),
    );
    write(root, "src/lib.rs", "pub struct Thing;\n");
    write(root, ".yidam/decisions/one.yml", "id: one\ntitle: One\n");
    write(
        root,
        ".yidam/sangha/electors.md",
        "| Name | Branch | Role | Kind | Model | Version | Config |\n\
         |---|---|---|---|---|---|---|\n\
         | `auditor` | `ma/auditor` | Audits. | agent | `m` | `1` | `c0ffee0` |\n",
    );
    commit(root, "genesis: a corpus");
    let pin = out(root, &["rev-parse", "HEAD"]);
    let pinned = format!(
        "type: code\nlocation:\n  - kind: file\n    value: src/lib.rs\n    commit: {pin}\n"
    );
    write(root, ".yidam/catalog/pinned.md", &entry("pinned", &pinned));
    commit(root, "extract: a pinned read");
    git(root, &["branch", "ma/auditor"]);
    git(root, &["switch", "-q", "-c", "phase/one"]);
    write(root, "out.txt", "x\n");
    commit(root, "extract: an output");
    git(root, &["switch", "-q", "main"]);
    commit(root, "blorp: a verb nothing declares");
    dir
}

fn yidam(root: &Path, env: &[(&str, &str)], args: &[&str]) -> Run {
    let mut cmd = common::yidam();
    cmd.current_dir(root).args(args);
    cmd.envs(env.iter().copied());
    Run::of(&mut cmd)
}

/// Every finding of one check, as `severity node: detail`.
fn findings(run: &Run, id: &str) -> Vec<String> {
    let report = run.json();
    let checks = report["checks"].as_array().unwrap();
    let check = checks.iter().find(|c| c["id"] == id);
    let check = check.unwrap_or_else(|| panic!("no check `{id}`"));
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let found = check["violations"].as_array().unwrap();
    found
        .iter()
        .map(|v| {
            let severity = match v.get("severity").filter(|s| !s.is_null()) {
                Some(own) => text(own),
                None => text(&check["severity"]),
            };
            format!("{severity} {}: {}", text(&v["node"]), text(&v["detail"]))
        })
        .collect()
}

fn lint(root: &Path, env: &[(&str, &str)]) -> Run {
    yidam(root, env, &["lint", "--commits", "--format", "json"])
}

/// One finding of `id` says git was not asked and names the call.
#[track_caller]
fn says(run: &Run, id: &str, starts: &str, call: &str) {
    let found = findings(run, id);
    let named = format!("`git {call}` failed: ");
    assert!(
        found.iter().any(|f| f.starts_with(starts)
            && f.contains("git could not be asked")
            && f.contains(&named)
            && !f.contains('\n')),
        "{id}, {starts}, {named}: {found:#?}"
    );
}

/// What each check says while git answers, so that a silence below is one the failure made.
#[test]
fn lint_finds_these_while_git_answers() {
    let dir = corpus();
    let run = lint(dir.path(), ANSWERS);
    assert_eq!(findings(&run, "unrecognized-verb").len(), 1);
    assert!(findings(&run, "catalog-expired")[0].contains("aged.md"));
    assert!(findings(&run, "prose-commit-unpinned")[0].contains("0123abc4567"));
    for id in [
        "domain-article-unverifiable",
        "catalog-pin-unchecked",
        "table-declaration-invalid",
    ] {
        assert_eq!(findings(&run, id), Vec::<String>::new(), "{id}");
    }
    assert!(!run.said().contains("git could not"), "{}", run.said());
}

/// Where git refuses the repository, every one of those says so. Before, `lint --commits`
/// found no commit, no expired source and no unpinned commit, and the table and the decision
/// read as if git had answered.
#[test]
fn lint_says_what_a_refused_repository_kept_from_it() {
    let dir = corpus();
    let run = lint(dir.path(), REFUSED);
    says(&run, "unrecognized-verb", "warn HEAD: ", "log");
    let aged = "warn .yidam/catalog/aged.md: ";
    says(&run, "catalog-expired", aged, "log");
    let b = "warn .yidam/corpus/concept/b.yml: ";
    says(&run, "prose-commit-unpinned", b, "cat-file");
    let articles = "warn .yidam/constitution: ";
    says(&run, "domain-article-unverifiable", articles, "rev-parse");
    let pinned = "info .yidam/catalog/pinned.md: ";
    says(&run, "catalog-pin-unchecked", pinned, "cat-file");
    let table = "warn .yidam/catalog/readings.md: ";
    says(&run, "table-declaration-invalid", table, "ls-files");
    let record = "info .yidam/decisions/one.yml: ";
    says(&run, "decision-uncited", record, "ls-files");
}

/// `lint` exits as it did: a check that could not read is reported and does not gate.
#[test]
fn a_repository_git_refuses_does_not_fail_lint_by_itself() {
    let dir = corpus();
    std::fs::remove_file(dir.path().join(".yidam/corpus/concept/a.yml")).unwrap();
    std::fs::remove_file(dir.path().join(".yidam/corpus/concept/b.yml")).unwrap();
    commit(dir.path(), "retract: both nodes");
    lint(dir.path(), ANSWERS).ok();
    lint(dir.path(), REFUSED).ok();
}

/// No repository, and one with no commit: git fails at everything there, and nothing is
/// reported as a failure. Nor is a shallow clone.
#[test]
fn a_directory_with_no_history_and_a_shallow_clone_are_not_failures() {
    let dir = corpus();
    let root = dir.path();
    write(root, "PRACTICE.md", PRACTICE);
    commit(root, "define: a practice document");
    let quiet = |root: &Path, what: &str| {
        for args in [
            &["lint", "--commits"][..],
            &["due"],
            &["cycle"],
            &["phases"],
            &["replay"],
            &["fit"],
            &["sangha"],
            &["doctor"],
            &["status"],
            &["kuten", "check"],
            &["practice"],
        ] {
            let run = yidam(root, ANSWERS, args);
            // A pinned read cannot be compared where there is no repository, and is reported as
            // that, as it always was.
            let said = run.said();
            if let ["kuten" | "practice", ..] = args {
                run.ok();
            }
            let failed = |l: &&str| l.contains("git could not") && !l.contains("pinned.md");
            assert_eq!(said.lines().find(failed), None, "{what}, {args:?}");
        }
    };
    let clone = tempfile::tempdir().unwrap();
    let url = format!("file://{}", root.display());
    git(clone.path(), &["clone", "-q", "--depth", "1", &url, "."]);
    quiet(clone.path(), "a shallow clone");
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    quiet(root, "no repository");
    common::git::init(root, "t@example.invalid", "T");
    quiet(root, "no commit yet");
}

/// A range that names nothing is the caller's mistake, so it is refused as one. It used to be
/// a range with no commit outside the vocabulary.
#[test]
fn a_range_that_names_nothing_is_refused() {
    let dir = corpus();
    for args in [
        &["lint", "--commits", "--range", "nope..HEAD"][..],
        &["lint", "--commits", "--range", "nope"],
    ] {
        let run = yidam(dir.path(), ANSWERS, args);
        run.failed();
        assert!(
            run.stderr.contains("names no commits in this repository"),
            "{}",
            run.stderr
        );
        assert!(!run.stderr.contains("git could not"), "{}", run.stderr);
    }
    // An empty range is a range.
    let run = yidam(
        dir.path(),
        ANSWERS,
        &["lint", "--commits", "--range", "HEAD..HEAD"],
    );
    assert!(!run.stderr.contains("names no commits"), "{}", run.stderr);
}

/// The genesis commit is here and its tree is not. Every article read as one added since.
#[test]
fn a_genesis_tree_git_cannot_read_has_not_sealed_nothing() {
    let dir = corpus();
    let root = dir.path();
    let genesis = out(root, &["rev-list", "--max-parents=0", "HEAD"]);
    lose(root, &format!("{genesis}:.yidam/constitution"));
    let run = lint(root, ANSWERS);
    let articles = "warn .yidam/constitution: ";
    says(&run, "domain-article-unverifiable", articles, "ls-tree");
    assert!(!run.stdout.contains("an-article.md"), "{}", run.stdout);
}

/// `git hash-object` runs the repository's clean filter, and one that fails is a failure.
/// Every sealed article read as deleted.
#[test]
fn an_article_git_cannot_hash_is_not_one_that_was_deleted() {
    let dir = corpus();
    let root = dir.path();
    git(root, &["config", "filter.broken.clean", "false"]);
    git(root, &["config", "filter.broken.required", "true"]);
    write(root, ".git/info/attributes", "*.md filter=broken\n");
    let run = lint(root, ANSWERS);
    let articles = "warn .yidam/constitution: ";
    says(&run, "domain-article-unverifiable", articles, "hash-object");
    let changed = findings(&run, "domain-article-edited");
    assert_eq!(changed, Vec::<String>::new());
}

/// The commit is here and the file it holds is lost: `cat-file` answers `missing`, as it does
/// of a path that was never there.
#[test]
fn a_pinned_file_git_cannot_read_is_not_one_the_commit_never_held() {
    let dir = corpus();
    let root = dir.path();
    lose(root, "HEAD:src/lib.rs");
    let run = lint(root, ANSWERS);
    assert_eq!(
        findings(&run, "catalog-pin-unresolved"),
        Vec::<String>::new()
    );
    let found = findings(&run, "catalog-pin-unchecked");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("git could not be asked for `src/lib.rs`"));
}

/// `replay` and `phases` have nothing else to report, so they fail with git's reason. They
/// used to exit zero and say there was no history and no branch.
#[test]
fn a_command_whose_whole_report_is_git_fails_with_its_reason() {
    let dir = corpus();
    for (args, asked) in [
        (&["replay"][..], "for the corpus's history"),
        (&["phases"], "for the inquiry branches"),
        (&["phases", "--format", "json"], "for the inquiry branches"),
    ] {
        yidam(dir.path(), ANSWERS, args).ok();
        let run = yidam(dir.path(), REFUSED, args);
        assert_eq!(run.code, 2, "{args:?}: {}", run.said());
        let said = format!("git could not be asked {asked}");
        assert!(run.stderr.contains(&said), "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains("dubious ownership"), "{}", run.stderr);
        assert_eq!(run.stdout, "", "{args:?}");
    }
}

/// These have something to say without git, so they say it, and what git kept from them is a
/// warning on stderr. The JSON has no field for it, so there it is the only sign.
#[test]
fn a_command_with_more_to_say_warns_of_what_git_kept_from_it() {
    let dir = corpus();
    for args in [
        &["fit"][..],
        &["fit", "--format", "json"],
        &["sangha"],
        &["sangha", "--format", "json"],
        &["status", "--format", "json"],
        &["cycle", "--format", "json"],
    ] {
        let answered = yidam(dir.path(), ANSWERS, args);
        answered.ok();
        assert!(!answered.stderr.contains("warning: "), "{args:?}");
        let run = yidam(dir.path(), REFUSED, args);
        run.ok();
        assert!(
            run.stderr.contains("warning: ")
                && run.stderr.contains("git could not be asked")
                && run.stderr.contains("dubious ownership"),
            "{args:?}: {}",
            run.stderr
        );
    }
}

/// `fit` asks git two things, and a refusal is said of each.
#[test]
fn fit_warns_of_the_ages_it_could_not_read() {
    let dir = corpus();
    let run = yidam(dir.path(), ANSWERS, &["fit"]);
    assert!(run.stdout.contains("since 2026-01-01"), "{}", run.stdout);
    let run = yidam(dir.path(), REFUSED, &["fit"]);
    let said = "git could not be asked how long each relationship has been undeclared";
    assert!(run.stderr.contains(said), "{}", run.stderr);
}

/// The phase is overdue. Unread, the clock said nothing was in flight.
#[test]
fn due_and_cycle_do_not_say_nothing_is_in_flight() {
    let dir = corpus();
    let line = |run: &Run, clock: &str| {
        let found = run.stdout.lines().find(|l| l.contains(clock));
        found.unwrap_or_default().to_string()
    };
    let due = yidam(dir.path(), ANSWERS, &["due"]);
    assert!(line(&due, " phases ").contains("1 of 1 in flight past 1 day"));
    let due = yidam(dir.path(), REFUSED, &["due"]);
    for clock in [" phases ", " ontology "] {
        let said = line(&due, clock);
        assert!(said.trim_start().starts_with('?'), "{said}");
        assert!(said.contains("git could not be asked"), "{said}");
    }

    let cycle = yidam(dir.path(), REFUSED, &["cycle"]);
    cycle.ok();
    assert!(!cycle.stdout.contains("nothing in flight"));
    let at = cycle.stdout.split("\nin flight\n").nth(1).unwrap();
    assert!(
        at.starts_with("  not read — git could not be asked"),
        "{at}"
    );
}

/// A round recorded while the branches were unread is compared with what the last round saw,
/// so the phase has not left.
#[test]
fn a_round_that_did_not_read_the_branches_does_not_say_one_was_settled() {
    let dir = corpus();
    let root = dir.path();
    yidam(root, ANSWERS, &["cycle", "--record"]).ok();
    // The listing alone fails, so the round still knows its branch and its commit.
    write(root, ".git/refs/heads/phase/two", "not a commit\n");
    let run = yidam(root, ANSWERS, &["cycle", "--since-last", "--record"]);
    run.ok();
    let still = "in flight\n  not read — git could not be asked";
    assert!(run.stdout.contains(still), "{}", run.stdout);
    assert!(run.stdout.contains("  nothing moved\n"), "{}", run.stdout);
    std::fs::remove_file(root.join(".git/refs/heads/phase/two")).unwrap();
    let run = yidam(root, ANSWERS, &["cycle", "--since-last"]);
    assert!(run.stdout.contains("  nothing moved\n"), "{}", run.stdout);
}

/// Git leaves a ref it cannot read out of the listing and exits zero. Where that is an inquiry
/// branch, the listing is not whole.
#[test]
fn a_broken_inquiry_branch_is_not_one_that_was_never_there() {
    let dir = corpus();
    let root = dir.path();
    write(root, ".git/refs/heads/topic", "not a commit\n");
    yidam(root, ANSWERS, &["phases"]).ok();
    write(root, ".git/refs/heads/phase/two", "not a commit\n");
    let run = yidam(root, ANSWERS, &["phases"]);
    assert_eq!(run.code, 2, "{}", run.said());
    assert!(
        run.stderr.contains("refs/heads/phase/two"),
        "{}",
        run.stderr
    );
}

/// Git's own commands cannot delete such a ref, so each command that reports one names the file
/// to delete, and what to do about the branch it held.
#[test]
fn a_broken_inquiry_branch_is_reported_with_the_file_to_delete() {
    for (name, about) in [
        ("refs/remotes/origin/phase/two", "git fetch"),
        (
            "refs/heads/phase/two",
            "reflog: the last line of `logs/refs/heads/phase/two`",
        ),
    ] {
        let dir = corpus();
        let root = dir.path();
        git(
            root,
            &["remote", "add", "origin", "https://example.invalid/r"],
        );
        write(root, &format!(".git/{name}"), "");
        for args in [
            &["phases"][..],
            &["due"],
            &["cycle"],
            &["sangha"],
            &["doctor"],
            &["lint"],
            &["status", "--format", "json"],
            &["dispatch", "why", "--seat", "auditor"],
        ] {
            let said = yidam(root, ANSWERS, args).said();
            for part in [
                &format!("delete the file `{name}`"),
                "--git-common-dir",
                about,
            ] {
                assert!(said.contains(part), "{args:?}, {part}: {said}");
            }
            // A finding goes into the baseline, so no path that differs by machine.
            let line = said.lines().find(|l| l.contains("delete the file"));
            let here = root.file_name().unwrap().to_str().unwrap();
            assert!(!line.unwrap().contains(here), "{said}");
        }
        // The advice works.
        std::fs::remove_file(root.join(".git").join(name)).unwrap();
        yidam(root, ANSWERS, &["phases"]).ok();
    }
}

/// Governance counts resolutions and commits. Unread, it said it was too early to tell.
#[test]
fn doctor_says_it_could_not_ask_about_the_sangha() {
    let dir = corpus();
    let row = |env| {
        let run = yidam(dir.path(), env, &["doctor"]);
        let line = run.stdout.lines().find(|l| l.contains(" governance "));
        line.unwrap().to_string()
    };
    assert!(row(ANSWERS).contains("too early to tell"));
    let said = row(REFUSED);
    assert!(said.trim_start().starts_with("warn"), "{said}");
    assert!(said.contains("git could not be asked"), "{said}");
}

/// The seat has a branch. Unread, `dispatch` told the person it did not.
#[test]
fn dispatch_does_not_say_a_seat_has_no_branch() {
    let dir = corpus();
    let args = ["dispatch", "why", "--seat", "auditor"];
    let run = yidam(dir.path(), REFUSED, &args);
    run.failed();
    assert!(!run.stdout.contains("this one has no branch"));
    assert!(
        run.stdout
            .contains("git could not be asked for `ma/auditor`"),
        "{}",
        run.stdout
    );
}

/// `main` is there. Unread, `check-diff` said that neither it nor `master` existed.
#[test]
fn check_diff_does_not_say_there_is_no_baseline() {
    let dir = corpus();
    git(dir.path(), &["switch", "-q", "phase/one"]);
    let run = yidam(dir.path(), REFUSED, &["check-diff"]);
    run.failed();
    assert!(run.stderr.contains("dubious ownership"), "{}", run.stderr);
    assert!(!run.stderr.contains("neither branch exists"));
}

/// Who wrote a class is read from every revision of its file. One lost, and a later commit was
/// named as the writer of what it did not write.
#[test]
fn graph_gives_no_review_where_a_revision_of_the_class_is_lost() {
    let dir = corpus();
    let root = dir.path();
    let class = ".yidam/corpus/concept.ont.yml";
    write(root, class, "class: concept\nlabel: Concept\n");
    commit(root, "define: a label");
    write(
        root,
        class,
        "class: concept\nlabel: Concept\ndescription: C.\n",
    );
    commit(root, "define: a description");
    let args = ["graph", "--format", "json"];
    let reviewed = |run: &Run| run.stdout.contains("\"unattested\"");
    let run = yidam(root, ANSWERS, &args);
    assert!(reviewed(run.ok()), "{}", run.stdout);
    lose(root, &format!("HEAD~:{class}"));
    let run = yidam(root, ANSWERS, &args);
    assert!(!reviewed(run.ok()), "{}", run.stdout);
    let said = "warning: git could not be asked who wrote the ontology";
    assert!(run.stderr.contains(said), "{}", run.stderr);
}

/// A phase whose record names no baseline settles onto `main` only where there is no position
/// to choose between. One position git could not list is not none.
#[test]
fn phase_settle_does_not_choose_main_while_a_position_is_unread() {
    let dir = corpus();
    let root = dir.path();
    git(root, &["branch", "-q", "-D", "ma/auditor"]);
    git(root, &["switch", "-q", "-c", "topic"]);
    yidam(root, ANSWERS, &["phase", "start", "p", "--type", "Reading"]).ok();
    git(root, &["switch", "-q", "phase/p"]);
    write(root, "read.txt", "x\n");
    commit(root, "extract: a reading");
    let settle = ["phase", "settle"];
    let run = yidam(root, ANSWERS, &settle);
    assert!(run.said().contains("main"), "{}", run.said());
    write(root, ".git/refs/heads/ma/two", "not a commit\n");
    let run = yidam(root, ANSWERS, &settle);
    run.failed();
    let said = "git could not be asked which `ma/*` branches there are";
    assert!(run.stderr.contains(said), "{}", run.said());
}

/// The class file is here and an older commit's tree is not, so the corpus cannot be replayed.
/// The member kept a series that began after the hole, and nothing said so.
#[test]
fn cohort_says_a_member_whose_corpus_was_not_replayed_has_no_series() {
    let dir = corpus();
    let root = dir.path();
    write(
        root,
        ".yidam/corpus/concept/c.yml",
        "class: concept\nlabel: C\n",
    );
    commit(root, "establish: a third node");
    lose(root, "HEAD:.yidam/corpus/concept/c.yml");
    let at = root.display().to_string();
    let run = yidam(root, ANSWERS, &["cohort", &at, "--format", "json"]);
    run.ok();
    assert!(
        run.stdout.contains("its corpus was not replayed"),
        "{}",
        run.said()
    );
}

const PRACTICE: &str = "# Practice\n\n<!-- REGEN: yidam practice\n-->\n<!-- /REGEN -->\n";

/// `kuten check` and `practice` measure the history, so they fail where git did not give it.
/// They used to exit zero, having measured no commits.
#[test]
fn a_command_that_measures_the_history_fails_with_its_reason() {
    let dir = corpus();
    write(dir.path(), "PRACTICE.md", PRACTICE);
    for (args, asked) in [
        (&["kuten", "check"][..], "for this repository's commits"),
        (
            &["kuten", "check", "--format", "json"],
            "for this repository's commits",
        ),
        (&["practice"], "for the history PRACTICE.md reads"),
    ] {
        yidam(dir.path(), ANSWERS, args).ok();
        let run = yidam(dir.path(), REFUSED, args);
        assert_eq!(run.code, 2, "{args:?}: {}", run.said());
        let said = format!("git could not be asked {asked}");
        assert!(run.stderr.contains(&said), "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains("dubious ownership"), "{}", run.stderr);
        assert_eq!(run.stdout, "", "{args:?}");
    }
}

/// Both ends of the range are here and a commit between them is not whole. The range read as
/// one with no commits, and the practice table as a history nobody had written.
#[test]
fn a_commit_git_cannot_read_is_not_one_nobody_made() {
    let dir = corpus();
    let root = dir.path();
    write(root, "PRACTICE.md", PRACTICE);
    let from = out(root, &["rev-parse", "HEAD"]);
    for n in ["one", "two"] {
        write(root, "count.txt", n);
        commit(root, &format!("extract: {n}"));
    }
    let range = format!("{from}..HEAD");
    let score = ["score", &range];
    let run = yidam(root, ANSWERS, &score);
    assert!(run.ok().stdout.contains("2 commit(s)"), "{}", run.stdout);
    yidam(root, ANSWERS, &["regen", "practice"]).ok();
    let written = std::fs::read_to_string(root.join("PRACTICE.md")).unwrap();
    assert!(written.contains("Read through commit "), "{written}");

    lose(root, "HEAD~^{tree}");
    for (args, asked) in [
        (&score[..], format!("for the commits in `{range}`")),
        (&["kuten", "check"], "for this repository's commits".into()),
        (&["practice"], "for the history PRACTICE.md reads".into()),
        (
            &["regen", "practice"],
            "for the history PRACTICE.md reads".into(),
        ),
    ] {
        let run = yidam(root, ANSWERS, args);
        assert_eq!(run.code, 2, "{args:?}: {}", run.said());
        let said = format!("git could not be asked {asked}");
        for part in [&*said, "`git log` failed: fatal: "] {
            assert!(run.stderr.contains(part), "{args:?}: {}", run.stderr);
        }
        // `regen` names a generator before it runs it.
        let begun = if args[0] == "regen" {
            "── practice\n"
        } else {
            ""
        };
        assert_eq!(run.stdout, begun, "{args:?}");
    }
    let after = std::fs::read_to_string(root.join("PRACTICE.md")).unwrap();
    assert_eq!(after, written);
}

/// The ref file of the branch that is checked out. `rev-parse --quiet` answers for it as it does
/// for a branch with no commit yet, so the history read as one that had not begun.
#[test]
fn a_broken_checked_out_branch_is_not_one_with_no_commit() {
    let dir = corpus();
    let root = dir.path();
    write(root, "PRACTICE.md", PRACTICE);
    let tip = out(root, &["rev-parse", "HEAD"]);
    let commands = [&["kuten", "check"][..], &["practice"], &["replay"]];
    // A stale remote-tracking branch and a broken branch that is not checked out change nothing.
    git(root, &["update-ref", "refs/remotes/origin/gone", &tip]);
    write(root, ".git/refs/heads/topic", "not a commit\n");
    for args in commands {
        yidam(root, ANSWERS, args).ok();
    }
    for held in ["", "not a commit\n"] {
        write(root, ".git/refs/heads/main", held);
        for args in commands {
            let run = yidam(root, ANSWERS, args);
            assert_eq!(run.code, 2, "{args:?}: {}", run.said());
            for part in [
                "git could not be asked for ",
                "ignoring broken ref refs/heads/main. ",
                "reflog: the last line of `logs/refs/heads/main`",
                "delete the file `refs/heads/main`",
                "--git-common-dir",
                "`git update-ref refs/heads/main <commit>`",
            ] {
                assert!(
                    run.stderr.contains(part),
                    "{args:?}, {part}: {}",
                    run.stderr
                );
            }
        }
        // The advice works.
        std::fs::remove_file(root.join(".git/refs/heads/main")).unwrap();
        let log = std::fs::read_to_string(root.join(".git/logs/refs/heads/main")).unwrap();
        let last = log.lines().last().unwrap().split(' ').nth(1).unwrap();
        assert_eq!(last, tip);
        git(root, &["update-ref", "refs/heads/main", last]);
        for args in commands {
            yidam(root, ANSWERS, args).ok();
        }
    }
}
