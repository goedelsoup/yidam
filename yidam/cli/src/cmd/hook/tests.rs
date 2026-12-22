//! The two hooks, held to #1444: silent outside a corpus, a brief at session start, a delta at
//! stop only when something moved, and nothing read when the fingerprint says nothing could
//! have.

use super::*;
use crate::git::fixture::{commit_at, git, init};
use serde_json::{json, Value};

fn node(root: &Path, rel: &str, body: &str) {
    let p = root.join(".yidam/corpus").join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn today() -> i64 {
    crate::dates::days_from_civil_str("2026-06-01").unwrap()
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    init(root);
    node(
        root,
        "concept/lonely.yml",
        "class: concept\nlabel: Lonely\n",
    );
    commit_at(root, "establish: lonely", "2026-01-01T00:00:00Z");
    tmp
}

/// 2027-01-15, in unix seconds: the ledger's clock, passed rather than read.
const T0: u64 = 1_800_000_000;

/// A fresh session start, run by hand, with no budget set.
fn start(root: &Path) -> Option<String> {
    session_start(root, &Value::Null, &crate::env::Env::default(), today(), T0)
}

fn record(root: &Path) -> Round {
    round::load(root, Some("main")).unwrap().unwrap()
}

fn message(out: &str) -> String {
    let v: Value = serde_json::from_str(out).unwrap();
    v["systemMessage"].as_str().unwrap().to_string()
}

/// Outside a corpus — no directory at all, or a git repository with no `.yidam/` — both hooks
/// print nothing and write nothing.
#[test]
fn outside_a_corpus_both_hooks_are_silent() {
    let tmp = tempfile::TempDir::new().unwrap();
    assert_eq!(start(tmp.path()), None);
    assert_eq!(stop(tmp.path(), &Value::Null, today()), None);
    init(tmp.path());
    assert_eq!(start(tmp.path()), None);
    assert_eq!(stop(tmp.path(), &Value::Null, today()), None);
    assert!(!tmp.path().join(round::LOOP_DIR).exists());
}

/// The session's first context is the brief, saying there was no round before it, and the
/// round it read is recorded with a fingerprint for the first stop to compare against.
#[test]
fn session_start_prints_the_brief_and_records_the_round() {
    let tmp = repo();
    let root = tmp.path();
    let out = start(root).unwrap();
    assert!(out.starts_with("yidam cycle --brief"), "{out}");
    assert!(out.contains("no round is recorded"), "{out}");
    assert!(record(root).fingerprint.is_some());

    // The second session is told what moved, not that nothing is recorded.
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = start(root).unwrap();
    assert!(!out.contains("no round is recorded"), "{out}");
    assert!(out.contains("stray.yml"), "{out}");
}

/// A turn that adds a finding is told so, once: the stop records the round, and the stop
/// after it, with nothing changed again, says nothing.
#[test]
fn a_stop_says_what_moved_and_then_nothing() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();

    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = stop(root, &json!({"stop_hook_active": false}), today()).unwrap();
    let msg = message(&out);
    assert!(msg.starts_with("yidam: since the round at"), "{msg}");
    assert!(
        msg.contains("+ finding") && msg.contains("stray.yml"),
        "{msg}"
    );

    assert_eq!(stop(root, &Value::Null, today()), None);
}

/// A fingerprint that matches skips the read. Shown by a record whose findings are a lie: a
/// read would report the difference, so silence means the read did not happen.
#[test]
fn a_matching_fingerprint_reads_nothing() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    let mut lie = record(root);
    lie.findings.clear();
    lie.due.push("invented".to_string());
    round::store(root, &lie).unwrap();

    assert_eq!(stop(root, &Value::Null, today()), None);

    // And with the fingerprint gone, the same record is read against, and the lie reported.
    lie.fingerprint = None;
    round::store(root, &lie).unwrap();
    let msg = message(&stop(root, &Value::Null, today()).unwrap());
    assert!(msg.contains("- due invented"), "{msg}");
}

/// Claude Code continuing already: return at once, and touch no record.
#[test]
fn a_stop_already_continuing_does_nothing() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    let before = record(root);
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    assert_eq!(
        stop(root, &json!({"stop_hook_active": true}), today()),
        None
    );
    assert_eq!(record(root), before);
}

/// A first stop has nothing to compare with. It records, and does not report the whole
/// round as having arrived.
#[test]
fn a_first_stop_records_quietly() {
    let tmp = repo();
    let root = tmp.path();
    assert_eq!(stop(root, &Value::Null, today()), None);
    assert!(record(root).fingerprint.is_some());
}

