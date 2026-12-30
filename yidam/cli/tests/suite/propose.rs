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

/// A question is closed when its finding stops gating, and that is not always because the
/// finding went away. The commit says which (#2735).
#[test]
fn a_close_says_what_became_of_a_finding_lint_still_reports() {
    let quiet = |root: &Path| {
        std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    };
    let bless = |root: &Path| {
        common::run(root, &["lint", "--bless"]).ok();
    };
    let answered = [
        (
            &bless as &dyn Fn(&Path),
            "the baseline now forgives this [orphan-in] finding",
            "`.yidam/lint-baseline.yml` now forgives it",
        ),
        (
            &quiet,
            "this [orphan-in] finding no longer fails the gate",
            "below an error, so it no longer fails the gate",
        ),
    ];
    for (answer, subject, body) in answered {
        let dir = fixture();
        let root = dir.path();
        propose(root, &[]);
        assert!(propose(root, &["accept", &drafts(root)[0]]).success());
        answer(root);
        commit(root, "decide: the orphan stands");

        let lint = common::run(root, &["lint"]);
        assert_eq!(lint.code, 0, "{}", lint.said());
        assert!(lint.stdout.contains(LONELY), "it is still reported");
        assert!(propose(root, &[]).success());
        let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
        // The body is wrapped.
        let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            message.starts_with(&format!("close: lonely — {subject}")),
            "{message}"
        );
        assert!(message.contains(body), "{message}");
        assert!(message.contains("`yidam lint` still reports"), "{message}");
        for untrue in ["is gone", "no longer reported"] {
            assert!(!message.contains(untrue), "{message}");
        }
    }
}

/// A question is about one finding. Another of the same check on its node, which the baseline
/// forgives, is not that one (#2735).
#[test]
fn a_close_does_not_say_a_fixed_finding_is_forgiven_because_another_is() {
    let dir = one_dangling(true);
    let root = dir.path();
    // Above the edge the baseline forgives: of two on a node, `propose` asks about the first.
    let path = root.join(CITED);
    let forgiven = std::fs::read_to_string(&path).unwrap();
    let edge = |to: &str| format!("  - target: ./{to}.yml\n    relationship: refines\n");
    let both = forgiven.replace(&edge("gone-a"), &(edge("gone-b") + &edge("gone-a")));
    assert_ne!(both, forgiven);
    std::fs::write(&path, both).unwrap();
    commit(root, "establish: a second edge at nothing");
    assert!(propose(root, &[]).success());
    let draft = drafts(root)[0].clone();
    let asked = git(root, &["log", "-1", "--format=%B", &draft]);
    assert!(asked.contains("gone-b"), "{asked}");
    assert!(propose(root, &["accept", &draft]).success());

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&edge("gone-b")), "{text}");
    std::fs::write(&path, text.replace(&edge("gone-b"), "")).unwrap();
    commit(root, "revise: the second edge goes");
    let lint = common::run(root, &["lint"]);
    assert_eq!(lint.code, 0, "{}", lint.said());

    assert!(propose(root, &[]).success());
    let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(message.starts_with("close: cited — "), "{message}");
    assert!(message.contains("gone-b"), "{message}");
    assert!(message.contains(IN_THESE_WORDS), "{message}");
    assert!(!message.contains("forgives"), "{message}");
    assert!(!message.contains("still reports the"), "{message}");
}

/// The subject of a close whose finding `lint` no longer words as the question does.
const IN_THESE_WORDS: &str = "finding in these words";

/// Many findings name other nodes, or count them, so their words change with an edit elsewhere.
/// A close cannot tell that from another finding, and says neither (#2735).
#[test]
fn a_close_does_not_say_a_finding_is_gone_where_its_words_changed() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    let class = root.join(".yidam/corpus/concept.ont.yml");
    let text = std::fs::read_to_string(&class).unwrap();
    let bound = "    direction: out\n    cardinality: zero-or-one\n";
    std::fs::write(&class, text.replace("    direction: out\n", bound)).unwrap();
    for name in ["second", "third"] {
        node(root, "concept", name, "One more. [verified]", &[]);
    }
    dangle(root, "lonely");
    dangle(root, "second");
    commit(root, "establish: cited refines two, where one is the bound");
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());

    let path = root.join(CITED);
    let text = std::fs::read_to_string(&path).unwrap();
    let edge = |to: &str| format!("  - target: ./{to}.yml\n    relationship: refines\n");
    let more = text.replace(&edge("second"), &(edge("second") + &edge("third")));
    assert_ne!(more, text);
    std::fs::write(&path, more).unwrap();
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");
    let lint = common::run(root, &["lint"]);
    assert_eq!(lint.code, 0, "{}", lint.said());
    assert!(lint.stdout.contains("links to 3 by it"), "{}", lint.said());

    assert!(propose(root, &[]).success());
    let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(message.contains("links to 2 by it"), "{message}");
    assert!(message.contains(IN_THESE_WORDS), "{message}");
    assert!(message.contains("may be the same one changed"), "{message}");
    assert!(!message.contains("is gone"), "{message}");
}

/// The paragraph an earlier release wrote says the same of a blessed finding as a record does.
#[test]
fn a_paragraph_closed_on_a_blessing_says_the_baseline_forgives_it() {
    let dir = fixture();
    let root = dir.path();
    let head = git(root, &["rev-parse", "--short", "HEAD"]);
    let path = root.join(LONELY);
    let asked = std::fs::read_to_string(&path).unwrap().replace(
        "properties:",
        &format!(
            "\n  Opened by `yidam propose` at {head} [orphan-in] — nothing links to this \
             node. [open]\nproperties:"
        ),
    );
    std::fs::write(&path, asked).unwrap();
    commit(root, "establish: a question an earlier release opened");
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");

    assert!(propose(root, &[]).success());
    let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
    let said = "close: lonely — the baseline now forgives this [orphan-in] finding";
    assert!(message.starts_with(said), "{message}");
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

/// The commits a proposal at this HEAD holds, oldest first.
fn drafts(root: &Path) -> Vec<String> {
    let range = format!("HEAD..{}", branch(root));
    git(root, &["log", "--reverse", "--format=%h", &range])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Everything a refusal must leave as it was.
fn state(root: &Path) -> (String, String, String) {
    (
        git(root, &["rev-parse", "HEAD"]),
        git(root, &["status", "--porcelain"]),
        git(root, &["for-each-ref"]),
    )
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
    common::assert_prints("propose", [&v], &["proposals[].verb = withdraw"]);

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
    common::assert_prints(
        "propose",
        [&v],
        &["skipped[].check", "skipped[].node", "skipped[].reason"],
    );
}

/// The issue's first done-when line.
#[test]
fn list_shows_what_every_open_proposal_would_change_and_whether_its_base_holds() {
    let dir = two_orphans();
    let root = dir.path();
    assert_eq!(json(root, &["list"])["open"], serde_json::json!([]));

    propose(root, &[]);
    let first = branch(root);
    std::fs::write(root.join("note.md"), "a note\n").unwrap();
    commit(root, "scaffold: a note");
    propose(root, &[]);
    let second = branch(root);

    let v = json(root, &["list"]);
    assert_eq!(v["current"], "main");
    let open = v["open"].as_array().unwrap();
    assert_eq!(open.len(), 2, "{v}");
    for p in open {
        assert_eq!(p["base_is_ancestor"], true);
        let drafts = p["drafts"].as_array().unwrap();
        assert_eq!(drafts.len(), 2, "{p}");
        for (d, node) in drafts.iter().zip([LONELY, OTHER]) {
            assert_eq!(d["verb"], "open");
            assert_eq!(d["check"], "orphan-in");
            assert_eq!(d["node"], node);
            assert_eq!(d["paths"], serde_json::json!([node]));
            assert_eq!(d["taken"], false);
            assert_eq!(d["declined"], serde_json::Value::Null);
        }
    }
    let said = propose(root, &["list"]).stdout;
    for shown in [first.as_str(), second.as_str(), "open: lonely", OTHER] {
        assert!(said.contains(shown), "{shown}: {said}");
    }

    // The second base is rewritten away. The first is still in the history.
    git(
        root,
        &["commit", "-q", "--amend", "-m", "scaffold: reworded"],
    );
    decline(
        root,
        "no",
        &format!("declines: {{node: {OTHER}, finding: orphan-in}}\n"),
    );
    let v = json(root, &["list"]);
    for p in v["open"].as_array().unwrap() {
        assert_eq!(p["base_is_ancestor"], p["branch"] == first.as_str(), "{p}");
        assert_eq!(p["drafts"].as_array().unwrap().len(), 2, "{p}");
        assert_eq!(p["drafts"][1]["declined"], ".yidam/decisions/no.yml");
    }
    assert!(propose(root, &["list"]).stdout.contains("does NOT hold"));
    common::assert_field_printed("propose list", "open", [&v], &[]);
}

/// A branch somebody named by hand is a proposal too, and says nothing about a base.
#[test]
fn list_shows_a_branch_that_names_no_base() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["switch", "-q", "-c", "propose/by-hand"]);
    std::fs::write(root.join("caf\u{e9} one.md"), "x\n").unwrap();
    commit(root, "a subject with no verb");
    git(root, &["switch", "-q", "main"]);
    let v = json(root, &["list"]);
    let p = &v["open"][0];
    assert_eq!(p["base"], serde_json::Value::Null);
    assert_eq!(p["base_is_ancestor"], serde_json::Value::Null);
    let d = &p["drafts"][0];
    assert_eq!(d["subject"], "a subject with no verb");
    assert_eq!(d["verb"], "");
    assert_eq!(d["check"], serde_json::Value::Null);
    assert_eq!(d["paths"], serde_json::json!(["caf\u{e9} one.md"]));
}

