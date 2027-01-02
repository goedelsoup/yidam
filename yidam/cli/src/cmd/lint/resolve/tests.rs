use super::*;
use crate::cmd::lint::model::{Severity, Violation};

fn check(id: &'static str, found: &[(&str, &str)]) -> Check {
    let found = found.iter().map(|(n, d)| Violation::new(*n, *d)).collect();
    Check::unregistered(id, "t", Severity::Error, "r", found)
}

fn entry(node: &str, detail: &str, since: &str, note: &str) -> Entry {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    Entry {
        node: node.to_string(),
        detail: detail.to_string(),
        since: some(since),
        note: some(note),
    }
}

fn baseline(id: &str, entries: &[Entry]) -> Baseline {
    Baseline {
        violations: BTreeMap::from([(id.to_string(), entries.to_vec())]),
        ..Baseline::default()
    }
}

fn sides(ours: &[Entry], theirs: &[Entry]) -> Sides {
    Sides {
        crlf: false,
        ours: baseline("c", ours),
        theirs: baseline("c", theirs),
        staged: None,
        base: None,
    }
}

/// Commits are named by their age here: `1` came before `2`.
fn commits() -> Vec<String> {
    (1..=5).map(|n| n.to_string()).collect()
}

fn merged(sides: &Sides, found: &[(&str, &str)]) -> (Vec<Entry>, Vec<(String, String)>) {
    let mut m = merge(sides, &[check("c", found)], &commits(), &[], |a, b| a < b);
    (m.violations.remove("c").unwrap_or_default(), m.dropped)
}

#[test]
fn an_entry_on_both_sides_keeps_the_older_since_and_both_notes() {
    let (a, b) = (entry("n", "d", "2", "mine"), entry("n", "d", "1", "yours"));
    for (ours, theirs, note) in [(&a, &b, "mine\nyours"), (&b, &a, "yours\nmine")] {
        let s = sides(std::slice::from_ref(ours), std::slice::from_ref(theirs));
        assert_eq!(merged(&s, &[("n", "d")]).0, [entry("n", "d", "1", note)]);
    }
}

#[test]
fn a_side_with_no_since_or_note_gives_way_to_the_one_that_has_them() {
    let s = sides(&[entry("n", "d", "", "")], &[entry("n", "d", "1", "why")]);
    assert_eq!(merged(&s, &[("n", "d")]).0, [entry("n", "d", "1", "why")]);
}

#[test]
fn a_note_already_held_is_not_repeated() {
    let both = |a: &str, b: &str| both_notes(Some(a.into()), Some(b.into())).unwrap();
    assert_eq!(both("a", "a"), "a");
    assert_eq!(both("a\nb", "b"), "a\nb");
    assert_eq!(both("b\n", "a\nb"), "a\nb");
    // Part of a line is not the line.
    assert_eq!(both("won't fix", "fix"), "won't fix\nfix");
}

/// One entry each for the same node, about two violations: both occur, so both stand.
#[test]
fn two_violations_of_one_node_keep_an_entry_each() {
    let (a, b) = (entry("n", "x", "1", "a"), entry("n", "y", "2", "b"));
    let s = sides(std::slice::from_ref(&a), std::slice::from_ref(&b));
    assert_eq!(merged(&s, &[("n", "x"), ("n", "y")]).0, [a, b]);
}

/// One violation the sides word differently is one entry.
#[test]
fn a_reworded_message_is_still_the_same_entry() {
    let s = sides(
        &[entry("n", "old", "1", "a")],
        &[entry("n", "new", "2", "b")],
    );
    let want = |detail| entry("n", detail, "1", "a\nb");
    assert_eq!(merged(&s, &[("n", "new")]), (vec![want("new")], vec![]));
    let (kept, _) = merged(&s, &[("n", "newer")]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].since.as_deref(), Some("1"));
}

/// Neither side recorded two, and no entry quotes the second. Accepting it would bless what the
/// merge introduced.
#[test]
fn a_second_occurrence_neither_side_recorded_is_not_accepted() {
    let s = sides(&[entry("n", "old", "1", "")], &[entry("n", "new", "2", "")]);
    let (kept, _) = merged(&s, &[("n", "new"), ("n", "introduced")]);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].detail, "new");
}

#[test]
fn an_entry_that_no_longer_occurs_is_dropped_and_named() {
    let s = sides(&[entry("gone", "d", "1", "")], &[entry("n", "d", "1", "")]);
    let (kept, dropped) = merged(&s, &[("n", "d")]);
    assert_eq!(kept, [entry("n", "d", "1", "")]);
    assert_eq!(dropped, [("c".to_string(), "gone".to_string())]);
}

