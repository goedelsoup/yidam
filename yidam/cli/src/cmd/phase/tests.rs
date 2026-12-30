//! The parts of `yidam phase` that are decidable without a repository.
//!
//! Everything that needs one — the commits, the resumption, the ranking against ref shape —
//! is in `tests/suite/phase_record.rs`, against the real binary. What is here is the three
//! judgements this module makes before it touches git: what a phase may be named, what a
//! kuten permits it to be, and what subject a person is handed to paste.

use super::*;

// ── the name, which is a ref, a file stem and an identity at once ─────────────

#[test]
fn a_phase_name_is_the_ref_it_would_become_or_it_is_refused() {
    for ok in [
        "outcome-axis",
        "the-local-half",
        "a",
        "s3-vectors",
        "phase2",
    ] {
        assert!(is_kebab(ok), "{ok}");
    }
    for bad in [
        "",
        "Outcome Axis",
        "outcome_axis",
        "-leading",
        "trailing-",
        "double--dash",
        "Investigation",
        "outcome/axis",
    ] {
        assert!(!is_kebab(bad), "{bad}");
    }
}

/// The suggestion a refusal names. It is a repair offered to a person, never a rename this
/// command performs — see [`start`].
#[test]
fn the_suggested_name_is_one_a_refusal_would_accept() {
    for input in [
        "Outcome Axis",
        "outcome_axis",
        "  outcome   axis  ",
        "Outcome--Axis",
        "The Local Half!",
    ] {
        let out = kebab(input);
        assert!(
            is_kebab(&out),
            "{input} → {out}, which would be refused too"
        );
    }
    assert_eq!(kebab("Outcome Axis"), "outcome-axis");
    assert_eq!(kebab("The Local Half!"), "the-local-half");
}

// ── the type, and the list it is held to ──────────────────────────────────────

fn held(types: Option<&[&str]>) -> Held {
    Held {
        name: Some("inquiry".into()),
        revision: Some(2),
        types: types.map(|t| t.iter().map(|s| s.to_string()).collect()),
    }
}

#[test]
fn a_type_the_vendored_kuten_declares_is_accepted_and_one_it_omits_is_not() {
    let h = held(Some(&["Investigation", "Synthesis"]));
    assert!(h.validate("Investigation").is_ok());
    assert!(h.validate("Synthesis").is_ok());

    let refused = h.validate("Extraction").unwrap_err().to_string();
    assert!(refused.contains("Investigation, Synthesis"), "{refused}");
    assert!(
        refused.contains("vendored"),
        "the refusal must say which list it read — RFC-0028 §2: {refused}"
    );
}

/// **There is no default list**, and the absence is RFC-0028 Erratum 1's finding rather than
/// a gap: implementing one is the only way to create the four-element phase-type list in the
/// binary that the section objects to. Nothing in any repository is typed — 60 `phase/*` refs
/// across eighteen derived corpora, 301 `phase:` subjects, and no file under any `.yidam/`
/// recording one — so a layer that refused an untyped phase would refuse all of them.
#[test]
fn a_repository_declaring_no_types_validates_against_nothing() {
    assert!(Held::default().validate("Excavation").is_ok());
    assert!(held(None).validate("Excavation").is_ok());
    assert!(
        held(Some(&[])).validate("Excavation").is_ok(),
        "an empty list is no list — a profile declaring `types: []` constrains nothing, and \
         reading it as a closed empty set would make every phase type invalid"
    );
}

// ── the merge subject, which a person pastes ──────────────────────────────────

/// The draft carries `phase`, which GRAPH.md closes and `lint --commits` reads. A subject this
/// tool hands somebody to paste is one it is answerable for.
#[test]
fn the_drafted_subject_is_in_the_closed_vocabulary() {
    let subject = merge_subject("outcome-axis", 4, 9, 0);
    let verb = subject.split_once(": ").unwrap().0;
    assert_eq!(verb, "phase");
    assert!(yidam_core::git::is_recognized_verb(verb));
    assert!(
        yidam_core::git::EPISTEMIC_VERBS.contains(&verb),
        "and it is the epistemic one, which is why nothing here writes it"
    );
}

/// The verb stands alone — GRAPH.md: *everything before the first `: ` is the verb*, so
/// `phase(outcome-axis):` is read as a verb in no list, reported off-vocabulary and classified
/// as Epistemic by fallthrough rather than by recognition.
#[test]
fn the_drafted_subject_carries_no_conventional_commits_scope() {
    let subject = merge_subject("outcome-axis", 1, 1, 0);
    let verb = subject.split_once(": ").unwrap().0;
    assert!(!verb.contains('('), "{subject}");
    assert!(subject.contains("outcome-axis"), "{subject}");
}

#[test]
fn the_drafted_subject_counts_in_the_plural_it_means() {
    assert!(merge_subject("x", 1, 1, 0).contains("1 commit across 1 file"));
    assert!(merge_subject("x", 2, 3, 2).contains("2 commits across 3 files"));
    // A phase whose steps changed no file says what they did, not "across 0 files".
    assert!(merge_subject("x", 3, 0, 1).ends_with("1 step run, no file changed on the branch"));
    assert!(merge_subject("x", 3, 0, 2).ends_with("2 steps run, no file changed on the branch"));
}

// ── the plan a phase records ──────────────────────────────────────────────────