/// The issue's second done-when line: a subset, and the gate over it. The gate was red before
/// on these same findings, so it does not refuse them.
#[test]
fn accept_takes_the_named_drafts_and_reports_the_gate() {
    let dir = two_orphans();
    let root = dir.path();
    propose(root, &[]);
    let from = branch(root);
    let named = drafts(root);
    std::fs::write(root.join("README.md"), "unfinished\n").unwrap();

    let run = propose(root, &["accept", &named[1]]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(
        run.stdout.contains("The gate is red on 2"),
        "{}",
        run.stdout
    );
    assert_eq!(git(root, &["diff", "--name-only", "HEAD~1", "HEAD"]), OTHER);
    assert_eq!(
        git(root, &["log", "-1", "--format=%ae"]),
        "propose@yidam",
        "a taken draft still says who drafted it"
    );
    assert_eq!(git(root, &["status", "--porcelain"]), "?? README.md");

    let v = json(root, &["list"]);
    assert_eq!(v["open"][0]["branch"], from.as_str(), "the branch stands");
    assert_eq!(v["open"][0]["drafts"][0]["taken"], false);
    assert_eq!(v["open"][0]["drafts"][1]["taken"], true);

    let before = state(root);
    let again = propose(root, &["accept", &named[1]]);
    assert!(!again.success());
    assert!(
        again.stderr.contains("already on `main`"),
        "{}",
        again.stderr
    );
    assert_eq!(state(root), before);
}

#[test]
fn accept_says_the_gate_passes_when_it_does() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 1\n\n[propose]\nwithdraw_uncited_after = 1\n",
    )
    .unwrap();
    commit(root, "scaffold: withdraw");
    propose(root, &[]);
    let run = accepted(root, &drafts(root)[0]);
    assert!(run.stdout.contains("The gate passes"), "{}", run.stdout);
    assert!(!root.join(LONELY).exists());
}

/// Put one commit on a `propose/` branch by hand, and come back to `main`.
fn hand_drafted(root: &Path, name: &str, edit: impl FnOnce(&Path)) -> String {
    let branch = format!("propose/{name}");
    git(root, &["switch", "-q", "-c", &branch]);
    edit(root);
    commit(root, "revise: by hand");
    let sha = git(root, &["rev-parse", "--short", "HEAD"]);
    git(root, &["switch", "-q", "main"]);
    sha
}

fn append(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    let held = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, held + text).unwrap();
}

#[test]
fn accept_puts_the_branch_back_when_a_draft_brings_a_failure() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join("README.md"), "kept\n").unwrap();
    commit(root, "scaffold: a readme");
    let bad = hand_drafted(root, "bad", |root| {
        append(
            root,
            ".yidam/corpus/concept/cited.yml",
            "  - target: ./gone.yml\n    relationship: refines\n",
        )
    });
    std::fs::write(root.join("README.md"), "an edit in progress\n").unwrap();
    let before = state(root);

    let run = propose(root, &["accept", &bad]);
    run.refuted();
    assert!(run.stderr.contains("gone.yml"), "{}", run.stderr);
    assert!(run.stderr.contains("was put back"), "{}", run.stderr);
    assert!(
        !run.stderr.contains("lonely.yml"),
        "what already failed is not theirs: {}",
        run.stderr
    );
    assert_eq!(state(root), before);
    assert_eq!(
        std::fs::read_to_string(root.join("README.md")).unwrap(),
        "an edit in progress\n"
    );
}

const CITED: &str = ".yidam/corpus/concept/cited.yml";

/// One more edge on `cited`, to a file that is not there.
fn dangle(root: &Path, target: &str) {
    append(
        root,
        CITED,
        &format!("  - target: ./{target}.yml\n    relationship: refines\n"),
    );
}

/// [`fixture`] with an orphan that never fails, and one dangling edge on `cited`.
fn one_dangling(blessed: bool) -> tempfile::TempDir {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    dangle(root, "gone-a");
    commit(root, "establish: cited refines something missing");
    if blessed {
        common::run(root, &["lint", "--bless"]).ok();
        commit(root, "refresh: baseline");
    }
    dir
}

/// The baseline forgives one finding of a check on a node, not two (#2844).
#[test]
fn accept_refuses_a_second_finding_of_a_check_the_node_already_had() {
    for blessed in [true, false] {
        let dir = one_dangling(blessed);
        let root = dir.path();
        assert_eq!(common::run(root, &["lint"]).code, i32::from(!blessed));
        let bad = hand_drafted(root, "bad", |root| dangle(root, "gone-b"));
        let before = state(root);

        let run = propose(root, &["accept", &bad]);
        run.refuted();
        assert!(run.stderr.contains("gone-b.yml"), "{}", run.stderr);
        assert!(!run.stderr.contains("gone-a.yml"), "{}", run.stderr);
        assert!(run.stderr.contains("was put back"), "{}", run.stderr);
        assert_eq!(state(root), before);
    }
}

