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
    assert_eq!(load(root).unwrap().rounds, 0, "opening counts nothing");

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
        let kept = begin(root, &env("9", ""), T0 + 600, Some(source));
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
        let fresh = begin(root, &e, T0 + 900, source);
        assert_eq!(fresh.rounds, 0, "{source:?}");
        assert_eq!(fresh.started_at, T0 + 900, "{source:?}");
    }
}

#[test]
fn a_compaction_with_no_ledger_opens_one() {
    let tmp = dir();
    let ledger = begin(tmp.path(), &env("3", ""), T0, Some("compact"));
    assert_eq!(ledger.rounds, 0);
    assert_eq!(load(tmp.path()), Some(ledger));
}

#[test]
fn a_ledger_in_another_format_reads_as_none() {
    let tmp = dir();
    let root = tmp.path();
    std::fs::create_dir_all(root.join(LOOP_DIR)).unwrap();
    std::fs::write(
        path(root),
        r#"{"format":99,"started_at":0,"rounds":4,"budget":{}}"#,
    )
    .unwrap();
    assert_eq!(load(root), None);
    assert_eq!(count_round(root, &Env::default(), T0).unwrap().rounds, 1);
}

#[test]
fn the_ledger_cannot_collide_with_a_branch_record() {
    assert!(!LEDGER.ends_with(".json") && !LEDGER.ends_with(".started"));
}
