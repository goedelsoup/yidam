//! `yidam propose` through the binary, against a real repository (#269).
//!
//! An integration test rather than unit tests, because the properties that matter are about
//! git objects and about what a person's checkout looks like afterwards — neither of which a
//! unit test can see. `cmd::propose`'s own tests hold the planner; this holds the loop:
//!
//! ```text
//!   finding → propose → review the branch → merge → the report sees the question
//!           → somebody fixes the finding → propose → close → the node is as it was
//! ```
//!
//! # The fixture is shaped like the worked example
//!
//! One class declaring an outbound edge at another is what makes the target's instances
//! citable, and therefore what makes an uncited one a finding. Before #336 that was not
//! enough — the derivation read only a class's own edge list — and a fixture in this shape
//! would have asserted that `propose` proposes nothing, and passed for the wrong reason.

use crate::common::yidam;
use std::path::Path;

use crate::common;

/// Every commit this file makes carries the same timestamp, so a report's dates are the
/// fixture's and not the run's.
fn git(dir: &Path, args: &[&str]) -> String {
    common::git::out_at(dir, args, "@1700000000 +0000")
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn propose(dir: &Path, args: &[&str]) -> common::Run {
    common::Run::of(
        yidam()
            .current_dir(dir)
            .arg("propose")
            .args(args)
            .env("GIT_AUTHOR_DATE", "@1700000000 +0000")
            .env("GIT_COMMITTER_DATE", "@1700000000 +0000"),
    )
}

/// Write an instance whose description is a block scalar, pointing at `links`.
fn node(dir: &Path, class: &str, name: &str, prose: &str, links: &[&str]) {
    let edges: String = links
        .iter()
        .map(|t| format!("  - target: {t}\n    relationship: sources-from\n"))
        .collect();
    std::fs::write(
        dir.join(format!(".yidam/corpus/{class}/{name}.yml")),
        format!(
            "class: {class}\nlabel: {name}\ndescription: |\n  {prose}\nproperties:\n  \
             claim_tag: verified\nlinks:\n  - target: ../{class}.ont.yml\n    \
             relationship: instance-of\n{edges}"
        ),
    )
    .unwrap();
}

/// A corpus with exactly one orphan, escalating to an error after one commit.
///
/// Shaped like the worked example: `gage` declares `sources-from -> concept`, which is what
/// makes an uncited `concept` a finding. A gage is exempt, because nothing is declared to
/// point at gages.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".yidam/corpus/concept")).unwrap();
    std::fs::create_dir_all(root.join(".yidam/corpus/gage")).unwrap();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/corpus/concept.ont.yml"),
        "class: concept\nlabel: Concept\ndescription: |\n  A notion.\nproperties:\n  \
         - name: claim_tag\n    type: claim\n    description: The standing.\nedges:\n  \
         - relationship: refines\n    target: concept\n    direction: out\n    \
         description: A concept this one narrows.\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/corpus/gage.ont.yml"),
        "class: gage\nlabel: Gage\ndescription: |\n  A station.\nproperties:\n  \
         - name: claim_tag\n    type: claim\n    description: The standing.\nedges:\n  \
         - relationship: sources-from\n    target: concept\n    direction: out\n    \
         description: A concept this record computes.\n",
    )
    .unwrap();
    node(
        root,
        "concept",
        "cited",
        "A gage points at this one. [verified]",
        &[],
    );
    node(
        root,
        "concept",
        "lonely",
        "Nothing points at this one. [verified]",
        &[],
    );
    node(
        root,
        "gage",
        "probe",
        "It sources from a concept. [verified]",
        &["../concept/cited.yml"],
    );

    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "tester@example.org"]);
    git(root, &["config", "user.name", "Tester"]);
    commit(root, "genesis: corpus");
    dir
}

fn branch(root: &Path) -> String {
    format!("propose/{}", git(root, &["rev-parse", "--short", "HEAD"]))
}

