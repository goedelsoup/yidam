//! `.yidam/bench/goals.yml` held to the corpus beside it (#2902).
//!
//! A goal expects nodes by id, and `rename` and `migrate` carry those ids along (#2718). A node
//! that is deleted, or moved by hand, leaves the goal naming nothing, and `bench` then scores
//! every arm against an answer none can give. `bench` says so in its own report. This says so at
//! the edit.
//!
//! # What counts as gone
//!
//! There is no file for the id. A node whose file does not parse is there, and `malformed-yaml`
//! reports it. A goal may also name a node of a dependency, as `query` prints it
//! (`pkg::class/name`) or by its path under `.yidam/tonpa/`. That one is looked for in the
//! installed copy. Where the dependency is declared and cannot be read here, nothing is known of
//! its nodes, so nothing is reported: `tonpa verify` and `doctor` report the dependency.
//!
//! # What else is reported
//!
//! A goal set that cannot be read, because no other check reads the file and silence would say
//! that every goal had been held. A goal with neither `expect` nor `expect_absent` is one such set:
//! the reader refuses it. A negative goal expects no node, and has nothing to hold.

use super::input::Input;
use super::model::{Check, CheckSpec, FixEdit, Severity, Violation};
use super::moves::{self, Step, Went};
use crate::cmd::bench::{questions::question_line, read_goals, Goal, GoalSet, GOALS_FILE};
use crate::cmd::rename_questions::GOALS;
use crate::corpus::id::{NodeId, CORPUS_DIR};

pub const GOAL_NODE_MISSING: CheckSpec = CheckSpec {
    id: "goal-node-missing",
    title: "Benchmark goal expecting a node that does not exist",
    // A warning in `cli/v0.38.0` and an error from `cli/v0.39.0`, by the owner's decisions on
    // #2902 and #3193. That includes a goal set that cannot be read, as `question-set-malformed`
    // is an error for the other set.
    severity: Severity::Error,
    rationale: "A goal's `expect` is every node a correct answer returns. Where one of them was \
         renamed or removed, no arm of `bench` can return it, so every arm's recall falls for a \
         reason that is the goal's and not the arm's. Correct the id, or remove the goal. Where \
         the node was deleted and the others still answer the goal, take out its entry. A goal \
         set that cannot be read is reported here too, because none of its goals was held to the \
         corpus.",
};

/// The check. A repository with no goal set has nothing to report.
pub(crate) fn goal_node_missing(i: &Input) -> Check {
    let path = crate::paths::yidam_bench_dir(i.root()).join(GOALS_FILE);
    let found = match i.overlay().try_read(&path) {
        None if path.exists() => vec![unread(None, "it is not UTF-8 text")],
        None => vec![],
        Some(text) => match read_goals(&text) {
            Ok(set) => missing(i, &text, &set),
            Err(why) => {
                let line = why
                    .downcast_ref::<yidam_core::yaml::Error>()
                    .and_then(|e| e.location())
                    .map(|at| at.line());
                vec![unread(line, &crate::yaml_text::one_line(&why.to_string()))]
            }
        },
    };
    Check::new(&GOAL_NODE_MISSING, found)
}

fn unread(line: Option<usize>, why: &str) -> Violation {
    Violation::new(
        place(line),
        format!("the goal set cannot be read, so no goal was held to the corpus: {why}"),
    )
}

/// The `path:line` identity the question checks use, because one file trips the check many times.
fn place(line: Option<usize>) -> String {
    line.map_or_else(|| GOALS.file.to_string(), |n| format!("{}:{n}", GOALS.file))
}

