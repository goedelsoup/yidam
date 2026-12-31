//! The ledger, held to #2406's definition of done: a run can be given a budget, and what it
//! used can be said at hand-back.

use super::*;

const T0: u64 = 1_800_000_000;

fn env(rounds: &str, minutes: &str) -> Env {
    Env::of(&[
        ("YIDAM_BUDGET_ROUNDS", rounds),
        ("YIDAM_BUDGET_MINUTES", minutes),
    ])
}

fn dir() -> tempfile::TempDir {
    tempfile::TempDir::new().unwrap()
}

/// The ledger of a session this binary counts.
#[track_caller]
fn open(session: Session) -> Ledger {
    match session {
        Session::Open(ledger) => ledger,
        Session::Newer(why) => panic!("{why}"),
    }
}

/// A later yidam's. Its `format_version` is some other field's name there (#3336).
const LATER: &str =
    r#"{"format":2,"started_at":0,"rounds":2,"budget":{"rounds":3},"format_version":"x"}"#;

fn write_ledger(root: &Path, text: &str) {
    std::fs::create_dir_all(root.join(LOOP_DIR)).unwrap();
    std::fs::write(path(root), text).unwrap();
}

#[test]
fn the_budget_is_read_from_the_environment_and_unset_is_uncapped() {
    assert_eq!(
        Budget::from_env(&env("5", "30")),
        (
            Budget {
                rounds: Some(5),
                minutes: Some(30)
            },
            Vec::new()
        )
    );
    assert_eq!(
        Budget::from_env(&Env::default()),
        (Budget::default(), Vec::new())
    );
}

#[test]
fn a_value_that_does_not_parse_is_named_and_read_as_no_cap() {
    let (budget, unread) = Budget::from_env(&env("five", "30"));
    assert_eq!(budget.rounds, None);
    assert_eq!(budget.minutes, Some(30));
    assert_eq!(unread.len(), 1);
    assert!(unread[0].contains("YIDAM_BUDGET_ROUNDS"), "{unread:?}");
    let lines = Ledger::open(&env("five", "30"), T0).brief_lines(T0);
    assert!(
        lines.iter().any(|l| l.contains("YIDAM_BUDGET_ROUNDS")),
        "the brief names the variable it could not read: {lines:?}"
    );
}

#[test]
fn the_brief_says_what_may_be_spent_or_that_nothing_caps_it() {
    let capped = Ledger::open(&env("5", "30"), T0).brief_lines(T0);
    assert_eq!(
        capped,
        ["budget: 5 round(s) and 30 minute(s) — finish inside it, and say what you used"]
    );
    let open = Ledger::open(&Env::default(), T0).brief_lines(T0);
    assert_eq!(open.len(), 1);
    assert!(open[0].starts_with("budget: none set"), "{open:?}");
}

#[test]
fn only_a_record_counts_a_round_and_the_line_says_where_the_run_stands() {
    let tmp = dir();
    let root = tmp.path();
    let e = env("2", "30");
    begin(root, &e, T0, None);
    assert_eq!(
        open(load(root).unwrap()).rounds,
        0,
        "opening counts nothing"
    );

    let one = count_round(root, &e, T0 + 120).unwrap();
    assert_eq!(
        one.round_line(T0 + 120),
        "session: round 1 of 2 · 2 of 30 minute(s)"
    );
    let two = count_round(root, &e, T0 + 300).unwrap();
    assert_eq!(
        two.round_line(T0 + 300),
        "session: budget spent at round 2 of 2 · 5 of 30 minute(s) — hand back"
    );
    assert!(
        root.join(".yidam/loop/.gitignore").exists(),
        "the ledger is never staged"
    );
}

#[test]
fn the_wall_clock_spends_the_budget_too() {
    let ledger = Ledger::open(&env("", "10"), T0);
    assert!(!ledger.spent(T0 + 599));
    assert!(ledger.spent(T0 + 600));
    assert_eq!(
        ledger.round_line(T0 + 600),
        "session: budget spent at round 0 · 10 of 10 minute(s) — hand back"
    );
}