/// The whole loop, in the order a person would run it.
#[test]
fn a_finding_becomes_a_reviewable_commit_and_the_question_it_opens_is_later_closed() {
    let dir = fixture();
    let root = dir.path();
    let before = std::fs::read_to_string(root.join(".yidam/corpus/concept/lonely.yml")).unwrap();

    // ── it drafts, and says what it did not do ──────────────────────────────
    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(
        run.stdout
            .contains("nothing was merged, and no claim was re-tagged"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("open: lonely"), "{}", run.stdout);

    // ── the checkout is untouched ───────────────────────────────────────────
    assert_eq!(
        std::fs::read_to_string(root.join(".yidam/corpus/concept/lonely.yml")).unwrap(),
        before,
        "the working tree was modified"
    );
    assert_eq!(
        git(root, &["status", "--porcelain"]),
        "",
        "the tree is dirty"
    );
    assert_eq!(
        git(root, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "main",
        "the branch was switched"
    );

    // ── the commit is the tool's, in the closed vocabulary ──────────────────
    let b = branch(root);
    let log = git(
        root,
        &["log", "--format=%an <%ae>%n%s", &format!("main..{b}")],
    );
    assert!(log.contains("yidam propose <propose@yidam>"), "{log}");
    assert!(log.contains("open: lonely"), "{log}");
    assert_eq!(
        git(root, &["log", "--format=%cn", &format!("main..{b}")]),
        "Tester",
        "the person who ran it is the committer"
    );

    // ── merged, the question is where the reports look ──────────────────────
    git(root, &["merge", "-q", "--ff-only", &b]);
    let questions = yidam()
        .current_dir(root)
        .args(["open-questions", "--format", "json"])
        .output()
        .unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&questions.stdout).expect("open-questions emits JSON");
    let nodes: Vec<&str> = json["open_questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|q| q["node"].as_str())
        .collect();
    assert!(
        nodes.contains(&".yidam/corpus/concept/lonely.yml"),
        "the proposed question is invisible to `open-questions`: {nodes:?}"
    );

    // ── somebody answers it ─────────────────────────────────────────────────
    node(
        root,
        "concept",
        "cited",
        "A gage points at this one. [verified]",
        &["./lonely.yml"],
    );
    commit(root, "establish: cited refines lonely");

    // ── and the question this command opened is retired, exactly ────────────
    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("close: lonely"), "{}", run.stdout);
    let b = branch(root);
    assert_eq!(
        git(
            root,
            &["show", &format!("{b}:.yidam/corpus/concept/lonely.yml")]
        ),
        before.trim_end(),
        "closing the question did not restore the node"
    );
}

/// `--dry-run` drafts and writes nothing — no ref, no objects anybody can reach.
#[test]
fn a_dry_run_writes_no_branch() {
    let dir = fixture();
    let root = dir.path();
    let run = propose(root, &["--dry-run"]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("--dry-run"), "{}", run.stdout);
    assert!(run.stdout.contains("open: lonely"), "{}", run.stdout);
    assert_eq!(
        git(root, &["branch", "--list", "propose/*"]),
        "",
        "a dry run left a branch behind"
    );
}

/// A second run at the same HEAD refuses rather than writing a second copy, and names both
/// ways out.
#[test]
fn a_second_run_at_the_same_head_refuses_and_force_replaces() {
    let dir = fixture();
    let root = dir.path();
    assert!(propose(root, &[]).success());

    let again = propose(root, &[]);
    assert!(
        !again.success(),
        "a second run should refuse: {}",
        again.stdout
    );
    assert!(again.stderr.contains("already exists"), "{}", again.stderr);
    assert!(again.stderr.contains("--force"), "{}", again.stderr);

    assert!(
        propose(root, &["--force"]).success(),
        "--force should replace it"
    );
}

/// Two writers at one HEAD, started together, as two editors on one checkout are (#2201).
///
/// Exactly one may be told its proposal is on the branch, and the committer on the branch is
/// that one. Before the update was conditional both exited 0 and one's commit was on no ref.
/// The committers differ because that is the field that names the person, and because two
/// runs by one committer inside a second build the same commit and hide the overwrite.
#[test]
fn two_writers_at_one_head_do_not_both_succeed() {
    for trial in 0..5 {
        let dir = fixture();
        let root = dir.path();
        let start = |name: &str| {
            yidam()
                .current_dir(root)
                .arg("propose")
                .env("GIT_COMMITTER_NAME", name)
                .env("GIT_COMMITTER_EMAIL", format!("{name}@example.org"))
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("starting the program under test")
        };
        let (ada, ben) = (start("ada"), start("ben"));
        let runs = [
            ("ada", common::Run::from(ada.wait_with_output().unwrap())),
            ("ben", common::Run::from(ben.wait_with_output().unwrap())),
        ];

        let won: Vec<&str> = runs
            .iter()
            .filter(|(_, r)| r.success())
            .map(|(n, _)| *n)
            .collect();
        assert_eq!(
            won.len(),
            1,
            "trial {trial}: exactly one writer lands; ada said {:?}, ben said {:?}",
            runs[0].1.said(),
            runs[1].1.said()
        );
        let (_, lost) = runs.iter().find(|(_, r)| !r.success()).unwrap();
        assert!(lost.stderr.contains("already exists"), "{}", lost.stderr);
        assert_eq!(
            git(root, &["log", "-1", "--format=%cn", &branch(root)]),
            won[0],
            "trial {trial}: the branch holds the commit of the writer that was refused"
        );
    }
}

/// The findings are read from the working tree and the commits are built on HEAD, so a corpus
/// that differs from HEAD would have every proposal drafted from one and applied to the other.
#[test]
fn a_dirty_corpus_is_refused_before_anything_is_drafted() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/corpus/concept/lonely.yml"),
        "class: concept\nlabel: edited but not committed\n",
    )
    .unwrap();

    let run = propose(root, &[]);
    assert!(!run.success(), "{}", run.stdout);
    assert!(run.stderr.contains("uncommitted changes"), "{}", run.stderr);
    assert!(
        run.stderr.contains("lonely.yml"),
        "it names the file: {}",
        run.stderr
    );
    assert_eq!(
        git(root, &["branch", "--list", "propose/*"]),
        "",
        "it drafted anyway"
    );
}