/// One finding for each expected node that is not there, on the line that names it.
fn missing(i: &Input, text: &str, set: &GoalSet) -> Vec<Violation> {
    // The parse keeps no line and the scan no goal. Both are in the order of the file, so they are
    // read together where they found the same number of ids. An id the scan did not read as the
    // parse did, one with an escape for example, is reported on the line of its goal.
    let written: Vec<_> = GOALS.cited_ids(text).collect();
    let expected = set
        .goals
        .iter()
        .enumerate()
        .flat_map(|(at, g)| (0..g.expect.len()).map(move |nth| (at, g, nth)));
    let paired = written.len() == expected.clone().count();
    expected
        .enumerate()
        .filter_map(|(n, (at, goal, nth))| {
            let id = &goal.expect[nth];
            let why = gone(i, id)?;
            let line = written
                .get(n)
                .filter(|c| paired && c.id == *id)
                .map(|c| c.line)
                .or_else(|| question_line(text, &goal.id));
            let words = format!(
                "goal `{}` expects `{}`, and {why} — correct the id, or remove the goal",
                goal.id,
                id.trim()
            );
            let went = i.moves().of_id(NodeId::typed(id, CORPUS_DIR).as_str());
            let fix = went
                .as_ref()
                .and_then(|went| respelled((text, line.unwrap_or(1)), (at, goal, nth), went));
            Some(
                moves::finding(place(line), words, went.as_ref())
                    .fixed_by(fix.into_iter().collect()),
            )
        })
        .collect()
}

/// The edit that gives a node's present id where a goal expects it by its old one, in the form the
/// entry has: `.yml` or not, and whatever path is before the id.
///
/// `None` where the goal already expects the node by its present id. It would then expect one
/// node twice, and which entry to take out is the author's to say.
fn respelled(
    (text, near): (&str, usize),
    (at, goal, nth): (usize, &Goal, usize),
    went: &Went,
) -> Option<FixEdit> {
    let now = went.id();
    let twice = |id: &String| NodeId::typed(id, CORPUS_DIR).as_str() == now;
    if goal.expect.iter().any(twice) {
        return None;
    }
    let written = goal.expect[nth].as_str();
    let to = Went::respelled(written, &went.old_id(), &now)?;
    let place = [
        Step::Key("goals"),
        Step::At(at),
        Step::Key("expect"),
        Step::At(nth),
    ];
    moves::scalar_edit((GOALS.file, text, near), &place, (written, &to))
}

/// Why the node `written` names is not there, or `None` where it is or where nobody can tell.
fn gone(i: &Input, written: &str) -> Option<String> {
    let id = NodeId::typed(written, CORPUS_DIR);
    let Some((package, node)) = foreign(id.as_str()) else {
        let here = i
            .nodes()
            .iter()
            .any(|n| NodeId::of_rel(&n.rel).as_ref() == Some(&id));
        return (!here).then(|| "the corpus has no node of that id".to_string());
    };
    if let Some(dep) = i.deps().get(package) {
        return (!dep.has(node)).then(|| format!("`{package}` has no such node"));
    }
    // Declared and not installed here is a fact about this machine. A manifest that does not load
    // is an error `lint` has already stopped on.
    let declared = crate::deps::unread(i.root()).unwrap_or_default();
    (!declared.iter().any(|name| name == package))
        .then(|| format!("`{package}` is not a dependency of this repository"))
}

