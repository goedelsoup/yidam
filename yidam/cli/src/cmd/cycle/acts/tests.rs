//! The ledger's parts that need no second process: the storage rule, the ref it is recognised
//! by, and what a stop hook makes of it. `tests/suite/cycle_ledger.rs` holds the rest.

use super::*;
use crate::git::fixture;

fn words(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|w| (*w).to_string()).collect()
}

/// Only an argv yidam hands out is recognised, and every one of those is.
#[test]
fn an_argv_is_recognised_whole_or_not_at_all() {
    for act in ToolAct::ALL {
        assert_eq!(ToolAct::named(&words(act.argv())), Some(act));
        let mut longer = words(act.argv());
        longer.push("--extra".into());
        assert_eq!(ToolAct::named(&longer), None, "{longer:?}");
    }
    assert_eq!(
        ToolAct::named(&words(&["/opt/bin/yidam", "run"])),
        Some(ToolAct::Run)
    );
    for other in [&["yidam"][..], &["notyidam", "run"], &["yidam", "RUN"], &[]] {
        assert_eq!(ToolAct::named(&words(other)), None, "{other:?}");
    }
}

#[test]
fn the_ledger_is_recognised_under_any_remote_and_nothing_else_is() {
    assert!(is_ledger("refs/heads/yidam/acts"));
    assert!(is_ledger("refs/remotes/origin/yidam/acts"));
    assert!(is_ledger("refs/remotes/a/b/yidam/acts"));
    for other in [
        "refs/heads/yidam/watch",
        "refs/heads/yidam/acts-old",
        "refs/heads/notyidam/acts",
        "refs/remotes/origin/notyidam/acts",
        "refs/tags/yidam/acts",
    ] {
        assert!(!is_ledger(other), "{other}");
    }
}

/// Settling an act must not cost the next quiet turn a full read (#1444).
#[test]
fn settling_an_act_leaves_the_round_fingerprint_alone() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    fixture::init(root);
    fixture::write(root, ".yidam/corpus/concept/a.yml", "class: concept\n");
    fixture::commit(root, "genesis: seed");
    let before = round::fingerprint(root, 1);
    assert!(before.is_some());
    let ask = Settle {
        outcome: Outcome::Refused,
        reason: Some("no".into()),
        argv: words(&["yidam", "run"]),
    };
    settle(root, &ask, 1_800_000_000).unwrap();
    assert_eq!(tips(root).len(), 1);
    assert_eq!(round::fingerprint(root, 1), before);
    fixture::git(root, &["branch", "phase/x"]);
    assert_ne!(
        round::fingerprint(root, 1),
        before,
        "another ref still counts"
    );
}

/// An entry from another clone is data. One this binary cannot read is counted, and one it can
/// is shown with nothing a terminal would obey.
#[test]
fn a_fetched_entry_is_counted_or_shown_plain() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    fixture::init(root);
    fixture::write(root, ".yidam/corpus/concept/a.yml", "class: concept\n");
    fixture::commit(root, "genesis: seed");
    let entry = |format: u32, reason: &str| Entry {
        format,
        at: "2026-01-01T00:00:00Z".into(),
        branch: None,
        commit: None,
        argv: Some(words(&["yidam", "run"])),
        outcome: Outcome::Undone,
        reason: Some(reason.into()),
        before_commit: None,
        before: None,
        after: None,
        moved: None,
    };
    append(root, &entry(FORMAT, "\u{1b}[2Jcleared"), 1).unwrap();
    append(root, &entry(FORMAT + 1, "later"), 2).unwrap();
    let r = report(root).unwrap();
    assert_eq!((r.acts.len(), r.acts_ledger.unread), (1, 1));
    let text = render(&r);
    assert!(
        text.contains("cleared") && !text.contains('\u{1b}'),
        "{text:?}"
    );
    assert!(text.contains("1 entry(ies) could not be read"), "{text}");
}

/// An entry is filed under the corpus's own directory, whose name may start with a space (#2952).
#[cfg(unix)]
#[test]
fn an_entry_is_filed_under_a_directory_that_starts_with_a_space() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = &tmp.path().join(" sub");
    fixture::init(tmp.path());
    fixture::write(root, ".yidam/corpus/concept/a.yml", "class: concept\n");
    fixture::commit(tmp.path(), "genesis: seed");
    let ask = Settle {
        outcome: Outcome::Refused,
        reason: Some("no".into()),
        argv: words(&["yidam", "run"]),
    };
    settle(root, &ask, 1_800_000_000).unwrap();
    let filed = Git::new(tmp.path())
        .args(["ls-tree", "-r", "--name-only", BRANCH])
        .nul_fields()
        .unwrap();
    assert_eq!(filed.len(), 1);
    assert!(filed[0].starts_with(&format!(" sub/{DIR}")), "{filed:?}");
}