/// The JSON report carries the finding each proposal quotes, so a consumer can check the
/// carriage rule rather than trust it.
#[test]
fn the_json_report_carries_each_proposals_finding() {
    let dir = fixture();
    let root = dir.path();
    let run = propose(root, &["--dry-run", "--format", "json"]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    let json: serde_json::Value = serde_json::from_str(&run.stdout).expect("valid JSON");
    assert_eq!(json["format_version"], "1");
    let p = &json["proposals"][0];
    assert_eq!(p["verb"], "open");
    assert_eq!(p["check"], "orphan-in");
    assert_eq!(p["node"], ".yidam/corpus/concept/lonely.yml");
    assert!(
        p["detail"]
            .as_str()
            .unwrap()
            .contains("nothing links to this node"),
        "{p}"
    );
    assert!(
        json["written"].is_null(),
        "--dry-run wrote something: {json}"
    );
}

/// A corpus that never declared the threshold gets no deletion drafted, and the report says
/// so rather than reading as a clean bill of health.
#[test]
fn without_the_declaration_nothing_is_withdrawn() {
    let dir = fixture();
    let root = dir.path();
    let run = propose(root, &["--dry-run"]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(!run.stdout.contains("withdraw:"), "{}", run.stdout);
}

/// With it, the same finding is drafted as a deletion instead of a question — and the node is
/// still on disk afterwards, because nothing merged.
#[test]
fn a_declared_threshold_drafts_a_withdrawal() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n\n[propose]\nwithdraw_uncited_after = 1\n",
    )
    .unwrap();
    commit(
        root,
        "decide: an uncited node is over-collection after one commit",
    );

    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("withdraw: lonely"), "{}", run.stdout);
    assert!(
        !run.stdout.contains("open: lonely"),
        "asked as well as deleted: {}",
        run.stdout
    );

    assert!(
        root.join(".yidam/corpus/concept/lonely.yml").exists(),
        "the node was deleted from the checkout"
    );
    let listed = git(root, &["ls-tree", "-r", "--name-only", &branch(root)]);
    assert!(
        !listed.contains("lonely.yml"),
        "still on the branch: {listed}"
    );
    assert!(
        listed.contains("cited.yml"),
        "took more than it meant to: {listed}"
    );
}

