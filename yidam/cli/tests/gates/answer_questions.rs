//! Every shipped `.yidam/bench/questions.yml` is true of the corpus it sits in (#2638).
//!
//! A question set is the yardstick RFC-0098's phase 0 is read against, and it is written by
//! hand. What makes one false of its corpus is `lint`'s to say, and
//! `src/cmd/lint/questions.rs` says it: a cited node that does not exist, a `value` no cited
//! node states, a `standing` no cited node claims at, a `multi-hop` question no links join.
//! This gate runs those checks over each example, so an example and a derived repository are
//! held to one rule (#2654).
//!
//! It adds what `lint` cannot know. An example is staged from its **tracked** files, so a node
//! somebody forgot to commit is missing here as it will be for everybody else. The `corpus:` a
//! set declares is the example's directory. And a warning fails here: a shipped set has no
//! reworded node to excuse it.

use std::collections::BTreeSet;
use std::path::Path;

use crate::common;

use common::{examples, repo_root, tracked_under};

/// The examples that carry a question set, with the tracked path of each.
fn shipped_sets() -> Vec<(String, String)> {
    examples()
        .into_iter()
        .filter_map(|name| {
            let path = format!(
                "examples/{name}/.yidam/bench/{}",
                yidam::BENCH_QUESTIONS_FILE
            );
            let tracked = tracked_under(&repo_root(), &path);
            tracked.contains(&path).then_some((name, path))
        })
        .collect()
}

#[test]
fn at_least_one_example_ships_a_question_set() {
    assert!(
        !shipped_sets().is_empty(),
        "no example carries .yidam/bench/{} — every test below would pass over nothing",
        yidam::BENCH_QUESTIONS_FILE
    );
}

/// The tracked files of example `name`, in a directory of their own.
fn staged(name: &str) -> tempfile::TempDir {
    let root = repo_root();
    let example = format!("examples/{name}/");
    let tmp = tempfile::tempdir().unwrap();
    for path in tracked_under(&root, &format!("{example}.yidam/")) {
        let to = tmp.path().join(path.strip_prefix(&example).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&path), &to).unwrap_or_else(|e| panic!("copy {path}: {e}"));
    }
    tmp
}

/// Every finding of the question checks over the repository at `root`, whatever its severity.
fn findings(root: &Path) -> Vec<String> {
    yidam::question_set_checks(root)
        .iter()
        .flat_map(|c| {
            c.violations
                .iter()
                .map(|v| format!("[{}] {}: {}", c.id, v.node, v.detail))
        })
        .collect()
}

#[test]
fn every_shipped_question_set_is_true_of_its_corpus() {
    let mut wrong = Vec::new();
    for (name, path) in shipped_sets() {
        let tmp = staged(&name);
        wrong.extend(
            findings(tmp.path())
                .iter()
                .map(|f| format!("examples/{name}: {f}")),
        );
        let text = std::fs::read_to_string(repo_root().join(&path)).unwrap();
        if let Ok(set) = yidam::parse_bench_questions(&text) {
            if set.corpus != name {
                wrong.push(format!(
                    "{path}: declares `corpus: {}` and sits in `{name}`",
                    set.corpus
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The gate above passes over a true set, so it would pass over a check that reads nothing.
/// Each fault it is there for is made in a shipped example and has to be found.
#[test]
fn a_fault_made_in_a_shipped_example_is_found() {
    let set = format!(".yidam/bench/{}", yidam::BENCH_QUESTIONS_FILE);
    let edit = |root: &Path, rel: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        assert!(text.contains(from), "{rel} does not hold {from:?}");
        std::fs::write(root.join(rel), text.replace(from, to)).unwrap();
    };
    let mut missed = Vec::new();
    for (name, _) in shipped_sets() {
        let text = std::fs::read_to_string(staged(&name).path().join(&set)).unwrap();
        let questions = yidam::parse_bench_questions(&text).unwrap().questions;
        let mut expect = |root: &Path, check: &str, id: &str, fault: &str| {
            let found = findings(root);
            let says =
                |f: &String| f.starts_with(&format!("[{check}]")) && f.contains(&format!("`{id}`"));
            if !found.iter().any(says) {
                missed.push(format!("{name}: {fault} for `{id}`, and found {found:#?}"));
            }
        };
        for q in &questions {
            for cites in q.citation_sets() {
                let node = |cite: &String| format!(".yidam/corpus/{cite}.yml");
                let tmp = staged(&name);
                std::fs::remove_file(tmp.path().join(node(&cites[0]))).unwrap();
                expect(
                    tmp.path(),
                    "question-cite-unresolved",
                    &q.id,
                    "a node removed",
                );

                // The cited nodes with their words taken out: no value and no claim is left.
                if q.value.is_empty() && q.standing.is_none() {
                    continue;
                }
                let tmp = staged(&name);
                for cite in cites {
                    std::fs::write(tmp.path().join(node(cite)), "class: emptied\n").unwrap();
                }
                expect(
                    tmp.path(),
                    "question-unsupported",
                    &q.id,
                    "its nodes emptied",
                );
            }
        }
        let tmp = staged(&name);
        edit(tmp.path(), &set, "questions:", "questions: [");
        let found = findings(tmp.path());
        if found.len() != 1 || !found[0].starts_with("[question-set-malformed]") {
            missed.push(format!(
                "{name}: a set that does not parse, and found {found:#?}"
            ));
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// With no shipped `also`, the per-set loop above would only ever run once per question.
#[test]
fn some_shipped_question_names_an_alternative_set() {
    let root = repo_root();
    let named = shipped_sets().into_iter().any(|(_, path)| {
        let text = std::fs::read_to_string(root.join(&path)).unwrap();
        yidam::parse_bench_questions(&text)
            .is_ok_and(|set| set.questions.iter().any(|q| !q.also.is_empty()))
    });
    assert!(named, "no shipped question set uses `also`");
}

/// A set that held one kind would report four measures of the five as 0/0.
#[test]
fn every_shipped_question_set_asks_each_kind() {
    let root = repo_root();
    for (_, path) in shipped_sets() {
        let text = std::fs::read_to_string(root.join(&path)).unwrap();
        let Ok(set) = yidam::parse_bench_questions(&text) else {
            continue; // reported by the test above, with the parser's reason
        };
        let asked: BTreeSet<&str> = set.questions.iter().map(|q| q.kind.as_str()).collect();
        for kind in ["lookup", "multi-hop", "numeric", "standing", "unanswerable"] {
            assert!(asked.contains(kind), "{path} asks no `{kind}` question");
        }
    }
}
