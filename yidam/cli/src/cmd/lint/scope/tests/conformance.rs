//! Replay the checked-in output of ResolutionFixtures.lean against real settlements.
use super::{audit_repo, commit, git, head, record, write, E_RECORD, X_TEXT};
use crate::git::fixture::{git_out, init};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct Graph {
    nodes: Vec<String>,
    edges: Vec<(String, String, String)>,
}

type Introduction = (String, Option<(String, String)>, bool);

#[derive(Deserialize)]
struct Settlement {
    name: String,
    parents: Vec<Graph>,
    tips: Vec<Graph>,
    result: Graph,
    question: String,
    introduced: Vec<Introduction>,
    accepted: bool,
}

fn path(name: &str) -> String {
    assert!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase()));
    format!(".yidam/corpus/concept/{name}.yml")
}

fn materialize(root: &Path, graph: &Graph) {
    use std::fmt::Write as _;
    for (src, _, _) in &graph.edges {
        assert!(graph.nodes.contains(src), "missing subject {src}");
    }
    for node in &graph.nodes {
        // Common lines let Git detect an edited move without a rename hint.
        let mut text = X_TEXT.to_string();
        for (src, verb, target) in &graph.edges {
            if src == node {
                if text == X_TEXT {
                    text.push_str("links:\n");
                }
                writeln!(text, "  - target: {target}.yml\n    relationship: {verb}").unwrap();
            }
        }
        write(root, &path(node), &text);
    }
}

fn replay(case: &Settlement) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init(root);
    commit(root, "genesis: empty corpus");
    let base = head(root);
    let mut tips = Vec::new();
    for (i, graph) in case.tips.iter().enumerate() {
        let branch = format!("ma/seat{i}");
        git(root, &["switch", "-c", &branch, &base]);
        materialize(root, graph);
        commit(root, &format!("open: position {i}"));
        tips.push(format!("{branch}@{}", head(root)));
    }

    // Give each parent its own history. The ours strategy leaves the first
    // tree in place until the fixture writes the exact settlement below.
    assert!((1..=2).contains(&case.parents.len()));
    if let Some(side) = case.parents.get(1) {
        git(root, &["switch", "-c", "side", &base]);
        materialize(root, side);
        commit(root, "establish: side");
    }
    git(root, &["switch", "main"]);
    let first = &case.parents[0];
    materialize(root, first);
    commit(root, "establish: baseline");
    let baseline = head(root);
    if case.parents.len() == 2 {
        git(
            root,
            &["merge", "--no-ff", "--no-commit", "-s", "ours", "side"],
        );
    }
    for node in &first.nodes {
        if !case.result.nodes.contains(node) {
            std::fs::remove_file(root.join(path(node))).unwrap();
        }
    }
    materialize(root, &case.result);
    let open = if case.question.is_empty() {
        "Nothing.".to_string()
    } else {
        format!("See `concept/{}`.", case.question)
    };
    write(root, E_RECORD, &record(&tips, &open));
    commit(root, "resolve: e");
    assert_eq!(
        git_out(root, &["show", "-s", "--format=%P", "HEAD"])
            .split_whitespace()
            .count(),
        case.parents.len()
    );

    compare(root, case);
    // Git provenance and structural scope are independent. Move the
    // elector ref behind its recorded commit, then remove the ref.
    if matches!(case.name.as_str(), "complete-tip" | "unheld-node-and-link") {
        let seat = if case.name == "complete-tip" {
            "ma/seat1"
        } else {
            "ma/seat0"
        };
        let original = git_out(root, &["rev-parse", seat]);
        let warning_count = || {
            super::super::tip_unreachable(root, &audit_repo(root, &[]))
                .violations
                .len()
        };
        assert_eq!(warning_count(), 0);
        git(root, &["branch", "-f", seat, &base]);
        assert_eq!(warning_count(), 1);
        compare(root, case);
        git(root, &["branch", "-D", seat]);
        assert_eq!(warning_count(), 0);
        compare(root, case);
        git(root, &["branch", seat, original.trim()]);
    }
    if case.parents.len() == 1 && !case.introduced.is_empty() {
        // Keep the entire synthesis but omit its record during integration.
        // The receiving branch holds only the original parent graph.
        git(root, &["switch", "-c", "integrate", &baseline]);
        git(root, &["merge", "--no-ff", "--no-commit", "main"]);
        std::fs::remove_file(root.join(E_RECORD)).unwrap();
        commit(root, "revise: integrate the corpus");
        compare(root, case);
        git(root, &["switch", "main"]);
    }
    if case.parents.len() == 2 || !case.question.is_empty() {
        // The settlement itself would witness its new items. Neither this
        // substitution nor removing the record may change the comparison.
        let later = format!("ma/seat0@{}", head(root));
        write(root, E_RECORD, &record(&[later], "Nothing."));
        commit(root, "revise: replace the record's evidence");
        compare(root, case);
        git(root, &["rm", E_RECORD]);
        commit(root, "withdraw: remove the record");
        compare(root, case);
    }
}

fn compare(root: &Path, case: &Settlement) {
    let audits = audit_repo(root, &[]);
    let name = &case.name;
    assert_eq!(audits.len(), 1, "{name}: {audits:?}");
    let audit = &audits[0];
    assert_eq!(audit.tips, case.tips.len(), "{name}");
    assert_eq!(audit.unverifiable(), None, "{name}");
    let slug = |id: &str| id.strip_prefix("concept/").unwrap().to_string();
    let mut actual: Vec<Introduction> = audit
        .introduced
        .iter()
        .map(|item| {
            let edge = item
                .edge
                .as_ref()
                .map(|(verb, target)| (verb.clone(), slug(target)));
            (slug(&item.node), edge, item.held)
        })
        .collect();
    let mut expected = case.introduced.clone();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected, "{name}: introductions and witnesses");
    let findings = super::super::unheld(&audits);
    assert_eq!(findings.passed(), case.accepted, "{name}: {findings:?}");
}

#[test]
fn git_settlements_match_lean() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/resolutions.json");
    let cases: Vec<Settlement> = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert!(cases.iter().any(|case| case.accepted));
    assert!(cases.iter().any(|case| !case.accepted));
    for case in &cases {
        replay(case);
    }
}