/// A manifest of a connector, a calculator waiting on it, and a calculator waiting on nothing.
const MIXED: &str = r#"
[capability.fetch]
kind   = "connector"
run    = ["sh", ".yidam/capabilities/fetch.sh"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "compute"

[capability.derived]
kind   = "calculator"
run    = ["sh", ".yidam/capabilities/derived.sh"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "compute"
after  = ["fetch"]

[capability.standalone]
kind   = "calculator"
run    = ["sh", ".yidam/capabilities/standalone.sh"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "compute"
"#;

/// #1463: a step this binary refuses, and the step that waits on it, leave the phase's plan
/// with their reasons, and the step that waits on neither stays in it.
#[test]
fn a_refused_step_and_what_runs_after_it_leave_the_plan() {
    let m = Manifest::parse(MIXED, &crate::kuten::Registers::corpus_only()).unwrap();
    let resolved = m.plan(None).unwrap();
    assert_eq!(resolved.len(), 3, "{resolved:?}");

    let (runnable, refused) = partition_plan(&m, &resolved).unwrap();
    assert_eq!(runnable, ["standalone"]);
    let names: Vec<&str> = refused.iter().map(|r| r.step.as_str()).collect();
    assert_eq!(names, ["fetch", "derived"]);
    assert!(
        refused[0].because.contains(r#"`kind = "connector"`"#),
        "the refusal quotes the declaration: {}",
        refused[0].because
    );
    assert!(
        refused[1].because.contains("`fetch`"),
        "a dependent names the step it waits on: {}",
        refused[1].because
    );
}

/// The restore line names what moved and nothing else, and is absent where nothing moved.
#[test]
fn restore_advice_names_the_landed_paths_or_says_nothing() {
    assert!(restore_advice(&[]).is_empty());
    let advice = restore_advice(&[".yidam/phases/x.yml".to_string()]);
    assert!(
        advice.contains("git restore --source=HEAD --worktree --staged -- .yidam/phases/x.yml"),
        "{advice}"
    );
}

/// A comparison git cannot make is an error. As an empty list it would say that nothing staged
/// differs from what `regen` writes, and `settle --merge` would take all of it (#2843).
#[test]
fn a_staged_comparison_that_fails_is_not_an_empty_one() {
    let tmp = tempfile::tempdir().unwrap();
    crate::git::fixture::init(tmp.path());
    assert!(staged_against(tmp.path(), "no-such-tree").is_err());
}

// ── why a phase is not ready (#2897) ──────────────────────────────────────────

/// A block a refresh does not clear needs a generator that reads outside the tree, which none here
/// does, so its reason is asked of the judgement itself. And several reasons are all given.
#[test]
fn a_block_that_a_refresh_does_not_clear_is_its_own_reason() {
    let regen = RegenSettle {
        passed: false,
        stale: vec![crate::regen::Stale {
            file: "README.md".into(),
            generator: "status".into(),
        }],
        unclaimed: Vec::new(),
        staged: Vec::new(),
        dirty: Vec::new(),
        failed: None,
        untracked: false,
        hidden: false,
        absent: vec![],
        unchecked: None,
    };
    let remaining = ["second".to_string()];
    let why = not_ready(1, true, "main", &remaining, &regen);
    let words: Vec<Reason> = why.iter().map(|r| r.reason).collect();
    assert_eq!(
        words,
        [Reason::BlocksStaleAfterRefresh, Reason::StepsRemaining]
    );
}

/// The schema names the words the code can give, and no other.
#[test]
fn every_reason_is_in_the_schema() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sdks/parity/fixtures/reports/report.schema.json");
    let schema: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let words = [
        Reason::NoCommits,
        Reason::NothingProduced,
        Reason::StepsRemaining,
        Reason::RegenFailed,
        Reason::BlocksReadUncommitted,
        Reason::BlocksStaleOverEdits,
        Reason::BlocksStaleAfterRefresh,
        Reason::BlocksUnclaimed,
        Reason::BlocksNotChecked,
    ];
    assert_eq!(
        schema["properties"]["not_ready"]["items"]["properties"]["reason"]["enum"],
        serde_json::json!(words)
    );
    let words = [
        Differs::StagedChange,
        Differs::StagedBlock,
        Differs::UnstagedChange,
    ];
    assert_eq!(
        schema["properties"]["merge_refuses"]["items"]["properties"]["reason"]["enum"],
        serde_json::json!(words)
    );
}

/// A quoted name is no file here, so a phase's output, a staged file and an untracked node were
/// each missed or misnamed (#2827).
#[cfg(unix)]
#[test]
fn a_file_whose_name_git_quotes_is_named_as_it_is() {
    use crate::git::fixture::{commit, git, init, write, ODD};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init(root);
    commit(root, "genesis: nothing");
    git(root, &["switch", "-q", "-c", "phase/p"]);
    let mut produced = ODD.map(|name| format!("out/{name}"));
    produced.sort();
    produced.iter().for_each(|p| write(root, p, "x"));
    commit(root, "extract: outputs");
    assert_eq!(outputs(root, "main", "phase/p", "p").unwrap(), produced);
    assert_eq!(landed_since(root, "main"), produced);

    let mut staged = ODD.map(|name| format!("staged/{name}"));
    staged.sort();
    staged.iter().for_each(|p| write(root, p, "x"));
    git(root, &["add", "-A"]);
    assert_eq!(staged_against(root, "HEAD").unwrap(), staged);
    let refuses = merge_refuses(root, &[]).unwrap();
    assert_eq!(
        refuses.into_iter().map(|f| f.file).collect::<Vec<_>>(),
        staged
    );

    let mut nodes = ODD.map(|name| format!(".yidam/corpus/concept/{name}.yml"));
    nodes.sort();
    nodes
        .iter()
        .for_each(|p| write(root, p, "class: concept\n"));
    assert_eq!(untracked_candidates(root).unwrap(), nodes);
}