#[test]
fn without_a_budget_the_line_still_counts() {
    let tmp = dir();
    let ledger = count_round(tmp.path(), &Env::default(), T0).unwrap();
    assert_eq!(
        ledger.round_line(T0 + 60),
        "session: round 1 · 1 minute(s) (no budget set)"
    );
}

#[test]
fn a_compaction_keeps_the_ledger_and_a_fresh_start_replaces_it() {
    let tmp = dir();
    let root = tmp.path();
    let e = env("5", "");
    begin(root, &e, T0, Some("startup"));
    count_round(root, &e, T0 + 60).unwrap();

    for source in ["compact", "resume"] {
        let kept = open(begin(root, &env("9", ""), T0 + 600, Some(source)));
        assert_eq!(kept.rounds, 1, "{source}");
        assert_eq!(kept.started_at, T0, "{source}");
        assert_eq!(
            kept.budget.rounds,
            Some(5),
            "{source}: read once, at the start"
        );
        let lines = kept.brief_lines(T0 + 600);
        assert!(
            lines
                .iter()
                .any(|l| l.contains("used so far: 1 round(s), 10 minute(s)")),
            "{source}: {lines:?}"
        );
    }

    for source in [Some("startup"), Some("clear"), None] {
        count_round(root, &e, T0 + 60).unwrap();
        let fresh = open(begin(root, &e, T0 + 900, source));
        assert_eq!(fresh.rounds, 0, "{source:?}");
        assert_eq!(fresh.started_at, T0 + 900, "{source:?}");
    }
}

#[test]
fn a_compaction_with_no_ledger_opens_one() {
    let tmp = dir();
    let ledger = begin(tmp.path(), &env("3", ""), T0, Some("compact"));
    assert_eq!(load(tmp.path()), Some(ledger.clone()));
    assert_eq!(open(ledger).rounds, 0);
}

#[test]
fn a_damaged_ledger_reads_as_none_and_is_replaced() {
    let tmp = dir();
    let root = tmp.path();
    for text in ["{", "{}", r#"{"format":1,"rounds":4}"#] {
        write_ledger(root, text);
        assert_eq!(load(root), None, "{text}");
        let counted = open(count_round(root, &Env::default(), T0).unwrap());
        assert_eq!(counted.rounds, 1, "{text}");
    }
}

/// #3280: a round is not counted into a ledger a later yidam wrote, and the ledger keeps its bytes.
#[test]
fn a_later_ledger_is_told_and_left_as_it_is() {
    let tmp = dir();
    let root = tmp.path();
    write_ledger(root, LATER);
    let e = env("5", "");
    for session in [
        count_round(root, &e, T0).unwrap(),
        begin(root, &e, T0, Some("compact")),
        begin(root, &e, T0, Some("resume")),
    ] {
        let line = session.round_line(T0);
        assert!(line.contains("not counted"), "{line}");
        assert!(
            line.contains("in format 2, and this yidam reads format 1"),
            "{line}"
        );
        let brief = session.brief_lines(T0);
        assert!(brief[0].starts_with("budget: not known"), "{brief:?}");
        assert_eq!(std::fs::read_to_string(path(root)).unwrap(), LATER);
    }
}

/// A fresh session has a budget of its own, so it opens a ledger. The later one keeps its bytes
/// under another name, and the brief says which, once.
#[test]
fn a_fresh_session_sets_a_later_ledger_aside() {
    let tmp = dir();
    let root = tmp.path();
    write_ledger(root, LATER);
    let e = env("5", "");
    let lines = begin(root, &e, T0, Some("startup")).brief_lines(T0);
    assert!(lines[0].starts_with("budget: 5 round(s)"), "{lines:?}");
    assert!(lines[1].contains("session.ledger.format-2"), "{lines:?}");
    let aside = root.join(LOOP_DIR).join("session.ledger.format-2");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), LATER);

    let counted = open(count_round(root, &e, T0).unwrap());
    assert_eq!((counted.rounds, counted.unread.len()), (1, 0));
}

#[test]
fn the_ledger_cannot_collide_with_a_branch_record() {
    assert!(!LEDGER.ends_with(".json") && !LEDGER.ends_with(".started"));
}