/// The dependency and the node in it that an id names, where it names one: `pkg::class/name`, or
/// `.yidam/tonpa/pkg/corpus/class/name`.
fn foreign(id: &str) -> Option<(&str, &str)> {
    id.split_once("::").or_else(|| {
        id.strip_prefix(".yidam/tonpa/")
            .and_then(|rest| rest.split_once("/corpus/"))
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::corpus::Overlay;

    const SET: &str = ".yidam/bench/goals.yml";
    const HEAD: &str = "version: 1\ncorpus: rules\ngoals:\n";

    /// One goal, whose first `expect` entry is five lines below its `id`.
    fn goal(id: &str, expect: &[&str]) -> String {
        let nodes: String = expect.iter().map(|n| format!("      - {n}\n")).collect();
        format!(
            "  - id: {id}\n    question: Which rules?\n    anchored: rule\n    flat: rules\n    \
             expect:\n{nodes}"
        )
    }

    /// Two nodes, one dependency that is installed and one that is not, and `set` as the goal set.
    fn repo(set: Option<&str>) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let class = "class: rule\ndescription: A rule.\n";
        let node = |label: &str| format!("class: rule\nlabel: {label}\n");
        let mut files = vec![
            (".yidam/corpus/rule.ont.yml", class.to_string()),
            (".yidam/corpus/rule/loan.yml", node("Loan")),
            (".yidam/corpus/rule/fine.yml", node("Fine")),
            (
                ".yidam/tonpa.toml",
                "[dependencies.absent]\npath = \"../absent\"\n".into(),
            ),
            (
                ".yidam/tonpa/tonpa.lock",
                format!(
                    "[[package]]\nname = \"up\"\nurl = \"https://example.invalid/b.yiz\"\n\
                     sha256 = \"{}\"\n",
                    "0".repeat(64)
                ),
            ),
            (".yidam/tonpa/up/manifest.yml", "name: up\n".into()),
            (".yidam/tonpa/up/corpus/rule/far.yml", node("Far")),
        ];
        files.extend(set.map(|s| (SET, s.to_string())));
        for (rel, text) in files {
            let to = tmp.path().join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        }
        tmp
    }

    fn check(root: &Path, overlay: &Overlay) -> Check {
        super::super::run_checks_with(root, &super::super::Options::default(), overlay)
            .into_iter()
            .find(|c| c.id == "goal-node-missing")
            .expect("the check is in the roster")
    }

    /// `at: detail`, every finding, read through the roster.
    fn found(root: &Path) -> Vec<String> {
        let found = check(root, &Overlay::default()).violations;
        found
            .iter()
            .map(|v| format!("{}: {}", v.node, v.detail))
            .collect()
    }

    fn found_in(goals: &str) -> Vec<String> {
        found(repo(Some(&format!("{HEAD}{goals}"))).path())
    }

    /// The finding for a goal set whose one stale entry is `id`, on `line`.
    fn says(line: usize, goal: &str, id: &str, why: &str) -> String {
        format!(
            "{SET}:{line}: goal `{goal}` expects `{id}`, and {why} — correct the id, or remove \
             the goal"
        )
    }

    const HERE: &str = "the corpus has no node of that id";

    #[test]
    fn a_goal_naming_a_missing_node_is_a_warning_on_the_line_that_names_it() {
        let goals = goal(
            "all",
            &["rule/loan", "rule/gone.yml   # it was removed", "rule/fine"],
        ) + &goal("fines", &["rule/fine", "rule/late"]);
        let tmp = repo(Some(&format!("{HEAD}{goals}")));
        assert_eq!(
            found(tmp.path()),
            [
                says(10, "all", "rule/gone.yml", HERE),
                says(18, "fines", "rule/late", HERE),
            ]
        );
        assert_eq!(
            check(tmp.path(), &Overlay::default()).severity,
            Severity::Error
        );
    }

    /// Each form `bench` reads a node of this corpus in.
    #[test]
    fn a_goal_naming_a_node_that_is_there_has_no_finding() {
        let forms = [
            "rule/loan",
            "rule/loan.yml",
            "./rule/fine",
            ".yidam/corpus/rule/fine.yml",
        ];
        assert_eq!(found_in(&goal("all", &forms)), Vec::<String>::new());
    }

    /// The node is there. That it does not parse is `malformed-yaml`'s to say.
    #[test]
    fn a_node_that_does_not_parse_is_not_missing() {
        let tmp = repo(Some(&format!("{HEAD}{}", goal("all", &["rule/loan"]))));
        std::fs::write(tmp.path().join(".yidam/corpus/rule/loan.yml"), "class: [").unwrap();
        assert_eq!(found(tmp.path()), Vec::<String>::new());
    }

    #[test]
    fn a_goal_naming_a_node_of_a_dependency_is_held_to_the_installed_copy() {
        let there = [
            "up::rule/far.yml",
            "up::rule/far",
            ".yidam/tonpa/up/corpus/rule/far.yml",
            "absent::rule/unknowable",
        ];
        assert_eq!(found_in(&goal("far", &there)), Vec::<String>::new());

        let gone = [
            "up::rule/near",
            ".yidam/tonpa/up/corpus/rule/near.yml",
            "other::rule/far",
        ];
        assert_eq!(
            found_in(&goal("far", &gone)),
            [
                says(9, "far", gone[0], "`up` has no such node"),
                says(10, "far", gone[1], "`up` has no such node"),
                says(
                    11,
                    "far",
                    gone[2],
                    "`other` is not a dependency of this repository"
                ),
            ]
        );
    }

    #[test]
    fn a_repository_with_no_goal_set_has_no_finding() {
        assert_eq!(found(repo(None).path()), Vec::<String>::new());
    }

    /// Its answer is that the corpus has nothing, so it names no node.
    #[test]
    fn a_negative_goal_has_nothing_to_hold() {
        let negative = "  - {id: none, anchored: rule, flat: rules, expect_absent: no-match}\n";
        assert_eq!(found_in(negative), Vec::<String>::new());
    }

    /// Flow style is on one line. An escape hides the id from the scan, and the goal's own line is
    /// the nearest that is known.
    #[test]
    fn an_id_written_another_way_is_still_placed() {
        let flow = "  - {id: a, anchored: rule, flat: rules, expect: [rule/loan, rule/gone]}\n";
        assert_eq!(found_in(flow), [says(4, "a", "rule/gone", HERE)]);
        let escaped = goal("a", &["\"rule/g\\x6fne\""]);
        assert_eq!(found_in(&escaped), [says(4, "a", "rule/gone", HERE)]);
    }

    /// Nothing else reads the file, so a set that does not read is said and not passed over.
    #[test]
    fn a_goal_set_that_cannot_be_read_is_one_finding() {
        let lead = "the goal set cannot be read, so no goal was held to the corpus: ";
        for (set, at, why) in [
            (format!("{HEAD}  - {{id: a, expect: [\n"), Some(()), ""),
            (
                format!("{HEAD}{}", goal("a", &["rule/gone"])).replace("version: 1", "version: 2"),
                None,
                "goal set declares version 2",
            ),
            (
                format!("{HEAD}  - {{id: a, anchored: rule, flat: rules}}\n"),
                None,
                "goal `a` has an empty `expect`",
            ),
        ] {
            let got = found(repo(Some(&set)).path());
            assert_eq!(got.len(), 1, "{got:#?}");
            assert!(got[0].contains(&format!(": {lead}{why}")), "{}", got[0]);
            assert_eq!(
                got[0].starts_with(&format!("{SET}:")) && !got[0].starts_with(&format!("{SET}: ")),
                at.is_some(),
                "a line where the parser gave one: {}",
                got[0]
            );
        }
        let tmp = repo(Some(""));
        std::fs::write(tmp.path().join(SET), [0xff, 0xfe]).unwrap();
        assert_eq!(
            found(tmp.path()),
            [format!("{SET}: {lead}it is not UTF-8 text")]
        );
    }

    /// Through an editor's unsaved buffer, as the question checks read theirs.
    #[test]
    fn an_unsaved_buffer_is_what_is_read() {
        let tmp = repo(Some(&format!("{HEAD}{}", goal("a", &["rule/loan"]))));
        let mut overlay = Overlay::default();
        assert!(check(tmp.path(), &overlay).violations.is_empty());
        let text = format!("{HEAD}{}", goal("a", &["rule/gone"]));
        overlay.set(tmp.path().join(SET), text);
        assert_eq!(check(tmp.path(), &overlay).violations.len(), 1);
    }
}