/// The lift, and the property #728 says to watch: **a lifted record still closes.**
///
/// The reconstructed `detail` is what the record's id is a digest of, and the generator wrote
/// the detail through `trim_end_matches('.')` — so an id recovered from a paragraph need not
/// equal the one a fresh run computes for the same live finding. That would be fatal if `close:`
/// matched on the id. It matches on `(check, node)`, and this is the test that says so from the
/// outside rather than from a comment: open the question as a released binary wrote it, lift it,
/// answer the finding, and require that the question is retired and the node is as it was.
#[test]
fn a_lifted_record_closes_on_the_next_run() {
    let dir = fixture();
    let root = dir.path();
    let path = root.join(".yidam/corpus/concept/lonely.yml");
    let before = std::fs::read_to_string(&path).unwrap();

    // ── a paragraph as a released binary wrote one ──────────────────────────
    //
    // Written literally, not drafted by this binary: the machinery that composed these is gone
    // (#712), and there is no version of this tree that can produce one to migrate.
    let head = git(root, &["rev-parse", "--short", "HEAD"]);
    let legacy = before.replace(
        "properties:",
        &format!(
            "\n  Opened by `yidam propose` at {head} [orphan-in] — nothing links to this \
             node. What follows from\n  that is unresolved here: `yidam propose` carries \
             findings into the corpus and does not\n  answer them. [open]\nproperties:"
        ),
    );
    std::fs::write(&path, &legacy).unwrap();
    commit(root, "establish: a question an earlier release opened");

    // ── the lift ────────────────────────────────────────────────────────────
    let out = yidam()
        .current_dir(root)
        .args(["migrate", "findings"])
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Migrated"), "{text}");
    assert!(text.contains("orphan-in"), "{text}");

    let lifted = std::fs::read_to_string(&path).unwrap();
    assert!(
        !lifted.contains("Opened by `yidam propose` at"),
        "the paragraph survived the lift:\n{lifted}"
    );
    assert!(lifted.contains("check: orphan-in"), "{lifted}");
    // The first of the two numbers #728 says move: the carried question stops being counted
    // among the claims the corpus makes.
    assert!(!lifted.contains("[open]"), "{lifted}");
    commit(root, "migrate: the paragraph into a record");

    // The second: it is still an open question on the node.
    let questions = yidam()
        .current_dir(root)
        .args(["open-questions", "--format", "json"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&questions.stdout).unwrap();
    let nodes: Vec<&str> = json["open_questions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|q| q["node"].as_str())
        .collect();
    assert!(
        nodes.contains(&".yidam/corpus/concept/lonely.yml"),
        "the lifted question is invisible to `open-questions`: {nodes:?}"
    );

    // ── somebody answers the finding ────────────────────────────────────────
    node(
        root,
        "concept",
        "cited",
        "A gage points at this one. [verified]",
        &["./lonely.yml"],
    );
    commit(root, "establish: cited refines lonely");

    // ── and the lifted record is retired, leaving the node as it was ────────
    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("close: lonely"), "{}", run.stdout);
    let b = branch(root);
    assert_eq!(
        git(
            root,
            &["show", &format!("{b}:.yidam/corpus/concept/lonely.yml")]
        ),
        before.trim_end(),
        "closing the lifted question did not restore the node"
    );
}

/// A paragraph reworded past recognition is the author's prose, and the lift leaves it there.
#[test]
fn a_reworded_paragraph_is_left_where_it_stands() {
    let dir = fixture();
    let root = dir.path();
    let path = root.join(".yidam/corpus/concept/lonely.yml");
    let before = std::fs::read_to_string(&path).unwrap();
    let head = git(root, &["rev-parse", "--short", "HEAD"]);
    let reworded = before.replace(
        "properties:",
        &format!(
            "\n  Opened by `yidam propose` at {head} [orphan-in] — nothing links to this \
             node. I have\n  looked and I think that is right. [open]\nproperties:"
        ),
    );
    std::fs::write(&path, &reworded).unwrap();
    commit(root, "establish: a question somebody answered in prose");

    let out = yidam()
        .current_dir(root)
        .args(["migrate", "findings"])
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Nothing to lift"), "{text}");
    assert!(text.contains("reworded past recognition"), "{text}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        reworded,
        "the author's sentence was edited"
    );
}

/// **#1452.** `[cluster] max_open_proposals` was read only by `cluster admit`, so a local loop
/// could pile up `propose/*` heads without limit. Now a run that would open a new head at the
/// cap is refused and writes nothing; replacing the head that stands at this commit is not a
/// new head, and is not refused.
#[test]
fn a_run_at_the_proposal_cap_opens_no_new_branch() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n\n[cluster]\nmax_open_proposals = 1\n",
    )
    .unwrap();
    commit(root, "scaffold: cap the open proposals");

    let first = propose(root, &[]);
    assert!(
        first.success(),
        "under the cap: {}\n{}",
        first.stdout,
        first.stderr
    );
    let again = propose(root, &["--force"]);
    assert!(
        again.success(),
        "replacing the standing head is not a new one: {}",
        again.stderr
    );

    std::fs::write(root.join("README.md"), "moved\n").unwrap();
    commit(root, "scaffold: a new head");
    let refused = propose(root, &[]);
    assert!(
        !refused.success(),
        "a second head was opened at the cap: {}",
        refused.stdout
    );
    assert!(
        refused.stderr.contains("max_open_proposals is 1"),
        "{}",
        refused.stderr
    );
    assert_eq!(
        git(root, &["branch", "--list", "propose/*"])
            .lines()
            .count(),
        1,
        "the refusal wrote a branch"
    );
    assert!(
        propose(root, &["--dry-run"]).success(),
        "a dry run writes nothing, so is not capped"
    );
}

