//! The committed goal set, held to the corpus it names.
//!
//! `.yidam/bench/goals.yml` is the fixed input to `yidam bench`, and #264's whole argument
//! for committing it is that a goal set chosen after the results measures the chooser. That
//! only holds while the file stays *true*: a goal whose expected answer names a node that no
//! longer exists scores zero recall for both arms and looks like a finding about traversal.
//!
//! `yidam rename` moves a node and rewrites every edge into it. It does not know about this
//! file. Nor does deleting a node. So the drift is silent, it is in the direction of "the
//! benchmark got worse", and nothing else would catch it.
//!
//! The flat arm over a vector index is not exercised here. It needs `--features index` and
//! a model download, and PR CI runs neither. What *is* exercised is the refusal — without
//! `--keyword`, a corpus with no index must decline to publish a number rather than
//! benchmark against keyword search — and `--keyword`, which measures keyword search on
//! purpose and says so in the report.

use crate::common;

use crate::common::yidam;
use std::path::{Path, PathBuf};

use common::{repo_root, tracked_under};

const EXAMPLE: &str = "examples/streamflow/";

fn goals_path(root: &Path) -> PathBuf {
    root.join(EXAMPLE).join(".yidam/bench/goals.yml")
}

/// RFC-0018's lexing rule: split on whitespace that is not inside `"…"` or `[…]`.
///
/// Written out here rather than imported because there is nothing to import yet — the
/// executor is #261. When it lands, this should be deleted in favour of its lexer, or the
/// two will come to disagree about what a query says.
fn tokens(query: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut depth) = (Vec::new(), String::new(), false, 0usize);
    for ch in query.chars() {
        match ch {
            '"' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
        if ch.is_whitespace() && !quoted && depth == 0 {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[test]
fn the_committed_goal_set_parses() {
    let root = repo_root();
    let text = std::fs::read_to_string(goals_path(&root)).expect("the example's goal set");
    let set = yidam::parse_bench_goals(&text).expect("the committed goal set must parse");
    assert!(
        set.goals.len() >= 5,
        "a goal set small enough to prove nothing: {} goal(s)",
        set.goals.len()
    );
}

/// The drift guard this file exists for.
#[test]
fn every_expected_answer_names_a_node_that_exists() {
    let root = repo_root();
    let corpus = root.join(EXAMPLE).join(".yidam/corpus");
    let text = std::fs::read_to_string(goals_path(&root)).unwrap();
    let set = yidam::parse_bench_goals(&text).unwrap();

    let mut missing = Vec::new();
    for goal in &set.goals {
        for expected in &goal.expect {
            if !corpus.join(expected).is_file() {
                missing.push(format!("{}: {expected}", goal.id));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "goals expect nodes the corpus does not have — a renamed or deleted node scores as \
         a traversal finding: {missing:?}"
    );
}

/// Both arms must be able to reach every expected answer *in principle*, or the goal is
/// measuring the corpus rather than the arms.
///
/// Weaker than checking the queries execute — there is no executor yet (#261) — but it
/// catches the case that matters: an `expect` set naming a node of a class the anchored
/// query's last step could never return.
#[test]
fn every_anchored_query_ends_on_the_class_its_answer_belongs_to() {
    let root = repo_root();
    let text = std::fs::read_to_string(goals_path(&root)).unwrap();
    let set = yidam::parse_bench_goals(&text).unwrap();

    let mut wrong = Vec::new();
    for goal in &set.goals {
        let Some(query) = &goal.anchored else {
            continue;
        };
        // The terminal step is the last token, and RFC-0018's rule is to split on whitespace
        // **that is not inside `"…"` or `[…]`**. Splitting naively takes `components"` out of
        // `concept~"…slow and fast components"` and calls it a class — which this test did,
        // and reported as a defect in the goal set.
        let last = tokens(query).pop().unwrap_or_default();
        let class = last
            .split(['~', '['])
            .next()
            .unwrap_or_default()
            .to_string();
        if class.is_empty() || class == "*" {
            continue;
        }
        for expected in &goal.expect {
            let actual = expected.split('/').next().unwrap_or_default();
            if actual != class {
                wrong.push(format!(
                    "{}: ends on `{class}` but expects {expected}",
                    goal.id
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "an anchored query whose last step cannot return its own expected answer: {wrong:?}"
    );
}

/// The example's tracked files in a scratch repository: no index, and no remote one declared.
fn staged_example() -> tempfile::TempDir {
    let root = repo_root();
    let dir = tempfile::tempdir().unwrap();
    for tracked in tracked_under(&root, EXAMPLE) {
        let to = dir.path().join(tracked.strip_prefix(EXAMPLE).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&tracked), &to).unwrap();
    }
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.email", "bench@yidam.test"],
        vec!["config", "user.name", "Bench"],
        vec!["add", "-A"],
        vec!["commit", "-qm", "chore: genesis — bench"],
    ] {
        common::git::git(dir.path(), &args);
    }
    dir
}

fn bench(dir: &Path, args: &[&str]) -> std::process::Output {
    yidam()
        .arg("bench")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// A benchmark that quietly measured keyword search would report a number about nothing.
#[test]
fn bench_refuses_when_the_flat_arm_would_be_keyword_search() {
    let dir = staged_example();
    let out = bench(dir.path(), &[]);

    // Refused in every build: the copy above is tracked files only, so it has no index and
    // declares no remote one, and both `vector-read` and the build without it read that as
    // keyword search. A build that answered here would be the regression this test is named
    // for, so a success is a failure rather than a skip (#1621).
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "bench measured a corpus with no index instead of refusing:\n{}{stderr}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        stderr.contains("keyword search"),
        "bench must name the reason it will not measure: {stderr}"
    );
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("mean precision"),
        "a refusal must not also print a score"
    );
    assert!(
        stderr.contains("--keyword"),
        "the refusal must name the flag that measures keyword search on purpose: {stderr}"
    );
}

/// The committed negative goal, run end to end (#1907).
///
/// Under `--keyword`, because that needs no index and no model, and because the goal's entry
/// step carries no anchor text: the anchored arm's answer is the same on every route. What
/// this holds is the part the unit tests cannot — that the query engine's absence reaches the
/// report, by the code the goal names, and that the goal moves none of the means.
#[test]
fn the_committed_negative_goal_passes_on_the_anchored_arm_and_stays_out_of_the_means() {
    let dir = staged_example();
    let out = bench(dir.path(), &["--keyword", "--format", "json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a JSON report");
    let goals = json["goals"].as_array().expect("goals");
    let negative: Vec<&serde_json::Value> = goals
        .iter()
        .filter(|g| !g["expect_absent"].is_null())
        .collect();
    assert_eq!(
        negative.len(),
        1,
        "the example commits one negative goal: {json}"
    );
    let goal = negative[0];
    assert_eq!(goal["counts_toward_ratio"], false);
    assert_eq!(
        goal["anchored"]["absence"], goal["expect_absent"],
        "the anchored arm gave another reason, or none: {goal}"
    );
    assert_eq!(goal["anchored"]["negative"], "pass", "{goal}");
    assert!(goal["anchored"]["precision"].is_null(), "{goal}");
    // Keyword search matches the words the question shares with the value the stations do
    // publish, and so hands back nodes for a question that has no answer.
    assert_eq!(goal["flat"]["negative"], "fail", "{goal}");
    assert!(goal["full_scan"].get("negative").is_none(), "{goal}");

    let summary = &json["summary"];
    assert_eq!(summary["negative"]["goals"], 1);
    assert_eq!(summary["negative"]["anchored_passed"], 1);
    assert_eq!(summary["negative"]["flat_passed"], 0);
    let counted =
        summary["compared"].as_u64().unwrap() + summary["reported_only"].as_u64().unwrap();
    assert_eq!(
        counted as usize,
        goals.len() - 1,
        "a negative goal is counted on its own line and in neither of the others: {summary}"
    );
}

/// The reports `bench` prints, held to `report.schema.json` (#2747): over a goal set, over the
/// generated corpora of `--scaling`, and the manifest of one of them under `--write`.
#[test]
fn every_bench_report_carries_what_the_contract_declares() {
    let dir = staged_example();
    let docs: Vec<serde_json::Value> = [
        &["--keyword"][..],
        &["--scaling"],
        &["--scaling", "--write", "written", "--corpus", "tiny"],
    ]
    .iter()
    .map(|args| {
        let out = bench(dir.path(), &[args, &["--format", "json"][..]].concat());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {stderr}");
        serde_json::from_slice(&out.stdout).expect("a JSON report")
    })
    .collect();
    common::assert_emits("bench", &docs, &[]);
    // The negative goal again, asked in words no node has, and naming another reason than the one
    // the corpus gives.
    let goals = dir.path().join(".yidam/bench/goals.yml");
    let text = std::fs::read_to_string(&goals).unwrap();
    let text = text
        .replace("flat: cubic metres per second", "flat: zzqx")
        .replace(
            "expect_absent: predicate-unsatisfied",
            "expect_absent: no-match",
        );
    std::fs::write(&goals, text).unwrap();
    let out = bench(dir.path(), &["--keyword", "--format", "json"]);
    let missed = serde_json::from_slice(&out.stdout).expect("a JSON report");
    let docs = [docs, vec![missed]].concat();
    // The reason a flat arm's verdict is `not-applicable`, which only an index run gives: an index
    // always answers. No index is built here.
    common::assert_shape(
        "bench",
        &docs,
        &[
            "bench_flat_arm.negative_reason",
            "goals[].flat.negative_reason",
            "goals[].flat.negative = not-applicable",
            "retrieval = index",
        ],
    );
}

/// `--keyword` is the measurement the refusal above declines to take by accident (#1672).
///
/// The same staged corpus, with no index and no model, now runs: every arm that resolves
/// text goes through keyword search, and the report says so in its own field.
#[test]
fn bench_keyword_measures_the_keyword_arm_on_a_corpus_with_no_index() {
    let dir = staged_example();
    let out = bench(dir.path(), &["--keyword", "--format", "json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "bench --keyword refused a corpus it exists to measure: {stderr}"
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a JSON report");
    assert_eq!(
        json["retrieval"], "keyword",
        "the report must say which arm it measured"
    );
    let goals = json["goals"].as_array().expect("goals");
    assert!(!goals.is_empty(), "no goals measured");
    let ran = goals.iter().filter(|g| g["flat"]["ran"] == true).count();
    assert!(
        ran > 0,
        "no flat arm ran, so nothing was measured against `expect`: {json}"
    );
    assert!(
        json["summary"]["flat_mean_recall"].is_number(),
        "a measurement with no score: {}",
        json["summary"]
    );

    let text = bench(dir.path(), &["--keyword"]);
    assert!(text.status.success());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.starts_with("retrieval: keyword search (--keyword), not the index\n"),
        "the text report must open by naming the arm:\n{text}"
    );
}

/// A benchmark is not an agent (#2104): a corpus that declares a call record must not have a
/// `bench` run appended to it, or the flat arm's `retrieve` calls count as usage and the
/// anchored arm, which bypasses `tools::call`, is absent from the same record.
#[test]
fn bench_writes_nothing_to_the_call_record() {
    let dir = staged_example();
    let config = dir.path().join(".yidam/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    assert!(
        !text.contains("[serve]"),
        "the example grew a [serve] table; fold `record = true` into it"
    );
    text.push_str("\n[serve]\nrecord = true\n");
    std::fs::write(&config, text).unwrap();
    let ignore = dir.path().join(".gitignore");
    let mut ignored = std::fs::read_to_string(&ignore).unwrap_or_default();
    ignored.push_str("\n.yidam/record/\n");
    std::fs::write(&ignore, ignored).unwrap();

    let out = bench(dir.path(), &["--keyword"]);
    assert!(
        out.status.success(),
        "bench --keyword failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record = dir.path().join(".yidam/record/calls.jsonl");
    let lines = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        lines.trim().is_empty(),
        "bench appended to the call record, so a benchmark run reads as usage:\n{lines}"
    );
}

/// `--scaling` holds the only recorded baseline; a keyword run must not be read against it.
#[test]
fn bench_keyword_refuses_scaling() {
    let dir = staged_example();
    let out = bench(dir.path(), &["--keyword", "--scaling"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "--keyword --scaling ran: {stderr}");
    assert!(
        stderr.contains("--scaling") && stderr.contains("separately"),
        "the refusal must say why: {stderr}"
    );
}

/// **`lint` reads the question set of every example that ships one (#2141).**
///
/// An example whose gate reports nothing proves its set is true only if the gate read it. So
/// each set gains one question citing a node that does not exist, in a copy, and `lint` has to
/// name it.
#[test]
fn lint_reads_the_question_set_of_every_example_that_ships_one() {
    const PROBE: &str = "\n  - id: probe-cites-nothing\n    question: Is this set read?\n    \
                         kind: lookup\n    cites: [probe/no-such-node]\n";
    let mut read = 0;
    for name in common::examples() {
        let example = common::Example::materialize(&name);
        let set = example.path().join(".yidam/bench/questions.yml");
        let Ok(committed) = std::fs::read_to_string(&set) else {
            continue;
        };
        std::fs::write(&set, committed + PROBE).unwrap();
        let (stdout, stderr, _) = example.run(&["lint"]);
        assert!(
            stdout.contains("question-cite-unresolved") && stdout.contains("probe/no-such-node"),
            "{name}: lint did not read its question set\n{stdout}{stderr}"
        );
        read += 1;
    }
    assert!(read > 1, "only {read} example(s) ship a question set");
}