/// One side removed the entry and git merged that away. The violation still occurs, and the
/// other side recorded it.
#[test]
fn an_entry_git_merged_away_comes_back_only_while_it_occurs() {
    let held = entry("n", "d", "1", "why");
    let mut s = sides(&[], &[]);
    s.staged = Some((
        baseline("c", std::slice::from_ref(&held)),
        baseline("c", &[]),
    ));
    assert_eq!(merged(&s, &[("n", "d")]).0, [held]);
    assert!(merged(&s, &[]).0.is_empty());
}

/// The file wins over the index for an entry both hold, so a note edited in it is kept.
#[test]
fn an_entry_edited_in_the_file_is_not_read_again_from_the_index() {
    let edited = entry("n", "d", "1", "edited");
    let mut s = sides(std::slice::from_ref(&edited), &[]);
    s.staged = Some((
        baseline("c", &[entry("n", "d", "1", "before")]),
        baseline("c", &[]),
    ));
    assert_eq!(merged(&s, &[("n", "d")]).0, [edited]);
}

/// The same entry in other words is not a second one, or the merge would accept a second
/// violation that nobody recorded.
#[test]
fn an_entry_the_index_words_differently_is_not_counted_twice() {
    let held = entry("n", "new", "1", "");
    let mut s = sides(std::slice::from_ref(&held), &[]);
    s.staged = Some((
        baseline("c", &[entry("n", "old", "1", "")]),
        baseline("c", &[]),
    ));
    assert_eq!(merged(&s, &[("n", "new"), ("n", "introduced")]).0, [held]);
}

/// A check this run did not ask says nothing about its entries. The side that removed one did
/// ask, so with the ancestor to show it was removed, it stays removed.
#[test]
fn an_unasked_check_keeps_what_neither_side_removed() {
    let (a, b, held) = (
        entry("a", "d", "1", ""),
        entry("b", "d", "2", ""),
        entry("held", "d", "1", "why"),
    );
    let mut s = sides(&[a.clone(), held.clone()], std::slice::from_ref(&b));
    let run = |s: &Sides| {
        let mut m = merge(s, &[], &commits(), &["c"], |a, b| a < b);
        (m.violations.remove("c").unwrap_or_default(), m.dropped)
    };
    assert_eq!(run(&s), (vec![a.clone(), b.clone(), held.clone()], vec![]));
    s.base = Some(baseline("c", &[held]));
    assert_eq!(
        run(&s),
        (vec![a, b], vec![("c".to_string(), "held".to_string())])
    );
}

/// The check ran and could not decide one subject, so its entry is kept from whichever side
/// recorded it. With the ancestor to show that a side removed it, it stays removed (#3354).
#[test]
fn an_undecided_entry_is_kept_unless_a_side_removed_it() {
    let words = |span: &str| format!("quoting `memo`: \"{span}\" is not in artifact 0604…");
    let own = entry("n", &words("x"), "1", "why");
    let fixed = entry("n", &words("y"), "2", "");
    let undecided = Undecided {
        node: "n".into(),
        says: [
            "quoting `memo`: \"x\" is not in".into(),
            "\"x\" is not in".into(),
        ],
    };
    let run = |s: &Sides, found: &[(&str, &str)]| {
        let ran = check("c", found).leaving(vec![undecided.clone()]);
        let mut m = merge(s, &[ran], &commits(), &[], |a, b| a < b);
        (m.violations.remove("c").unwrap_or_default(), m.dropped)
    };
    let gone = || vec![("c".to_string(), "n".to_string())];

    let mut s = sides(std::slice::from_ref(&own), &[]);
    assert_eq!(run(&s, &[]), (vec![own.clone()], vec![]));
    s.base = Some(baseline("c", std::slice::from_ref(&own)));
    assert_eq!(run(&s, &[]), (vec![], gone()));

    // Both sides hold it, and one a finding that is fixed.
    let s = sides(&[own.clone(), fixed.clone()], &[own.clone(), fixed]);
    assert_eq!(run(&s, &[]), (vec![own.clone()], gone()));

    // A finding neither side recorded does not take it.
    let s = sides(std::slice::from_ref(&own), &[]);
    assert_eq!(run(&s, &[("n", "introduced")]).0, [own]);

    let silent = entry("n", "", "1", "by hand");
    let s = sides(std::slice::from_ref(&silent), &[]);
    assert_eq!(run(&s, &[]).0, [silent]);
}