// ── a dependency file that does not load (#2007) ──────────────────────────────
//
// `propose` and `cycle` ran lint's checks without lint's refusal. Beside a `tonpa.toml` or a
// `tonpa.lock` that does not load the checks read no dependencies, so `propose` drafted a
// proposal saying a dependency on disk "is not installed".

/// A committed consumer citing one node of `sib`, a sibling it declares as a path dependency.
fn citing_a_sibling() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let weir = tmp.path().join("sib/.yidam/corpus/concept");
    std::fs::create_dir_all(&weir).unwrap();
    std::fs::write(
        weir.join("weir.yml"),
        "class: concept\nlabel: Weir\ndescription: about Weir\n",
    )
    .unwrap();

    let consumer = tmp.path().join("consumer");
    let reach = consumer.join(".yidam/corpus/reach");
    std::fs::create_dir_all(&reach).unwrap();
    std::fs::write(
        consumer.join(".yidam/tonpa.toml"),
        "[dependencies.sib]\npath = \"../sib\"\n",
    )
    .unwrap();
    std::fs::write(
        reach.join("tailwater.yml"),
        "class: reach\nlabel: Tailwater\ncites:\n  - package: sib\n    node: concept/weir\n    \
         span: Weir\n",
    )
    .unwrap();
    git(&consumer, &["init", "-q", "-b", "main"]);
    git(&consumer, &["config", "user.email", "tester@example.org"]);
    git(&consumer, &["config", "user.name", "Tester"]);
    commit(&consumer, "genesis: consumer");
    (tmp, consumer)
}