/// A finding the baseline forgave, and stops forgiving because a draft took its entry out.
#[test]
fn accept_refuses_a_draft_that_takes_a_finding_out_of_the_baseline() {
    let dir = one_dangling(true);
    let root = dir.path();
    let bad = hand_drafted(root, "bad", |root| {
        std::fs::write(root.join(".yidam/lint-baseline.yml"), "violations: {}\n").unwrap();
    });
    let before = state(root);
    let run = propose(root, &["accept", &bad]);
    run.refuted();
    assert!(run.stderr.contains("gone-a.yml"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// A warning no clock moves, made an error by the draft itself.
#[test]
fn accept_refuses_a_draft_that_makes_a_warning_an_error() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    let class = root.join(".yidam/corpus/gage.ont.yml");
    let text = std::fs::read_to_string(&class).unwrap();
    let datum = "properties:\n  - name: datum\n    type: string\n    description: The datum.\n";
    let warns = text.replacen("properties:\n", datum, 1);
    std::fs::write(&class, &warns).unwrap();
    commit(root, "scaffold: a datum");
    let lint = common::run(root, &["lint"]);
    assert_eq!(lint.code, 0, "{}", lint.said());
    assert!(lint.stdout.contains("`datum` is declared"), "a warning");
    let bad = hand_drafted(root, "bad", |_| {
        let required = format!("{datum}    required: true\n");
        std::fs::write(&class, warns.replacen(datum, &required, 1)).unwrap();
    });
    let before = state(root);
    let run = propose(root, &["accept", &bad]);
    run.refuted();
    assert!(run.stderr.contains("[missing-property]"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// A gate that was already red refuses no draft that adds nothing to it. A swap adds nothing:
/// the ratchet tells two findings of one check on one node apart by nothing.
#[test]
fn accept_takes_a_draft_that_leaves_the_count_where_it_was() {
    let swap = |root: &Path| {
        let path = root.join(CITED);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, text.replace("gone-a", "gone-b")).unwrap();
    };
    let remark = |root: &Path| append(root, CITED, "# a remark\n");
    let edits = [("swap", &swap as &dyn Fn(&Path)), ("remark", &remark)];
    for (name, edit) in edits {
        for blessed in [true, false] {
            let dir = one_dangling(blessed);
            let root = dir.path();
            let draft = hand_drafted(root, name, edit);
            let run = accepted(root, &draft);
            let says = match blessed {
                true => "The gate passes",
                false => "The gate is red on 1 finding(s) these drafts did not bring",
            };
            assert!(run.stdout.contains(says), "{name}: {}", run.stdout);
        }
    }
}

/// `accept`, and the check that it says the gate passes exactly where `lint` does (#2845).
fn accepted(root: &Path, draft: &str) -> common::Run {
    let run = propose(root, &["accept", draft]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    let lint = common::run(root, &["lint"]);
    assert_eq!(
        run.stdout.contains("The gate passes"),
        lint.code == 0,
        "{}\n{}",
        run.stdout,
        lint.said()
    );
    run
}

/// Fixing a finding the baseline holds leaves its entry stale, and `lint` fails on that.
#[test]
fn accept_says_to_bless_where_a_draft_fixed_a_baselined_finding() {
    let fix = |root: &Path| {
        let path = root.join(CITED);
        let text = std::fs::read_to_string(&path).unwrap();
        let edge = "  - target: ./gone-a.yml\n    relationship: refines\n";
        std::fs::write(path, text.replace(edge, "")).unwrap();
    };
    let dir = one_dangling(true);
    let root = dir.path();
    let run = accepted(root, &hand_drafted(root, "fix", fix));
    assert!(
        run.stdout
            .contains("red on 1 baseline entry(ies) that no longer occur"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("Run `yidam lint --bless`"),
        "{}",
        run.stdout
    );
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");
    let remark = hand_drafted(root, "remark", |root| append(root, CITED, "# a remark\n"));
    let run = accepted(root, &remark);
    assert!(run.stdout.contains("The gate passes"), "{}", run.stdout);

    // Beside a finding nobody accepted, a blessing would accept that too, and it says so.
    let dir = one_dangling(true);
    let root = dir.path();
    node(
        root,
        "gage",
        "adrift",
        "It sources from nothing. [verified]",
        &["../concept/no.yml"],
    );
    commit(root, "establish: a gage adrift");
    let run = accepted(root, &hand_drafted(root, "fix", fix));
    assert!(
        run.stdout.contains("It also accepts each finding above"),
        "{}",
        run.stdout
    );
}

/// An `expire_record` that does not argue `expire_after` fails `lint` with no finding at all.
/// A draft made under one is taken, and a draft that causes one is not.
#[test]
fn accept_reads_what_the_expiry_record_says() {
    let dir = one_dangling(true);
    let root = dir.path();
    let baseline = root.join(".yidam/lint-baseline.yml");
    let text = std::fs::read_to_string(&baseline).unwrap();
    std::fs::write(
        &baseline,
        text.replacen(
            "\nviolations:",
            "\nexpire_after: 50\nexpire_record: clock\nviolations:",
            1,
        ),
    )
    .unwrap();
    commit(root, "decide: a clock with no record");
    let remark = |root: &Path| append(root, CITED, "# a remark\n");
    let run = accepted(root, &hand_drafted(root, "remark", remark));
    assert!(
        run.stdout
            .contains("red on the baseline's expiry: expire_record names clock"),
        "{}",
        run.stdout
    );

    let record = |n: usize| {
        let dir = root.join(".yidam/decisions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("clock.yml"),
            format!("id: clock\nsummary: Fifty.\nrationale: Enough.\nexpire_after: {n}\n"),
        )
        .unwrap();
    };
    record(50);
    commit(root, "decide: fifty commits");
    let run = accepted(root, &hand_drafted(root, "again", remark));
    assert!(run.stdout.contains("The gate passes"), "{}", run.stdout);

    let raised = hand_drafted(root, "raised", |_| record(60));
    let before = state(root);
    let run = propose(root, &["accept", &raised]);
    run.refuted();
    assert!(run.stderr.contains("clock states 60"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// The orphan was a warning, and this commit is the one that ages it into a failure. Any commit
/// would have, so it is not the draft's.
#[test]
fn accept_does_not_charge_a_draft_with_a_warning_its_commit_escalated() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\nescalate_after = 2\n",
    )
    .unwrap();
    commit(root, "scaffold: a longer clock");
    assert!(drafted(root).is_empty(), "nothing gates yet");
    let good = hand_drafted(root, "good", |root| {
        append(root, ".yidam/corpus/concept/cited.yml", "# a remark\n")
    });
    let run = accepted(root, &good);
    assert!(
        run.stdout.contains("The gate is red on 1"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains(LONELY), "{}", run.stdout);
}

/// Two drafts named, the second conflicts: neither lands, and nothing is left in progress.
#[test]
fn accept_aborts_on_a_conflict_and_takes_none_of_the_named_drafts() {
    let dir = two_orphans();
    let root = dir.path();
    std::fs::write(root.join("README.md"), "kept\n").unwrap();
    commit(root, "scaffold: a readme");
    propose(root, &[]);
    let named = drafts(root);
    append(root, OTHER, "yidam: written by somebody\n");
    commit(root, "revise: other");
    std::fs::write(root.join("README.md"), "an edit in progress\n").unwrap();
    let before = state(root);

    let run = propose(root, &["accept", &named[0], &named[1]]);
    assert!(!run.success(), "{}", run.stdout);
    assert!(run.stderr.contains("nothing was taken"), "{}", run.stderr);
    assert!(
        run.stderr.contains(&format!("conflicts in {OTHER}")),
        "{}",
        run.stderr
    );
    assert_eq!(state(root), before);
    assert!(!root.join(".git/CHERRY_PICK_HEAD").exists());
    assert!(!root.join(".git/sequencer").exists());
}

/// Every refusal made before the pick, and that each changes nothing.
#[test]
fn accept_refuses_before_it_starts_and_changes_nothing() {
    let dir = two_orphans();
    let root = dir.path();
    propose(root, &[]);
    let from = branch(root);
    let named = drafts(root);
    let elector = hand_drafted(root, "elector/ada/budget/abc", |root| {
        std::fs::write(root.join("position.md"), "a position\n").unwrap()
    });
    let refused = |args: &[&str], says: &str| {
        let before = state(root);
        let run = propose(root, &[&["accept"], args].concat());
        assert!(!run.success(), "{args:?}: {}", run.stdout);
        assert!(run.stderr.contains(says), "{args:?}: {}", run.stderr);
        assert!(
            run.stderr.contains("Nothing was changed"),
            "{args:?}: {}",
            run.stderr
        );
        assert_eq!(state(root), before, "{args:?}");
    };
    refused(&[&from], "is not a draft on any open proposal");
    refused(&["main"], "is not a draft on any open proposal");
    refused(
        &[&named[0], &git(root, &["rev-parse", "HEAD"])],
        "is not a draft on any open proposal",
    );
    refused(&[&elector], "an elector's position");

    append(root, LONELY, "# an edit\n");
    refused(&[&named[1]], "uncommitted changes");
    git(root, &["checkout", "-q", "--", "."]);

    std::fs::write(root.join("staged.md"), "x\n").unwrap();
    git(root, &["add", "staged.md"]);
    refused(&[&named[1]], "staged.md");
    git(root, &["rm", "-q", "-f", "staged.md"]);

    let head = git(root, &["rev-parse", "HEAD"]);
    std::fs::write(root.join(".git/MERGE_HEAD"), format!("{head}\n")).unwrap();
    refused(&[&named[1]], "MERGE_HEAD exists");
    std::fs::remove_file(root.join(".git/MERGE_HEAD")).unwrap();

    git(root, &["checkout", "-q", "--detach"]);
    refused(&[&named[1]], "HEAD is detached");
}

// ── which finding a question is about (#2862, #2883) ──────────────────────────

/// Every draft of a dry run, as its verb and the words it quotes.
fn quoted(root: &Path) -> Vec<(String, String)> {
    let report = json(root, &["--dry-run"]);
    let rows = report["proposals"].as_array().unwrap().iter();
    let said = |p: &serde_json::Value, key: &str| p[key].as_str().unwrap().to_string();
    rows.map(|p| (said(p, "verb"), said(p, "detail"))).collect()
}

/// Whether the drafts are these, each a verb and a word its finding holds.
fn assert_quoted(root: &Path, want: &[(&str, &str)]) {
    let got = quoted(root);
    let same = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|((verb, said), (v, word))| verb == v && said.contains(word));
    assert!(same, "wanted {want:?}, got {got:?}");
}

fn undangle(root: &Path, target: &str) {
    let path = root.join(CITED);
    let text = std::fs::read_to_string(&path).unwrap();
    let edge = format!("  - target: ./{target}.yml\n    relationship: refines\n");
    assert!(text.contains(&edge), "{text}");
    std::fs::write(&path, text.replace(&edge, "")).unwrap();
}

/// `cited` holding an entry inside its limit, and after it one that ran out.
///
/// The file lists `gone-a` first. `gone-b` was blessed four corpus commits before it.
fn one_expired() -> tempfile::TempDir {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    dangle(root, "gone-b");
    commit(root, "establish: cited refines something missing");
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");
    for n in 0..3 {
        append(root, CITED, &format!("# remark {n}\n"));
        commit(root, "revise: a remark");
    }
    undangle(root, "gone-b");
    dangle(root, "gone-a");
    dangle(root, "gone-b");
    commit(root, "establish: another");
    common::run(root, &["lint", "--bless"]).ok();
    expire_after(root, 4);
    commit(root, "refresh: baseline");
    let lint = common::run(root, &["lint"]);
    assert!(
        lint.said().contains("0 introduced, 1 expired, 0 stale"),
        "{}",
        lint.said()
    );
    dir
}

/// Set the baseline's `expire_after`.
fn expire_after(root: &Path, commits: usize) {
    let path = root.join(".yidam/lint-baseline.yml");
    let text = std::fs::read_to_string(&path).unwrap();
    let clock = format!("\nexpire_after: {commits}\nviolations:");
    let set = text.replacen("\nviolations:", &clock, 1);
    assert_ne!(set, text);
    std::fs::write(path, set).unwrap();
}

/// The question is about the finding that fails the gate, and not about one of its check on the
/// node that the baseline forgives (#2883).
#[test]
fn a_question_is_about_the_finding_that_fails_the_gate() {
    let dir = one_dangling(true);
    let root = dir.path();
    dangle(root, "gone-b");
    commit(root, "establish: a second edge at nothing");
    assert_quoted(root, &[("open", "gone-b")]);

    let dir = one_expired();
    assert_quoted(dir.path(), &[("open", "gone-b")]);
}

/// One question for each check on a node, about the first finding that fails.
#[test]
fn two_failing_findings_of_a_check_get_one_question() {
    let dir = one_dangling(false);
    let root = dir.path();
    dangle(root, "gone-b");
    commit(root, "establish: a second edge at nothing");
    assert_quoted(root, &[("open", "gone-a")]);
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    assert_quoted(root, &[]);
}

/// A question about a fixed finding is retired while another of its check on the node fails, and
/// the one that fails is asked about in its place (#2883).
#[test]
fn a_question_is_retired_when_its_finding_is_fixed_and_another_still_fails() {
    let dir = one_dangling(false);
    let root = dir.path();
    dangle(root, "gone-b");
    commit(root, "establish: a second edge at nothing");
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    undangle(root, "gone-a");
    commit(root, "revise: the first edge goes");

    assert_quoted(root, &[("open", "gone-b"), ("close", "gone-a")]);
    assert!(propose(root, &[]).success());
    let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(message.contains(IN_THESE_WORDS), "{message}");
    assert!(
        message.contains("A [dangling-edge] finding there fails the gate"),
        "{message}"
    );
    let both = drafts(root);
    let take: Vec<&str> = std::iter::once("accept")
        .chain(both.iter().map(String::as_str))
        .collect();
    let run = propose(root, &take);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    let text = std::fs::read_to_string(root.join(CITED)).unwrap();
    assert_eq!(text.matches("check: dangling-edge").count(), 1, "{text}");
    assert_quoted(root, &[]);
}

/// A question a person reworded no longer holds its finding's words, so nothing says that its
/// finding is the fixed one. It stands while its check fails there, as a record and as the
/// paragraph an earlier release wrote.
#[test]
fn a_reworded_question_stands_while_its_check_still_fails() {
    let paragraph = |words: &str| {
        format!(
            "\n  Opened by `yidam propose` at abc1234 [dangling-edge] — target does not exist: \
             ./gone-a.yml. {words}\nproperties:"
        )
    };
    let framing = "What follows from that is unresolved here: `yidam propose` carries findings \
                   into the corpus and does not answer them. [open]";
    let asks_again: &[(&str, &str)] = &[("open", "gone-b"), ("close", "gone-a")];
    for (words, want) in [(framing, asks_again), ("I have looked. [open]", &[])] {
        let dir = one_dangling(false);
        let root = dir.path();
        dangle(root, "gone-b");
        undangle(root, "gone-a");
        let path = root.join(CITED);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replacen("properties:", &paragraph(words), 1)).unwrap();
        commit(root, "establish: a question an earlier release opened");
        assert_quoted(root, want);
    }

    let dir = one_dangling(false);
    let root = dir.path();
    dangle(root, "gone-b");
    commit(root, "establish: a second edge at nothing");
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    undangle(root, "gone-a");
    let path = root.join(CITED);
    let text = std::fs::read_to_string(&path).unwrap();
    let reworded = text.replace(
        "target does not exist",
        "I have looked, and it is not there",
    );
    assert_ne!(reworded, text);
    std::fs::write(&path, reworded).unwrap();
    commit(root, "revise: the question, by hand");
    assert_quoted(root, &[]);
}

/// A dated finding's words count the commits since, so they are never the ones its question was
/// opened with. The question stands all the same.
#[test]
fn a_dated_findings_question_stands_while_its_words_change() {
    let dir = fixture();
    let root = dir.path();
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    append(root, CITED, "# a remark\n");
    commit(root, "revise: a remark");
    assert_quoted(root, &[]);
}

/// A check this build did not ask, and one no build knows, say nothing of their findings, so
/// neither record is closed (#2862).
#[test]
fn a_record_whose_check_was_not_asked_is_not_closed() {
    let dir = fixture();
    let root = dir.path();
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    commit(root, "decide: no clock");
    assert_quoted(root, &[("close", "nothing links to this node")]);

    let path = root.join(LONELY);
    let asked = std::fs::read_to_string(&path).unwrap();
    // `unrecognized-verb` is asked under `--commits` alone, in every build.
    for check in ["unrecognized-verb", "a-check-no-build-knows"] {
        let other = asked.replace("check: orphan-in", &format!("check: {check}"));
        assert_ne!(other, asked);
        std::fs::write(&path, other).unwrap();
        commit(root, "revise: a record of another check");
        assert_quoted(root, &[]);
    }

    // A paragraph an earlier release wrote is held to the same.
    let held = asked.split("yidam:").next().unwrap();
    let paragraph = |check: &str| {
        held.replace(
            "properties:",
            &format!(
                "\n  Opened by `yidam propose` at abc1234 [{check}] — nothing links to this \
                 node. [open]\nproperties:"
            ),
        )
    };
    for (check, drafts) in [("orphan-in", 1), ("unrecognized-verb", 0)] {
        std::fs::write(&path, paragraph(check)).unwrap();
        commit(root, "revise: a paragraph");
        assert_eq!(quoted(root).len(), drafts, "{check}");
    }
}

// ── a draft that changes a threshold, and what `accept` says of it (#2890) ────

/// The paragraph `accept` prints for findings the drafts brought by changing a threshold.
const BY_A_THRESHOLD: &str = "these drafts brought, by changing";

/// A draft that lowers a threshold is taken, and the run says that it brought the failure. Where
/// the finding fails under the old threshold too, the clock brought it and the draft did not.
#[test]
fn accept_says_a_draft_that_lowers_a_threshold_brought_the_failure() {
    let clock = |root: &Path, n: usize| {
        let text = format!("[lint]\nescalate_after = {n}\n");
        std::fs::write(root.join(".yidam/config.toml"), text).unwrap();
    };
    // The draft's own commit touches the corpus, so the orphan is one commit older after it.
    for (before, brought) in [(None, true), (Some(3), true), (Some(2), false)] {
        let dir = fixture();
        let root = dir.path();
        match before {
            Some(n) => clock(root, n),
            None => std::fs::write(root.join(".yidam/config.toml"), "").unwrap(),
        }
        commit(root, "scaffold: another clock");
        assert_eq!(common::run(root, &["lint"]).code, 0);
        let draft = hand_drafted(root, "lower", |root| {
            clock(root, 1);
            append(root, CITED, "# a remark\n");
        });
        let run = accepted(root, &draft);
        assert!(run.stdout.contains(LONELY), "{}", run.stdout);
        assert_eq!(
            run.stdout.contains(BY_A_THRESHOLD),
            brought,
            "{before:?}: {}",
            run.stdout
        );
        assert_eq!(
            run.stdout.contains("did not bring"),
            !brought,
            "{before:?}: {}",
            run.stdout
        );
    }

    // The baseline's own clock.
    let dir = one_dangling(true);
    let root = dir.path();
    let run = accepted(
        root,
        &hand_drafted(root, "expire", |root| expire_after(root, 1)),
    );
    assert!(run.stdout.contains(BY_A_THRESHOLD), "{}", run.stdout);
    assert!(run.stdout.contains(CITED), "{}", run.stdout);
    assert!(!run.stdout.contains("did not bring"), "{}", run.stdout);
}

/// A finding that failed before the draft is not one the lower threshold brought.
#[test]
fn accept_tells_a_finding_a_threshold_brought_from_one_that_stood() {
    let dir = one_dangling(false);
    let root = dir.path();
    let draft = hand_drafted(root, "lower", |root| {
        std::fs::write(
            root.join(".yidam/config.toml"),
            "[lint]\nescalate_after = 1\n",
        )
        .unwrap();
    });
    let run = accepted(root, &draft);
    let (stood, brought) = run.stdout.split_once(BY_A_THRESHOLD).unwrap();
    assert!(
        stood.contains("red on 1 finding(s) these drafts did not bring"),
        "{stood}"
    );
    assert!(stood.contains(CITED) && !stood.contains(LONELY), "{stood}");
    assert!(
        brought.contains(LONELY) && !brought.contains(CITED),
        "{brought}"
    );
}

/// A blessing takes a stale entry out and leaves an expired one's clock as it was, so the advice
/// names what stays red.
#[test]
fn accept_says_a_blessing_does_not_clear_an_expired_finding() {
    let dir = one_expired();
    let root = dir.path();
    let run = accepted(
        root,
        &hand_drafted(root, "fix", |root| undangle(root, "gone-a")),
    );
    let (_, advice) = run.stdout.split_once("`yidam lint --bless`").unwrap();
    let (_, stays) = advice.split_once("Still red:").unwrap();
    assert!(stays.contains("gone-b.yml"), "{}", run.stdout);
    assert!(!stays.contains("gone-a.yml"), "{}", run.stdout);

    common::run(root, &["lint", "--bless"]).ok();
    let lint = common::run(root, &["lint"]);
    assert!(
        lint.said().contains("0 introduced, 1 expired, 0 stale"),
        "{}",
        lint.said()
    );
}

/// An expired entry forgives nothing, and it does not hold a second finding either.
#[test]
fn accept_refuses_a_second_finding_beside_an_expired_entry() {
    let dir = one_dangling(true);
    let root = dir.path();
    expire_after(root, 1);
    commit(root, "decide: one commit");
    let bad = hand_drafted(root, "bad", |root| dangle(root, "gone-b"));
    let before = state(root);
    let run = propose(root, &["accept", &bad]);
    run.refuted();
    assert!(run.stderr.contains("gone-b.yml"), "{}", run.stderr);
    assert!(!run.stderr.contains("gone-a.yml"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// Drafts named together are judged together: what one brings another can take away, and what
/// two bring is counted once for each.
#[test]
fn accept_counts_what_several_drafts_bring_across_them() {
    let two = |root: &Path, name: &str, first: &dyn Fn(&Path), second: &dyn Fn(&Path)| {
        let branch = format!("propose/{name}");
        git(root, &["switch", "-q", "-c", &branch]);
        let shas = [first, second].map(|edit| {
            edit(root);
            commit(root, "revise: by hand");
            git(root, &["rev-parse", "--short", "HEAD"])
        });
        git(root, &["switch", "-q", "main"]);
        shas
    };
    let add_b = |root: &Path| dangle(root, "gone-b");
    let add_c = |root: &Path| dangle(root, "gone-c");
    let fix_b = |root: &Path| undangle(root, "gone-b");

    let dir = one_dangling(true);
    let root = dir.path();
    let [b, c] = two(root, "both", &add_b, &add_c);
    let before = state(root);
    let run = propose(root, &["accept", &b, &c]);
    run.refuted();
    for brought in ["gone-b.yml", "gone-c.yml"] {
        assert_eq!(run.stderr.matches(brought).count(), 1, "{}", run.stderr);
    }
    assert!(!run.stderr.contains("gone-a.yml"), "{}", run.stderr);
    assert_eq!(state(root), before);

    let [b, fix] = two(root, "undone", &add_b, &fix_b);
    propose(root, &["accept", &b]).refuted();
    let run = propose(root, &["accept", &b, &fix]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("The gate passes"), "{}", run.stdout);
}

const NONE_FAILS: &str = "no finding is failing the gate";

/// A class file keeps its question while its check reports another finding there (RFC-0020). The
/// run says so, and does not say that nothing fails (#2922).
#[test]
fn a_class_file_finding_with_no_question_is_reported_with_the_one_that_stands() {
    let dir = fixture();
    let root = dir.path();
    std::fs::write(root.join(".yidam/config.toml"), "").unwrap();
    let class = root.join(".yidam/corpus/concept.ont.yml");
    let bound = |n: &str| format!("    cardinality: bogus-{n}\n");
    let second = format!(
        "  - relationship: near\n    target: concept\n    direction: out\n    description: Near.\n{}",
        bound("b")
    );
    append(
        root,
        ".yidam/corpus/concept.ont.yml",
        &(bound("a") + &second),
    );
    commit(root, "revise: two bad bounds");
    let skipped = |root: &Path| {
        json(root, &["--dry-run"])["skipped"]
            .as_array()
            .unwrap()
            .clone()
    };
    assert_quoted(root, &[("open", "bogus-a")]);
    assert!(skipped(root).is_empty(), "no question stands yet");
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());

    // The second is listed whether or not the finding the question is about still fails.
    let held = std::fs::read_to_string(&class).unwrap();
    let id = held.split("- id: ").nth(1).unwrap().lines().next().unwrap();
    let names_both = |root: &Path| {
        assert_quoted(root, &[]);
        let rows = skipped(root);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["check"], "edge-cardinality-invalid");
        assert_eq!(rows[0]["node"], ".yidam/corpus/concept.ont.yml");
        let reason = rows[0]["reason"].as_str().unwrap();
        let (fails, stands) = reason.split_once(id).unwrap();
        assert!(fails.contains("bogus-b"), "{reason}");
        assert!(stands.contains("bogus-a"), "{reason}");
        let text = propose(root, &["--dry-run"]).stdout;
        assert!(text.contains(reason), "{text}");
        assert!(text.contains("The gate is failing"), "{text}");
        assert!(!text.contains(NONE_FAILS), "{text}");
    };
    names_both(root);
    std::fs::write(&class, held.replacen(&bound("a"), "", 1)).unwrap();
    commit(root, "revise: the first is fixed");
    names_both(root);

    // With both fixed the question is retired, and then nothing fails.
    let held = std::fs::read_to_string(&class).unwrap();
    std::fs::write(&class, held.replacen(&bound("b"), "", 1)).unwrap();
    commit(root, "revise: and the second");
    assert_quoted(root, &[("close", "bogus-a")]);
    assert!(propose(root, &[]).success());
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    let text = propose(root, &["--dry-run"]).stdout;
    assert!(text.contains(NONE_FAILS), "{text}");
}

// ── a finding that names its line (#2937) ─────────────────────────────────────

const ENTRY: &str = ".yidam/catalog/d.md";

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A catalog entry whose prose links to each of `targets`, the first on line 7. An empty one is
/// a line with no link.
fn linking(targets: &[&str]) -> String {
    let links: String = targets
        .iter()
        .map(|t| match *t {
            "" => "\n".to_string(),
            t => format!("See [it]({t}).\n"),
        })
        .collect();
    format!("---\nname: d\nsummary: A source.\n---\n\n# D\n{links}")
}

/// A corpus where nothing fails but what a test adds.
fn quiet() -> tempfile::TempDir {
    let dir = fixture();
    put(dir.path(), ".yidam/config.toml", "");
    dir
}

/// Draft for real, and return what each commit does to each file: `M\t<path>`.
fn changed(root: &Path) -> Vec<String> {
    let run = propose(root, &[]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    let range = format!("HEAD..{}", branch(root));
    git(
        root,
        &["log", "--reverse", "--format=", "--name-status", &range],
    )
    .lines()
    .filter(|l| !l.is_empty())
    .map(str::to_string)
    .collect()
}

fn skipped(root: &Path) -> Vec<(String, String)> {
    let report = json(root, &["--dry-run"]);
    let rows = report["skipped"].as_array().unwrap();
    let text = |r: &serde_json::Value, key: &str| r[key].as_str().unwrap().to_string();
    rows.iter()
        .map(|r| (text(r, "node"), text(r, "reason")))
        .collect()
}

/// `lint` names the line, and the question goes in the file. No file is added.
#[test]
fn a_finding_that_names_its_line_is_asked_about_in_its_file() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./gone-a.md", "./gone-b.md"]));
    commit(root, "decide: a choice");
    let lint = common::Run::of(yidam().current_dir(root).args(["lint", "--format", "json"]));
    assert!(
        lint.stdout.contains(".yidam/catalog/d.md:7"),
        "{}",
        lint.stdout
    );

    // Two findings of one check on one file, on two lines: one question.
    assert_eq!(changed(root), [format!("M\t{ENTRY}")]);
    let message = git(root, &["log", "-1", "--format=%B", &branch(root)]);
    // `cluster land --drafts` refuses a draft whose trailer names anything but its path.
    let trailer = format!("Finding: broken-prose-link {ENTRY}\n");
    assert!(message.contains(&trailer), "{message}");
    assert!(propose(root, &["accept", &drafts(root)[0]]).success());
    let text = std::fs::read_to_string(root.join(ENTRY)).unwrap();
    assert_eq!(
        text.matches("check: broken-prose-link").count(),
        1,
        "{text}"
    );
    assert!(
        text.ends_with(
            &linking(&["./gone-a.md", "./gone-b.md"])["---\nname: d\nsummary: A source.\n".len()..]
        ),
        "{text}"
    );

    // The question stands, though its record moved the finding to another line.
    assert_quoted(root, &[]);
}

/// A node's question is not closed while the finding that raised it names a line of the node.
#[test]
fn a_question_stands_while_a_finding_on_a_line_of_its_node_does() {
    let dir = quiet();
    let root = dir.path();
    let entry = ".yidam/catalog/a-source.md";
    let body = |link: &str| format!("---\nname: a-source\n---\n\n# A source\n\n{link}\n");
    put(root, entry, &body("See [it](./gone-a.md)."));
    commit(root, "catalog: a source");
    let ours = |root: &Path| {
        let all = json(root, &["--dry-run"]);
        let rows = all["proposals"].as_array().unwrap().clone();
        let rows = rows.iter().filter(|p| p["check"] == "broken-prose-link");
        rows.map(|p| (p["verb"].clone(), p["node"].clone(), p["paths"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(ours(root), [("open".into(), entry.into(), [entry].into())]);
    assert!(propose(root, &[]).success());
    git(root, &["merge", "-q", "--ff-only", &branch(root)]);
    assert_eq!(ours(root), []);

    let held = std::fs::read_to_string(root.join(entry)).unwrap();
    put(
        root,
        entry,
        &held.replace("See [it](./gone-a.md).", "Gone."),
    );
    commit(root, "catalog: the link goes");
    assert_eq!(ours(root), [("close".into(), entry.into(), [entry].into())]);
}

/// A colon in a name is a name where the corpus holds that file, with a line after it or not.
#[cfg(unix)]
#[test]
fn a_file_with_a_colon_in_its_name_is_asked_about_itself() {
    let dir = quiet();
    let root = dir.path();
    let odd = ".yidam/catalog/a:7.md";
    put(root, odd, &linking(&["./gone-a.md"]));
    // What a split at the first colon, or a second one, would reach.
    put(root, ".yidam/catalog/a", "no question goes here\n");
    let node = ".yidam/corpus/concept/b:7.yml";
    let cited = std::fs::read_to_string(root.join(CITED)).unwrap();
    put(
        root,
        node,
        &format!("{cited}  - target: ./gone-c.yml\n    relationship: refines\n"),
    );
    commit(root, "establish: two odd names");
    // The node fails two checks, so it has two drafts.
    let mut files = changed(root);
    files.dedup();
    assert_eq!(files, [format!("M\t{odd}"), format!("M\t{node}")]);
}

/// The file an earlier release named after a line does not take the question for the file.
#[cfg(unix)]
#[test]
fn a_file_an_earlier_release_named_after_a_line_is_not_written_again() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./gone-a.md"]));
    put(root, ".yidam/catalog/d.md:7", "yidam:\n  findings: []\n");
    commit(root, "decide: a choice");
    assert_eq!(changed(root), [format!("M\t{ENTRY}")]);
}

/// What cannot hold a question is listed with the reason, once, and nothing is written.
#[test]
fn a_finding_on_a_file_that_cannot_hold_a_question_is_listed() {
    let dir = quiet();
    let root = dir.path();
    // No frontmatter, so the record would be text in the body that nothing reads.
    let bare = ".yidam/catalog/bare.md";
    put(
        root,
        bare,
        "# Bare\n\n[a](./gone-a.md)\n\n[b](./gone-b.md)\n",
    );
    // Outside `.yidam/`, where an uncommitted edit is not refused.
    put(
        root,
        "docs/x.md",
        "---\ntitle: X\n---\n\n[a](./gone-a.md)\n",
    );
    // On disk and in no commit.
    put(root, ".gitignore", ".yidam/catalog/private.md\n");
    put(
        root,
        ".yidam/catalog/private.md",
        &linking(&["./gone-a.md"]),
    );
    commit(root, "decide: a choice");

    let rows = skipped(root);
    let on = |node: &str| rows.iter().filter(|(n, _)| n == node).collect::<Vec<_>>();
    assert_eq!(on(bare).len(), 1, "{rows:?}");
    assert!(on(bare)[0].1.contains("no YAML"), "{rows:?}");
    for node in ["docs/x.md:5", ".yidam/catalog/private.md:7"] {
        assert_eq!(on(node).len(), 1, "{rows:?}");
        assert!(
            on(node)[0].1.contains("committed under `.yidam/`"),
            "{rows:?}"
        );
    }
    let run = propose(root, &[]);
    assert!(run.success(), "{}", run.stderr);
    assert!(run.stdout.contains("Nothing to propose"), "{}", run.stdout);
    assert_eq!(git(root, &["for-each-ref", "refs/heads/propose/"]), "");
}

/// A decline copied from `lint`, or from a draft an earlier release made, still holds.
#[test]
fn a_decline_that_names_a_line_holds_the_files_question_back() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./gone-a.md"]));
    let entry =
        |node: &str| format!("declines:\n  - node: {node}\n    finding: broken-prose-link\n");
    for node in [ENTRY.to_string(), format!("{ENTRY}:7")] {
        decline(root, "no", &entry(&node));
        let report = json(root, &["--dry-run"]);
        assert_eq!(report["proposals"], serde_json::json!([]), "{node}");
        assert_eq!(report["withheld"][0]["node"], ENTRY, "{report}");
        assert_eq!(report["skipped"], serde_json::json!([]), "{node}");
    }
}

/// A question adds lines above the finding, so `lint` calls it by another line. `accept` does not
/// charge the draft with that, whether the baseline holds the finding or not, and still refuses a
/// finding that is new to the file.
#[test]
fn accept_does_not_charge_a_draft_with_a_finding_whose_line_moved() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./gone-a.md"]));
    commit(root, "decide: a choice");
    let run = common::Run::of(yidam().current_dir(root).args(["lint", "--init-baseline"]));
    assert!(run.success(), "{}{}", run.stdout, run.stderr);
    append(root, ENTRY, "See [it](./gone-b.md).\n");
    commit(root, "revise: a second link");
    assert_quoted(root, &[("open", "gone-b")]);
    assert!(propose(root, &[]).success());

    let before = state(root);
    let third = hand_drafted(root, "third", |root| {
        put(
            root,
            ENTRY,
            &linking(&["./gone-c.md", "./gone-a.md", "./gone-b.md"]),
        );
    });
    let refused = propose(root, &["accept", &third]);
    assert!(!refused.success(), "{}", refused.stdout);
    // The new one, by the line `lint` gives.
    let named = "  [broken-prose-link] .yidam/catalog/d.md:7 — `./gone-c.md`";
    assert!(refused.stderr.contains(named), "{}", refused.stderr);
    assert_eq!(git(root, &["rev-parse", "HEAD"]), before.0);

    let run = propose(root, &["accept", &drafts(root)[0]]);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    // Both moved, and only the first had an entry to lose.
    assert!(
        run.stdout.contains("on 2 finding(s) these drafts moved"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("holds 1 of them"), "{}", run.stdout);
}

/// Write [`ENTRY`] linking `target` on line 7, with that finding in the baseline.
fn one_line_blessed(root: &Path, config: &str) {
    put(root, ".yidam/config.toml", config);
    put(root, ENTRY, &linking(&["./gone-a.md"]));
    commit(root, "catalog: a source");
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");
    let lint = common::run(root, &["lint"]);
    assert_eq!(lint.code, 0, "{}", lint.said());
}

/// An `accept` that puts the branch back over `named` and says nothing of `gone-a`.
fn refuses(root: &Path, named: &[&str], drafts: &[&str]) {
    let before = state(root);
    let run = propose(root, &[&["accept"], drafts].concat());
    run.refuted();
    for words in named {
        assert!(run.stderr.contains(words), "{}", run.stderr);
    }
    assert!(!run.stderr.contains("gone-a"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// A line that moved does not pay for a finding that is new, where the moved one was failing
/// already because its entry ran out.
#[test]
fn accept_refuses_a_new_finding_beside_an_expired_one_that_moved() {
    let dir = quiet();
    let root = dir.path();
    one_line_blessed(root, "");
    expire_after(root, 1);
    commit(root, "decide: one commit");
    let lint = common::run(root, &["lint"]);
    assert!(lint.said().contains("1 expired"), "{}", lint.said());
    // The new one below the line that moved, and on the line it left.
    for (name, links) in [
        ("below", ["", "./gone-a.md", "./gone-b.md"]),
        ("above", ["./gone-b.md", "./gone-a.md", ""]),
    ] {
        let bad = hand_drafted(root, name, |root| put(root, ENTRY, &linking(&links)));
        refuses(root, &["gone-b"], &[&bad]);
    }
}

/// The same from this command's own drafts: the question moves the line, and the withdrawal
/// takes out a node the same file links to in prose.
#[test]
fn accept_refuses_a_question_and_a_withdrawal_that_breaks_a_link_beside_it() {
    let dir = quiet();
    let root = dir.path();
    one_line_blessed(root, "[propose]\nwithdraw_uncited_after = 1\n");
    append(root, ENTRY, "See [it](../corpus/concept/lonely.yml).\n");
    expire_after(root, 1);
    commit(root, "decide: one commit");
    let made = changed(root);
    assert!(made.contains(&format!("D\t{LONELY}")), "{made:?}");
    assert!(made.contains(&format!("M\t{ENTRY}")), "{made:?}");
    let all = drafts(root);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    refuses(root, &["lonely.yml"], &all);
}

/// A finding fixed on one line does not pay for another on another line.
#[test]
fn accept_refuses_a_swap_across_lines() {
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        one_line_blessed(root, "");
        if !blessed {
            std::fs::remove_file(root.join(".yidam/lint-baseline.yml")).unwrap();
            commit(root, "refresh: no baseline");
        }
        let bad = hand_drafted(root, "swap", |root| {
            put(root, ENTRY, &linking(&["", "", "./gone-b.md"]));
        });
        refuses(root, &["d.md:9", "gone-b"], &[&bad]);
    }
}

/// A moved finding whose entry the draft took out is not forgiven by it.
#[test]
fn accept_refuses_a_moved_finding_whose_entry_a_draft_took_out() {
    let dir = quiet();
    let root = dir.path();
    one_line_blessed(root, "");
    let bad = hand_drafted(root, "bad", |root| {
        put(root, ENTRY, &linking(&["", "./gone-a.md"]));
        put(root, ".yidam/lint-baseline.yml", "violations: {}\n");
    });
    let before = state(root);
    let run = propose(root, &["accept", &bad]);
    run.refuted();
    assert!(run.stderr.contains("d.md:8"), "{}", run.stderr);
    assert_eq!(state(root), before);
}

/// A moved finding is said to have moved, with what a blessing costs. One that was failing with
/// no entry has nothing to lose.
#[test]
fn accept_says_a_finding_moved_and_what_a_blessing_costs() {
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        one_line_blessed(root, "");
        if !blessed {
            std::fs::remove_file(root.join(".yidam/lint-baseline.yml")).unwrap();
            commit(root, "refresh: no baseline");
        }
        let draft = hand_drafted(root, "move", |root| {
            put(root, ENTRY, &linking(&["", "", "./gone-a.md"]));
        });
        let run = accepted(root, &draft);
        let said = "red on 1 finding(s) these drafts moved to another line:\n  \
                    [broken-prose-link] .yidam/catalog/d.md:9 (was .yidam/catalog/d.md:7)\n";
        assert!(run.stdout.contains(said), "{}", run.stdout);
        assert!(!run.stdout.contains("did not bring"), "{}", run.stdout);
        assert!(!run.stdout.contains("no longer occur"), "{}", run.stdout);
        assert_eq!(run.stdout.contains("`since`"), blessed, "{}", run.stdout);
        assert_eq!(run.stdout.contains("`note`"), blessed, "{}", run.stdout);
    }
}

/// Two findings, where one moves onto the line the other left. Neither is new.
#[test]
fn accept_takes_a_draft_that_moves_one_finding_onto_the_line_of_another() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./gone-a.md", "./gone-b.md"]));
    commit(root, "catalog: a source");
    common::run(root, &["lint", "--bless"]).ok();
    commit(root, "refresh: baseline");
    let bad = hand_drafted(root, "bad", |root| {
        put(
            root,
            ENTRY,
            &linking(&["./gone-c.md", "./gone-a.md", "./gone-b.md"]),
        );
    });
    refuses(root, &["gone-c"], &[&bad]);
    let draft = hand_drafted(root, "move", |root| {
        put(root, ENTRY, &linking(&["", "./gone-a.md", "./gone-b.md"]));
    });
    let run = accepted(root, &draft);
    assert!(run.stdout.contains("d.md:9 (was"), "{}", run.stdout);
}

// ── a finding whose words count lines, and one that shares a line (#2966) ─────

/// A concept with a dangling edge, eleven lines long, which [`ENTRY`] cites past its end.
fn cites_past_the_end(root: &Path) {
    put(
        root,
        ".yidam/corpus/concept/x.yml",
        "class: concept\nlabel: X\ndescription: |\n  A concept. [verified]\nproperties:\n  \
         claim_tag: verified\nlinks:\n  - target: ../concept.ont.yml\n    relationship: \
         instance-of\n  - target: ./gone.yml\n    relationship: refines\n",
    );
    put(root, ENTRY, &linking(&["../corpus/concept/x.yml#L99"]));
}

/// The question on `x.yml` makes it longer, so what `lint` says of the citation counts other
/// lines, and the question on the entry moves it.
#[test]
fn accept_follows_a_finding_whose_words_count_lines() {
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        cites_past_the_end(root);
        commit(root, "catalog: a source");
        let lint = common::run(root, &["lint"]);
        assert!(lint.said().contains("(11 lines)"), "{}", lint.said());
        assert!(propose(root, &[]).success());
        let all = drafts(root);
        if blessed {
            common::run(root, &["lint", "--bless"]).ok();
            commit(root, "refresh: baseline");
        }
        assert_eq!(all.len(), 2, "{all:?}");
        let both: Vec<&str> = ["accept"]
            .into_iter()
            .chain(all.iter().map(String::as_str))
            .collect();
        let run = propose(root, &both);
        assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
        assert!(
            run.stdout.contains("(was .yidam/catalog/d.md:7)"),
            "{}",
            run.stdout
        );
        assert!(!run.stdout.contains("d.md:14\n"), "{}", run.stdout);
        let lint = common::run(root, &["lint"]);
        assert!(!lint.said().contains("(11 lines)"), "{}", lint.said());
        assert!(lint.said().contains("past the end"), "{}", lint.said());
    }
}

/// The question changes the line the finding is on and the count in its words at once.
#[test]
fn accept_takes_the_question_on_a_file_that_cites_itself() {
    let dir = quiet();
    let root = dir.path();
    put(root, ENTRY, &linking(&["./d.md#L99"]));
    commit(root, "catalog: a source");
    assert!(propose(root, &[]).success());
    let run = accepted(root, &drafts(root)[0]);
    assert!(
        run.stdout.contains("(was .yidam/catalog/d.md:7)"),
        "{}",
        run.stdout
    );
}

/// Which line a passage is on now is a measurement too. A citation that quotes other words is
/// another one, though it names the same lines.
#[test]
fn accept_follows_a_quoted_citation_whose_passage_moved_and_no_other() {
    let dir = quiet();
    let root = dir.path();
    // Both files at once: the citation on another line, and the passage it quotes on another.
    let write = |above: usize, words: &str| {
        let blank = "\n".repeat(above);
        let link = format!("It says \"The {words} passage of them all\" ([here](./e.md#L2)).");
        put(root, ENTRY, &format!("{}{blank}{link}\n", linking(&[])));
        let held = "The first passage of them all.\n\nThe second passage of them all.\n";
        let other = linking(&[]).replace("name: d", "name: e");
        put(
            root,
            ".yidam/catalog/e.md",
            &format!("{other}{blank}{held}"),
        );
    };
    write(0, "first");
    commit(root, "catalog: a source");
    let lint = common::run(root, &["lint"]);
    assert!(
        lint.said().contains("[slid-line-citation]"),
        "{}",
        lint.said()
    );
    assert!(lint.said().contains("is now at L7"), "{}", lint.said());
    let bad = hand_drafted(root, "other", |_| write(3, "second"));
    refuses(root, &["slid-line-citation", "d.md:10"], &[&bad]);
    let good = hand_drafted(root, "same", |_| write(3, "first"));
    let run = accepted(root, &good);
    assert!(run.stdout.contains("d.md:10 (was"), "{}", run.stdout);
}

/// [`ENTRY`] with a link on line 7 and one on line 9, and a draft that takes the second out and
/// puts the first on line 9 beside a new one.
fn sharing_a_line(root: &Path, first: &str, second: &str, new: &str, blessed: bool) -> String {
    put(root, ENTRY, &linking(&[first, "", second]));
    commit(root, "catalog: a source");
    if blessed {
        common::run(root, &["lint", "--bless"]).ok();
        commit(root, "refresh: baseline");
    }
    hand_drafted(root, "shared", |root| {
        let shared = format!("{first}) and [it]({new}");
        put(root, ENTRY, &linking(&["", "", &shared]));
    })
}

/// The one that went does not pay for the new one, and its entry does not forgive it.
#[test]
fn accept_refuses_a_new_finding_on_the_line_another_moved_to() {
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        let bad = sharing_a_line(root, "./gone-a.md", "./gone-b.md", "./gone-c.md", blessed);
        refuses(root, &["d.md:9", "gone-c"], &[&bad]);
    }
}

/// The same on the line that the moved finding left.
#[test]
fn accept_refuses_a_new_finding_on_a_line_the_file_moved_past() {
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        put(root, ENTRY, &linking(&["./gone-b.md", "./gone-a.md"]));
        commit(root, "catalog: a source");
        if blessed {
            common::run(root, &["lint", "--bless"]).ok();
            commit(root, "refresh: baseline");
        }
        let bad = hand_drafted(root, "bad", |root| {
            put(root, ENTRY, &linking(&["./gone-c.md", "", "./gone-a.md"]));
        });
        refuses(root, &["d.md:7", "gone-c"], &[&bad]);
    }
}

/// Both edges at once: the citation that moved also counts other lines, and the one beside it
/// is new.
#[test]
fn accept_refuses_a_new_citation_beside_one_whose_words_changed() {
    let x = "../corpus/concept/x.yml#L99";
    for blessed in [true, false] {
        let dir = quiet();
        let root = dir.path();
        cites_past_the_end(root);
        let bad = sharing_a_line(root, x, "./d.md#L98", "./d.md#L97", blessed);
        let grown = hand_drafted(root, "grown", |root| {
            append(root, ".yidam/corpus/concept/x.yml", "# one\n# two\n");
        });
        let before = state(root);
        let run = propose(root, &["accept", &bad, &grown]);
        run.refuted();
        assert!(
            run.stderr.contains("d.md:9 — `./d.md#L97`"),
            "{}",
            run.stderr
        );
        assert!(!run.stderr.contains("x.yml#L99"), "{}", run.stderr);
        assert_eq!(state(root), before);
    }
}

/// Nothing would close a question there, and a lander refuses the draft (#2963).
#[test]
fn a_finding_on_a_file_no_lander_takes_is_listed() {
    let dir = quiet();
    let root = dir.path();
    let record = ".yidam/decisions/d.md";
    put(root, record, &linking(&["./gone-a.md"]));
    put(root, ENTRY, &linking(&["./gone-a.md"]));
    commit(root, "decide: a choice");
    assert_eq!(changed(root), [format!("M\t{ENTRY}")]);
    let rows = skipped(root);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, record);
    assert!(rows[0].1.contains("decision record"), "{rows:?}");
}

// ── a question in a decision record (#2963) ───────────────────────────────────

const RECORD: &str = ".yidam/decisions/d.yml";

/// A decision record whose summary links to each of `targets`, and what a rewrite of the whole
/// file would lose.
fn deciding(targets: &[&str]) -> String {
    let links: String = targets
        .iter()
        .map(|t| format!("  See [it]({t}).\n"))
        .collect();
    format!("id: d\nsummary: |   # as it was said\n  A choice.\n{links}\n# Who asked.\nby: me\n")
}

/// Take every draft of a run, and return the record as they leave it.
fn taken(root: &Path) -> String {
    assert!(propose(root, &[]).success());
    let all = drafts(root);
    let args: Vec<&str> = std::iter::once("accept")
        .chain(all.iter().map(String::as_str))
        .collect();
    let run = propose(root, &args);
    assert!(run.success(), "{}\n{}", run.stdout, run.stderr);
    std::fs::read_to_string(root.join(RECORD)).unwrap()
}

/// The question goes in, stands, is retired once its finding is fixed, and leaves the record as
/// it was. The other finding of its check there is then asked about.
#[test]
fn a_question_in_a_decision_record_is_closed_once_its_finding_is_fixed() {
    let dir = quiet();
    let root = dir.path();
    put(root, RECORD, &deciding(&["./gone-a.md", "./gone-b.md"]));
    commit(root, "decide: a choice");
    assert_quoted(root, &[("open", "gone-a")]);
    let held = taken(root);
    assert!(
        held.starts_with(&deciding(&["./gone-a.md", "./gone-b.md"])),
        "{held}"
    );
    assert_quoted(root, &[]);

    put(
        root,
        RECORD,
        &held.replace("  See [it](./gone-a.md).\n", ""),
    );
    commit(root, "decide: one link goes");
    assert_quoted(root, &[("open", "gone-b"), ("close", "gone-a")]);
    let held = taken(root);
    assert_eq!(
        held.matches("check: broken-prose-link").count(),
        1,
        "{held}"
    );

    put(
        root,
        RECORD,
        &held.replace("  See [it](./gone-b.md).\n", ""),
    );
    commit(root, "decide: the other link goes");
    assert_quoted(root, &[("close", "gone-b")]);
    assert_eq!(taken(root), deciding(&[]));
    assert!(common::run(root, &["lint"]).success());
}

/// A question an earlier release wrote, whose finding was fixed before this one could close it.
#[test]
fn a_question_already_in_a_decision_record_is_closed() {
    let dir = quiet();
    let root = dir.path();
    let id = "1c7300201a48";
    let block = |id: &str, more: &str| {
        format!(
            "yidam:\n{more}  findings:\n    - id: {id}\n      check: broken-prose-link\n      \
             opened_at: abc1234\n      detail: 'a fixed finding'\n      standing: open\n"
        )
    };
    put(root, RECORD, &(deciding(&[]) + &block(id, "")));
    commit(root, "decide: a choice");
    assert_quoted(root, &[("close", "a fixed finding")]);

    // What a person wrote in the block, or reworded, is left and listed.
    for theirs in [block(id, "  # Mine.\n"), block("0123456789ab", "")] {
        put(root, RECORD, &(deciding(&[]) + &theirs));
        commit(root, "decide: a note");
        assert_quoted(root, &[]);
        let rows = skipped(root);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].0, RECORD);
        assert!(rows[0].1.contains("is a person's"), "{rows:?}");
    }

    // Nor is a question written into such a block, and the finding is listed.
    put(
        root,
        RECORD,
        &(deciding(&["./gone-a.md"]) + "yidam:\n  # Mine.\n  findings: []\n"),
    );
    commit(root, "decide: a link");
    assert_quoted(root, &[]);
    let rows = skipped(root);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].1.contains("something else in it"), "{rows:?}");
}

/// A baselined finding is held to the baseline's limit by counting commits. With one of them
/// unread nothing had an age, and `accept` moved the branch (#3138).
#[test]
fn accept_refuses_where_git_cannot_count_the_commits_a_limit_counts() {
    let dir = one_dangling(true);
    let root = dir.path();
    let draft = hand_drafted(root, "good", |root| {
        node(root, "concept", "another", "One more. [verified]", &[]);
    });
    let lost = git(root, &["rev-parse", "HEAD~2:.yidam/corpus/concept"]);
    std::fs::remove_file(root.join(format!(".git/objects/{}/{}", &lost[..2], &lost[2..]))).unwrap();
    let before = git(root, &["rev-parse", "HEAD"]);
    let run = propose(root, &["accept", &draft]);
    run.failed();
    let said = "git could not be asked for the corpus's commits";
    assert!(run.stderr.contains(said), "{}", run.said());
    assert_eq!(git(root, &["rev-parse", "HEAD"]), before);
}