/// A stop that finishes leaves no marker, and clears one a killed stop left behind (#2217).
#[test]
fn a_finished_stop_clears_the_started_marker() {
    let tmp = repo();
    let root = tmp.path();
    round::mark_started(root, Some("main"));
    assert!(round::started_path(root, Some("main")).exists());
    stop(root, &Value::Null, today());
    assert!(!round::started_path(root, Some("main")).exists());
    // The cheap path reads nothing and so marks nothing.
    stop(root, &Value::Null, today());
    assert!(!round::started_path(root, Some("main")).exists());
}

/// A long delta is cut, and says where the rest is.
#[test]
fn a_long_delta_is_cut() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    for i in 0..(STOP_LINES + 3) {
        node(
            root,
            &format!("concept/stray{i}.yml"),
            "class: concept\nlabel: Stray\n",
        );
    }
    let msg = message(&stop(root, &Value::Null, today()).unwrap());
    assert!(msg.contains("more — `yidam cycle --since-last`"), "{msg}");
    assert_eq!(
        msg.lines().filter(|l| l.starts_with("  + ")).count(),
        STOP_LINES
    );
}

/// What the fingerprint sees: an edit to a tracked file, a new untracked file, a new ref, a
/// commit, the day. And what it does not: an ignored file.
#[test]
fn the_fingerprint_moves_with_what_a_round_reads() {
    let tmp = repo();
    let root = tmp.path();
    let fp = || round::fingerprint(root, today()).unwrap();
    let base = fp();
    assert_eq!(fp(), base, "stable when nothing changes");
    assert_ne!(
        round::fingerprint(root, today() + 1).unwrap(),
        base,
        "the day"
    );

    std::fs::write(root.join(".gitignore"), "scratch/\n").unwrap();
    let ignored_rule = fp();
    assert_ne!(ignored_rule, base, "an untracked file");
    std::fs::create_dir_all(root.join("scratch")).unwrap();
    std::fs::write(root.join("scratch/x"), "x").unwrap();
    assert_eq!(fp(), ignored_rule, "an ignored file");

    let lonely = root.join(".yidam/corpus/concept/lonely.yml");
    std::fs::write(&lonely, "class: concept\nlabel: Lonely, edited\n").unwrap();
    let edited = fp();
    assert_ne!(edited, ignored_rule, "an edit to a tracked file");
    std::fs::write(&lonely, "class: concept\nlabel: Lonely, edited again\n").unwrap();
    assert_ne!(fp(), edited, "a second edit to an already-modified file");

    let before_ref = fp();
    git(root, &["branch", "propose/x"]);
    assert_ne!(fp(), before_ref, "a ref");

    // A round's own record is not something it reads.
    let before_store = fp();
    start(root).unwrap();
    assert_eq!(fp(), before_store, "the loop's own record");
}

/// #2406: the brief says what the run may spend, and after a compaction what it has spent.
#[test]
fn the_brief_carries_the_budget_and_a_compaction_keeps_the_count() {
    let tmp = repo();
    let root = tmp.path();
    let env = crate::env::Env::of(&[("YIDAM_BUDGET_ROUNDS", "3"), ("YIDAM_BUDGET_MINUTES", "20")]);
    let fresh = json!({ "source": "startup" });
    let out = session_start(root, &fresh, &env, today(), T0).unwrap();
    assert!(out.contains("budget: 3 round(s) and 20 minute(s)"), "{out}");
    assert!(!out.contains("used so far"), "{out}");

    session::count_round(root, &env, T0 + 60).unwrap();
    let compact = json!({ "source": "compact" });
    let out = session_start(root, &compact, &env, today(), T0 + 300).unwrap();
    assert!(
        out.contains("used so far: 1 round(s), 5 minute(s)"),
        "{out}"
    );

    // A recorded ledger does not move the fingerprint, so a quiet stop stays quiet.
    assert_eq!(stop(root, &Value::Null, today()), None);
}

/// With no budget set the brief says so, rather than saying nothing about one.
#[test]
fn the_brief_says_when_no_budget_is_set() {
    let tmp = repo();
    let out = start(tmp.path()).unwrap();
    assert!(out.contains("budget: none set"), "{out}");
}

/// An https origin on loopback that accepts every connection and never answers, and how many
/// connections it has accepted. Held open for the life of the test binary.
pub(crate) fn stalled_origin() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = accepted.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            held.push(stream);
        }
    });
    (format!("http://127.0.0.1:{port}/template.git"), accepted)
}