/// The issue's reproduction, each state committed first as `propose` requires. Beside either
/// file, `propose --dry-run` and `cycle` exit nonzero on the line `lint` prints, and draft
/// nothing. With both files loading, neither names a file nor says `sib` is not installed.
#[test]
fn propose_and_cycle_refuse_a_dependency_file_that_does_not_load_as_lint_does() {
    let (_tmp, consumer) = citing_a_sibling();
    let commands: [&[&str]; 2] = [&["propose", "--dry-run"], &["cycle"]];
    for args in commands {
        let r = common::run(&consumer, args);
        assert_eq!(
            r.code, 0,
            "control, {args:?}: stdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        assert!(
            !r.said().contains("tonpa.") && !r.said().contains("is not installed"),
            "control, {args:?}: stdout: {}\nstderr: {}",
            r.stdout,
            r.stderr
        );
    }

    let toml = ".yidam/tonpa.toml";
    let lock = ".yidam/tonpa/tonpa.lock";
    let declared = std::fs::read_to_string(consumer.join(toml)).unwrap();
    let states: [(&str, &str, String, &str); 2] = [
        ("tonpa.toml", toml, format!("{declared}\n[broken\n"), toml),
        (
            "tonpa.lock",
            lock,
            "[[package]\nname = \n".to_string(),
            toml,
        ),
    ];
    for (name, rel, broken, restore) in states {
        // One file is broken at a time: `tonpa.toml` is whole again before the lock is written.
        std::fs::write(consumer.join(restore), &declared).unwrap();
        std::fs::create_dir_all(consumer.join(rel).parent().unwrap()).unwrap();
        std::fs::write(consumer.join(rel), broken).unwrap();
        commit(&consumer, "a dependency file that does not load");

        let lint = common::run(&consumer, &["lint"]);
        assert_ne!(lint.code, 0, "{name}: stdout: {}", lint.stdout);
        let line = lint.stderr.trim();
        assert!(
            line.lines().count() == 1 && line.contains("parsing") && line.contains(name),
            "{name}: lint's stderr: {}",
            lint.stderr
        );
        for args in commands {
            let r = common::run(&consumer, args);
            assert_ne!(r.code, 0, "{name}, {args:?}: stdout: {}", r.stdout);
            assert_eq!(r.stderr.trim(), line, "{name}, {args:?}");
            assert!(
                !r.stdout.contains("is not installed") && !r.stdout.contains("proposal(s)"),
                "{name}, {args:?}: stdout: {}",
                r.stdout
            );
        }
    }
}

