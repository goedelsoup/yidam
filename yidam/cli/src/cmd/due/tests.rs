//! What `yidam due` must not do, mostly.
//!
//! The failure this command is one wrong line away from is reading as a second `doctor` — a
//! report whose numbers a person learns to treat as defects. Most of what is asserted here is
//! that a clock nobody set never comes due, that being owed never fails a run, and that the
//! sentence saying so is on every rendering including the quiet one.

use super::*;
use std::path::Path;

use crate::git::fixture::{git, init};

/// Commit at a fixed date. Every clock here is read against a `today` this file supplies, so
/// nothing in it can depend on the day it runs.
fn commit(dir: &Path, day: &str, msg: &str) {
    crate::git::fixture::commit_at(dir, msg, &format!("{day}T00:00:00Z"));
}

fn node(dir: &Path, rel: &str, body: &str) {
    let p = dir.join(".yidam/corpus").join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

/// A derived repository with one node and one commit, and no configuration at all.
///
/// Its `.yidam.toml` names no origin, so the template clock is present and reads nothing
/// from the network: a derived repository has a pin, and the row set is the one it sees.
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    init(root);
    std::fs::write(
        root.join(crate::provenance::MANIFEST),
        "[yidam]\norigin = \"unknown\"\ncommit = \"unknown\"\n",
    )
    .unwrap();
    node(root, "concept/a.yml", "class: concept\nlabel: A\n");
    commit(root, "2026-01-01", "establish: a");
    tmp
}

fn config(root: &Path, body: &str) {
    std::fs::create_dir_all(root.join(".yidam")).unwrap();
    std::fs::write(root.join(".yidam/config.toml"), body).unwrap();
}

/// `2026-03-01`, the day every clock here is read on.
fn today() -> i64 {
    crate::dates::days_from_civil_str("2026-03-01").unwrap()
}

fn clocks(root: &Path) -> Vec<Clock> {
    let loaded = crate::config::Config::at(root);
    let cfg = loaded.strict().unwrap();
    read_clocks_with(root, cfg, today(), &crate::env::Env::process(), |_, _| None).unwrap()
}

/// The one line the clocks stop on, beside a `tonpa.toml` that does not load.
fn stopped(root: &Path) -> String {
    let loaded = crate::config::Config::at(root);
    let cfg = loaded.strict().unwrap();
    let err = read_clocks_with(root, cfg, today(), &crate::env::Env::process(), |_, _| None)
        .expect_err("no clock is read beside a tonpa.toml that does not load");
    format!("{err:#}")
}

/// `[catalog] ttl_days`, as the caller of [`read_clocks_with`] hands it over.
fn ttl(root: &Path) -> Option<u32> {
    crate::config::Config::at(root)
        .strict()
        .unwrap()
        .catalog
        .ttl_days
}

/// The fixture's `tonpa.toml`, loaded as [`read_clocks_with`] loads it.
fn declared(root: &Path) -> crate::deps::TonpaConfig {
    crate::deps::load_config(&crate::paths::tonpa_config_path(root)).unwrap()
}

fn find<'a>(clocks: &'a [Clock], id: &str) -> &'a Clock {
    clocks.iter().find(|c| c.id == id).expect("clock present")
}

// ── an unset clock ────────────────────────────────────────────────────────────

/// The default state of every derived repository, and it must be silent about being owed.
#[test]
fn a_corpus_that_declared_nothing_is_owed_nothing() {
    let tmp = repo();
    let all = clocks(tmp.path());
    assert_eq!(all.len(), 10, "ten clocks: {all:?}");
    for c in &all {
        assert_ne!(
            c.state,
            State::Due,
            "{} came due against an interval nobody set",
            c.id
        );
        assert_eq!(c.overdue, 0, "{}", c.id);
        // The row set does not vary by build. `Unbuildable` was added instead of dropping the
        // clock precisely so that a reader comparing two `due` runs is comparing five rows to
        // five rows — see [`State::Unbuildable`].
        let expected = match (c.id, cfg!(feature = "vector-read")) {
            ("index", false) => State::Unbuildable,
            _ => State::Undeclared,
        };
        assert_eq!(c.state, expected, "{}", c.id);
    }
    assert_eq!(DueReport::new(all, false).due, 0);
}

/// An unset clock still reports its measurement. A clock nobody set is not one that reads
/// zero, and the number is what a person needs to pick the interval.
#[test]
fn an_unset_clock_still_says_what_it_measured() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    commit(root, "2026-02-01", "open: whether b holds");

    let all = clocks(root);
    let q = find(&all, "questions");
    assert!(q.detail.contains('1'), "{}", q.detail);
    // And it names the key that would turn it into a clock.
    assert_eq!(
        q.remedy.as_deref(),
        Some("declare `[due] questions_after` in .yidam/config.toml")
    );
}

// ── the index clock ───────────────────────────────────────────────────────────

/// An index that was never built, against a corpus that asked for one — **in a build that can
/// build one**.
///
/// `clock_index` is called directly with `can_build = true` rather than through
/// [`clocks`], and that is the whole reason the argument exists. Under `cargo test` with the
/// default features this assertion would otherwise be about the *other* arm, and the arm it
/// means to check would be compiled-and-verified only by `ci (cli · full features)` — which
/// runs on `main` and a Monday cron, never on the pull request that changes it.
#[test]
fn a_corpus_that_wants_an_index_and_has_none_is_due_one() {
    let tmp = repo();
    let index = clock_index(tmp.path(), Some(5), true);
    assert_eq!(index.state, State::Due);
    assert_eq!(index.overdue, 1);
    assert_eq!(index.remedy.as_deref(), Some("yidam index build"));
    // And it is a tool act, because this binary runs the command it names (#1442).
    assert!(
        matches!(&index.actor, Some(Actor::Tool(argv)) if argv == &["yidam", "index", "build"]),
        "{index:?}"
    );
    // And it does not hedge about a feature the reader has. The parenthetical was #1061's
    // other half: the remedy named `index` whether or not the binary carried it.
    assert!(
        !index
            .remedy
            .as_deref()
            .unwrap_or_default()
            .contains("feature"),
        "a build that can do it should not be told which feature would let it: {index:?}"
    );
}

/// The same corpus, read by a binary that cannot build an index: **not** due (#1061).
///
/// The row this replaces could not be discharged by anything the reader had. `index-build`
/// refuses in this build and refusing is correct, so the clock reported a corpus doing nothing
/// wrong as permanently owed — and both repositories that met it silenced the clock rather than
/// repairing an index.
#[test]
fn a_build_that_cannot_make_an_index_is_not_owed_one() {
    let tmp = repo();
    let index = clock_index(tmp.path(), Some(5), false);
    assert_eq!(index.state, State::Unbuildable, "{index:?}");
    // Owed nothing. `overdue` counts subjects past an interval and there is no subject here.
    assert_eq!(index.overdue, 0);
    // Which means `--strict` passes over it, which is the cost the old row was really carrying.
    assert!(DueReport::new(vec![index], true).passed);
}

/// It says which of the two facts is in the way, and what to do about it.
///
/// Asserted on the sentence rather than on the state, because a reader meeting this row has to
/// be able to tell *my corpus has no index* from *my binary cannot make one*, and the state tag
/// alone says neither.
#[test]
fn the_unbuildable_row_names_the_binary_and_the_install() {
    let tmp = repo();
    let index = clock_index(tmp.path(), Some(5), false);
    assert!(
        index.detail.contains("no index has been built")
            && index.detail.contains("this binary cannot build one"),
        "both facts, not one: {}",
        index.detail
    );
    let remedy = index.remedy.as_deref().unwrap_or_default();
    assert!(remedy.contains("--features vector-read"), "{remedy}");
    // The other route, because it needs no install at all: an index built elsewhere can be
    // pulled into this corpus.
    assert!(remedy.contains("vault pull"), "{remedy}");
    // A person's act: `index-build` refuses in this binary, so naming it as the command that
    // discharges the clock would hand a loop a command that cannot run (#1442).
    assert!(matches!(index.actor, Some(Actor::Person)), "{index:?}");
    // And the row prints it. `render` shows a remedy on three states, and a state added to the
    // enum without being added there is a row that names a problem and withholds the fix.
    let out = render(&DueReport::new(vec![index], false), tmp.path());
    assert!(out.contains("--features vector-read"), "{out}");
}

/// A corpus that never declared the interval is told about the build **before** it is told to
/// declare one.
///
/// This is the arm that made the defect self-inflicting. `Undeclared`'s remedy is *declare
/// `[due] index_after`*, and following it in this build is what produces the permanently red
/// row — so a reader of the light build must not be handed that advice first.
#[test]
fn an_undeclared_index_clock_does_not_advise_a_build_that_cannot_act_on_it() {
    let tmp = repo();
    let index = clock_index(tmp.path(), None, false);
    assert_eq!(index.state, State::Unbuildable, "{index:?}");
    assert!(
        !index
            .remedy
            .as_deref()
            .unwrap_or_default()
            .contains("declare"),
        "it advised declaring an interval it cannot satisfy: {index:?}"
    );
    // The build that can act on it still gets the advice.
    let capable = clock_index(tmp.path(), None, true);
    assert_eq!(capable.state, State::Undeclared);
    assert_eq!(
        capable.remedy.as_deref(),
        Some("declare `[due] index_after` in .yidam/config.toml")
    );
}

/// A declared interval is recorded on the unbuildable row, so a decline over it still reads as
/// the contradiction it is.
///
/// `declined()` finds a corpus that declared and declined the same clock by reading
/// `interval.is_some()`. Dropping the interval under this arm would take that contradiction out
/// of view over a detail of the build the report happened to be run from.
#[test]
fn an_unbuildable_clock_still_carries_the_interval_the_corpus_declared() {
    let tmp = repo();
    assert_eq!(
        clock_index(tmp.path(), Some(5), false).interval.as_deref(),
        Some("[due] index_after = 5")
    );
    assert_eq!(clock_index(tmp.path(), None, false).interval, None);
}

/// A light build holding an index reads its freshness for real, and is due a rebuild.
///
/// The asymmetry this repository has to keep: `stale_nodes` is a `meta.json` and a walk of file
/// times, so *reading* an index needs no feature. A corpus that pulled one with
/// `yidam vault pull --index` gets the true verdict, and the act that would discharge it is
/// available — the route it arrived by. Widening #1061's fix to every arm would have turned
/// that into silence.
#[test]
fn a_build_that_cannot_make_an_index_still_grades_one_it_holds() {
    let tmp = repo();
    let root = tmp.path();
    // Built before the node below is written, so the node is stale against it.
    let dir = root.join(".yidam/index");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        r#"{"generated_at":1,"model_name":"m","embedding_dim":1,"node_count":1}"#,
    )
    .unwrap();
    node(
        root,
        "concept/c.yml",
        "class: concept
label: C
",
    );

    let index = clock_index(root, Some(1), false);
    assert_eq!(index.state, State::Due, "{index:?}");
    assert!(index.overdue >= 1, "{index:?}");
    // And the remedy is the one this build can reach, not `index-build`.
    let remedy = index.remedy.as_deref().unwrap_or_default();
    assert!(remedy.contains("vault pull"), "{remedy}");
    // A person's act: `index-build` refuses in this binary, so naming it as the command that
    // discharges the clock would hand a loop a command that cannot run (#1442).
    assert!(matches!(index.actor, Some(Actor::Person)), "{index:?}");
}

/// The state tag is its own spelling.
///
/// A tag reused from another state is how two facts come to render identically, which is the
/// whole argument `Declined` was added under.
#[test]
fn every_clock_state_has_its_own_tag() {
    let tags = [
        State::Due,
        State::Ok,
        State::Undeclared,
        State::Declined,
        State::Unmeasurable,
        State::Unbuildable,
    ]
    .map(State::tag);
    let unique: std::collections::BTreeSet<&str> = tags.iter().copied().collect();
    assert_eq!(unique.len(), tags.len(), "{tags:?}");
}

// ── the questions clock ───────────────────────────────────────────────────────

/// The clock this issue had no machinery for, end to end: an open question whose residence
/// passes the declared interval.
#[test]
fn a_question_past_its_declared_residence_is_due() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    commit(root, "2026-01-02", "open: whether b holds");
    for i in 3..8 {
        node(
            root,
            "concept/a.yml",
            &format!("class: concept\nlabel: A{i}\n"),
        );
        commit(root, &format!("2026-01-0{i}"), "revise: a");
    }

    config(root, "[due]\nquestions_after = 3\n");
    let due = find(&clocks(root), "questions").clone();
    assert_eq!(due.state, State::Due, "{due:?}");
    assert_eq!(due.overdue, 1);

    // And the same corpus against an interval it has not reached.
    config(root, "[due]\nquestions_after = 500\n");
    let held = find(&clocks(root), "questions").clone();
    assert_eq!(held.state, State::Ok, "{held:?}");
    assert_eq!(held.overdue, 0);
}

/// A renamed question is still overdue (#1180).
///
/// The clock filters on the count before it sorts. So when a rename restarted the count, the
/// question did not just drop to the bottom of the list. It dropped off it, and the clock
/// read Ok over a question nobody had answered.
#[test]
fn a_question_moved_under_a_declared_origin_stays_overdue() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    commit(root, "2026-01-02", "open: whether b holds");
    node(root, "concept/a.yml", "class: concept\nlabel: A2\n");
    commit(root, "2026-01-03", "revise: a");
    git(
        root,
        &[
            "mv",
            ".yidam/corpus/concept/b.yml",
            ".yidam/corpus/concept/bee.yml",
        ],
    );
    node(
        root,
        "concept/bee.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\nmoved-from: ../concept/b.yml\n",
    );
    commit(
        root,
        "2026-01-04",
        "migrate: concept/b.yml → concept/bee.yml",
    );

    config(root, "[due]\nquestions_after = 3\n");
    let due = find(&clocks(root), "questions").clone();
    assert_eq!(due.state, State::Due, "{due:?}");
    assert!(
        due.detail
            .ends_with("longest 3 (.yidam/corpus/concept/bee.yml)"),
        "{due:?}"
    );
}

/// Answering an open question is a resolution event, so the remedy must not name `propose`.
///
/// RFC-0020 and `cmd/sangha.rs` both draw that line, and #289 proposed crossing it — "under
/// E4, proposes the commits that would discharge them" is true of exactly one of the five
/// clocks. A remedy pointing a person at `yidam propose` here would be telling them a tool
/// can close a question, which it deliberately cannot.
#[test]
fn the_remedy_for_an_overdue_question_is_not_a_proposal() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    commit(root, "2026-01-02", "open: whether b holds");
    config(root, "[due]\nquestions_after = 1\n");

    let q = find(&clocks(root), "questions").clone();
    assert_eq!(q.state, State::Due, "{q:?}");
    let remedy = q.remedy.unwrap_or_default();
    assert!(
        !remedy.contains("propose"),
        "a question is not closed by a drafted commit: {remedy}"
    );
}

/// A node whose YAML does not parse still carries its question.
///
/// `open-questions` finds the tag in the prose and lists it; a local walk here that gave up
/// on the parse would not, and the clock would count a set the command it names in its own
/// remedy does not list. That was the near-miss — this walk was reimplemented before it was
/// shared — and the shape has cost this repository three implementations of one predicate
/// before.
#[test]
fn a_node_that_does_not_parse_is_still_counted() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/broken.yml",
        "class: concept\nlabel: B\n\tdescription: it is `[open]`\n",
    );
    commit(root, "2026-01-02", "open: whether b holds");

    let listed = crate::cmd::corpus::open_questions_data(&crate::corpus::Corpus::open(root))
        .open_questions
        .len();
    assert_eq!(listed, 1, "the fixture's node is not read as a question");

    config(root, "[due]\nquestions_after = 1\n");
    let q = find(&clocks(root), "questions").clone();
    assert_eq!(q.state, State::Due, "{q:?}");
    assert!(q.detail.contains("of 1 "), "{}", q.detail);
}

/// A record in a class file is on the clock, by its own age and beside the nodes'.
#[test]
fn a_question_in_a_class_file_is_counted_and_aged() {
    use crate::findings::{add, Finding};
    let tmp = repo();
    let root = tmp.path();
    let old = add("class: site\n", &Finding::open("x", "old", "")).unwrap();
    node(root, "site.ont.yml", &old);
    commit(root, "2026-01-02", "open: old");
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    commit(root, "2026-01-03", "open: whether b holds");
    let both = add(&old, &Finding::open("x", "new", "")).unwrap();
    node(root, "site.ont.yml", &both);
    commit(root, "2026-01-04", "open: new");

    let undeclared = find(&clocks(root), "questions").clone();
    assert_eq!(undeclared.detail, "3 open question(s)");
    for (after, detail) in [
        (
            3,
            "1 of 3 open question(s) past 3 commit(s), longest 3 (.yidam/corpus/site.ont.yml)",
        ),
        (
            2,
            "2 of 3 open question(s) past 2 commit(s), longest 3 (.yidam/corpus/site.ont.yml)",
        ),
        (4, "3 open question(s), none past 4 commit(s)"),
    ] {
        config(root, &format!("[due]\nquestions_after = {after}\n"));
        assert_eq!(find(&clocks(root), "questions").detail, detail);
    }
}

