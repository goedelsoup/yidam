//! Every shipped `.yidam/bench/questions.yml` is true of the corpus it sits in (#2638).
//!
//! A question set is the yardstick RFC-0098's phase 0 is read against, and it is written by
//! hand. `parse_bench_questions` holds a file to its own shape and reads no corpus, so it
//! cannot see the three ways a set goes wrong against one:
//!
//! - a `cites` entry names a node that was renamed or never existed, so no answer can be
//!   scored right;
//! - a `numeric` question's `value` is in none of the nodes it cites, so exact match is
//!   measuring the author's memory;
//! - a `standing` question requires `open` of nodes that make no open claim, so an honest
//!   answer is scored as a failure.
//!
//! A question's `also` sets are held to the same three, each alone (#2650).
//!
//! Each is a wrong number in a report, not an error, and each arrives silently when a corpus
//! is edited after its set was written. This is the gate that says so at the edit.
//!
//! It reads tracked files and nothing else. The standing check looks for the tag's opening,
//! `[open` or `[inference`, in the cited files. That is coarser than the claim parser and
//! errs toward passing: it is here to catch a set that names the wrong node, not to re-lint
//! the corpus.

use std::collections::BTreeSet;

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

#[test]
fn every_shipped_question_set_is_true_of_its_corpus() {
    let root = repo_root();
    let mut wrong = Vec::new();
    for (name, path) in shipped_sets() {
        let text = std::fs::read_to_string(root.join(&path)).unwrap();
        let set = match yidam::parse_bench_questions(&text) {
            Ok(set) => set,
            Err(e) => {
                wrong.push(format!("{path}: {e}"));
                continue;
            }
        };
        if set.corpus != name {
            wrong.push(format!(
                "{path}: declares `corpus: {}` and sits in `{name}`",
                set.corpus
            ));
        }
        let corpus = format!("examples/{name}/.yidam/corpus/");
        let nodes: BTreeSet<String> = tracked_under(&root, &corpus).into_iter().collect();
        for q in &set.questions {
            // Each set is held to the corpus alone. An alternative that passes only with a
            // node borrowed from another set is not one.
            for cites in q.citation_sets() {
                let mut cited_text = String::new();
                for cite in cites {
                    let file = format!("{corpus}{cite}.yml");
                    if nodes.contains(&file) {
                        cited_text.push_str(&std::fs::read_to_string(root.join(&file)).unwrap());
                    } else {
                        wrong.push(format!(
                            "{path}: `{}` cites `{cite}`, and {file} is not tracked",
                            q.id
                        ));
                    }
                }
                // Case is ignored, as the scorer ignores it: a node may open a sentence with
                // "Two".
                let lowered = cited_text.to_lowercase();
                if !q.value.is_empty()
                    && !q.value.iter().any(|v| lowered.contains(&v.to_lowercase()))
                {
                    wrong.push(format!(
                        "{path}: `{}` expects one of {:?}, and none is in {cites:?}",
                        q.id, q.value
                    ));
                }
                if let Some(standing) = &q.standing {
                    if !cited_text.contains(&format!("[{standing}")) {
                        wrong.push(format!(
                            "{path}: `{}` requires `{standing}`, and no node of {cites:?} makes \
                             a claim at it",
                            q.id
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