/// #2318. Every `config.toml` table refuses a key it does not know, so one typo fails the
/// whole file. `lint`, `propose` and `cycle` ran on the defaults without a word, and this
/// corpus's misspelled `escalate_after` passed the gate it was written to tighten. They now
/// stop on the parse error, as they do beside a `tonpa.toml` that does not load, and so does
/// `status`. An anchored `query` rejects its anchor naming the file, in every build; and
/// `vault-status`, which writes the README, refuses rather than writing "no vault" over the
/// defaults.
#[test]
fn a_config_toml_that_does_not_load_is_refused_rather_than_read_as_the_defaults() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_afterr = 1\n",
    )
    .unwrap();
    commit(root, "a misspelled key");

    let lint = common::run(root, &["lint"]);
    assert_ne!(lint.code, 0, "stdout: {}", lint.stdout);
    // The parse error is several lines: the file, then the parser's snippet naming the key.
    let line = lint.stderr.trim();
    assert!(
        line.contains("parsing")
            && line.contains("config.toml")
            && line.contains("escalate_afterr"),
        "lint's stderr: {}",
        lint.stderr
    );
    for args in [&["propose", "--dry-run"][..], &["cycle"], &["status"]] {
        let r = common::run(root, args);
        assert_ne!(r.code, 0, "{args:?}: stdout: {}", r.stdout);
        assert_eq!(r.stderr.trim(), line, "{args:?}");
        assert!(!r.stdout.contains("proposal(s)"), "{args:?}: {}", r.stdout);
    }

    // Anchored, so the query reads the index, and the index reads `[index]`. Answering from
    // the default cache instead would be a ranking out of an index the corpus did not name,
    // so the anchor is rejected and the file named, as an index that does not load is.
    let query = common::run(root, &["query", r#"concept~"a notion""#]);
    assert!(
        query.stdout.contains("anchor-unresolvable") && query.stdout.contains("config.toml"),
        "query: stdout: {}\nstderr: {}",
        query.stdout,
        query.stderr
    );

    let vault = common::run(root, &["vault-status"]);
    assert_ne!(vault.code, 0, "vault-status: stdout: {}", vault.stdout);
    assert!(vault.stderr.contains("config.toml"), "{}", vault.stderr);
    assert!(
        !root.join("README.md").exists(),
        "no README block is written"
    );

    // The control: spelled right, every one of them is quiet about the file.
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n",
    )
    .unwrap();
    commit(root, "the key spelled right");
    for args in [
        &["status"][..],
        &["query", r#"concept~"a notion""#],
        &["propose", "--dry-run"],
    ] {
        let r = common::run(root, args);
        assert!(
            !r.said().contains("config.toml") && !r.said().contains("anchor-unresolvable"),
            "control, {args:?}: stderr: {}",
            r.stderr
        );
    }
}

/// The block `propose` adds takes the node's own line ending (#2573).
#[test]
fn a_crlf_node_with_a_gating_finding_is_proposed_in_crlf_throughout() {
    let dir = fixture();
    let root = dir.path();
    // So git stores and checks out the bytes as written, whatever this machine configures.
    git(root, &["config", "core.autocrlf", "false"]);
    let lonely = ".yidam/corpus/concept/lonely.yml";
    let crlf = std::fs::read_to_string(root.join(lonely))
        .unwrap()
        .replace('\n', "\r\n");
    std::fs::write(root.join(lonely), &crlf).unwrap();
    commit(root, "revise: saved with CRLF endings");

    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("open: lonely"), "{}", run.stdout);

    git(root, &["checkout", "-q", &branch(root)]);
    let tip = std::fs::read_to_string(root.join(lonely)).unwrap();
    assert!(
        tip.starts_with(&crlf) && tip.contains("yidam:\r\n"),
        "{tip:?}"
    );
    assert!(
        tip.split_inclusive('\n').all(|l| l.ends_with("\r\n")),
        "a line does not end in CRLF: {tip:?}"
    );
}

// ── what a reviewer does with a proposal (#2537) ────────────────────────────

const LONELY: &str = ".yidam/corpus/concept/lonely.yml";
const OTHER: &str = ".yidam/corpus/concept/other.yml";

/// [`fixture`] with a second orphan, so a proposal holds two drafts.
fn two_orphans() -> tempfile::TempDir {
    let dir = fixture();
    node(
        dir.path(),
        "concept",
        "other",
        "Nor at this one. [verified]",
        &[],
    );
    commit(dir.path(), "establish: other");
    dir
}

fn decline(root: &Path, id: &str, rest: &str) {
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(format!(".yidam/decisions/{id}.yml")),
        format!("id: {id}\nsummary: A choice.\n{rest}"),
    )
    .unwrap();
    commit(root, "decide: a choice");
}