/// An unanswerable question is listed and named, and neither counted nor aged (RFC-0061).
///
/// Two questions of one age, one marked terminal: the clock owes the other alone, and its line
/// names the total and the excluded figure so it is never silent about what it left out.
#[test]
fn an_unanswerable_question_is_off_the_clock_and_named() {
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\n",
    );
    node(
        root,
        "concept/c.yml",
        "class: concept\nlabel: C\ndescription: it is `[open — unanswerable: superseded]`\n",
    );
    commit(root, "2026-01-02", "open: whether b and c hold");

    let undeclared = find(&clocks(root), "questions").clone();
    assert_eq!(undeclared.detail, "2 open question(s), 1 unanswerable");

    config(root, "[due]\nquestions_after = 1\n");
    let q = find(&clocks(root), "questions").clone();
    assert_eq!(q.state, State::Due, "{q:?}");
    assert_eq!(q.overdue, 1);
    assert!(
        q.detail.starts_with("1 of 1 owed question(s)"),
        "{}",
        q.detail
    );
    assert!(
        q.detail.ends_with("; 2 open, 1 unanswerable"),
        "{}",
        q.detail
    );

    // Every question terminal: nothing is owed, and the line still says what was left out.
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open — unanswerable: out of scope]`\n",
    );
    let ok = find(&clocks(root), "questions").clone();
    assert_eq!(ok.state, State::Ok, "{ok:?}");
    assert_eq!(ok.detail, "no owed questions; 2 open, 2 unanswerable");
}

// ── the phases clock ──────────────────────────────────────────────────────────

/// A `phase/*` ref that has not settled, older than the declared interval.
#[test]
fn a_phase_in_flight_past_its_interval_is_due() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["checkout", "-q", "-b", "phase/survey"]);
    node(root, "concept/c.yml", "class: concept\nlabel: C\n");
    commit(root, "2026-01-10", "scope: the survey");
    git(root, &["checkout", "-q", "main"]);
    config(root, "[due]\nphases_after = 30\n");

    // 2026-01-10 to 2026-03-01 is 50 days.
    let p = find(&clocks(root), "phases").clone();
    assert_eq!(p.state, State::Due, "{p:?}");
    assert_eq!(p.overdue, 1);
    assert!(p.detail.contains("phase/survey"), "{}", p.detail);
}

/// A standing elector position is not bounded work and has no settlement to be late for.
///
/// It is `ma/*`'s whole purpose to sit ahead of the baseline. Counting it as an overdue phase
/// is the category error #272 found in the status line, and this asserts it did not move here.
#[test]
fn an_elector_position_is_never_in_flight() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["checkout", "-q", "-b", "ma/reader"]);
    node(root, "concept/d.yml", "class: concept\nlabel: D\n");
    commit(root, "2026-01-10", "position: the reader's");
    git(root, &["checkout", "-q", "main"]);
    config(root, "[due]\nphases_after = 1\n");

    let p = find(&clocks(root), "phases").clone();
    assert_eq!(p.state, State::Ok, "a position came due: {p:?}");
    assert_eq!(p.detail, "nothing in flight");
}

/// A merged phase has settled; its ref outliving the settlement is a hygiene question and
/// not a clock.
#[test]
fn a_settled_phase_is_not_in_flight() {
    let tmp = repo();
    let root = tmp.path();
    git(root, &["checkout", "-q", "-b", "phase/done"]);
    node(root, "concept/e.yml", "class: concept\nlabel: E\n");
    commit(root, "2026-01-10", "scope: done");
    git(root, &["checkout", "-q", "main"]);
    git(root, &["merge", "-q", "--no-edit", "phase/done"]);
    config(root, "[due]\nphases_after = 1\n");

    let p = find(&clocks(root), "phases").clone();
    assert_eq!(p.state, State::Ok, "{p:?}");
}

// ── the catalog clock ─────────────────────────────────────────────────────────

/// The one clock whose interval was already declared where it belongs, and the one whose
/// remedy `propose` genuinely covers.
#[test]
fn an_expired_source_is_due_and_propose_is_what_discharges_it() {
    let tmp = repo();
    let root = tmp.path();
    // Retrieved 59 days before the clock's day and committed on it: read from `retrieved:` the
    // entry is 29 days past a 30-day TTL, read from its commit date it is not past at all.
    source(root, "gauge", "2026-01-01", None);
    commit(root, "2026-03-01", "cite: the gauge record");
    config(root, "[catalog]\nttl_days = 30\n");

    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 1);
    assert_eq!(c.expired[0].overdue_days, 29, "{c:?}");
    assert!(
        c.remedy.as_deref().unwrap_or_default().contains("propose"),
        "{c:?}"
    );
    // The interval is reported from where the corpus declared it, not restated under `[due]`.
    assert!(
        c.interval
            .as_deref()
            .unwrap_or_default()
            .contains("[catalog] ttl_days"),
        "{c:?}"
    );
}

/// A catalog entry `name`, retrieved on `retrieved`, under its own `ttl` where one is given.
///
/// `location` is the list the header is typed as. Written as a bare URL the whole header fails
/// to load, `retrieved:` with it, and the entry is dated from its commit instead.
fn source(root: &Path, name: &str, retrieved: &str, ttl: Option<u32>) {
    let ttl = ttl.map_or(String::new(), |d| format!("ttl_days: {d}\n"));
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.md")),
        format!(
            "---\nid: {name}\nlocation:\n  - kind: url\n    value: https://example.test/{name}\nretrieved: \"{retrieved}\"\n{ttl}---\n\nA {name} record.\n"
        ),
    )
    .unwrap();
}

/// A node at `rel` citing the catalog entry `entry`.
fn citing_entry(root: &Path, rel: &str, label: &str, entry: &str) {
    node(
        root,
        rel,
        &format!("class: concept\nlabel: {label}\nlinks:\n  - target: ../../catalog/{entry}.md\n    relationship: sourced-from\n"),
    );
}

/// Two expired records and one inside its TTL (#2299). `gauge` is 29 days past and cited by
/// two nodes; `rainfall` is 60 days past and cited by none; `stage` is nine days old and cited
/// by one. The uncited record is the more overdue, so an order by age alone would lead with it.
fn two_expired_one_cited() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    source(root, "gauge", "2026-01-01", None);
    source(root, "rainfall", "2025-12-01", None);
    source(root, "stage", "2026-02-20", None);
    citing_entry(root, "concept/tailwater.yml", "Tailwater", "gauge");
    citing_entry(root, "concept/low-flow.yml", "Low flow", "gauge");
    citing_entry(root, "concept/crest.yml", "Crest", "stage");
    commit(root, "2026-02-20", "cite: three records");
    config(root, "[catalog]\nttl_days = 30\n");
    tmp
}

/// The join the issue asks for: each expired record carries the nodes resting on it, the one
/// nothing cites says so with an empty list, and a record inside its TTL has no row at all.
#[test]
fn each_expired_source_names_the_nodes_citing_it() {
    let tmp = two_expired_one_cited();
    let c = find(&clocks(tmp.path()), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 2, "{c:?}");
    assert_eq!(
        c.expired,
        vec![
            Expired {
                entry: ".yidam/catalog/gauge.md".into(),
                overdue_days: 29,
                cited_by: vec![
                    ".yidam/corpus/concept/low-flow.yml".into(),
                    ".yidam/corpus/concept/tailwater.yml".into(),
                ],
            },
            Expired {
                entry: ".yidam/catalog/rainfall.md".into(),
                overdue_days: 60,
                cited_by: Vec::new(),
            },
        ],
        "the cited record first, though the uncited one is further past: {c:?}"
    );
    // The row count is the clock's own count, and `detail` still names the worst by age.
    assert!(
        c.detail.contains("2 expired, worst 60 day(s) past"),
        "{c:?}"
    );
    // Not the acts `cycle` hands out: those lines are the pinned files, and there are none.
    assert!(c.subjects.is_empty(), "{c:?}");
}

/// The text report gives a count per record and no names; the record inside its TTL and the
/// node citing it are on no line.
#[test]
fn the_text_report_counts_the_nodes_under_each_expired_source() {
    let tmp = two_expired_one_cited();
    let root = tmp.path();
    let out = render(&DueReport::new(clocks(root), false), root);
    assert!(
        out.contains(".yidam/catalog/gauge.md — 29 day(s) past, cited by 2 node(s)"),
        "{out}"
    );
    assert!(
        out.contains(".yidam/catalog/rainfall.md — 60 day(s) past, cited by nothing"),
        "{out}"
    );
    assert!(!out.contains("stage.md"), "{out}");
    assert!(
        !out.contains("low-flow"),
        "names are JSON's to carry: {out}"
    );
}

/// More expired records than the text report lists are counted, not printed.
#[test]
fn the_text_report_caps_the_expired_sources_it_lists() {
    let row = |n: usize| Expired {
        entry: format!(".yidam/catalog/s{n:02}.md"),
        overdue_days: 1,
        cited_by: Vec::new(),
    };
    let mut clock = Clock::new("catalog", "Q", State::Due, "many").owing(
        SUBJECTS_SHOWN + 3,
        "yidam propose",
        Actor::tool(ToolAct::Propose),
    );
    clock.expired = (0..SUBJECTS_SHOWN + 3).map(row).collect();
    let out = render(&DueReport::new(vec![clock], false), Path::new("/tmp/x"));
    assert_eq!(
        out.matches("cited by nothing").count(),
        SUBJECTS_SHOWN,
        "{out}"
    );
    assert!(out.contains("… and 3 more"), "{out}");
}

/// The key is absent where nothing has expired, and `cited_by` is present on every row: a
/// record nothing cites is a list of none, not a field a consumer has to default.
#[test]
fn the_expired_rows_serialize_only_where_something_expired() {
    let tmp = two_expired_one_cited();
    let root = tmp.path();
    let due = serde_json::to_value(find(&clocks(root), "catalog")).unwrap();
    assert_eq!(
        due["expired"][1]["cited_by"],
        serde_json::json!([]),
        "{due}"
    );
    assert_eq!(
        due["expired"][0]["cited_by"].as_array().map(Vec::len),
        Some(2)
    );

    config(root, "[catalog]\nttl_days = 365\n");
    let ok = serde_json::to_value(find(&clocks(root), "catalog")).unwrap();
    assert_eq!(ok["state"], "ok", "{ok}");
    assert!(ok.get("expired").is_none(), "{ok}");
    // Every other clock, due or not, has no such key either.
    for c in clocks(root).iter().filter(|c| c.id != "catalog") {
        assert!(c.expired.is_empty(), "{c:?}");
    }
}

/// A changed pin and an expiry on one clock: the pinned file stays the only subject, which is
/// what `cycle` hands out as the act's target, and the expired record keeps its row beside it.
#[test]
fn a_changed_pin_leaves_the_expired_rows_beside_the_subjects() {
    let tmp = repo();
    let root = tmp.path();
    let at = code(root, "2026-01-02", "pub fn load() {}\n");
    pinned_entry(root, &at, None);
    source(root, "gauge", "2026-01-01", Some(30));
    citing_entry(root, "concept/low-flow.yml", "Low flow", "gauge");
    commit(root, "2026-01-03", "cite: the game crate and the gauge");
    code(root, "2026-01-04", "pub fn load() -> u8 { 1 }\n");

    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 2, "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    assert!(
        c.subjects[0].starts_with("game — src/lib.rs changed"),
        "{c:?}"
    );
    assert_eq!(
        c.expired,
        vec![Expired {
            entry: ".yidam/catalog/gauge.md".into(),
            overdue_days: 29,
            cited_by: vec![".yidam/corpus/concept/low-flow.yml".into()],
        }]
    );
}

// ── the superseded clock ──────────────────────────────────────────────────────

/// A catalog entry for `gauge`, holding one record per digest, each fetched from location 0.
fn gauge(root: &Path, digests: &[&str]) {
    let records: String = digests
        .iter()
        .map(|d| format!("  - sha256: {d}\n    retrieved: 2026-01-01\n    from: 0\n"))
        .collect();
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("gauge.md"),
        format!("---\nid: gauge\nlocation:\n  - kind: file\n    value: sources/gauge.csv\nartifacts:\n{records}---\n\nA gauge record.\n"),
    )
    .unwrap();
}

fn citing(root: &Path, rel: &str, label: &str) {
    node(
        root,
        rel,
        &format!("class: concept\nlabel: {label}\nlinks:\n  - target: ../../catalog/gauge.md\n    relationship: sourced-from\n"),
    );
}

/// The case #1200 names: one entry, two versions, a node citing it on each side of the new
/// digest. The node read before it is owed; the node committed to after it is not.
fn two_versions_one_node_either_side() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    citing(root, "concept/before.yml", "Before");
    citing(root, "concept/after.yml", "After");
    commit(root, "2026-01-10", "cite: the gauge, twice");
    gauge(root, &["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]);
    commit(root, "2026-02-01", "fetch: gauge changed");
    citing(root, "concept/after.yml", "After, re-read");
    commit(root, "2026-02-05", "revise: after, against the new gauge");
    tmp
}

#[test]
fn a_node_read_before_a_new_version_is_owed_and_one_touched_after_is_not() {
    let tmp = two_versions_one_node_either_side();
    let root = tmp.path();
    config(root, "[due]\nsuperseded_after = 14\n");

    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 1, "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    let s = &c.subjects[0];
    assert!(s.starts_with(".yidam/corpus/concept/before.yml"), "{s}");
    assert!(s.contains("gauge"), "{s}");
    assert!(s.contains("28 day(s)"), "{s}");
    assert!(s.contains("sha256:bbbbbbbbbbbb"), "{s}");
    assert!(!c.subjects.iter().any(|s| s.contains("after.yml")), "{c:?}");
}

/// Undeclared, the clock still names what it measured, and never comes due.
#[test]
fn an_unset_superseded_clock_measures_and_owes_nothing() {
    let tmp = two_versions_one_node_either_side();
    let c = find(&clocks(tmp.path()), "superseded").clone();
    assert_eq!(c.state, State::Undeclared, "{c:?}");
    assert_eq!(c.overdue, 0);
    assert!(c.subjects.is_empty(), "{c:?}");
    assert!(c.detail.contains("1 node(s) cite 1 of 1"), "{}", c.detail);
}

/// Inside its interval the node is not yet owed. The interval runs from the superseding
/// commit, not from the node's own last touch.
#[test]
fn a_new_version_inside_its_interval_is_not_yet_due() {
    let tmp = two_versions_one_node_either_side();
    let root = tmp.path();
    config(root, "[due]\nsuperseded_after = 60\n");
    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

/// A commit to the node is what discharges it, under a verb that says somebody read it. A pin to
/// the new digest is one such commit.
#[test]
fn a_commit_to_the_owed_node_discharges_it() {
    let tmp = two_versions_one_node_either_side();
    let root = tmp.path();
    citing(root, "concept/before.yml", "Before, re-read");
    commit(root, "2026-02-20", "revise: before, against the new gauge");
    config(root, "[due]\nsuperseded_after = 14\n");
    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

/// One version is not a supersession, however old the node citing it.
#[test]
fn a_source_with_one_version_owes_nothing() {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    citing(root, "concept/before.yml", "Before");
    commit(root, "2026-01-10", "cite: the gauge");
    config(root, "[due]\nsuperseded_after = 1\n");
    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(
        c.detail.contains("no source holds a second version"),
        "{}",
        c.detail
    );
}

/// A renamed entry keeps its history (#2218). The new digest arrives in the commit that
/// renames the file, so read from the rename on, the entry's first revision holds both
/// digests, and two digests arriving together are one event. Only the revision from before
/// the rename shows the second one as new.
#[test]
fn a_new_version_recorded_in_a_rename_is_still_a_new_version() {
    let tmp = repo();
    let root = tmp.path();
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    let entry = |digests: &[&str]| {
        let records: String = digests
            .iter()
            .map(|d| format!("  - sha256: {d}\n    retrieved: 2026-01-01\n    from: 0\n"))
            .collect();
        let body = "A gauge record, with enough prose beside its records that a rename which adds \
                    one record stays well inside git's similarity threshold.\n"
            .repeat(6);
        format!("---\nid: gauge\nlocation:\n  - kind: file\n    value: sources/gauge.csv\nartifacts:\n{records}---\n\n{body}")
    };
    std::fs::write(dir.join("gauge-old.md"), entry(&["aaaaaaaaaaaaaaaa"])).unwrap();
    citing(root, "concept/before.yml", "Before");
    commit(root, "2026-01-10", "cite: the gauge");
    git(
        root,
        &[
            "mv",
            ".yidam/catalog/gauge-old.md",
            ".yidam/catalog/gauge.md",
        ],
    );
    std::fs::write(
        dir.join("gauge.md"),
        entry(&["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]),
    )
    .unwrap();
    commit(
        root,
        "2026-02-01",
        "fetch: gauge changed, under its new name",
    );
    config(root, "[due]\nsuperseded_after = 14\n");

    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    assert!(c.subjects[0].contains("before.yml"), "{c:?}");
    assert!(c.subjects[0].contains("sha256:bbbbbbbbbbbb"), "{c:?}");
}

/// A touch counts when it is in `<version>..HEAD` by reachability, not by date (#2218). The
/// node is re-read on a branch cut before the new version and merged after it. Its commit is
/// dated before the version, and it is still not an ancestor of the version commit.
#[test]
fn a_touch_merged_in_after_the_version_discharges_it_whatever_its_date() {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    citing(root, "concept/before.yml", "Before");
    commit(root, "2026-01-10", "cite: the gauge");
    git(root, &["checkout", "-q", "-b", "reread"]);
    citing(root, "concept/before.yml", "Before, re-read");
    commit(root, "2026-01-15", "revise: before");
    git(root, &["checkout", "-q", "main"]);
    gauge(root, &["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]);
    commit(root, "2026-02-01", "fetch: gauge changed");
    git(root, &["merge", "-q", "--no-edit", "reread"]);
    config(root, "[due]\nsuperseded_after = 14\n");

    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

// ── what rests on a node that cites a changed source ─────────────────────────

fn claim(root: &Path, stem: &str, label: &str, links: &[(&str, &str)]) {
    let links: String = links
        .iter()
        .map(|(target, rel)| format!("  - target: {target}\n    relationship: {rel}\n"))
        .collect();
    node(
        root,
        &format!("concept/{stem}.yml"),
        &format!("class: concept\nlabel: {label}\nlinks:\n{links}"),
    );
}

const GAUGE: (&str, &str) = ("../../catalog/gauge.md", "sourced-from");
const RESTS: &str = "[due]\nsuperseded_after = 14\nrests_on = [\"depends-on\"]\n";

/// #2874's corpus. `b` and `c` cite the gauge and `d` rests on both; `f` rests on `d`; `near`
/// links to `b` by a relationship nobody named. The gauge then gains a version.
fn a_conclusion_two_links_out() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    claim(root, "b", "B", &[GAUGE]);
    claim(root, "c", "C", &[GAUGE]);
    claim(
        root,
        "d",
        "D",
        &[("b.yml", "depends-on"), ("c.yml", "depends-on")],
    );
    claim(root, "f", "F", &[("d.yml", "depends-on")]);
    claim(root, "near", "Near", &[("b.yml", "related-to")]);
    commit(root, "2026-01-10", "establish: the chain");
    gauge(root, &["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]);
    commit(root, "2026-02-01", "fetch: gauge changed");
    config(root, RESTS);
    tmp
}

fn superseded(root: &Path) -> Clock {
    find(&clocks(root), "superseded").clone()
}

/// The path of each owed dependent, by file stem.
fn paths(c: &Clock) -> Vec<String> {
    c.dependents
        .iter()
        .map(|d| {
            let stems: Vec<&str> = d
                .path
                .iter()
                .map(|p| p.rsplit('/').next().unwrap().trim_end_matches(".yml"))
                .collect();
            assert!(d.node.ends_with(&format!("/{}.yml", stems.last().unwrap())));
            stems.join(">")
        })
        .collect()
}

fn revise(root: &Path, day: &str, stems: &[&str]) {
    for stem in stems {
        let p = root.join(format!(".yidam/corpus/concept/{stem}.yml"));
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, format!("{text}# read again {day}\n")).unwrap();
    }
    commit(root, day, "revise: read again");
}

#[test]
fn what_rests_on_a_citing_node_is_listed_beside_it_with_its_path() {
    let tmp = a_conclusion_two_links_out();
    let c = superseded(tmp.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.subjects.len(), 2, "{c:?}");
    assert_eq!(paths(&c), ["b>d", "b>d>f"], "{c:?}");
    assert_eq!(c.overdue, 4, "{c:?}");
    assert_eq!(c.dependents[0].entry, "gauge");
    assert_eq!(c.dependents[0].changed_days, 28);
    assert_eq!(c.targets().len(), 4, "{c:?}");
}

/// The gap the issue found: every citing node reviewed, and the conclusion not looked at.
#[test]
fn a_conclusion_stays_owed_after_the_nodes_it_rests_on_are_reviewed() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    revise(root, "2026-02-05", &["b", "c"]);
    let c = superseded(root);
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
    assert_eq!(paths(&c), ["b>d", "b>d>f"], "{c:?}");
    assert!(!DueReport::new(vec![c.clone()], true).passed);

    revise(root, "2026-02-06", &["d"]);
    assert_eq!(paths(&superseded(root)), ["b>d>f"]);
    revise(root, "2026-02-07", &["f"]);
    let c = superseded(root);
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.dependents.is_empty(), "{c:?}");
}

/// Read before the node it rests on was reviewed, a conclusion is owed again; it is measured
/// against each citing node on its own.
#[test]
fn a_touch_counts_only_at_or_after_each_citing_nodes_own() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    revise(root, "2026-02-05", &["b"]);
    revise(root, "2026-02-06", &["d", "f"]);
    // `c` is still to be read, so `d` rests on one unread node.
    assert_eq!(paths(&superseded(root)), ["c>d", "c>d>f"]);
    revise(root, "2026-02-07", &["c"]);
    let c = superseded(root);
    assert!(c.subjects.is_empty(), "{c:?}");
    assert_eq!(paths(&c), ["c>d", "c>d>f"], "{c:?}");
    revise(root, "2026-02-08", &["d", "f"]);
    assert_eq!(superseded(root).state, State::Ok);
    // A later edit to a node already reviewed asks for nothing again.
    revise(root, "2026-02-09", &["b"]);
    assert_eq!(superseded(root).state, State::Ok);
}

#[test]
fn a_conclusion_revised_in_the_same_commit_is_discharged() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    revise(root, "2026-02-05", &["b", "c", "d", "f"]);
    assert_eq!(superseded(root).state, State::Ok);
}

#[test]
fn a_cycle_of_dependencies_ends_and_lists_each_node_once() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    // d rests on f and f on d, d on itself, and c, which cites the gauge, on f.
    let d = [
        ("b.yml", "depends-on"),
        ("f.yml", "depends-on"),
        ("d.yml", "depends-on"),
    ];
    claim(root, "d", "D", &d);
    claim(root, "c", "C", &[GAUGE, ("f.yml", "depends-on")]);
    commit(root, "2026-02-04", "revise: a loop");
    revise(root, "2026-02-05", &["b"]);
    let c = superseded(root);
    assert!(c.subjects.is_empty(), "{c:?}");
    assert_eq!(
        paths(&c),
        ["b>d", "b>d>f"],
        "a citing node is not a dependent: {c:?}"
    );
    revise(root, "2026-02-06", &["f"]);
    assert_eq!(paths(&superseded(root)), ["b>d"]);
    revise(root, "2026-02-07", &["d"]);
    assert_eq!(superseded(root).state, State::Ok);
}

/// Without the key the row is what it was before there was one, in every state.
#[test]
fn a_corpus_that_names_no_relationship_reads_one_link_out() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    config(root, "[due]\nsuperseded_after = 14\n");
    let c = superseded(root);
    assert_eq!(
        c.detail,
        "2 node(s) past 14 day(s), longest 28 (gauge); 2 node(s) cite 1 of 1 source(s) from \
         before its latest version"
    );
    assert!(c.dependents.is_empty(), "{c:?}");
    revise(root, "2026-02-05", &["b", "c"]);
    let c = superseded(root);
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert_eq!(
        c.detail,
        "0 node(s) cite 0 of 1 source(s) from before its latest version"
    );
}

/// With no corrected source the whole report is the one a corpus without the key prints.
#[test]
fn no_corrected_source_prints_what_it_printed_before() {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    claim(root, "b", "B", &[GAUGE]);
    claim(root, "d", "D", &[("b.yml", "depends-on")]);
    commit(root, "2026-01-10", "establish: the chain");
    let said = |body: &str| {
        config(root, body);
        let report = DueReport::new(clocks(root), false);
        (
            render(&report, root),
            serde_json::to_value(&report).unwrap(),
        )
    };
    let named = said(RESTS);
    assert_eq!(named, said("[due]\nsuperseded_after = 14\n"));
    assert!(
        named
            .0
            .contains("  ok    superseded no source holds a second version\n"),
        "{}",
        named.0
    );
}

/// A misspelt name walks nothing, and a clean row over it would say nothing rests there.
#[test]
fn a_relationship_nothing_declares_is_named_and_reads_unmeasurable() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    revise(root, "2026-02-05", &["b", "c"]);
    config(
        root,
        "[due]\nsuperseded_after = 14\nrests_on = [\"depend-on\"]\n",
    );
    let c = superseded(root);
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(
        c.detail
            .contains("`rests_on` names `depend-on`, which no class declares"),
        "{c:?}"
    );
    // Declared by a class and carried by no link, it is a relationship nobody has used yet.
    node(
        root,
        "../corpus/concept.ont.yml",
        "class: concept\nlabel: Concept\nedges:\n  - relationship: depend-on\n    target: concept\n",
    );
    assert_eq!(superseded(root).state, State::Ok);
}

// ── what counts as a re-read (#3269, #3075) ──────────────────────────────────

/// Append a line to each node and commit them under `subject`.
fn touch(root: &Path, day: &str, subject: &str, stems: &[&str]) {
    for stem in stems {
        let p = root.join(format!(".yidam/corpus/concept/{stem}.yml"));
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, format!("{text}# {day}\n")).unwrap();
    }
    commit(root, day, subject);
}

/// `git mv` of one node, staged and not committed.
fn mv(root: &Path, from: &str, to: &str) {
    let at = |stem: &str| format!(".yidam/corpus/concept/{stem}.yml");
    git(root, &["mv", &at(from), &at(to)]);
}

/// The stems of the citing nodes owed a re-read.
fn owed(root: &Path) -> Vec<String> {
    let c = superseded(root);
    c.subjects
        .iter()
        .map(|s| {
            let path = s.split(" — ").next().unwrap();
            let stem = path.strip_prefix(".yidam/corpus/concept/").unwrap();
            stem.trim_end_matches(".yml").to_string()
        })
        .collect()
}

/// `b` and `c` cite the gauge, which then gains a version.
fn two_citing() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    gauge(root, &["aaaaaaaaaaaaaaaa"]);
    claim(root, "b", "B, read against the first edition", &[GAUGE]);
    claim(root, "c", "C, read against the first edition", &[GAUGE]);
    commit(root, "2026-01-10", "establish: two readings");
    gauge(root, &["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]);
    commit(root, "2026-02-01", "refresh: gauge changed");
    config(root, "[due]\nsuperseded_after = 14\n");
    tmp
}

#[test]
fn the_verb_decides_whether_a_commit_is_a_re_read() {
    let tmp = two_citing();
    let root = tmp.path();
    for subject in [
        "fix: a trailing line on every node",
        "regen: the blocks",
        "fix(corpus): a trailing line on every node",
        "Revert \"fix: a trailing line on every node\"",
        "fixup! fix: a trailing line on every node",
    ] {
        touch(root, "2026-02-03", subject, &["b", "c"]);
        assert_eq!(owed(root), ["b", "c"], "{subject}");
    }
    touch(
        root,
        "2026-02-04",
        "revise: b, against the new gauge",
        &["b"],
    );
    assert_eq!(owed(root), ["c"]);
    // A sweep after the re-read does not undo it.
    touch(root, "2026-02-05", "fix: a trailing line", &["b"]);
    assert_eq!(owed(root), ["c"]);
}

#[test]
fn extract_and_a_verb_nobody_listed_are_re_reads() {
    for subject in [
        "extract: c, from the new gauge",
        "extract(gauge): c",
        "reread: c",
        "read c against the new gauge",
        "feat(corpus): c",
    ] {
        let tmp = two_citing();
        let root = tmp.path();
        touch(root, "2026-02-03", subject, &["c"]);
        assert_eq!(owed(root), ["b"], "{subject}");
    }
}

/// Whoever wrote it had the new version in front of them, whatever they called the commit.
#[test]
fn a_node_added_after_the_version_is_read_whatever_the_verb() {
    let tmp = two_citing();
    let root = tmp.path();
    claim(root, "new", "New", &[GAUGE]);
    commit(root, "2026-02-03", "scaffold: a node");
    assert_eq!(owed(root), ["b", "c"]);
}

#[test]
fn a_rename_is_followed_and_is_not_itself_a_re_read() {
    let tmp = two_citing();
    let root = tmp.path();
    mv(root, "b", "b2");
    commit(root, "2026-02-03", "migrate: b to b2");
    assert_eq!(owed(root), ["b2", "c"]);
    // Again, this time with an edit in the same commit.
    mv(root, "b2", "b3");
    touch(root, "2026-02-04", "migrate: b2 to b3", &["b3"]);
    assert_eq!(owed(root), ["b3", "c"]);
    touch(root, "2026-02-05", "revise: b3, read again", &["b3"]);
    assert_eq!(owed(root), ["c"]);
}

#[test]
fn a_node_re_read_and_then_renamed_twice_stays_discharged() {
    let tmp = two_citing();
    let root = tmp.path();
    touch(root, "2026-02-03", "revise: b, read again", &["b"]);
    for (from, to) in [("b", "b2"), ("b2", "b3")] {
        mv(root, from, to);
        commit(root, "2026-02-04", "migrate: b moves");
        assert_eq!(owed(root), ["c"], "{to}");
    }
    // And back to the name it started with.
    mv(root, "b3", "b");
    commit(root, "2026-02-05", "migrate: b moves back");
    assert_eq!(owed(root), ["c"]);
}

/// The re-read under a name belongs to the node that had the name then.
#[test]
fn a_name_used_again_lends_nothing_to_or_from_the_node_that_left_it() {
    let tmp = two_citing();
    let root = tmp.path();
    // `b` leaves, unread, and a new node takes its name and is revised.
    mv(root, "b", "b2");
    commit(root, "2026-02-03", "migrate: b to b2");
    claim(root, "b", "Another claim entirely", &[GAUGE]);
    commit(root, "2026-02-04", "establish: another b");
    touch(root, "2026-02-05", "revise: the other b", &["b"]);
    assert_eq!(owed(root), ["b2", "c"]);

    // The other way: `b` was read, and the unread `c` then moves onto its name.
    mv(root, "b", "gone");
    commit(root, "2026-02-06", "migrate: b to gone");
    mv(root, "c", "b");
    commit(root, "2026-02-07", "migrate: c to b");
    assert_eq!(owed(root), ["b", "b2"]);
}

/// A branch renames the node while the trunk reads it again under the old name.
#[test]
fn a_rename_merged_in_later_finds_the_re_read_under_the_old_name() {
    for read_again in [true, false] {
        let tmp = two_citing();
        let root = tmp.path();
        git(root, &["add", "-A"]);
        commit(root, "2026-02-02", "decide: an interval");
        git(root, &["checkout", "-q", "-b", "moves"]);
        mv(root, "b", "b2");
        commit(root, "2026-02-03", "migrate: b to b2");
        git(root, &["checkout", "-q", "main"]);
        let subject = match read_again {
            true => "revise: b, read again",
            false => "fix: a trailing line",
        };
        touch(root, "2026-02-04", subject, &["b"]);
        git(root, &["merge", "-q", "--no-edit", "moves"]);
        let want: &[&str] = if read_again { &["c"] } else { &["b2", "c"] };
        assert_eq!(owed(root), want, "{subject}");
    }
}

/// One link on, both ends are held to the same rule.
#[test]
fn a_sweep_or_a_rename_discharges_nothing_one_link_on() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    revise(root, "2026-02-05", &["b", "c"]);
    touch(root, "2026-02-06", "fix: a trailing line", &["d", "f"]);
    assert_eq!(paths(&superseded(root)), ["b>d", "b>d>f"]);

    revise(root, "2026-02-07", &["d", "f"]);
    assert_eq!(superseded(root).state, State::Ok);
    // A sweep over the citing nodes is not a new reading of them for `d` to come after.
    touch(root, "2026-02-08", "fix: a trailing line", &["b", "c"]);
    assert_eq!(superseded(root).state, State::Ok);

    // `b` and `d` move. Each was read, and the reads are under the old names.
    mv(root, "b", "b2");
    mv(root, "d", "d2");
    let links = [("b2.yml", "depends-on"), ("c.yml", "depends-on")];
    claim(root, "d2", "D", &links);
    claim(root, "f", "F", &[("d2.yml", "depends-on")]);
    commit(root, "2026-02-09", "migrate: b and d move");
    assert_eq!(superseded(root).state, State::Ok, "{:?}", superseded(root));
}

/// The citing node's re-read is what a conclusion is measured from. A sweep that comes first
/// does not stand in for it.
#[test]
fn a_conclusion_read_after_a_sweep_of_the_citing_node_is_still_owed() {
    let tmp = a_conclusion_two_links_out();
    let root = tmp.path();
    touch(root, "2026-02-05", "fix: a trailing line", &["b", "c"]);
    revise(root, "2026-02-06", &["d", "f"]);
    assert_eq!(owed(root), ["b", "c"]);
    assert_eq!(paths(&superseded(root)), ["b>d", "b>d>f"]);
}

#[test]
fn the_text_report_caps_the_dependents_it_lists() {
    let mut clock = Clock::new("superseded", "Q", State::Due, "many");
    let row = |n: usize| Dependent {
        node: format!(".yidam/corpus/concept/n{n}.yml"),
        entry: "gauge".into(),
        changed_days: 3,
        path: ["b", "d", &format!("n{n}")]
            .iter()
            .map(|s| format!(".yidam/corpus/concept/{s}.yml"))
            .collect(),
    };
    clock.dependents = (0..SUBJECTS_SHOWN + 2).map(row).collect();
    let text = render(&DueReport::new(vec![clock], false), Path::new("/r"));
    assert!(
        text.contains(
            ".yidam/corpus/concept/n0.yml — rests on concept/d, on concept/b, which cites gauge, \
             changed 3 day(s) ago"
        ),
        "{text}"
    );
    assert!(text.contains("… and 2 more resting on those"), "{text}");
    assert!(!text.contains("n20.yml"), "{text}");
}

// ── the verdict, and the sentence about it ────────────────────────────────────

/// Being owed is not a failure. `--strict` is the only thing that makes it one.
#[test]
fn only_strict_turns_a_due_clock_into_a_nonzero_exit() {
    let overdue = vec![Clock::new("x", "Q", State::Due, "one").owing(1, "do it", Actor::Person)];
    assert!(DueReport::new(overdue.clone(), false).passed);
    assert!(!DueReport::new(overdue, true).passed);
    // And nothing due passes under either.
    let clear = vec![Clock::new("x", "Q", State::Ok, "none")];
    assert!(DueReport::new(clear.clone(), false).passed);
    assert!(DueReport::new(clear, true).passed);
}

/// An unmeasurable clock is not a due one.
///
/// A corpus that asked to be told when a source aged and holds one it cannot date has a gap
/// in its bookkeeping. Calling that due would assert something nobody knows.
#[test]
fn an_unmeasurable_clock_does_not_come_due() {
    let unknown = vec![Clock::new("x", "Q", State::Unmeasurable, "no date")];
    let r = DueReport::new(unknown, true);
    assert_eq!(r.due, 0);
    assert!(r.passed);
}

/// The line separating this report from `doctor` is on every rendering, including the one
/// with nothing to report.
#[test]
fn every_rendering_says_that_owed_is_not_broken() {
    let root = Path::new("/tmp/x");
    let clear = render(
        &DueReport::new(vec![Clock::new("x", "Q", State::Ok, "n")], false),
        root,
    );
    assert!(clear.contains("doctor"), "{clear}");

    let owed = render(
        &DueReport::new(
            vec![Clock::new("x", "Q", State::Due, "one").owing(1, "do it", Actor::Person)],
            false,
        ),
        root,
    );
    assert!(owed.contains("not being broken"), "{owed}");
    assert!(owed.contains("→ do it"), "{owed}");

    let strict = render(
        &DueReport::new(
            vec![Clock::new("x", "Q", State::Due, "one").owing(1, "do it", Actor::Person)],
            true,
        ),
        root,
    );
    assert!(strict.contains("--strict"), "{strict}");
}

/// An unset clock's remedy prints; an `ok` clock's does not exist to print.
#[test]
fn a_clean_clock_prints_no_arrow() {
    let out = render(
        &DueReport::new(vec![Clock::new("x", "Q", State::Ok, "nothing")], false),
        Path::new("/tmp/x"),
    );
    assert!(!out.contains('→'), "{out}");
}

// ── a clock a corpus declined ─────────────────────────────────────────────────

/// A decision record, by the identity `decisions-log` gives one.
fn decision(root: &Path, stem: &str, summary: &str) {
    let dir = root.join(".yidam/decisions");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{stem}.yml")),
        format!("summary: {summary}\n"),
    )
    .unwrap();
}

/// The state the report had no way to express: a corpus that decided against the thing a
/// clock measures, rather than one that has not thought about it.
///
/// Both read as `undeclared` before this key, and the only remedy on offer to the first was
/// to declare an interval for work nobody intends.
#[test]
fn a_clock_declined_in_writing_is_not_a_clock_nobody_set() {
    let tmp = repo();
    let root = tmp.path();
    decision(
        root,
        "due-clocks",
        "no index; typed retrieval answers these",
    );
    config(root, "[due.declined]\nindex = \"due-clocks\"\n");

    let all = clocks(root);
    let index = find(&all, "index");
    assert_eq!(index.state, State::Declined, "{index:?}");
    assert_eq!(
        index.record.as_deref(),
        Some(".yidam/decisions/due-clocks.yml"),
        "the decline must carry where to read why"
    );
    assert_eq!(index.remedy, None, "nothing discharges a decline");

    // And it leaves the sentence about unset clocks to the clocks that really are unset.
    let report = DueReport::new(all, false);
    assert_eq!(report.declined, 1);
    assert_eq!(report.undeclared, 9, "a decline was counted as an absence");
    assert_eq!(report.due, 0);
}

/// A declined clock still reports its measurement, for [`an_unset_clock_still_says_what_it_measured`]'s
/// reason: the reader who may one day revisit the decision is the one who needs the number.
#[test]
fn a_declined_clock_still_says_what_it_measured() {
    let tmp = repo();
    let root = tmp.path();
    decision(root, "due-clocks", "declined");
    config(root, "[due.declined]\ncatalog = \"due-clocks\"\n");

    let catalog = find(&clocks(root), "catalog").clone();
    assert_eq!(
        catalog.detail, "0 source(s), none under a TTL",
        "{catalog:?}"
    );
}

/// A decline is honoured over a clock this build could not have discharged anyway.
///
/// The two reasons a row goes quiet compose in one direction only. `Unbuildable` is a fact
/// about the binary and says nothing about whether the corpus wants the clock, so a written
/// decline still outranks it — and it must, or a corpus that argued its way out of the index
/// would see its record go unread on exactly the build that cannot act on one.
#[test]
fn a_decline_outranks_a_build_that_cannot_act() {
    let tmp = repo();
    let root = tmp.path();
    decision(root, "due-clocks", "declined");

    // `can_build = false` passed directly, and the decline composed by hand, for exactly the
    // reason [`a_corpus_that_wants_an_index_and_has_none_is_due_one`] gives. Read through
    // [`clocks`] this asserted the *other* arm's detail: with the feature on there is no
    // `Unbuildable` to outrank, so it passed on every pull request and failed on `main` under
    // `ci (cli · full features)`. The `[due.declined] index` config route is not lost with it —
    // [`a_clock_declined_in_writing_is_not_a_clock_nobody_set`] holds that, on assertions no
    // build feature can move.
    let index = clock_index(root, None, false)
        .declined("due-clocks", &crate::paths::yidam_decisions_dir(root));

    assert_eq!(index.state, State::Declined, "{index:?}");
    assert!(index.record.is_some(), "{index:?}");
    assert_eq!(index.remedy, None, "nothing discharges a decline");
    // The measurement survives, build fact and all, for the reader revisiting the decision.
    assert!(
        index.detail.contains("this binary cannot build one"),
        "{}",
        index.detail
    );
}

/// The property that keeps this from being a mute button, and the one `.yidam/lint-baseline.yml`
/// has: a decline whose record is gone stops being honoured and says so.
///
/// The record could be renamed, or never written. Either way what is left is a key asserting
/// an argument nobody can read, and the clock reverts to what it actually is.
#[test]
fn a_decline_whose_record_is_missing_is_not_honoured() {
    let tmp = repo();
    let root = tmp.path();
    config(root, "[due.declined]\ncatalog = \"due-clocks\"\n");

    let catalog = find(&clocks(root), "catalog").clone();
    assert_eq!(catalog.state, State::Undeclared, "{catalog:?}");
    assert_eq!(catalog.record, None);
    let remedy = catalog.remedy.unwrap_or_default();
    assert!(remedy.contains("due-clocks"), "{remedy}");
    assert!(remedy.contains(".yidam/decisions/"), "{remedy}");
    assert!(
        catalog.detail.contains("does not hold"),
        "{}",
        catalog.detail
    );
}

/// Declaring an interval and declining the same clock is a contradiction, and the interval
/// wins.
///
/// The direction matters: a corpus that set a clock is asking to be told, and resolving the
/// contradiction by going quiet would let a decline silence a live interval. The clock reads
/// as declared and names the contradiction, so the person who wrote both finds out.
#[test]
fn an_interval_beats_a_decline_of_the_same_clock() {
    let tmp = repo();
    let root = tmp.path();
    decision(root, "due-clocks", "declined");
    // Retrieved 59 days before the clock's day and committed on it: read from `retrieved:` the
    // entry is 29 days past a 30-day TTL, read from its commit date it is not past at all.
    source(root, "gauge", "2026-01-01", None);
    commit(root, "2026-03-01", "cite: the gauge record");
    config(
        root,
        "[catalog]\nttl_days = 30\n\n[due.declined]\ncatalog = \"due-clocks\"\n",
    );

    let catalog = find(&clocks(root), "catalog").clone();
    assert_eq!(
        catalog.state,
        State::Due,
        "a decline silenced an interval: {catalog:?}"
    );
    assert!(catalog.detail.contains("contradicts"), "{}", catalog.detail);
    assert_eq!(catalog.record, None);
}

/// A decline keyed on a clock that does not exist does nothing, so the report says so.
///
/// A typo here is the same failure as a missing record arriving through the other half of
/// the key: a declaration that reads as deliberate and has no effect.
#[test]
fn a_decline_naming_no_clock_is_reported_rather_than_ignored() {
    let tmp = repo();
    let root = tmp.path();
    decision(root, "due-clocks", "declined");
    config(root, "[due.declined]\nindices = \"due-clocks\"\n");

    let loaded = crate::config::Config::at(root);

    let cfg = loaded.strict().unwrap();
    let all = read_clocks(root, cfg, today(), &crate::env::Env::process()).unwrap();
    let unknown = unknown_declines(&cfg.due, &all);
    assert_eq!(unknown, vec!["indices".to_string()]);

    let out = render(&DueReport::new(all, false).noting(unknown), root);
    assert!(out.contains("names no clock called `indices`"), "{out}");
    assert!(out.contains("index, catalog"), "{out}");
}

/// The row prints where the decision is recorded. Without it the report says only that
/// somebody switched a clock off, which is the reading `Declined` exists to prevent.
#[test]
fn a_declined_row_prints_the_record_behind_it() {
    let declined = Clock {
        record: Some(".yidam/decisions/due-clocks.yml".to_string()),
        ..Clock::new("x", "Q", State::Declined, "no index has been built")
    };
    let report = DueReport::new(vec![declined], true);
    let out = render(&report, Path::new("/tmp/x"));
    assert!(
        out.contains("→ declined in .yidam/decisions/due-clocks.yml"),
        "{out}"
    );
    assert!(out.contains("1 clock(s) declined"), "{out}");
    // And it is not owed, under `--strict` or otherwise.
    assert_eq!(report.due, 0);
    assert!(report.passed);
    assert!(!out.contains("can never come due"), "{out}");
}

// ── asks ──────────────────────────────────────────────────────────────────────

const ASKED_AT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const REPINNED: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn pin_upstream(root: &Path, commit: &str) {
    std::fs::create_dir_all(root.join(".yidam/tonpa")).unwrap();
    std::fs::write(
        root.join(".yidam/tonpa.toml"),
        format!("[dependencies.up]\npath = \"../up\"\nrev = \"{commit}\"\n"),
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/tonpa/tonpa.lock"),
        format!(
            "[[package]]\nname = \"up\"\nurl = \"../up\"\nsha256 = \"x\"\nrev = \"{commit}\"\n"
        ),
    )
    .unwrap();
}

fn ask(root: &Path, stem: &str, header: &str) {
    let p = root.join(".yidam/asks/up").join(format!("{stem}.md"));
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("---\n{header}\n---\n# {stem}?\n")).unwrap();
}

/// One ask read at the first pin, and the dependency re-pinned past it on 2026-02-01 — 28 days
/// before `today()`. A second ask asked at the new pin, and a third already answered.
fn repinned_past_an_ask() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    pin_upstream(root, ASKED_AT);
    ask(
        root,
        "stale",
        &format!("pin: {}\nstatus: open", &ASKED_AT[..8]),
    );
    ask(
        root,
        "settled",
        &format!("pin: {ASKED_AT}\nstatus: answered\nanswered_at: {REPINNED}"),
    );
    commit(root, "2026-01-10", "ask: up, twice");
    pin_upstream(root, REPINNED);
    commit(root, "2026-02-01", "pin: up moved");
    ask(
        root,
        "current",
        &format!("pin: {}\nstatus: open", &REPINNED[..12]),
    );
    commit(root, "2026-02-03", "ask: up, at the new pin");
    tmp
}

#[test]
fn an_ask_its_corpus_has_moved_past_is_due_from_the_re_pin() {
    let tmp = repinned_past_an_ask();
    let root = tmp.path();
    config(root, "[due]\nasks_after = 7\n");

    let c = find(&clocks(root), "asks").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 1, "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    let s = &c.subjects[0];
    assert!(s.starts_with(".yidam/asks/up/stale.md"), "{s}");
    assert!(s.contains("28 day(s)"), "{s}");
    assert!(s.contains("bbbbbbbbbbbb"), "{s}");
    assert_eq!(c.actor, Some(Actor::Person), "{c:?}");
    assert!(
        !c.remedy.unwrap_or_default().contains("propose"),
        "whether a corpus answered is a reading, not a drafted commit"
    );
}

/// A pin that still matches is waiting on the far side, however old, and an answered ask is
/// not open — neither is owed, at any interval.
#[test]
fn an_ask_at_the_current_pin_or_answered_is_owed_nothing() {
    let tmp = repinned_past_an_ask();
    let root = tmp.path();
    std::fs::remove_file(root.join(".yidam/asks/up/stale.md")).unwrap();
    config(root, "[due]\nasks_after = 0\n");
    let c = find(&clocks(root), "asks").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(
        c.detail.contains("1 open ask(s), 0 read against"),
        "{}",
        c.detail
    );
}

#[test]
fn an_ask_inside_its_interval_is_not_yet_due() {
    let tmp = repinned_past_an_ask();
    let root = tmp.path();
    config(root, "[due]\nasks_after = 60\n");
    let c = find(&clocks(root), "asks").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

#[test]
fn an_unset_asks_clock_measures_and_owes_nothing() {
    let tmp = repinned_past_an_ask();
    let c = find(&clocks(tmp.path()), "asks").clone();
    assert_eq!(c.state, State::Undeclared, "{c:?}");
    assert_eq!(c.overdue, 0);
    assert!(
        c.detail
            .contains("2 open ask(s), 1 read against a pin since moved"),
        "{}",
        c.detail
    );
}

/// A re-pin nobody committed has no date. It is owed on the day at `0`, and unmeasurable
/// past it rather than either due or clean.
#[test]
fn an_uncommitted_re_pin_is_unmeasurable_past_zero() {
    let tmp = repo();
    let root = tmp.path();
    pin_upstream(root, REPINNED);
    ask(root, "stale", &format!("pin: {ASKED_AT}\nstatus: open"));

    config(root, "[due]\nasks_after = 7\n");
    let c = find(&clocks(root), "asks").clone();
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");

    config(root, "[due]\nasks_after = 0\n");
    let c = find(&clocks(root), "asks").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
}

/// A dependency read live from a sibling's tree has nothing to have moved past, and the clock
/// says so rather than counting the ask clean.
#[test]
fn an_ask_to_a_live_dependency_is_said_to_have_no_pin() {
    let tmp = repo();
    let root = tmp.path();
    std::fs::create_dir_all(root.join(".yidam")).unwrap();
    std::fs::write(
        root.join(".yidam/tonpa.toml"),
        "[dependencies.up]\npath = \"../up\"\n",
    )
    .unwrap();
    ask(root, "q", &format!("pin: {ASKED_AT}\nstatus: open"));
    let c = find(&clocks(root), "asks").clone();
    assert!(
        c.detail.contains("1 to a dependency with no pin"),
        "{}",
        c.detail
    );
}

/// Declared at `ASKED_AT`, locked at `REPINNED`, and one open ask at the lock's pin: owed
/// nothing while both files read, at any interval.
fn asked_at_the_lock(root: &Path) {
    pin_upstream(root, REPINNED);
    std::fs::write(
        root.join(".yidam/tonpa.toml"),
        format!("[dependencies.up]\npath = \"../up\"\nrev = \"{ASKED_AT}\"\n"),
    )
    .unwrap();
    ask(root, "q", &format!("pin: {REPINNED}\nstatus: open"));
    config(root, "[due]\nasks_after = 7\n");
}

/// The control for the two below, and the line they change: both files read, nothing said.
#[test]
fn an_ask_read_against_both_files_says_nothing_about_them() {
    let tmp = repo();
    asked_at_the_lock(tmp.path());
    let c = find(&clocks(tmp.path()), "asks").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert_eq!(c.detail, "1 open ask(s), 0 read against a pin since moved");
}

/// Best-effort since #1657, and said (#1665). Every pin falls back to the declared `rev`,
/// so the ask reads as moved when nothing moved, and the line names the file it could not
/// read. Still no failure: `doctor` is the report that fails over it.
#[test]
fn an_unreadable_lock_is_named_beside_the_count() {
    let tmp = repo();
    let root = tmp.path();
    asked_at_the_lock(root);
    std::fs::write(root.join(".yidam/tonpa/tonpa.lock"), "[[package\n").unwrap();
    let c = find(&clocks(root), "asks").clone();
    assert!(
        c.detail.contains("1 read against a pin since moved")
            && c.detail.contains("could not read .yidam/tonpa/tonpa.lock"),
        "{}",
        c.detail
    );
    assert!(!c.detail.contains("tonpa.toml"), "{}", c.detail);
    assert!(!c.detail.contains('\n'), "one line: {}", c.detail);
}

/// The config is not best-effort (#2009). Read as declaring nothing, the ask was compared with
/// no pin, and the line that named the file was `?`, which is not `due` and passed `--strict`.
/// No clock is read beside it: the error is `load_config`'s one line, naming the file.
#[test]
fn an_unreadable_tonpa_toml_stops_the_clocks() {
    let tmp = repo();
    let root = tmp.path();
    asked_at_the_lock(root);
    std::fs::write(root.join(".yidam/tonpa.toml"), "[dependencies.up\n").unwrap();
    let line = stopped(root);
    assert!(
        crate::paths::slash_str(&line).contains(".yidam/tonpa.toml"),
        "{line}"
    );
    assert!(!line.contains("tonpa.lock"), "{line}");
    assert!(!line.contains('\n'), "one line: {line}");
}

/// An absent lock is nothing locked yet, a normal state and not a read that failed.
#[test]
fn an_absent_lock_is_not_reported_as_unreadable() {
    let tmp = repo();
    let root = tmp.path();
    asked_at_the_lock(root);
    std::fs::remove_file(root.join(".yidam/tonpa/tonpa.lock")).unwrap();
    let c = find(&clocks(root), "asks").clone();
    assert!(!c.detail.contains("could not read"), "{}", c.detail);
    assert!(
        c.detail.contains("1 read against a pin since moved"),
        "{}",
        c.detail
    );
}

// ── the coverage clock ────────────────────────────────────────────────────────

/// Bytes filed in a scratch cache under their digest, the way `catalog-fetch` leaves them.
fn cached(cache: &Path, bytes: &[u8]) -> String {
    let hash = crate::vault::ContentHash::of_bytes(bytes);
    let path = crate::vault::Cache::at(cache).path_of(&hash);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    hash.as_str().to_string()
}

/// A catalog entry `lis` holding one record per digest, oldest first, with an optional TTL and
/// `resource:` per record.
fn lis(root: &Path, records: &[(&str, Option<&str>)], ttl: Option<u32>) {
    use std::fmt::Write as _;
    let body: String = records
        .iter()
        .map(|(d, r)| {
            let mut s = format!("  - sha256: {d}\n    retrieved: 2026-02-20\n    from: 0\n");
            if let Some(r) = r {
                writeln!(s, "    resource: {r}").unwrap();
            }
            s
        })
        .collect();
    let ttl = ttl.map(|t| format!("ttl_days: {t}\n")).unwrap_or_default();
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lis-136-legislation-list.md"),
        format!(
            "---\nid: lis-136-legislation-list\nretrieved: 2026-02-20\n{ttl}location:\n  - kind: url\n    value: https://example.test/lis\nartifacts:\n{body}---\n\nThe session's bill list.\n"
        ),
    )
    .unwrap();
}

fn bill(root: &Path, stem: &str, number: &str) {
    node(
        root,
        &format!("bill/{stem}.yml"),
        &format!("class: bill\nlabel: {number}\nproperties:\n  number: \"{number}\"\n"),
    );
}

fn universe_json() -> crate::config::CoverageConfig {
    crate::config::CoverageConfig {
        source: "lis-136-legislation-list".into(),
        select: Some("$.items[*].number".into()),
        class: "bill".into(),
        property: "number".into(),
        ..Default::default()
    }
}

fn coverage_clock(root: &Path, decls: &[crate::config::CoverageConfig], cache: &Path) -> Clock {
    clock_coverage(
        root,
        &declared(root),
        decls,
        ttl(root),
        today(),
        &Default::default(),
        Some(&crate::vault::Cache::at(cache)),
    )
}

const THREE_BILLS: &[u8] =
    br#"{"items":[{"number":"HB 1"},{"number":"S.B. 214"},{"number":"HJR 2"},{"number":"HB 1"}]}"#;

/// The case #1491 reports: a list in the catalog, a class covering part of it, and the member
/// nobody held — named, not only counted.
#[test]
fn a_listed_member_no_instance_carries_is_due_and_named() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    bill(root, "hb-1", "HB 1");
    bill(root, "hjr-2", "hjr2");

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    // Three distinct members — the repeated `HB 1` is one — and the two held are matched
    // across case and spacing.
    assert_eq!(c.overdue, 1, "{c:?}");
    assert!(c.detail.contains("2 of 3 covered, 1 missing"), "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    assert!(c.subjects[0].starts_with("S.B. 214 — "), "{c:?}");
    assert_eq!(c.actor, Some(Actor::Person));
    assert_eq!(c.interval.as_deref(), Some("[[due.coverage]]"));
}

#[test]
fn a_universe_every_member_of_which_is_held_is_ok() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    bill(root, "hb-1", "HB 1");
    bill(root, "sb-214", "SB 214");
    bill(root, "hjr-2", "HJR 2");

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert_eq!(c.overdue, 0);
    assert!(c.subjects.is_empty());
}

/// Only the newest record is the universe. An older list that named a bill since withdrawn
/// is not owed.
#[test]
fn the_newest_record_is_the_universe() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let old = cached(cache.path(), br#"{"items":[{"number":"HB 99"}]}"#);
    let new = cached(cache.path(), br#"{"items":[{"number":"HB 1"}]}"#);
    lis(root, &[(&old, None), (&new, None)], None);
    bill(root, "hb-1", "HB 1");

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Ok, "{c:?}");
}

/// A declared resource reads that resource's newest record, not the entry's.
#[test]
fn a_declared_resource_picks_its_own_record() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let bills = cached(cache.path(), br#"{"items":[{"number":"HB 1"}]}"#);
    let other = cached(cache.path(), br#"{"items":[{"number":"MTG 7"}]}"#);
    lis(
        root,
        &[(&bills, Some("bills")), (&other, Some("meetings"))],
        None,
    );
    bill(root, "hb-1", "HB 1");

    let mut u = universe_json();
    u.resource = Some("bills".into());
    assert_eq!(coverage_clock(root, &[u], cache.path()).state, State::Ok);
    // Without it the newest record is the meetings list, and its member is owed.
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
}

/// A CSV column is read by its header.
#[test]
fn a_csv_universe_is_read_by_column() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(
        cache.path(),
        b"Bill,Title\nHB 1,An act\n\"SB 214\",\"Another, act\"\n",
    );
    lis(root, &[(&d, None)], None);
    bill(root, "hb-1", "HB 1");

    let u = crate::config::CoverageConfig {
        select: None,
        column: Some("Bill".into()),
        ..universe_json()
    };
    let c = coverage_clock(root, std::slice::from_ref(&u), cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.subjects.len(), 1);
    assert!(c.subjects[0].starts_with("SB 214"), "{c:?}");

    let wrong = crate::config::CoverageConfig {
        column: Some("Number".into()),
        ..u
    };
    let c = coverage_clock(root, &[wrong], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("no column `Number`"), "{c:?}");
    assert!(c.detail.contains("`Bill`, `Title`"), "{c:?}");
}

/// The second instance #1491 reports: a list filed empty under a long TTL. Empty is not
/// settled, so it is not `ok`.
#[test]
fn an_empty_list_is_not_a_covered_universe() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), br#"{"items":[]}"#);
    lis(root, &[(&d, None)], Some(3650));

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("empty is not settled"), "{c:?}");
}

/// A source past its TTL makes a zero gap stale coverage — and leaves a real gap owed, since a
/// newer list can only add to it.
#[test]
fn a_stale_source_undermines_only_a_zero() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    // Retrieved 2026-02-20, read on 2026-03-01: nine days old against a TTL of one.
    lis(root, &[(&d, None)], Some(1));
    bill(root, "hb-1", "HB 1");
    bill(root, "sb-214", "SB 214");
    bill(root, "hjr-2", "HJR 2");

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("stale coverage, not zero gap"), "{c:?}");

    std::fs::remove_file(root.join(".yidam/corpus/bill/sb-214.yml")).unwrap();
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(c.detail.contains("stale coverage"), "{c:?}");
}

/// Bytes the cache does not hold are a universe nobody can read here, and the remedy says how
/// to get them.
#[test]
fn bytes_missing_from_the_cache_are_unmeasurable() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = crate::vault::ContentHash::of_bytes(THREE_BILLS);
    lis(root, &[(d.as_str(), None)], None);

    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("`yidam vault pull`"), "{c:?}");
}

#[test]
fn a_universe_naming_no_entry_or_no_artifact_is_unmeasurable() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("names no catalog entry"), "{c:?}");

    lis(root, &[], None);
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("records no artifact"), "{c:?}");
    assert!(c.detail.contains("catalog fetch"), "{c:?}");
}

/// Both selectors, or neither, is a declaration that does not say how to read the list.
#[test]
fn a_universe_must_say_one_way_to_read_it() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    for (select, column, says) in [
        (Some("$.items"), Some("Bill"), "both"),
        (None, None, "neither"),
    ] {
        let u = crate::config::CoverageConfig {
            select: select.map(Into::into),
            column: column.map(Into::into),
            ..universe_json()
        };
        let c = coverage_clock(root, &[u], cache.path());
        assert_eq!(c.state, State::Unmeasurable, "{c:?}");
        assert!(c.detail.contains(says), "{c:?}");
    }
}

/// One unreadable universe does not hide another's gap.
#[test]
fn a_gap_in_one_universe_is_due_beside_one_that_cannot_be_read() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    let broken = crate::config::CoverageConfig {
        source: "nowhere".into(),
        ..universe_json()
    };
    let c = coverage_clock(root, &[broken, universe_json()], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 3);
    assert!(
        c.detail.contains("names no catalog entry `nowhere`"),
        "{c:?}"
    );
    assert_eq!(c.interval.as_deref(), Some("[[due.coverage]] × 2"));
}

/// No universe is an unset clock, read through the config like every other.
#[test]
fn an_undeclared_coverage_clock_names_the_table() {
    let tmp = repo();
    let all = clocks(tmp.path());
    let c = find(&all, "coverage");
    assert_eq!(c.state, State::Undeclared, "{c:?}");
    assert!(
        c.remedy
            .as_deref()
            .unwrap_or_default()
            .contains("[[due.coverage]]"),
        "{c:?}"
    );
}

/// The table parses from `.yidam/config.toml`, and a key it does not know is refused there.
#[test]
fn a_coverage_table_parses_and_refuses_a_typo() {
    let tmp = repo();
    let root = tmp.path();
    config(
        root,
        "[[due.coverage]]\nsource = \"lis\"\nselect = \"$.items[*].number\"\nclass = \"bill\"\nproperty = \"number\"\n",
    );
    let loaded = crate::config::Config::at(root);
    let cfg = loaded.strict().unwrap();
    assert_eq!(cfg.due.coverage.len(), 1);
    assert_eq!(cfg.due.coverage[0].class, "bill");

    config(
        root,
        "[[due.coverage]]\nsource = \"lis\"\nselct = \"$.items\"\nclass = \"bill\"\nproperty = \"number\"\n",
    );
    assert!(crate::config::Config::at(root).strict().is_err());
}

// ── narrowing a universe (#1495) ──────────────────────────────────────────────

/// An assembly's list: two bills, a joint resolution, and two resolutions the corpus leaves
/// out. Its `HB 1` is the 136th's.
const MIXED_LIST: &[u8] = br#"{"items":[{"number":"HB 1"},{"number":"SB 2"},{"number":"HJR 3"},{"number":"HCR 4"},{"number":"SR 5"}]}"#;

fn universe_matching(pattern: &str) -> crate::config::CoverageConfig {
    crate::config::CoverageConfig {
        matches: Some(pattern.into()),
        ..universe_json()
    }
}

/// The first half of #1495: the list itself is the universe, and the resolutions the corpus
/// leaves out are outside it — counted, so a pattern that drops too much is seen.
#[test]
fn matches_puts_identifiers_outside_the_universe_and_counts_them() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), MIXED_LIST);
    lis(root, &[(&d, None)], None);
    bill(root, "hb-1", "HB 1");
    bill(root, "sb-2", "SB 2");

    let decl = universe_matching(r"^(HB|SB|HJR|SJR)\b");
    let c = coverage_clock(root, std::slice::from_ref(&decl), cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(
        c.detail
            .contains("2 of 3 covered, 1 missing, 2 listed outside `matches`"),
        "{c:?}"
    );
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    assert!(c.subjects[0].starts_with("HJR 3 — "), "{c:?}");

    bill(root, "hjr-3", "HJR 3");
    let c = coverage_clock(root, &[decl], cache.path());
    assert_eq!(c.state, State::Ok, "{c:?}");

    // The control: without the pattern the two resolutions are owed.
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.overdue, 2, "{c:?}");
    assert!(!c.detail.contains("outside `matches`"), "{c:?}");
}

/// A pattern that excludes every member leaves an empty universe, which is not a covered one;
/// a pattern that does not compile is reported as itself, not as a gap.
#[test]
fn a_pattern_that_excludes_everything_or_does_not_compile_is_unmeasurable() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), MIXED_LIST);
    lis(root, &[(&d, None)], None);

    let c = coverage_clock(root, &[universe_matching("^XX")], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(
        c.detail
            .contains("puts all 5 of `lis-136-legislation-list`'s identifiers outside"),
        "{c:?}"
    );

    let c = coverage_clock(root, &[universe_matching("^(HB")], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("is not a regular expression"), "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

fn assembly(root: &Path, stem: &str) {
    node(
        root,
        &format!("general-assembly/{stem}.yml"),
        &format!("class: general-assembly\nlabel: {stem}\n"),
    );
}

/// A bill node introduced in one assembly, linked the way a node writes it: relative to itself.
fn bill_in(root: &Path, stem: &str, number: &str, assembly: &str) {
    node(
        root,
        &format!("bill/{stem}.yml"),
        &format!(
            "class: bill\nlabel: {number}\nproperties:\n  number: \"{number}\"\nlinks:\n  \
             - target: ../general-assembly/{assembly}.yml\n    relationship: introduced-in\n"
        ),
    );
}

fn universe_in(assembly: &str) -> crate::config::CoverageConfig {
    crate::config::CoverageConfig {
        scope: Some(crate::config::CoverageScopeConfig {
            relationship: "introduced-in".into(),
            target: format!("general-assembly/{assembly}.yml"),
        }),
        ..universe_json()
    }
}

/// The second half of #1495: bill numbers restart every assembly, so the 135th's `HB 1` must
/// not cover the 136th's.
#[test]
fn a_scoped_class_is_covered_only_by_instances_carrying_the_edge() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), br#"{"items":[{"number":"HB 1"}]}"#);
    lis(root, &[(&d, None)], None);
    assembly(root, "135th");
    assembly(root, "136th");
    bill_in(root, "hb-1-135", "HB 1", "135th");

    // The control: class-wide, the 135th's bill covers the 136th's member.
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.state, State::Ok, "{c:?}");

    let c = coverage_clock(root, &[universe_in("136th")], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(
        c.detail
            .contains("bill.number with `introduced-in → general-assembly/136th.yml`"),
        "{c:?}"
    );
    assert!(
        c.subjects[0].contains(
            "carried by no `bill` with `introduced-in → general-assembly/136th.yml` as `number`"
        ),
        "{c:?}"
    );

    // A bill with the right number and the wrong relationship to the right assembly does not
    // cover it either.
    node(
        root,
        "bill/hb-1-136-cited.yml",
        "class: bill\nlabel: HB 1\nproperties:\n  number: \"HB 1\"\nlinks:\n  \
         - target: ../general-assembly/136th.yml\n    relationship: cites\n",
    );
    let c = coverage_clock(root, &[universe_in("136th")], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");

    bill_in(root, "hb-1-136", "HB 1", "136th");
    let c = coverage_clock(
        root,
        &[universe_in("136th"), universe_in("135th")],
        cache.path(),
    );
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert_eq!(c.interval.as_deref(), Some("[[due.coverage]] × 2"));
}

/// A scope naming no node would read every member as missing; it is reported as what it is.
#[test]
fn a_scope_targeting_no_node_is_unmeasurable() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), br#"{"items":[{"number":"HB 1"}]}"#);
    lis(root, &[(&d, None)], None);
    assembly(root, "136th");

    let c = coverage_clock(root, &[universe_in("137th")], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(
        c.detail
            .contains("targets `general-assembly/137th.yml`, which is no node"),
        "{c:?}"
    );
    assert!(c.subjects.is_empty(), "{c:?}");

    let mut blank = universe_in("136th");
    blank.scope.as_mut().unwrap().relationship = " ".into();
    let c = coverage_clock(root, &[blank], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("needs both"), "{c:?}");
}

/// Both keys parse from `.yidam/config.toml`, the scope as an inline table, and a key the
/// scope does not know is refused there.
#[test]
fn matches_and_scope_parse_and_a_scope_typo_is_refused() {
    let tmp = repo();
    let root = tmp.path();
    let table = "[[due.coverage]]\nsource = \"lis\"\nselect = \"$[*].number\"\nclass = \"bill\"\nproperty = \"number\"\nmatches = '^(HB|SB)\\b'\n";
    config(
        root,
        &format!("{table}scope = {{ relationship = \"introduced-in\", target = \"general-assembly/136th.yml\" }}\n"),
    );
    let loaded = crate::config::Config::at(root);
    let cfg = loaded.strict().unwrap();
    let u = &cfg.due.coverage[0];
    assert_eq!(u.matches.as_deref(), Some(r"^(HB|SB)\b"));
    let scope = u.scope.as_ref().unwrap();
    assert_eq!(scope.relationship, "introduced-in");
    assert_eq!(scope.target, "general-assembly/136th.yml");

    config(
        root,
        &format!("{table}scope = {{ relation = \"introduced-in\", target = \"x.yml\" }}\n"),
    );
    assert!(crate::config::Config::at(root).strict().is_err());
}

// ── orphans and except (RFC-0051 §6, #1526) ──────────────────────────────────

fn universe_orphans() -> crate::config::CoverageConfig {
    crate::config::CoverageConfig {
        orphans: true,
        ..universe_json()
    }
}

/// One report names both directions: the member no node carries, and the node whose key the
/// list no longer holds.
#[test]
fn orphans_names_a_node_whose_key_no_member_names() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    bill(root, "hb-1", "HB 1");
    bill(root, "hjr-2", "HJR 2");
    bill(root, "hb-9", "HB 9");
    node(root, "bill/untitled.yml", "class: bill\nlabel: Untitled\n");

    let c = coverage_clock(root, &[universe_orphans()], cache.path());
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 2, "{c:?}");
    assert!(
        c.detail.contains("2 of 3 covered, 1 missing, 1 orphan(s)"),
        "{c:?}"
    );
    assert!(c.subjects[0].starts_with("S.B. 214 — "), "{c:?}");
    // A node carrying no key names nothing, so it is no orphan.
    assert_eq!(
        c.subjects[1],
        "bill/hb-9.yml — its `number` `HB 9` is no member of lis-136-legislation-list"
    );
    assert!(c.remedy.as_deref().unwrap().contains("except"), "{c:?}");

    // Without `orphans`, the report is what it was.
    let c = coverage_clock(root, &[universe_json()], cache.path());
    assert_eq!(c.overdue, 1, "{c:?}");
    assert!(!c.detail.contains("orphan"), "{c:?}");
    assert!(!c.remedy.as_deref().unwrap().contains("except"), "{c:?}");
}

/// `except` leaves a retired instance out and counts it; it still covers a member it holds.
/// `matches` keeps an identifier the list was narrowed away from out of the orphans.
#[test]
fn except_keeps_a_retired_instance_and_counts_it() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], None);
    node(
        root,
        "bill/hb-1.yml",
        "class: bill\nlabel: HB 1 (retired)\nproperties:\n  number: HB 1\n",
    );
    bill(root, "hjr-2", "HJR 2");
    bill(root, "sb-214", "SB 214");
    node(
        root,
        "bill/hb-7.yml",
        "class: bill\nlabel: HB 7 (retired)\nproperties:\n  number: HB 7\n",
    );
    bill(root, "hcr-3", "HCR 3");

    let mut u = universe_orphans();
    u.matches = Some(r"^(HB|SB|HJR|S\.B\.)".into());
    u.except = Some(crate::config::CoverageExcept::One(
        crate::config::CoverageExceptConfig {
            field: "label".into(),
            matches: r"\(retired\)$".into(),
        },
    ));
    let c = coverage_clock(root, &[u.clone()], cache.path());
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(
        c.detail
            .contains("3 of 3 covered, 0 missing, 0 orphan(s), 1 kept by `except`"),
        "{c:?}"
    );

    // An `except` on a property, as a list, and one that does not compile.
    u.except = Some(crate::config::CoverageExcept::Many(vec![
        crate::config::CoverageExceptConfig {
            field: "number".into(),
            matches: "^HB 7$".into(),
        },
    ]));
    assert_eq!(
        coverage_clock(root, &[u.clone()], cache.path()).state,
        State::Ok
    );
    u.except = Some(crate::config::CoverageExcept::Many(vec![
        crate::config::CoverageExceptConfig {
            field: "label".into(),
            matches: "(".into(),
        },
    ]));
    let c = coverage_clock(root, &[u], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("not a regular expression"), "{c:?}");
}

/// A stale list may predate a key, so it does not call that key's node an orphan.
#[test]
fn a_stale_list_reads_no_orphans() {
    let tmp = repo();
    let root = tmp.path();
    let cache = tempfile::TempDir::new().unwrap();
    let d = cached(cache.path(), THREE_BILLS);
    lis(root, &[(&d, None)], Some(1));
    bill(root, "hb-1", "HB 1");
    bill(root, "sb-214", "SB 214");
    bill(root, "hjr-2", "HJR 2");
    bill(root, "hb-9", "HB 9");

    let c = coverage_clock(root, &[universe_orphans()], cache.path());
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("orphans not read"), "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");
}

/// `except` reads one table or a list of them from config.
#[test]
fn except_reads_one_table_or_a_list() {
    for table in [
        "except = { field = \"label\", matches = \"x\" }\n",
        "except = [{ field = \"label\", matches = \"x\" }, { field = \"n\", matches = \"y\" }]\n",
    ] {
        let tmp = repo();
        let root = tmp.path();
        config(
            root,
            &format!(
                "[[due.coverage]]\nsource = \"s\"\nselect = \"$\"\nclass = \"c\"\nproperty = \"p\"\norphans = true\n{table}"
            ),
        );
        let loaded = crate::config::Config::at(root);
        let cfg = loaded.strict().unwrap();
        let u = &cfg.due.coverage[0];
        assert!(u.orphans);
        assert!(!u.except.as_ref().unwrap().tables().is_empty());
    }
}

/// The text report lists a long gap's first members and says the rest are in JSON.
#[test]
fn a_long_subject_list_is_capped_in_text_only() {
    let mut c = Clock::new("coverage", "Q", State::Due, "many").owing(30, "add", Actor::Person);
    c.subjects = (0..30).map(|i| format!("HB {i}")).collect();
    let r = DueReport::new(vec![c], false);
    let out = render(&r, Path::new("/tmp/x"));
    assert!(out.contains("HB 19"), "{out}");
    assert!(!out.contains("HB 20\n"), "{out}");
    assert!(out.contains("… and 10 more"), "{out}");
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["clocks"][0]["subjects"].as_array().unwrap().len(), 30);
}

// ── pinned reads (RFC-0051 §4) ────────────────────────────────────────────────

/// Write `src/lib.rs` and commit it on `day`, returning the commit.
fn code(dir: &Path, day: &str, body: &str) -> String {
    crate::git::fixture::write(dir, "src/lib.rs", body);
    commit(dir, day, &format!("establish: code of {day}"));
    crate::git::fixture::git_out(dir, &["rev-parse", "HEAD"])
}

/// A catalog entry `game` holding one pinned read of `src/lib.rs`.
fn pinned_entry(root: &Path, at: &str, repo: Option<&str>) {
    let repo = repo.map_or(String::new(), |r| format!("    repo: {r}\n"));
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("game.md"),
        format!(
            "---\nid: game\nlocation:\n  - kind: file\n    value: src/lib.rs\n    commit: {at}\n{repo}---\n\nThe game crate.\n"
        ),
    )
    .unwrap();
}

/// A registry kept as TOML in the corpus's own repository, read by a pin (RFC-0051 §6).
fn registry(dir: &Path, day: &str, ids: &[&str]) -> String {
    let body: String = ids
        .iter()
        .map(|id| format!("[[entry]]\nid = \"{id}\"\n\n"))
        .collect();
    crate::git::fixture::write(dir, "game/defaults.toml", &body);
    commit(dir, day, &format!("establish: registry of {day}"));
    crate::git::fixture::git_out(dir, &["rev-parse", "HEAD"])
}

fn pinned_registry(root: &Path, at: &str) {
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ce-gameplay-defaults.md"),
        format!(
            "---\nid: ce-gameplay-defaults\nlocation:\n  - kind: file\n    value: game/defaults.toml\n    commit: {at}\n---\n\nThe defaults registry.\n"
        ),
    )
    .unwrap();
}

fn choice(root: &Path, key: &str) {
    node(
        root,
        &format!("engine-choice/{key}.yml"),
        &format!("class: engine-choice\nlabel: {key}\nproperties:\n  key: {key}\n"),
    );
}

fn universe_registry() -> crate::config::CoverageConfig {
    crate::config::CoverageConfig {
        source: "ce-gameplay-defaults".into(),
        select: Some("$.entry[*].id".into()),
        class: "engine-choice".into(),
        property: "key".into(),
        ..Default::default()
    }
}

fn registry_clock(root: &Path) -> Clock {
    clock_coverage(
        root,
        &declared(root),
        &[universe_registry()],
        ttl(root),
        today(),
        &Default::default(),
        None,
    )
}

/// A pinned TOML registry needs no fetch and no cache: its keys with no node are named.
#[test]
fn a_pinned_toml_registry_is_a_universe_without_a_fetch() {
    let tmp = repo();
    let root = tmp.path();
    let at = registry(
        root,
        "2026-01-02",
        &["build-period", "cap-rate", "pro-forma"],
    );
    pinned_registry(root, &at);
    choice(root, "build-period");
    commit(root, "2026-01-03", "cite: the registry");

    let c = registry_clock(root);
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(c.detail.contains("1 of 3 covered, 2 missing"), "{c:?}");
    assert!(c.subjects[0].starts_with("cap-rate — "), "{c:?}");
    assert!(c.subjects[1].starts_with("pro-forma — "), "{c:?}");

    // The universe is the file at the pin, not the file now: a key added since is not listed.
    registry(
        root,
        "2026-01-04",
        &["build-period", "cap-rate", "pro-forma", "new"],
    );
    let c = registry_clock(root);
    assert!(c.detail.contains("1 of 3 covered, 2 missing"), "{c:?}");
}

/// A registry that changed after its read makes a zero gap stale coverage, not zero, and
/// leaves a non-zero gap owed.
#[test]
fn a_pinned_registry_that_changed_is_stale_coverage() {
    let tmp = repo();
    let root = tmp.path();
    let at = registry(root, "2026-01-02", &["build-period"]);
    pinned_registry(root, &at);
    choice(root, "build-period");
    commit(root, "2026-01-03", "cite: the registry");
    assert_eq!(registry_clock(root).state, State::Ok);

    registry(root, "2026-01-04", &["build-period", "cap-rate"]);
    let c = registry_clock(root);
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(
        c.detail
            .contains("game/defaults.toml changed in 1 commit since"),
        "{c:?}"
    );
    assert!(c.detail.contains("stale coverage, not zero gap"), "{c:?}");

    // A gap read at the pin is owed whatever has changed since.
    std::fs::remove_file(root.join(".yidam/corpus/engine-choice/build-period.yml")).unwrap();
    let c = registry_clock(root);
    assert_eq!(c.state, State::Due, "{c:?}");
}

/// A pin git cannot read is unmeasurable, and says so, rather than every member missing.
#[test]
fn a_pin_git_does_not_hold_is_unread() {
    let tmp = repo();
    let root = tmp.path();
    pinned_registry(root, "0123456789abcdef0123456789abcdef01234567");
    let c = registry_clock(root);
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
    assert!(c.detail.contains("which git does not hold"), "{c:?}");
}

/// A read of code is current however old it is: a TTL the corpus declared does not reach it,
/// and an unrelated commit since does not move it.
#[test]
fn a_pin_on_unchanged_code_is_never_due_however_old() {
    let tmp = repo();
    let root = tmp.path();
    let at = code(root, "2020-01-01", "pub fn load() {}\n");
    pinned_entry(root, &at, None);
    commit(root, "2020-01-02", "cite: the game crate");
    node(root, "concept/b.yml", "class: concept\nlabel: B\n");
    commit(root, "2026-02-01", "establish: b");
    config(root, "[catalog]\nttl_days = 30\n");

    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.detail.contains("1 pinned read(s) compared"), "{c:?}");
    assert!(c.detail.contains("0 of 1 source(s) under a TTL"), "{c:?}");
}

/// The branch that changed the code sees the read come due, and the line names the change.
#[test]
fn a_branch_that_changes_pinned_code_sees_the_read_come_due() {
    let tmp = repo();
    let root = tmp.path();
    let at = code(root, "2026-01-02", "pub fn load() {}\n");
    pinned_entry(root, &at, None);
    commit(root, "2026-01-03", "cite: the game crate");
    git(root, &["checkout", "-q", "-b", "change"]);
    let now = code(root, "2026-01-04", "pub fn load() -> u8 { 1 }\n");

    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.overdue, 1);
    assert_eq!(
        c.subjects,
        vec![format!(
            "game — src/lib.rs changed in 1 commit since {} (now {})",
            &at[..7],
            &now[..8]
        )]
    );
    assert!(
        !c.remedy.as_deref().unwrap_or_default().contains("propose"),
        "{c:?}"
    );

    // Back on the branch that did not change it, nothing is owed.
    git(root, &["checkout", "-q", "-"]);
    assert_eq!(find(&clocks(root), "catalog").state, State::Ok);
}

/// Moving `commit:` across commits that left the file alone is a re-date, not a new edition,
/// and asks nothing of the nodes citing the entry. Moving it onto changed code does.
#[test]
fn re_dating_a_read_of_unchanged_code_supersedes_nothing() {
    let tmp = repo();
    let root = tmp.path();
    let first = code(root, "2026-01-02", "pub fn load() {}\n");
    pinned_entry(root, &first, None);
    node(
        root,
        "concept/reader.yml",
        "class: concept\nlabel: Reader\nlinks:\n  - target: ../../catalog/game.md\n    relationship: sourced-from\n",
    );
    commit(root, "2026-01-03", "cite: the game crate");
    node(root, "concept/b.yml", "class: concept\nlabel: B\n");
    commit(root, "2026-01-04", "establish: b");
    let same = crate::git::fixture::git_out(root, &["rev-parse", "HEAD"]);
    pinned_entry(root, &same, None);
    commit(root, "2026-01-05", "revise: re-read the game crate");
    config(root, "[due]\nsuperseded_after = 1\n");

    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Ok, "{c:?}");
    assert!(c.subjects.is_empty(), "{c:?}");

    let changed = code(root, "2026-01-06", "pub fn load() -> u8 { 1 }\n");
    pinned_entry(root, &changed, None);
    commit(root, "2026-01-07", "revise: re-read the changed game crate");
    let c = find(&clocks(root), "superseded").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert_eq!(c.subjects.len(), 1, "{c:?}");
    assert!(
        c.subjects[0].contains(&format!("to `src/lib.rs` at {}", &changed[..8])),
        "{c:?}"
    );
}

/// A sibling's new commits are owed nothing until the corpus agrees to read them by moving
/// `rev`.
#[test]
fn a_dependencys_new_commits_make_nothing_due_until_its_rev_moves() {
    let outer = tempfile::TempDir::new().unwrap();
    let root = outer.path().join("corpus");
    let sib = outer.path().join("sib");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&sib).unwrap();
    init(&sib);
    let at = code(&sib, "2026-01-01", "pub fn load() {}\n");

    init(&root);
    node(&root, "concept/a.yml", "class: concept\nlabel: A\n");
    pinned_entry(&root, &at, Some("sib"));
    let tonpa = |rev: &str| {
        std::fs::write(
            root.join(".yidam/tonpa.toml"),
            format!("[dependencies.sib]\npath = \"../sib\"\nrev = \"{rev}\"\n"),
        )
        .unwrap();
    };
    tonpa(&at);
    commit(&root, "2026-01-02", "cite: the sibling's game crate");

    let later = code(&sib, "2026-01-03", "pub fn load() -> u8 { 1 }\n");
    assert_eq!(find(&clocks(&root), "catalog").state, State::Ok);

    tonpa(&later);
    let c = find(&clocks(&root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    assert!(
        c.subjects[0].starts_with("game — sib:src/lib.rs changed in 1 commit since"),
        "{c:?}"
    );
}

/// #2009. An entry pinned under `repo:` is owed a re-read, and a `tonpa.toml` that stops
/// loading does not make it a question. Read as declaring nothing, the pin could not be placed
/// and counted as unread: `due` became `?`, which `--strict` passes. Nothing is read beside
/// the file now, whether it fails on its syntax or on a dependency name the loader refuses.
/// A missing file is the control: it declares nothing, and the clocks answer.
#[test]
fn a_tonpa_toml_that_does_not_load_does_not_turn_an_owed_entry_into_a_question() {
    let outer = tempfile::TempDir::new().unwrap();
    let root = outer.path().join("corpus");
    let sib = outer.path().join("sib");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&sib).unwrap();
    init(&sib);
    let at = code(&sib, "2026-01-01", "pub fn load() {}\n");
    let later = code(&sib, "2026-01-03", "pub fn load() -> u8 { 1 }\n");

    init(&root);
    node(&root, "concept/a.yml", "class: concept\nlabel: A\n");
    pinned_entry(&root, &at, Some("sib"));
    let tonpa = root.join(".yidam/tonpa.toml");
    let declared = format!("[dependencies.sib]\npath = \"../sib\"\nrev = \"{later}\"\n");
    std::fs::write(&tonpa, &declared).unwrap();
    commit(&root, "2026-01-02", "cite: the sibling's game crate");
    assert_eq!(find(&clocks(&root), "catalog").state, State::Due);

    std::fs::write(&tonpa, format!("{declared}\n[broken\n")).unwrap();
    let line = stopped(&root);
    assert!(
        crate::paths::slash_str(&line).contains(".yidam/tonpa.toml") && line.contains("line 5"),
        "names the file and the line: {line}"
    );
    assert!(!line.contains('\n'), "one line: {line}");

    std::fs::write(&tonpa, "[dependencies.\"..\"]\npath = \"../sib\"\n").unwrap();
    let line = stopped(&root);
    assert!(
        crate::paths::slash_str(&line).contains(".yidam/tonpa.toml"),
        "{line}"
    );

    std::fs::remove_file(&tonpa).unwrap();
    let c = find(&clocks(&root), "catalog").clone();
    assert_eq!(c.state, State::Unmeasurable, "{c:?}");
}

/// A catalog entry `game` holding one pinned read of `symbol` in `src/lib.rs`.
fn symbol_entry(root: &Path, at: &str, symbol: &str) {
    let dir = root.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("game.md"),
        format!(
            "---\nid: game\nlocation:\n  - kind: file\n    value: src/lib.rs\n    commit: {at}\n    symbol: {symbol}\n---\n\nThe game crate.\n"
        ),
    )
    .unwrap();
}

const TWO_FNS: &str = "pub fn load() -> u8 {\n    1\n}\n\npub fn other() -> u8 {\n    2\n}\n";

/// RFC-0051 §4.1 on the clock. Built with `symbol-pins`, an edit elsewhere in the file owes
/// nothing, an edit inside the symbol does, and a symbol that disappears is `symbol gone`.
/// Built without it, the same three commits owe a re-read every time: never fewer.
#[test]
fn a_symbol_pin_is_due_at_the_grain_the_build_can_read() {
    let tmp = repo();
    let root = tmp.path();
    let at = code(root, "2026-01-02", TWO_FNS);
    symbol_entry(root, &at, "load");
    commit(root, "2026-01-03", "cite: the game crate");
    let symbols = cfg!(feature = "symbol-pins");
    let line = |now: &str, grain: &str, n: u8| {
        let s = if n == 1 { "" } else { "s" };
        format!(
            "game — src/lib.rs `load`: {grain}, in {n} commit{s} since {} (now {})",
            &at[..7],
            &now[..8]
        )
    };
    let fallback = "file changed (built without `symbol-pins`)";

    // An edit elsewhere in the file.
    let now = code(root, "2026-01-04", &TWO_FNS.replace("    2\n", "    3\n"));
    let c = find(&clocks(root), "catalog").clone();
    if symbols {
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert!(
            c.detail
                .contains("1 pinned symbol(s) unchanged in a changed file"),
            "{c:?}"
        );
    } else {
        assert_eq!(c.state, State::Due, "{c:?}");
        assert_eq!(c.subjects, vec![line(&now, fallback, 1)]);
    }

    // An edit inside it.
    let now = code(root, "2026-01-05", &TWO_FNS.replace("    1\n", "    10\n"));
    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    let grain = if symbols { "symbol changed" } else { fallback };
    assert_eq!(c.subjects, vec![line(&now, grain, 2)]);

    // It disappears.
    let now = code(root, "2026-01-06", "pub fn other() -> u8 {\n    2\n}\n");
    let c = find(&clocks(root), "catalog").clone();
    assert_eq!(c.state, State::Due, "{c:?}");
    let grain = if symbols { "symbol gone" } else { fallback };
    assert_eq!(c.subjects, vec![line(&now, grain, 3)]);
}

/// The superseded clock compares a symbol pin's move as the catalog clock does: moving
/// `commit:` across an edit elsewhere in the file is a re-date, built with `symbol-pins`.
#[test]
fn moving_a_symbol_pin_across_an_edit_elsewhere_is_a_re_date_when_symbols_are_read() {
    let tmp = repo();
    let root = tmp.path();
    let first = code(root, "2026-01-02", TWO_FNS);
    symbol_entry(root, &first, "load");
    node(
        root,
        "concept/reader.yml",
        "class: concept\nlabel: Reader\nlinks:\n  - target: ../../catalog/game.md\n    relationship: sourced-from\n",
    );
    commit(root, "2026-01-03", "cite: the game crate");
    let elsewhere = code(root, "2026-01-04", &TWO_FNS.replace("    2\n", "    3\n"));
    symbol_entry(root, &elsewhere, "load");
    commit(root, "2026-01-05", "revise: re-read the game crate");
    config(root, "[due]\nsuperseded_after = 1\n");

    let c = find(&clocks(root), "superseded").clone();
    let expected = if cfg!(feature = "symbol-pins") {
        State::Ok
    } else {
        State::Due
    };
    assert_eq!(c.state, expected, "{c:?}");
}

// ── the template clock (#1511) ────────────────────────────────────────────────

mod template_clock {
    use super::super::template::{measure, parse_releases, read_pin, Pin};
    use super::*;

    /// An origin's listing, as `git ls-remote --tags` prints it: an annotated tag's bare line
    /// names the tag object, and its `^{}` line the commit.
    const LISTING: &str = "\
aaaa\trefs/tags/cli/v0.23.0
c023\trefs/tags/cli/v0.23.0^{}
c024\trefs/tags/cli/v0.24.0
c100\trefs/tags/cli/v0.100.0-rc.1
c025\trefs/tags/cli/v0.25.0
c026\trefs/tags/cli/v0.26.0
c999\trefs/tags/cli/v0.26
";

    fn pin(release: Option<&str>, commit: &str) -> Pin {
        Pin {
            origin: "git@example.test:o/yidam.git".into(),
            commit: commit.into(),
            release: release.map(str::to_string),
        }
    }

    fn listed() -> Option<String> {
        Some(LISTING.to_string())
    }

    #[test]
    fn releases_are_read_by_the_vendor_tasks_rules() {
        let r = parse_releases(LISTING);
        let tags: Vec<&str> = r.iter().map(|r| r.tag.as_str()).collect();
        // Version order, not listing order; a pre-release and a two-number tag are not releases.
        assert_eq!(
            tags,
            ["cli/v0.23.0", "cli/v0.24.0", "cli/v0.25.0", "cli/v0.26.0"]
        );
        assert_eq!(r[0].commit, "c023", "the peeled line names the commit");
        // Peeled wins in whichever order the lines come.
        let reversed = "c023\trefs/tags/cli/v0.23.0^{}\naaaa\trefs/tags/cli/v0.23.0\n";
        assert_eq!(parse_releases(reversed)[0].commit, "c023");
        // And by number, not by string: 0.100 sorts above 0.26.
        let wide = "x\trefs/tags/cli/v0.100.0\ny\trefs/tags/cli/v0.26.0\n";
        assert_eq!(parse_releases(wide)[1].tag, "cli/v0.100.0");
    }

    #[test]
    fn no_interval_reports_the_count_and_owes_nothing() {
        let c = measure(&pin(Some("cli/v0.23.0"), "c023"), None, listed);
        assert_eq!(c.state, State::Undeclared);
        assert_eq!(
            c.detail,
            "3 release(s) past cli/v0.23.0; newest cli/v0.26.0"
        );
        assert_eq!(c.overdue, 0);
        assert!(
            c.remedy.as_deref().unwrap().contains("template_after"),
            "{c:?}"
        );
    }

    #[test]
    fn an_interval_reached_is_due_to_a_person() {
        let c = measure(&pin(Some("cli/v0.23.0"), "c023"), Some(2), listed);
        assert_eq!(c.state, State::Due);
        assert_eq!(c.overdue, 3);
        assert_eq!(c.interval.as_deref(), Some("[due] template_after = 2"));
        assert_eq!(
            c.actor,
            Some(Actor::Person),
            "adopting a release is a judgement"
        );
        assert!(c
            .remedy
            .as_deref()
            .unwrap()
            .contains("mise run yidam-vendor-update"));

        let ok = measure(&pin(Some("cli/v0.25.0"), "c025"), Some(2), listed);
        assert_eq!(ok.state, State::Ok, "{ok:?}");
        assert_eq!(ok.overdue, 0);
    }

    #[test]
    fn a_pin_past_a_release_counts_from_it() {
        // Five commits past the newest release is zero behind, however far past it sits.
        let c = measure(&pin(Some("cli/v0.26.0+5"), "beef"), Some(0), listed);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert_eq!(c.detail, "no release past cli/v0.26.0; due at 1");
        let c = measure(&pin(Some("cli/v0.25.0+5"), "beef"), Some(0), listed);
        assert_eq!(
            c.state,
            State::Due,
            "`0` makes any release past the pin due"
        );
    }

    #[test]
    fn a_pin_from_before_the_field_is_measured_from_its_commit() {
        let c = measure(&pin(None, "c024"), None, listed);
        assert_eq!(
            c.detail,
            "2 release(s) past cli/v0.24.0; newest cli/v0.26.0"
        );
        // An annotated tag is matched by its peeled commit, not the tag object.
        let c = measure(&pin(None, "c023"), None, listed);
        assert!(
            c.detail.starts_with("3 release(s) past cli/v0.23.0"),
            "{c:?}"
        );
    }

    #[test]
    fn a_pin_that_is_no_release_follows_the_interval() {
        for release in [None, Some("unreleased")] {
            let c = measure(&pin(release, "beef"), None, listed);
            assert_eq!(c.state, State::Undeclared);
            assert_eq!(
                c.detail,
                "pin is not a release; re-vendor to record release"
            );
            let c = measure(&pin(release, "beef"), Some(2), listed);
            assert_eq!(c.state, State::Unmeasurable);
            assert_eq!(c.remedy, None);
        }
    }

    #[test]
    fn an_unreachable_origin_is_a_row_and_never_due() {
        let c = measure(&pin(Some("cli/v0.23.0"), "c023"), None, || None);
        assert_eq!(c.state, State::Undeclared);
        assert_eq!(
            c.detail,
            "could not read releases from git@example.test:o/yidam.git"
        );
        let c = measure(&pin(Some("cli/v0.23.0"), "c023"), Some(1), || None);
        assert_eq!(c.state, State::Unmeasurable);
        // And a strict run over it passes: only `Due` fails one.
        assert!(DueReport::new(vec![c], true).passed);
    }

    #[test]
    fn no_manifest_is_no_row() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        assert_eq!(read_pin(root), None);
        let cfg = crate::config::YidamConfig::default();
        let all = read_clocks_with(root, &cfg, today(), &crate::env::Env::process(), |_, _| {
            panic!("no pin, no network")
        })
        .unwrap();
        assert!(all.iter().all(|c| c.id != "template"), "{all:?}");
        assert_eq!(all.len(), 9);
    }

    #[test]
    fn the_listing_is_read_once_against_the_pins_origin() {
        let tmp = repo();
        let root = tmp.path();
        std::fs::write(
            root.join(crate::provenance::MANIFEST),
            "[yidam]\norigin = \"/srv/yidam.git\"\ncommit = \"c024\"\nrelease = \"cli/v0.24.0\"\n",
        )
        .unwrap();
        config(root, "[due]\ntemplate_after = 2\n");
        let loaded = crate::config::Config::at(root);
        let cfg = loaded.strict().unwrap();
        let all = read_clocks_with(
            root,
            cfg,
            today(),
            &crate::env::Env::process(),
            |_, origin| {
                assert_eq!(origin, "/srv/yidam.git");
                listed()
            },
        )
        .unwrap();
        let c = find(&all, "template");
        assert_eq!(c.state, State::Due, "{c:?}");
        assert_eq!(c.overdue, 2);
    }

    #[test]
    fn an_origin_that_reads_as_an_option_never_reaches_git() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert_eq!(
            super::super::template::list_releases(
                tmp.path(),
                "--upload-pack=touch x",
                &crate::env::Env::process()
            ),
            None
        );
        assert_eq!(
            super::super::template::list_releases(
                tmp.path(),
                "unknown",
                &crate::env::Env::process()
            ),
            None
        );
    }

    #[test]
    fn a_local_origin_is_listed_for_real() {
        let up = tempfile::TempDir::new().unwrap();
        init(up.path());
        commit(up.path(), "2026-01-01", "seed");
        git(up.path(), &["tag", "cli/v0.1.0"]);
        git(up.path(), &["tag", "-a", "-m", "r", "cli/v0.2.0"]);
        git(up.path(), &["tag", "v0.1.0"]);
        let here = tempfile::TempDir::new().unwrap();
        let out = super::super::template::list_releases(
            here.path(),
            up.path().to_str().unwrap(),
            &crate::env::Env::process(),
        )
        .expect("a local origin is readable");
        let tags: Vec<String> = parse_releases(&out).into_iter().map(|r| r.tag).collect();
        assert_eq!(
            tags,
            ["cli/v0.1.0", "cli/v0.2.0"],
            "only the cli layer: {out}"
        );
    }

    #[test]
    fn a_declined_clock_never_reads_the_network() {
        let tmp = repo();
        let root = tmp.path();
        decision(root, "offline", "this corpus is air-gapped");
        config(root, "[due.declined]\ntemplate = \"offline\"\n");
        let loaded = crate::config::Config::at(root);
        let cfg = loaded.strict().unwrap();
        let all = read_clocks_with(root, cfg, today(), &crate::env::Env::process(), |_, _| {
            panic!("a declined clock read the origin")
        })
        .unwrap();
        let c = find(&all, "template");
        assert_eq!(c.state, State::Declined, "{c:?}");
    }

    #[test]
    fn batch_flags_go_only_to_openssh() {
        for ssh in ["ssh", "/usr/bin/ssh -i key", "C:\\Git\\usr\\bin\\ssh.exe"] {
            assert!(super::super::template::is_openssh(ssh), "{ssh}");
        }
        for other in ["plink.exe", "/opt/wrap-ssh.sh", "", "sshpass -p x ssh"] {
            assert!(!super::super::template::is_openssh(other), "{other}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_read_past_its_deadline_is_killed_and_unmeasured() {
        let child = std::process::Command::new("sleep")
            .arg("30")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        let out =
            super::super::template::wait_bounded(child, std::time::Duration::from_millis(200));
        assert_eq!(out, None);
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }

    /// What the environment says about ssh is decided from an environment handed in (#2241).
    /// `GIT_SSH_COMMAND` names the command, read trimmed; a `GIT_SSH` wrapper is kept, since
    /// a command set here would bypass it; and with neither, git's configuration decides.
    #[test]
    fn the_ssh_override_is_read_from_the_environment_handed_in() {
        use super::super::template::{ssh_override, SshOverride};
        use crate::env::{Env, GIT_SSH, GIT_SSH_COMMAND};

        let command = Env::of(&[(GIT_SSH_COMMAND.name, " ssh -i key ")]);
        assert_eq!(
            ssh_override(&command),
            SshOverride::Command("ssh -i key".to_string())
        );
        let wrapper = Env::of(&[(GIT_SSH.name, "/usr/local/bin/wrap")]);
        assert_eq!(ssh_override(&wrapper), SshOverride::Kept);
        let both = Env::of(&[(GIT_SSH_COMMAND.name, "plink"), (GIT_SSH.name, "/wrap")]);
        assert_eq!(
            ssh_override(&both),
            SshOverride::Command("plink".to_string())
        );
        assert_eq!(ssh_override(&Env::default()), SshOverride::Unset);
        let blank = Env::of(&[(GIT_SSH_COMMAND.name, "  "), (GIT_SSH.name, "")]);
        assert_eq!(ssh_override(&blank), SshOverride::Unset);
    }

    /// A command that is not UTF-8 cannot have flags added to it, so it is left as it is
    /// rather than replaced by `core.sshCommand` or plain `ssh`.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_ssh_command_is_kept() {
        use super::super::template::{ssh_override, SshOverride};
        use std::os::unix::ffi::OsStrExt;

        let bytes = std::ffi::OsStr::from_bytes(b"ssh -i \xff");
        let env = crate::env::Env::of(&[(crate::env::GIT_SSH_COMMAND.name, bytes)]);
        assert_eq!(ssh_override(&env), SshOverride::Kept);
    }
}

// ── the dates clock (RFC-0090, #2297) ─────────────────────────────────────────

mod dates_clock {
    use super::*;

    /// A class with one `date` property to watch and one property that is not a date.
    const OBLIGATION: &str = "class: obligation\nlabel: Obligation\nproperties:\n  \
                              - name: renews\n    type: date\n  \
                              - name: counterparty\n    type: string\n";

    /// Ninety days from [`today`] is `2026-05-30`.
    const WATCH: &str =
        "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\nwithin = 90\n";

    fn obligation(root: &Path, stem: &str, properties: &str) {
        node(
            root,
            &format!("obligation/{stem}.yml"),
            &format!("class: obligation\nlabel: {stem}\nproperties:\n{properties}"),
        );
    }

    /// [`repo`], with the class defined and `[[due.dates]]` watching `renews` ninety days out.
    fn watched() -> tempfile::TempDir {
        let tmp = repo();
        node(tmp.path(), "obligation.ont.yml", OBLIGATION);
        config(tmp.path(), WATCH);
        tmp
    }

    fn dates(root: &Path) -> Clock {
        find(&clocks(root), "dates").clone()
    }

    /// The case #2297 asks for: three dated nodes, the clock pinned, and the two inside the
    /// window named — the third not.
    #[test]
    fn the_two_dates_inside_the_window_are_named_and_the_third_is_not() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "lease", "  renews: 2026-03-15\n");
        obligation(root, "licence", "  renews: 2026-05-20\n");
        obligation(root, "insurance", "  renews: 2026-09-01\n");

        let c = dates(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert_eq!(c.overdue, 2, "{c:?}");
        assert_eq!(
            c.subjects,
            [
                "obligation/lease.yml — `renews` 2026-03-15, in 14 day(s)",
                "obligation/licence.yml — `renews` 2026-05-20, in 80 day(s)",
            ],
            "{c:?}"
        );
        assert!(
            c.subjects.iter().all(|s| !s.contains("insurance")),
            "a date outside the window was named: {c:?}"
        );
        assert_eq!(
            c.detail,
            "obligation.renews: 2 of 3 within 90 day(s), by 2026-05-30"
        );
        assert_eq!(c.interval.as_deref(), Some("[[due.dates]]"));
        // Not `propose`: the date a node moves to is the outcome of the act it names.
        assert_eq!(c.actor, Some(Actor::Person));
    }

    /// The row is the answer to `class[property<=HORIZON]`, so the clock adds no second rule
    /// for ordering dates — coarse values included.
    #[test]
    fn the_row_is_what_query_answers_for_the_horizon() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "a", "  renews: 2026-03-15\n");
        obligation(root, "b", "  renews: 2026-05\n");
        obligation(root, "c", "  renews: 2026\n");
        obligation(root, "d", "  renews: 2026-06\n");
        obligation(root, "e", "  renews: 2027\n");
        obligation(root, "f", "  renews: 2026-05-31\n");
        obligation(root, "g", "  counterparty: nobody\n");

        let c = dates(root);
        let asked = crate::cmd::query::run(
            root,
            "obligation[renews<=2026-05-30]",
            &crate::cmd::query::Options::default(),
        )
        .unwrap();
        assert!(asked.rejected.is_none(), "{:?}", asked.rejected);
        assert_eq!(asked.matched, 3);
        assert_eq!(c.overdue, asked.matched, "{c:?}");
    }

    /// The window's last day is inside it and the day after is not.
    #[test]
    fn the_horizon_itself_is_inside_the_window() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "on", "  renews: 2026-05-30\n");
        obligation(root, "after", "  renews: 2026-05-31\n");

        let c = dates(root);
        assert_eq!(
            c.subjects,
            ["obligation/on.yml — `renews` 2026-05-30, in 90 day(s)"],
            "{c:?}"
        );
    }

    /// A date already past is inside every window. Dropping it would shrink the worklist on
    /// the day a renewal was missed.
    #[test]
    fn a_lapsed_date_is_still_owed_and_listed_first() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "soon", "  renews: 2026-03-02\n");
        obligation(root, "missed", "  renews: 2026-02-01\n");
        obligation(root, "now", "  renews: 2026-03-01\n");

        let c = dates(root);
        assert_eq!(
            c.subjects,
            [
                "obligation/missed.yml — `renews` 2026-02-01, lapsed 28 day(s) ago",
                "obligation/now.yml — `renews` 2026-03-01, today",
                "obligation/soon.yml — `renews` 2026-03-02, in 1 day(s)",
            ],
            "{c:?}"
        );
        let remedy = c.remedy.unwrap_or_default();
        assert!(remedy.contains("commit the date it moves to"), "{remedy}");
    }

    /// A date written to the month or the year is compared at the precision it shares with
    /// the horizon (RFC-0018), and printed as written: there is no day count to give.
    #[test]
    fn a_coarse_date_is_compared_at_the_precision_it_was_written_to() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "may", "  renews: 2026-05\n");
        obligation(root, "june", "  renews: 2026-06\n");
        obligation(root, "next-year", "  renews: 2027\n");

        let c = dates(root);
        assert_eq!(
            c.subjects,
            ["obligation/may.yml — `renews` 2026-05"],
            "{c:?}"
        );
    }

    /// One node, one subject, on the earliest date it is owed on.
    #[test]
    fn a_list_of_dates_is_one_subject_on_its_earliest() {
        let tmp = watched();
        let root = tmp.path();
        obligation(
            root,
            "staged",
            "  renews:\n    - 2026-09-01\n    - 2026-04-10\n    - 2026-03-20\n",
        );

        let c = dates(root);
        assert_eq!(
            c.subjects,
            ["obligation/staged.yml — `renews` 2026-03-20, in 19 day(s)"],
            "{c:?}"
        );
        assert!(c.detail.contains("1 of 1 within"), "{}", c.detail);
    }

    /// An instance that carries no date owes none, and is not counted as dated.
    #[test]
    fn an_instance_without_the_property_is_not_a_subject() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "undated", "  counterparty: nobody\n");
        obligation(root, "far", "  renews: 2026-12-01\n");

        let c = dates(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert_eq!(c.overdue, 0);
        assert_eq!(
            c.detail,
            "obligation.renews: 0 of 1 within 90 day(s), by 2026-05-30"
        );
        assert_eq!(c.remedy, None);
    }

    /// A value nobody could order is not one shown to be outside the window, so a table
    /// holding one is not reported as measured-and-clear.
    #[test]
    fn a_value_that_is_not_a_date_is_counted_and_never_read_as_clear() {
        let tmp = watched();
        let root = tmp.path();
        obligation(root, "vague", "  renews: when the board meets\n");
        obligation(root, "far", "  renews: 2026-12-01\n");

        let c = dates(root);
        assert_eq!(c.state, State::Unmeasurable, "{c:?}");
        assert!(c.detail.ends_with("1 not a date"), "{}", c.detail);

        // Beside a date that is owed, the clock is due and still says so.
        obligation(root, "lease", "  renews: 2026-03-15\n");
        let c = dates(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert_eq!(c.overdue, 1);
        assert!(c.detail.ends_with("1 not a date"), "{}", c.detail);
    }

    /// A table the corpus cannot back is unmeasured, never zero owed.
    #[test]
    fn a_table_the_corpus_cannot_back_is_unmeasured() {
        let tmp = watched();
        let root = tmp.path();
        obligation(
            root,
            "lease",
            "  renews: 2026-03-15\n  counterparty: 2026-03-15\n",
        );

        for (class, property, why) in [
            (
                "lease",
                "renews",
                "lease.renews: this corpus defines no class `lease`",
            ),
            (
                "obligation",
                "counterparty",
                "obligation.counterparty: `counterparty` is declared `string`, not `date`",
            ),
            (
                "obligation",
                "expires",
                "obligation.expires: neither `obligation` nor universal.yml declares `expires`",
            ),
        ] {
            config(
                root,
                &format!(
                    "[[due.dates]]\nclass = \"{class}\"\nproperty = \"{property}\"\nwithin = 90\n"
                ),
            );
            let c = dates(root);
            assert_eq!(c.state, State::Unmeasurable, "{c:?}");
            assert_eq!(c.detail, why);
            assert_eq!(c.overdue, 0, "{c:?}");
            assert!(c.subjects.is_empty(), "{c:?}");
        }
    }

    /// `universal.yml` declares a property for every class, and a date declared there is a
    /// date.
    #[test]
    fn a_date_universal_yml_declares_is_watched() {
        let tmp = watched();
        let root = tmp.path();
        node(
            root,
            "universal.yml",
            "properties:\n  - name: review_by\n    type: date\n    description: When to look again\n",
        );
        config(
            root,
            "[[due.dates]]\nclass = \"obligation\"\nproperty = \"review_by\"\nwithin = 7\n",
        );
        obligation(root, "lease", "  review_by: 2026-03-05\n");

        let c = dates(root);
        assert_eq!(
            c.subjects,
            ["obligation/lease.yml — `review_by` 2026-03-05, in 4 day(s)"],
            "{c:?}"
        );
    }

    /// A class with an interval: an instance whose `end` has passed no longer holds, and owes
    /// nothing on a date it carried while it did.
    const CONTRACT: &str = "class: contract\nlabel: Contract\nproperties:\n  \
                            - name: began\n    type: date\n  \
                            - name: ended\n    type: date\n  \
                            - name: renews\n    type: date\n\
                            interval:\n  start: began\n  end: ended\n";

    fn contract(root: &Path, stem: &str, properties: &str) {
        node(
            root,
            &format!("contract/{stem}.yml"),
            &format!(
                "class: contract\nlabel: {stem}\nproperties:\n  began: 2020-01-01\n{properties}"
            ),
        );
    }

    fn contracts(property: &str, within: u32) -> tempfile::TempDir {
        let tmp = repo();
        node(tmp.path(), "contract.ont.yml", CONTRACT);
        config(
            tmp.path(),
            &format!(
                "[[due.dates]]\nclass = \"contract\"\nproperty = \"{property}\"\nwithin = {within}\n"
            ),
        );
        tmp
    }

    #[test]
    fn an_instance_whose_interval_has_ended_owes_nothing() {
        let tmp = contracts("renews", 90);
        let root = tmp.path();
        contract(root, "over", "  renews: 2026-03-15\n  ended: 2026-02-01\n");
        // `end` is exclusive: an instance ending today no longer holds today.
        contract(
            root,
            "over-today",
            "  renews: 2026-03-15\n  ended: 2026-03-01\n",
        );
        contract(root, "open", "  renews: 2026-03-16\n");
        contract(
            root,
            "ending-later",
            "  renews: 2026-03-17\n  ended: 2026-06-01\n",
        );

        let c = dates(root);
        assert_eq!(
            c.subjects,
            [
                "contract/open.yml — `renews` 2026-03-16, in 15 day(s)",
                "contract/ending-later.yml — `renews` 2026-03-17, in 16 day(s)",
            ],
            "{c:?}"
        );
        assert_eq!(
            c.detail,
            "contract.renews: 2 of 4 within 90 day(s), by 2026-05-30, 2 ended"
        );
    }

    /// `ended: 2026` read on 1 March 2026 says only that the instance ends some time this
    /// year. It has not been shown to have passed, so the date is still owed.
    #[test]
    fn an_end_too_coarse_to_have_passed_discharges_nothing() {
        let tmp = contracts("renews", 90);
        let root = tmp.path();
        contract(root, "this-year", "  renews: 2026-03-15\n  ended: 2026\n");
        contract(
            root,
            "this-month",
            "  renews: 2026-03-16\n  ended: 2026-03\n",
        );
        contract(root, "last-year", "  renews: 2026-03-17\n  ended: 2025\n");

        let c = dates(root);
        assert_eq!(c.overdue, 2, "{c:?}");
        assert!(c.subjects[0].starts_with("contract/this-year.yml"), "{c:?}");
        assert!(
            c.subjects[1].starts_with("contract/this-month.yml"),
            "{c:?}"
        );
        assert!(c.detail.ends_with("1 ended"), "{}", c.detail);
    }

    /// Where the watched property is the interval's own `end`, a lapsed date must not
    /// discharge itself by passing.
    #[test]
    fn the_watched_date_is_never_its_own_end() {
        let tmp = contracts("ended", 30);
        let root = tmp.path();
        contract(root, "lapsed", "  ended: 2026-02-01\n");
        contract(root, "ending", "  ended: 2026-03-20\n");

        let c = dates(root);
        assert_eq!(
            c.subjects,
            [
                "contract/lapsed.yml — `ended` 2026-02-01, lapsed 28 day(s) ago",
                "contract/ending.yml — `ended` 2026-03-20, in 19 day(s)",
            ],
            "{c:?}"
        );
        assert!(!c.detail.contains("ended,"), "{}", c.detail);
        assert!(!c.detail.ends_with("ended"), "{}", c.detail);
    }

    /// Two tables are one clock: each reports its own count, and the subjects are both's.
    #[test]
    fn every_table_is_read_into_the_one_clock() {
        let tmp = watched();
        let root = tmp.path();
        node(root, "contract.ont.yml", CONTRACT);
        config(
            root,
            &format!(
                "{WATCH}\n[[due.dates]]\nclass = \"contract\"\nproperty = \"renews\"\nwithin = 7\n"
            ),
        );
        obligation(root, "lease", "  renews: 2026-03-15\n");
        contract(root, "hosting", "  renews: 2026-03-04\n");
        contract(root, "audit", "  renews: 2026-03-15\n");

        let c = dates(root);
        assert_eq!(c.interval.as_deref(), Some("[[due.dates]] × 2"));
        assert_eq!(
            c.detail,
            "obligation.renews: 1 of 1 within 90 day(s), by 2026-05-30; \
             contract.renews: 1 of 2 within 7 day(s), by 2026-03-08"
        );
        assert_eq!(
            c.subjects,
            [
                "obligation/lease.yml — `renews` 2026-03-15, in 14 day(s)",
                "contract/hosting.yml — `renews` 2026-03-04, in 3 day(s)",
            ],
            "{c:?}"
        );
    }

    /// No table is an unset clock: it names the table that would set it and reads no corpus.
    #[test]
    fn no_table_is_an_unset_clock() {
        let tmp = repo();
        let all = clocks(tmp.path());
        let c = find(&all, "dates");
        assert_eq!(c.state, State::Undeclared);
        assert_eq!(c.detail, "no date declared");
        let remedy = c.remedy.clone().unwrap_or_default();
        assert!(
            remedy.starts_with("declare `[[due.dates]]` in .yidam/config.toml"),
            "{remedy}"
        );
    }

    /// A corpus that keeps no dated obligations says so once, in writing.
    #[test]
    fn the_clock_can_be_declined() {
        let tmp = repo();
        let root = tmp.path();
        decision(root, "no-dates", "this corpus holds no dated obligations");
        config(root, "[due.declined]\ndates = \"no-dates\"\n");

        let all = clocks(root);
        let c = find(&all, "dates");
        assert_eq!(c.state, State::Declined, "{c:?}");
        assert_eq!(c.remedy, None);
        assert!(
            unknown_declines(&crate::config::Config::at(root).strict().unwrap().due, &all)
                .is_empty()
        );
    }

    /// A half-written table is a configuration that does not load, as `[[due.coverage]]`'s is
    /// — not a clock that silently watches nothing.
    #[test]
    fn a_table_missing_a_key_or_carrying_a_stray_one_does_not_load() {
        let tmp = repo();
        let root = tmp.path();
        for body in [
            "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\n",
            "[[due.dates]]\nclass = \"obligation\"\nwithin = 90\n",
            "[[due.dates]]\nproperty = \"renews\"\nwithin = 90\n",
            "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\nwithin = 90\nexcept = \"x\"\n",
            "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\nwithin = -1\n",
        ] {
            config(root, body);
            assert!(
                crate::config::Config::at(root).strict().is_err(),
                "this loaded:\n{body}"
            );
        }
    }
}

// ── the hooks' kept listing (#2257) ───────────────────────────────────────────

mod template_kept {
    use super::super::template::{
        kept_listing, kept_path, list_releases_within, load_kept, Kept, HOOK, KEPT_SECS,
    };
    // For the test that a timeout ends a process group, which Windows has none of.
    #[cfg(unix)]
    use super::super::template::{start_read, wait_bounded};
    use crate::cmd::hook::tests::{dripping_origin, CUT_OFF};

    const ORIGIN: &str = "git@example.test:o/yidam.git";
    const T: u64 = 1_800_000_000;

    fn keep(root: &std::path::Path, kept: &Kept) {
        std::fs::create_dir_all(kept_path(root).parent().unwrap()).unwrap();
        std::fs::write(kept_path(root), serde_json::to_string(kept).unwrap()).unwrap();
    }

    fn kept(asked_at: u64, listing: Option<&str>) -> Kept {
        Kept {
            origin: ORIGIN.to_string(),
            asked_at,
            listing: listing.map(str::to_string),
        }
    }

    /// With nothing kept, the origin is asked and its answer kept, in a directory that ignores
    /// itself.
    #[test]
    fn a_first_read_asks_and_keeps() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let out = kept_listing(root, ORIGIN, T, || Some("listed".to_string()));
        assert_eq!(out.as_deref(), Some("listed"));
        assert_eq!(load_kept(root), Some(kept(T, Some("listed"))));
        assert!(kept_path(root)
            .parent()
            .unwrap()
            .join(".gitignore")
            .exists());
    }

    /// A listing asked for less than a day ago answers, and the origin is not asked.
    #[test]
    fn a_fresh_listing_reads_no_network() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        keep(root, &kept(T, Some("kept")));
        let out = kept_listing(root, ORIGIN, T + KEPT_SECS - 1, || {
            panic!("a fresh listing asked the origin")
        });
        assert_eq!(out.as_deref(), Some("kept"));
        // A clock set back is not a refresh owed every turn.
        let out = kept_listing(root, ORIGIN, T - 3_600, || panic!("asked"));
        assert_eq!(out.as_deref(), Some("kept"));
    }

    /// A day old, the origin is asked again and the new listing replaces the kept one.
    #[test]
    fn a_stale_listing_is_refreshed() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        keep(root, &kept(T, Some("kept")));
        let now = T + KEPT_SECS;
        let out = kept_listing(root, ORIGIN, now, || Some("new".to_string()));
        assert_eq!(out.as_deref(), Some("new"));
        assert_eq!(load_kept(root), Some(kept(now, Some("new"))));
    }

    /// A refresh that fails keeps the last listing, so the row does not flip to unmeasurable
    /// and back; and it counts as asking, so a down origin costs one attempt a day.
    #[test]
    fn a_failed_refresh_keeps_the_last_listing_and_waits_a_day() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        keep(root, &kept(T, Some("kept")));
        let now = T + 2 * KEPT_SECS;
        assert_eq!(
            kept_listing(root, ORIGIN, now, || None).as_deref(),
            Some("kept")
        );
        assert_eq!(load_kept(root), Some(kept(now, Some("kept"))));
        assert_eq!(
            kept_listing(root, ORIGIN, now + 60, || panic!("asked twice")).as_deref(),
            Some("kept")
        );

        // Never answered: unmeasurable, and still not asked again within the day.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        assert_eq!(kept_listing(root, ORIGIN, T, || None), None);
        assert_eq!(kept_listing(root, ORIGIN, T + 60, || panic!("asked")), None);
    }

    /// Another origin's listing, or a file this binary cannot read, answers nothing.
    #[test]
    fn a_listing_kept_for_another_origin_is_not_read() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        keep(
            root,
            &Kept {
                origin: "elsewhere".to_string(),
                ..kept(T, Some("theirs"))
            },
        );
        let out = kept_listing(root, ORIGIN, T, || Some("ours".to_string()));
        assert_eq!(out.as_deref(), Some("ours"));

        std::fs::write(kept_path(root), "not json").unwrap();
        let out = kept_listing(root, ORIGIN, T, || Some("again".to_string()));
        assert_eq!(out.as_deref(), Some("again"));
    }

    /// An origin that never finishes answering is given up on at the hook's bound, not the live
    /// read's twenty seconds. No network: a listener on loopback.
    ///
    /// Timed from the origin accepting the connection, so a machine that takes the whole deadline
    /// to start git passes: that read was cut off too. The test below shows a read connects.
    #[test]
    fn a_stalled_origin_is_abandoned_at_the_hooks_bound() {
        let (origin, accepted) = dripping_origin();
        let tmp = tempfile::TempDir::new().unwrap();
        let out = list_releases_within(tmp.path(), &origin, &crate::env::Env::default(), HOOK);
        let ended = std::time::SystemTime::now();
        assert_eq!(out, None);
        let took = accepted
            .lock()
            .unwrap()
            .first()
            .and_then(|at| ended.duration_since(*at).ok())
            .unwrap_or_default();
        assert!(took < CUT_OFF, "the read took {took:?}");
    }

    /// Past the deadline nothing the read started is running, though the origin is still sending
    /// to it (#2646). The deadline is held back until the origin is reached, however long that takes.
    ///
    /// Every process the read starts names the origin in its command line. Before the deadline they
    /// must be in this process's group: a terminal's Ctrl-C reaches no other, and a program outside
    /// it is stopped when it asks for a passphrase.
    #[cfg(unix)]
    #[test]
    fn no_process_a_read_started_outlives_its_deadline() {
        use crate::process_tree::tests::{left_after, running};
        use std::time::{Duration, Instant};

        let (origin, accepted) = dripping_origin();
        let tmp = tempfile::TempDir::new().unwrap();
        let child = start_read(tmp.path(), &origin, &crate::env::Env::default(), HOOK).unwrap();
        let start = Instant::now();
        while accepted.lock().unwrap().is_empty() {
            assert!(start.elapsed() < Duration::from_secs(60), "never connected");
            std::thread::sleep(Duration::from_millis(10));
        }
        let me = std::process::id().to_string();
        let ours = std::process::Command::new("ps")
            .args(["-o", "pgid=", "-p", &me])
            .output()
            .unwrap();
        let ours: u32 = String::from_utf8(ours.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let before = running(&origin);
        assert!(before.len() > 1, "git started no helper: {before:?}");
        assert!(
            before.iter().all(|&(_, group)| group == ours),
            "not in group {ours}: {before:?}"
        );

        assert_eq!(wait_bounded(child, Duration::from_millis(100)), None);
        assert_eq!(left_after(&origin, Duration::from_secs(3)), []);
    }
}

/// The ontology clock (RFC-0094, #2132).
mod ontology_clock {
    use super::*;

    /// A corpus of three classes and five corpus commits, the first of which adds the classes.
    ///
    /// `alluvium` fits its instances but for a link it never declared, `gauge` for two, and
    /// `reach` fits. So the order a review reads them in is not the order of their names.
    fn written() -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        for class in ["alluvium", "gauge", "reach"] {
            node(
                root,
                &format!("{class}.ont.yml"),
                &format!("class: {class}\nlabel: {class}\ndescription: A {class}.\nedges: []\n"),
            );
        }
        commit(root, "2026-01-01", "establish: the ontology");
        node(root, "reach/r.yml", "class: reach\nlabel: R\n");
        commit(root, "2026-01-02", "add: r");
        node(
            root,
            "alluvium/a.yml",
            "class: alluvium\nlabel: A\nlinks:\n  - relationship: near\n    target: ../reach/r.yml\n",
        );
        commit(root, "2026-01-03", "add: a");
        for (stem, day) in [("g", "2026-01-04"), ("h", "2026-01-05")] {
            node(
                root,
                &format!("gauge/{stem}.yml"),
                &format!(
                    "class: gauge\nlabel: {stem}\nlinks:\n  - relationship: on\n    target: ../reach/r.yml\n"
                ),
            );
            commit(root, day, "add: a gauge");
        }
        tmp
    }

    fn review(root: &Path, id: &str) {
        let dir = root.join(".yidam/decisions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{id}.yml")),
            format!("id: {id}\nsummary: Read, and left alone.\nreviews: ontology\n"),
        )
        .unwrap();
    }

    fn ontology(root: &Path) -> Clock {
        find(&clocks(root), "ontology").clone()
    }

    /// The bytes of every class file, so a test can say none was edited.
    fn classes(root: &Path) -> Vec<Vec<u8>> {
        ["alluvium", "gauge", "reach"]
            .iter()
            .map(|c| std::fs::read(root.join(format!(".yidam/corpus/{c}.ont.yml"))).unwrap())
            .collect()
    }

    /// The case #2132 asks for: due, then discharged with no class file edited, then due
    /// again once as many commits have landed since.
    #[test]
    fn a_declared_interval_comes_due_and_a_recorded_review_discharges_it() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 4\n");
        let before = classes(root);

        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert_eq!(c.overdue, 1, "{c:?}");
        assert_eq!(c.actor, Some(Actor::Person), "{c:?}");
        assert_eq!(c.interval.as_deref(), Some("[due] ontology_after = 4"));
        assert!(
            c.detail.starts_with(
                "4 corpus commit(s) since the first class file (2026-01-01), no review recorded"
            ),
            "{c:?}"
        );

        review(root, "ontology-review-1");
        commit(root, "2026-02-01", "decide: the ontology stands");
        let c = ontology(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert_eq!(
            c.detail,
            "0 corpus commit(s) since `ontology-review-1` reviewed it (2026-02-01); last class \
             change 2026-01-01"
        );
        assert_eq!(classes(root), before, "a class file was edited");

        for n in 1..=4 {
            node(root, &format!("reach/n{n}.yml"), "class: reach\nlabel: N\n");
            commit(root, &format!("2026-02-0{}", n + 1), "add: a reach");
        }
        assert_eq!(ontology(root).state, State::Due);
    }

    /// The names are in `subjects` for a machine and in the detail for `cycle`'s text.
    #[test]
    fn a_due_row_names_the_worst_fitting_classes_first() {
        let tmp = written();
        config(tmp.path(), "[due]\nontology_after = 1\n");
        let c = ontology(tmp.path());
        assert_eq!(c.subjects, ["gauge", "alluvium"], "{c:?}");
        assert!(
            c.detail.ends_with(
                "2 of 3 class(es) part from their instances, read first: gauge, alluvium"
            ),
            "{c:?}"
        );
    }

    #[test]
    fn cycle_shows_it_as_owed_and_names_the_classes_to_read_first() {
        let tmp = written();
        config(tmp.path(), "[due]\nontology_after = 1\n");
        let r = crate::cmd::cycle::read_cycle(tmp.path(), false, today()).unwrap();
        let clock = r.owed.iter().find(|c| c.id == "ontology").unwrap();
        assert_eq!(clock.state, State::Due);
        let act = r
            .next
            .iter()
            .find(|a| Some(&a.act) == clock.remedy.as_ref())
            .expect("the due clock names an act");
        assert_eq!(act.targets, ["gauge", "alluvium"]);
        assert!(act.why.contains("read first: gauge, alluvium"), "{act:?}");
    }

    /// Measured, and never owed.
    #[test]
    fn with_nothing_declared_it_reports_the_age_and_is_never_due() {
        let tmp = written();
        let c = ontology(tmp.path());
        assert_eq!(c.state, State::Undeclared, "{c:?}");
        assert_eq!(c.overdue, 0, "{c:?}");
        assert_eq!(
            c.detail,
            "3 class(es); 4 corpus commit(s) since the first class file (2026-01-01), no review \
             recorded; last class change 2026-01-01"
        );
        let remedy = c.remedy.unwrap_or_default();
        assert!(
            remedy.starts_with("declare `[due] ontology_after` in .yidam/config.toml"),
            "{remedy}"
        );
    }

    /// The reading #2132 warns about: a typo fix is not a review.
    #[test]
    fn an_edit_to_a_class_does_not_discharge_it() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 4\n");
        node(
            root,
            "gauge.ont.yml",
            "class: gauge\nlabel: gauge\ndescription: One gauge.\nedges: []\n",
        );
        commit(root, "2026-01-20", "revise: a typo");
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(c.detail.starts_with("5 corpus commit(s)"), "{c:?}");
        assert!(c.detail.contains("last class change 2026-01-20"), "{c:?}");
    }

    /// Two corpus commits, enough to pass an interval of two.
    fn two_more(root: &Path, day: &str) {
        for n in 1..=2 {
            node(
                root,
                &format!("reach/{day}-{n}.yml"),
                "class: reach\nlabel: N\n",
            );
            commit(root, day, "add: a reach");
        }
    }

    /// The clock counts from the latest review, so each new record discharges it afresh.
    #[test]
    fn a_second_review_discharges_the_clock_again() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        review(root, "first");
        commit(root, "2026-02-01", "decide: the ontology stands");
        two_more(root, "2026-02-02");
        assert_eq!(ontology(root).state, State::Due);

        review(root, "second");
        commit(root, "2026-02-03", "decide: the ontology still stands");
        let c = ontology(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert!(
            c.detail
                .starts_with("0 corpus commit(s) since `second` reviewed it (2026-02-03)"),
            "{c:?}"
        );
    }

    /// The count is of commits the review could not have read, wherever their dates fall.
    #[test]
    fn a_branch_merged_after_a_review_adds_its_commits_to_the_age() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        commit(root, "2026-01-06", "revise: the interval");
        git(root, &["checkout", "-q", "-b", "side"]);
        two_more(root, "2026-01-10");
        git(root, &["checkout", "-q", "main"]);
        review(root, "first");
        commit(root, "2026-02-01", "decide: the ontology stands");
        assert_eq!(ontology(root).state, State::Ok);

        git(root, &["merge", "-q", "--no-ff", "--no-commit", "side"]);
        commit(root, "2026-02-02", "merge: the side branch");
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(
            c.detail
                .starts_with("2 corpus commit(s) since `first` reviewed it (2026-02-01)"),
            "{c:?}"
        );
    }

    /// Marking an old decision is a review made when the marker is committed: not before, and
    /// not on the day the decision was written.
    #[test]
    fn a_marker_added_to_an_old_decision_counts_from_the_commit_that_added_it() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        decision(root, "old", "the classes were chosen here");
        commit(root, "2026-02-01", "decide: the classes");
        two_more(root, "2026-02-02");

        review(root, "old");
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(c.detail.contains("no review recorded"), "{c:?}");
        assert!(
            c.detail.contains("1 review(s) written and not committed"),
            "{c:?}"
        );

        commit(root, "2026-02-03", "decide: the ontology stands");
        let c = ontology(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert!(c.detail.contains("(2026-02-03)"), "{c:?}");
    }

    /// A copy whose `id:` was left in is a second review: the file it was copied from stands.
    #[test]
    fn a_review_copied_with_its_id_has_a_date_of_its_own() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        review(root, "first");
        commit(root, "2026-02-01", "decide: the ontology stands");
        two_more(root, "2026-02-02");

        let dir = root.join(".yidam/decisions");
        std::fs::copy(dir.join("first.yml"), dir.join("second.yml")).unwrap();
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(
            c.detail.contains("1 review(s) written and not committed"),
            "{c:?}"
        );

        commit(root, "2026-02-03", "decide: the ontology still stands");
        let c = ontology(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert!(c.detail.contains("(2026-02-03)"), "{c:?}");

        // The original goes, then the copy moves: it keeps its own date and not the first's.
        std::fs::remove_file(dir.join("first.yml")).unwrap();
        commit(root, "2026-02-04", "revise: drop the first");
        std::fs::rename(dir.join("second.yml"), dir.join("third.yml")).unwrap();
        commit(root, "2026-02-05", "revise: the review's file name");
        let c = ontology(root);
        assert!(c.detail.contains("(2026-02-03)"), "{c:?}");
    }

    /// `git log` prints no changes for a merge unless asked.
    #[test]
    fn a_review_first_written_in_a_merge_commit_is_seen() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        commit(root, "2026-01-06", "revise: the interval");
        git(root, &["checkout", "-q", "-b", "side"]);
        two_more(root, "2026-01-10");
        git(root, &["checkout", "-q", "main"]);
        commit(root, "2026-01-11", "revise: the interval");
        git(root, &["merge", "-q", "--no-ff", "--no-commit", "side"]);
        review(root, "merged");
        commit(root, "2026-02-01", "merge: the side branch, read");
        let c = ontology(root);
        assert_eq!(c.state, State::Ok, "{c:?}");
        assert!(
            c.detail
                .starts_with("0 corpus commit(s) since `merged` reviewed it (2026-02-01)"),
            "{c:?}"
        );
    }

    /// A review is dated by the commit that made it: neither an edit nor a move re-dates it.
    #[test]
    fn an_edit_to_an_old_review_is_not_a_new_one() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 2\n");
        review(root, "first");
        commit(root, "2026-02-01", "decide: the ontology stands");
        for n in 1..=2 {
            node(root, &format!("reach/n{n}.yml"), "class: reach\nlabel: N\n");
            commit(root, "2026-02-02", "add: a reach");
        }
        let dir = root.join(".yidam/decisions");
        let mended = "id: first\nsummary: Read, and left as it was.\nreviews: [ontology]\n";
        std::fs::write(dir.join("first.yml"), mended).unwrap();
        commit(root, "2026-02-03", "revise: a typo in the review");
        assert_eq!(ontology(root).state, State::Due);

        // Moved in the working tree and then in a commit: the same date both times.
        std::fs::rename(dir.join("first.yml"), dir.join("moved.yml")).unwrap();
        let c = ontology(root);
        assert!(c.detail.contains("(2026-02-01)"), "{c:?}");
        commit(root, "2026-02-04", "revise: the review's file name");
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(c.detail.contains("(2026-02-01)"), "{c:?}");
    }

    #[test]
    fn a_review_nobody_committed_discharges_nothing_and_is_named() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 1\n");
        review(root, "drafted");
        let c = ontology(root);
        assert_eq!(c.state, State::Due, "{c:?}");
        assert!(
            c.detail.contains("1 review(s) written and not committed"),
            "{c:?}"
        );
    }

    /// `0` would otherwise stay due straight after the act that discharges it.
    #[test]
    fn an_interval_of_zero_is_dischargeable() {
        let tmp = written();
        let root = tmp.path();
        config(root, "[due]\nontology_after = 0\n");
        assert_eq!(ontology(root).state, State::Due);
        review(root, "r");
        commit(root, "2026-02-01", "decide: the ontology stands");
        assert_eq!(ontology(root).state, State::Ok);
    }

    /// A shallow clone would date the ontology from its boundary and report a young one.
    #[test]
    fn a_shallow_clone_is_unmeasurable_and_not_ok() {
        let tmp = written();
        config(tmp.path(), "[due]\nontology_after = 4\n");
        commit(tmp.path(), "2026-01-06", "revise: the interval");
        let far = tempfile::TempDir::new().unwrap();
        let url = format!("file://{}", tmp.path().display());
        git(far.path(), &["clone", "-q", "--depth", "1", &url, "c"]);
        let c = ontology(&far.path().join("c"));
        assert_eq!(c.state, State::Unmeasurable, "{c:?}");
        assert!(c.detail.contains("whole history"), "{c:?}");
    }

    #[test]
    fn a_corpus_with_no_class_has_nothing_to_review() {
        let tmp = repo();
        config(tmp.path(), "[due]\nontology_after = 1\n");
        let c = ontology(tmp.path());
        assert_eq!(c.state, State::Unmeasurable, "{c:?}");
        assert!(c.detail.contains("defines no class"), "{c:?}");
    }

    #[test]
    fn the_clock_can_be_declined() {
        let tmp = written();
        let root = tmp.path();
        decision(
            root,
            "no-reviews",
            "this ontology is fixed by its publisher",
        );
        config(root, "[due.declined]\nontology = \"no-reviews\"\n");
        assert_eq!(ontology(root).state, State::Declined);
    }
}

// ── the clocks, over a corpus opened for them ───────────────────────────────────────────
//
// A clock takes the corpus its caller opened (#2701). Each test here hands a root, so these
// open one for it, as `yidam due` does once for all ten.

fn read_clocks(
    root: &Path,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
) -> Result<Vec<Clock>> {
    super::read_clocks(&Corpus::open(root), cfg, today, env)
}

fn read_clocks_with(
    root: &Path,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
    list: impl FnOnce(&Path, &str) -> Option<String>,
) -> Result<Vec<Clock>> {
    super::read_clocks_with(&Corpus::open(root), cfg, today, env, list)
}

fn clock_coverage(
    root: &Path,
    deps: &crate::deps::TonpaConfig,
    decls: &[crate::config::CoverageConfig],
    default_ttl: Option<u32>,
    today: i64,
    history: &crate::cmd::lint::ttl::History,
    cache: Option<&crate::vault::Cache>,
) -> Clock {
    let read = Corpus::open(root);
    super::clock_coverage(&read, deps, decls, default_ttl, today, history, cache)
}

/// **One run reads one corpus** (#2701). With every clock declared, five of them opened one
/// each: `questions`, `coverage`, `dates`, `ontology`, and the citation walk `catalog` and
/// `superseded` share. `catalog` and `coverage` loaded the entries again beside those.
#[test]
fn one_run_opens_the_corpus_once() {
    use crate::corpus::read::OPENS;
    let tmp = repo();
    let root = tmp.path();
    node(
        root,
        "../corpus/concept.ont.yml",
        "class: concept\nproperties:\n  - name: review_by\n    type: date\n    description: When to look again\n",
    );
    commit(root, "2026-01-02", "add: the class");
    node(
        root,
        "concept/b.yml",
        "class: concept\nlabel: B\ndescription: it is `[open]`\nreview_by: 2026-03-10\n\
         links:\n  - target: ../../catalog/readings.md\n    relationship: cites\n",
    );
    source(root, "readings", "2025-01-01", Some(30));
    config(
        root,
        "[due]\nquestions_after = 0\nsuperseded_after = 0\nontology_after = 0\n\
         rests_on = [\"cites\"]\n\n\
         [[due.dates]]\nclass = \"concept\"\nproperty = \"review_by\"\nwithin = 30\n\n\
         [[due.coverage]]\nsource = \"readings\"\nselect = \"$.rows[*].id\"\n\
         class = \"concept\"\nproperty = \"label\"\n",
    );
    commit(root, "2026-01-03", "add: a question, a source and a date");

    let loaded = crate::config::Config::at(root);
    let cfg = loaded.strict().unwrap();
    OPENS.set(0);
    let read = Corpus::open(root);
    let env = crate::env::Env::process();
    let all = super::read_clocks_with(&read, cfg, today(), &env, |_, _| None).unwrap();
    assert_eq!(OPENS.get(), 1, "one corpus for every clock");

    // Each of the five did read it: these are statements about the files.
    let said = |id: &str| {
        let c = all.iter().find(|c| c.id == id).expect(id);
        (c.state, c.detail.clone())
    };
    let (catalog, detail) = said(Clock::CATALOG);
    assert_eq!(catalog, State::Due, "{detail}");
    let cited = all.iter().find(|c| c.id == Clock::CATALOG).unwrap();
    assert_eq!(cited.expired[0].cited_by, [".yidam/corpus/concept/b.yml"]);
    let (_, questions) = said(Clock::QUESTIONS);
    assert!(questions.contains("1 open question(s)"), "{questions}");
    let (_, coverage) = said(Clock::COVERAGE);
    assert!(coverage.contains("readings"), "{coverage}");
    let (_, dates) = said(Clock::DATES);
    assert!(dates.contains("within 30 day(s)"), "{dates}");
    let (ontology, detail) = said(Clock::ONTOLOGY);
    assert_eq!(ontology, State::Due, "{detail}");

    // And the command itself, which opens the one it hands them.
    OPENS.set(0);
    due(Some(root), false, crate::report::Format::Json).unwrap();
    assert_eq!(OPENS.get(), 1, "`yidam due`");
}

/// The kept listing states no version. One whose shape a later yidam changed is a cache that
/// says nothing: the origin is asked, and what it says is kept (#3283).
#[test]
fn a_kept_listing_that_does_not_parse_is_asked_for_again() {
    use crate::cmd::due::template::{kept_listing, kept_path, load_kept};

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let at = kept_path(root);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, r#"{"origin":"o","asked_at":"today","listing":"old"}"#).unwrap();

    let read = kept_listing(root, "o", 9, || Some("new".to_string()));
    assert_eq!(read.as_deref(), Some("new"));
    assert_eq!(load_kept(root).unwrap().listing.as_deref(), Some("new"));
}