/// A stalled template origin costs a hook its two-second bound, at most once a day, and the
/// hook says what moved exactly as it would otherwise (#2257). A kept listing is read with no
/// connection; one a day old is refreshed.
#[test]
fn a_stalled_template_origin_costs_a_hook_its_bound_once_a_day() {
    use crate::cmd::due::template::{kept_path, load_kept, HOOK, KEPT_SECS};
    use std::sync::atomic::Ordering::SeqCst;

    let tmp = repo();
    let root = tmp.path();
    let (origin, accepted) = stalled_origin();
    std::fs::write(
        root.join(".yidam.toml"),
        format!("[yidam]\norigin = \"{origin}\"\ncommit = \"abc\"\nrelease = \"cli/v0.1.0\"\n"),
    )
    .unwrap();
    let bound = HOOK.deadline + std::time::Duration::from_secs(2);

    // The first read asks, stalls, and gives up within the bound.
    let t = std::time::Instant::now();
    assert!(start(root).unwrap().starts_with("yidam cycle --brief"));
    assert!(t.elapsed() < bound, "session-start took {:?}", t.elapsed());
    assert_eq!(accepted.load(SeqCst), 1);
    let kept = load_kept(root).expect("the attempt is kept");
    assert_eq!(kept.listing, None);

    // A turn later: the kept answer is read, nothing connects, and the stop reports as usual.
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let msg = message(&stop(root, &Value::Null, today()).unwrap());
    assert!(msg.contains("stray.yml"), "{msg}");
    assert_eq!(accepted.load(SeqCst), 1, "a fresh listing asked the origin");
    assert_eq!(
        stop(root, &Value::Null, today()),
        None,
        "the kept file moved nothing"
    );

    // A day on, the origin is asked again, within the same bound.
    let mut old = kept;
    old.asked_at -= KEPT_SECS;
    std::fs::write(kept_path(root), serde_json::to_string(&old).unwrap()).unwrap();
    node(root, "concept/other.yml", "class: concept\nlabel: Other\n");
    let t = std::time::Instant::now();
    let msg = message(&stop(root, &Value::Null, today()).unwrap());
    assert!(t.elapsed() < bound, "stop took {:?}", t.elapsed());
    assert!(msg.contains("other.yml"), "{msg}");
    assert_eq!(
        accepted.load(SeqCst),
        2,
        "a stale listing was not refreshed"
    );
}

/// Claude Code's output is pinned byte for byte (#2231): a SessionStart prints the brief as it
/// is, and a Stop prints one compact JSON object with a `systemMessage` and nothing else.
#[test]
fn claude_codes_output_is_the_bytes_it_always_was() {
    assert_eq!(
        Harness::ClaudeCode.session_start_output("yidam cycle --brief\nx".into()),
        "yidam cycle --brief\nx"
    );
    assert_eq!(
        Harness::ClaudeCode.stop_output("yidam: since \"a\"\n  + b"),
        r#"{"systemMessage":"yidam: since \"a\"\n  + b"}"#
    );

    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = stop(root, &Value::Null, today()).unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 1, "{out}");
    assert_eq!(out, json!({ "systemMessage": message(&out) }).to_string());
    assert!(!out.contains('\n'), "{out}");
}

/// The root is read from the working directory first, then `$CLAUDE_PROJECT_DIR`, then the
/// `cwd` the harness reports; a root that was named is not second-guessed.
#[test]
fn the_root_comes_from_several_sources() {
    use crate::env::Env;
    let tmp = repo();
    let root = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".yidam")).unwrap();
    let far = tempfile::TempDir::new().unwrap();
    let far = far.path().canonicalize().unwrap();
    let h = Harness::ClaudeCode;

    // This repository is the template and holds no `.yidam/`, so the test process's own working
    // directory is no corpus here and each source below is the one that decides.
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let by_env = Env::of(&[("CLAUDE_PROJECT_DIR", root.as_os_str())]);
    assert_eq!(hook_root(None, &Value::Null, &by_env, h).unwrap(), root);
    let by_input = json!({ "cwd": root.join("sub") });
    let none = Env::default();
    assert_eq!(hook_root(None, &by_input, &none, h).unwrap(), root);
    // With no corpus anywhere, the working directory's own answer stands and the hook goes quiet.
    assert_ne!(
        hook_root(None, &Value::Null, &none, h).ok(),
        Some(root.clone())
    );
    // A named root is the answer, or a refusal, and never another source.
    let named = hook_root(Some(&far), &by_input, &by_env, h);
    assert!(named.is_err(), "{named:?}");
    let named = hook_root(Some(&root), &Value::Null, &none, h).unwrap();
    assert_eq!(named, root);
}