/// Both keys are quoted as the parser reads them, and a record named like a number survives.
#[test]
fn a_clock_in_conflict_reads_back_from_either_side() {
    let mut s = sides(&[], &[]);
    s.ours.expire_after = Some(5);
    s.ours.expire_record = Some("0012".to_string());
    s.theirs.expire_after = Some(9);
    let (text, left) = render(&s, &Merged::default()).unwrap();
    assert_eq!(left, ["`expire_after`", "`expire_record`"]);
    let hunks = conflict::hunks(&text).unwrap();
    let (ours, _) = conflict::replace(&text, &hunks, |_, h| h.ours.clone());
    let ours = Baseline::parse(&ours).unwrap();
    assert_eq!(ours.expire_after, Some(5));
    assert_eq!(ours.expire_record.as_deref(), Some("0012"));
}

/// Ancestry first, since a rebase or a wrong clock can date a child before its parent. A commit
/// this clone does not hold never wins, because an entry stamped with it never expires.
#[test]
fn the_older_commit_is_the_ancestor_then_the_earlier_date() {
    use crate::git::fixture::{commit_at, git, git_out, repo};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let head = || git_out(root, &["rev-parse", "HEAD"]).trim().to_string();
    let empty = |date: &str| {
        commit_at(root, date, date);
        head()
    };
    repo(root, "genesis: a");
    let parent = empty("2030-01-05T00:00:00Z");
    let child = empty("2030-01-02T00:00:00Z");
    git(root, &["checkout", "-q", "--detach", &parent]);
    let cousin = empty("2030-01-09T00:00:00Z");
    let gone = "0123456789012345678901234567890123456789";
    for (first, second) in [(&*parent, &*child), (&*child, &*cousin), (&*cousin, gone)] {
        assert!(older(root, first, second), "{first} {second}");
        assert!(!older(root, second, first), "{second} {first}");
    }
}

/// Every order of `of`.
fn orders(of: &[Entry]) -> Vec<Vec<Entry>> {
    if of.len() < 2 {
        return vec![of.to_vec()];
    }
    let mut out = Vec::new();
    for at in 0..of.len() {
        let mut rest = of.to_vec();
        let first = rest.remove(at);
        for mut tail in orders(&rest) {
            tail.insert(0, first.clone());
            out.push(tail);
        }
    }
    out
}

/// A reworded finding takes the entry here that the gate gives it, the oldest on its node and not
/// the first in the file (#2891). Both sides hold the same entries, so the merge has nothing to
/// add to what a blessing of either would leave.
#[test]
fn a_reworded_finding_takes_the_entry_the_gate_gives_it() {
    let held = [
        entry("n", "a", "3", "of a"),
        entry("n", "b", "1", "of b"),
        entry("n", "c", "rebased-away", "of c"),
        entry("n", "d", "", "of d"),
    ];
    for entries in orders(&held) {
        for found in [
            &["reworded"][..],
            &["reworded", "b"],
            &["reworded", "a"],
            &["one", "two"],
            &["one", "two", "three"],
        ] {
            let found: Vec<(&str, &str)> = found.iter().map(|d| ("n", *d)).collect();
            let no_one = Default::default();
            let previous = baseline("c", &entries);
            let gate =
                Baseline::blessed(&[check("c", &found)], &previous, &commits(), &no_one, &[]);
            // A blessing starts the clock of the one with none, and a merge starts no clock.
            let said = |entries: &[Entry]| {
                let mut said: Vec<_> = entries
                    .iter()
                    .map(|e| (e.detail.clone(), e.note.clone()))
                    .collect();
                said.sort();
                said
            };
            let (kept, _) = merged(&sides(&entries, &entries), &found);
            assert_eq!(
                said(&kept),
                said(gate.entries("c")),
                "{entries:?} {found:?}"
            );
            for e in kept {
                let own = held.iter().find(|h| h.note == e.note).unwrap();
                assert_eq!(e.since, own.since);
            }
        }
    }
}

/// A finding whose end changed keeps its own entry, and one the merge introduced on its node is not
/// accepted by it (#3468).
#[test]
fn an_entry_stays_with_the_finding_it_is_about() {
    let held = entry("n", "no x", "1", "why");
    let now = format!("no x{}y`", crate::cmd::lint::moves::NOW_AT);
    let mut found = [check("c", &[("n", "introduced"), ("n", &now)])];
    found[0].violations[1].about = Some("no x".into());
    for s in [
        sides(std::slice::from_ref(&held), &[]),
        sides(&[], std::slice::from_ref(&held)),
        sides(std::slice::from_ref(&held), std::slice::from_ref(&held)),
    ] {
        let mut m = merge(&s, &found, &commits(), &[], |a, b| a < b);
        let kept = m.violations.remove("c").unwrap_or_default();
        assert_eq!(kept, [entry("n", &now, "1", "why")]);
    }
}