fn json(root: &Path, args: &[&str]) -> serde_json::Value {
    let run = propose(root, &[args, &["--format", "json"]].concat());
    assert!(run.success(), "{}", run.stderr);
    let report = run.json();
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&report, "", &mut emitted);
    for path in &emitted {
        assert!(common::declares(&schema, path), "`{path}` is undeclared");
    }
    report
}

/// The issue's third done-when line, and the reproduction it asked for first: deleting the
/// branch is not a refusal, and a record is.
#[test]
fn a_declined_draft_is_not_drafted_at_a_later_head_and_a_deleted_branch_is() {
    let dir = two_orphans();
    let root = dir.path();
    assert_eq!(drafted(root), [LONELY, OTHER]);

    propose(root, &[]);
    git(root, &["branch", "-D", &branch(root)]);
    std::fs::write(root.join("note.md"), "a note\n").unwrap();
    commit(root, "scaffold: a note");
    assert_eq!(
        drafted(root),
        [LONELY, OTHER],
        "a deleted branch is no record"
    );

    decline(
        root,
        "0001-lonely-stands",
        &format!("declines:\n  - node: {LONELY}\n    finding: orphan-in\n"),
    );
    for later in ["", "one more\n"] {
        if !later.is_empty() {
            std::fs::write(root.join("note.md"), later).unwrap();
            commit(root, "scaffold: another");
        }
        assert_eq!(drafted(root), [OTHER]);
        let v = json(root, &["--dry-run"]);
        assert_eq!(
            v["withheld"],
            serde_json::json!([{
                "check": "orphan-in",
                "node": LONELY,
                "declined": "finding: orphan-in",
                "record": ".yidam/decisions/0001-lonely-stands.yml",
            }])
        );
        assert_eq!(v["skipped"], serde_json::json!([]));
    }

    decline(root, "0002-ask-again", "supersedes: 0001-lonely-stands\n");
    assert_eq!(drafted(root), [LONELY, OTHER], "superseding brings it back");
}

fn drafted(root: &Path) -> Vec<String> {
    json(root, &["--dry-run"])["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["node"].as_str().unwrap().to_string())
        .collect()
}

/// One decline covers the finding, whichever verb it is drafted under. A refused withdrawal
/// that came back as a question would be the same thing asked twice.
#[test]
fn a_declined_withdrawal_does_not_come_back_as_a_question() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n\n[propose]\nwithdraw_uncited_after = 1\n",
    )
    .unwrap();
    commit(root, "scaffold: withdraw");
    let v = json(root, &["--dry-run"]);
    assert_eq!(v["proposals"][0]["verb"], "withdraw", "{v}");

    decline(
        root,
        "keep-it",
        &format!("declines: {{node: {LONELY}, finding: orphan-in}}\n"),
    );
    let v = json(root, &["--dry-run"]);
    assert_eq!(v["proposals"], serde_json::json!([]), "{v}");
    assert_eq!(v["withheld"].as_array().unwrap().len(), 1, "{v}");
    let said = propose(root, &["--dry-run"]).stdout;
    assert!(said.contains("is declined on the record"), "{said}");
    assert!(said.contains("keep-it.yml"), "{said}");
}

/// The person who wrote the entry expects it to hold, so one that holds nothing says so.
#[test]
fn a_decline_that_matches_nothing_is_reported() {
    let dir = fixture();
    let root = dir.path();
    decline(
        root,
        "mistyped",
        "declines:\n  - {node: concept/lonely.yml, finding: orphan-in}\n  - {node: a.yml}\n",
    );
    let v = json(root, &["--dry-run"]);
    assert_eq!(v["proposals"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["withheld"], serde_json::json!([]));
    let skipped = v["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 2, "{v}");
    for row in skipped {
        assert_eq!(row["check"], "declines");
        assert_eq!(row["node"], ".yidam/decisions/mistyped.yml");
    }
}
