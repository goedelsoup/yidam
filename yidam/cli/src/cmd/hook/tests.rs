//! The two hooks, held to #1444: silent outside a corpus, a brief at session start, a delta at
//! stop only when something moved, and nothing read when the fingerprint says nothing could
//! have.

use super::*;
use crate::git::fixture::{commit_at, git, init};
use serde_json::{json, Value};

use crate::cmd::cycle::round::Half;

const CC: Harness = Harness::ClaudeCode;
const AG: Harness = Harness::Antigravity;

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

/// Longer than any test runs, so only a test about the limit meets it.
fn no_limit() -> Limit {
    Limit::of(std::time::Duration::from_secs(3600))
}

/// A fresh session start, run by hand, with no budget set.
fn start(root: &Path) -> Option<String> {
    session_start(
        root,
        CC,
        &Value::Null,
        &crate::env::Env::default(),
        today(),
        T0,
        &no_limit(),
    )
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
    assert_eq!(
        stop(tmp.path(), CC, &Value::Null, today(), &no_limit()),
        None
    );
    init(tmp.path());
    assert_eq!(start(tmp.path()), None);
    assert_eq!(
        stop(tmp.path(), CC, &Value::Null, today(), &no_limit()),
        None
    );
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
    let out = stop(
        root,
        CC,
        &json!({"stop_hook_active": false}),
        today(),
        &no_limit(),
    )
    .unwrap();
    let msg = message(&out);
    assert!(msg.starts_with("yidam: since the round at"), "{msg}");
    assert!(
        msg.contains("+ finding") && msg.contains("stray.yml"),
        "{msg}"
    );

    assert_eq!(stop(root, CC, &Value::Null, today(), &no_limit()), None);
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

    assert_eq!(stop(root, CC, &Value::Null, today(), &no_limit()), None);

    // And with the fingerprint gone, the same record is read against, and the lie reported.
    lie.fingerprint = None;
    round::store(root, &lie).unwrap();
    let msg = message(&stop(root, CC, &Value::Null, today(), &no_limit()).unwrap());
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
        stop(
            root,
            CC,
            &json!({"stop_hook_active": true}),
            today(),
            &no_limit()
        ),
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
    assert_eq!(stop(root, CC, &Value::Null, today(), &no_limit()), None);
    assert!(record(root).fingerprint.is_some());
}

/// The halves a round did not read, by the names the record gives them.
fn unread(round: &Round) -> Vec<Half> {
    round.unread.iter().map(|u| u.half).collect()
}

/// The time runs out while the clocks are being read (#2724). The stop says what the turn did to
/// the findings, which it had read, and names what it had not. The record holds the same.
#[test]
fn a_stop_out_of_time_records_what_it_has_and_names_the_rest() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    let mut before = record(root);
    before.due = vec!["invented".to_string()];
    round::store(root, &before).unwrap();

    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = stop(root, CC, &Value::Null, today(), &Limit::out_at(Half::Due)).unwrap();
    let msg = message(&out);
    assert!(msg.contains("+ finding"), "{msg}");
    assert!(
        msg.contains(
            "not read: the due clocks (still being read after 20 s); \
             the manifest's steps (not started after 20 s)"
        ),
        "{msg}"
    );
    assert!(!msg.contains("- due"), "unread is not discharged: {msg}");

    let now = record(root);
    assert_eq!(unread(&now), [Half::Due, Half::StaleSteps]);
    assert_eq!(now.due, ["invented"], "the last reading of them stands");
    assert_eq!(now.unread[0].last_read.as_deref(), Some(&*before.head));
    assert!(now.gates.is_some(), "the gates were read");
    assert!(!round::started_path(root, Some("main")).exists());

    // Nothing has moved since, so the next stop spends none of it again.
    assert_eq!(stop(root, CC, &Value::Null, today(), &no_limit()), None);
}

/// A finding that arrived in a turn whose findings were not read is reported by the next round
/// that reads them, against the last round that had. The one between is neither clean nor lost.
#[test]
fn a_finding_missed_by_a_partial_round_is_told_by_the_next_full_one() {
    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    let first = record(root);

    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    commit_at(root, "establish: stray", "2026-01-02T00:00:00Z");
    let limit = Limit::out_at(Half::Findings);
    let msg = message(&stop(root, CC, &Value::Null, today(), &limit).unwrap());
    assert!(msg.starts_with("yidam: not read: the lint and"), "{msg}");
    let partial = record(root);
    assert_eq!(partial.findings, first.findings);
    assert_eq!(partial.gates, None, "an act is not settled against these");
    assert_ne!(partial.head, first.head);

    // A second partial round still points at the round that read them.
    node(root, "concept/other.yml", "class: concept\nlabel: Other\n");
    stop(root, CC, &Value::Null, today(), &limit).unwrap();
    let again = record(root);
    assert_eq!(again.unread[0].last_read.as_deref(), Some(&*first.head));

    node(root, "concept/third.yml", "class: concept\nlabel: Third\n");
    let msg = message(&stop(root, CC, &Value::Null, today(), &no_limit()).unwrap());
    let since = format!("findings since {}", first.short_head());
    assert!(
        msg.contains("stray.yml") && msg.contains(&since) && !msg.contains("not read"),
        "{msg}"
    );
    assert!(record(root).unread.is_empty());
}

/// With no round before it, a half that was not read has nothing to stand for it. The next round
/// says it has nothing to compare with, and does not report the whole half as having arrived.
#[test]
fn a_first_round_that_is_partial_is_no_baseline() {
    let tmp = repo();
    let root = tmp.path();
    let limit = Limit::out_at(Half::Findings);
    let msg = message(&stop(root, CC, &Value::Null, today(), &limit).unwrap());
    assert!(msg.starts_with("yidam: not read:"), "{msg}");
    let first = record(root);
    assert!(first.findings.is_empty() && first.unread[0].last_read.is_none());

    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = start(root).unwrap();
    assert!(out.contains("nothing to compare against"), "{out}");
    assert!(!out.contains("+ finding"), "{out}");
}

/// The brief a session opens with says a part was not read, and never that it is clear.
#[test]
fn a_brief_out_of_time_calls_nothing_clean_that_it_did_not_read() {
    let tmp = repo();
    let root = tmp.path();
    let limit = Limit::out_at(Half::Findings);
    let env = crate::env::Env::default();
    let out = session_start(root, CC, &Value::Null, &env, today(), T0, &limit).unwrap();
    for said in [
        "not read: the lint and graph-check findings (still being read after 20 s)",
        "blocking: not read",
        "owed: not read in full",
        "in flight: nothing",
    ] {
        assert!(out.contains(said), "{said:?} is missing from:\n{out}");
    }
    for clean in ["blocking: nothing", "nothing is due", "the loop is quiet"] {
        assert!(!out.contains(clean), "{clean:?} is said by:\n{out}");
    }
}

/// A read that never returns does not hold the hook: it answers when its time is out, by the
/// real clock. The baseline is a pipe nobody writes to, so `lint` waits on it for good.
#[cfg(unix)]
#[test]
fn a_read_that_never_ends_is_left_behind() {
    let tmp = repo();
    let root = tmp.path();
    let pipe = crate::cmd::lint::baseline::path(root);
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let limit = Limit::of(std::time::Duration::from_millis(200));
    let msg = message(&stop(root, CC, &Value::Null, today(), &limit).unwrap());
    assert!(msg.contains("the lint and graph-check findings"), "{msg}");
    assert!(unread(&record(root)).contains(&Half::Findings));
}

/// A stop that finishes leaves no marker, and clears one a killed stop left behind (#2217).
#[test]
fn a_finished_stop_clears_the_started_marker() {
    let tmp = repo();
    let root = tmp.path();
    round::mark_started(root, Some("main"));
    assert!(round::started_path(root, Some("main")).exists());
    stop(root, CC, &Value::Null, today(), &no_limit());
    assert!(!round::started_path(root, Some("main")).exists());
    // The cheap path reads nothing and so marks nothing.
    stop(root, CC, &Value::Null, today(), &no_limit());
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
    let msg = message(&stop(root, CC, &Value::Null, today(), &no_limit()).unwrap());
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
    let out = session_start(root, CC, &fresh, &env, today(), T0, &no_limit()).unwrap();
    assert!(out.contains("budget: 3 round(s) and 20 minute(s)"), "{out}");
    assert!(!out.contains("used so far"), "{out}");

    session::count_round(root, &env, T0 + 60).unwrap();
    let compact = json!({ "source": "compact" });
    let out = session_start(root, CC, &compact, &env, today(), T0 + 300, &no_limit()).unwrap();
    assert!(
        out.contains("used so far: 1 round(s), 5 minute(s)"),
        "{out}"
    );

    // A recorded ledger does not move the fingerprint, so a quiet stop stays quiet.
    assert_eq!(stop(root, CC, &Value::Null, today(), &no_limit()), None);
}

/// With no budget set the brief says so, rather than saying nothing about one.
#[test]
fn the_brief_says_when_no_budget_is_set() {
    let tmp = repo();
    let out = start(tmp.path()).unwrap();
    assert!(out.contains("budget: none set"), "{out}");
}

/// How long a [`dripping_origin`] keeps one answer going before it hangs up.
const DRIP: std::time::Duration = std::time::Duration::from_secs(8);

/// The longest a hook's read of its origin may take once connected: the two-second deadline, and two more for a
/// slow machine. Written out and not derived from `HOOK`, so that a longer deadline fails.
pub(crate) const CUT_OFF: std::time::Duration = std::time::Duration::from_secs(4);

/// When each connection to a [`dripping_origin`] was accepted.
pub(crate) type Accepted = std::sync::Arc<std::sync::Mutex<Vec<std::time::SystemTime>>>;

/// An http origin on loopback whose answer never finishes, and when it was connected to.
///
/// It sends steadily, because git gives up on a silent origin by itself: `http.lowSpeedTime` is
/// as long as the hook's deadline, so a silent one is let go in two seconds with the deadline or
/// without it. Nothing but the deadline ends this one before [`DRIP`].
pub(crate) fn dripping_origin() -> (String, Accepted) {
    use std::io::Write as _;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = Accepted::default();
    let log = accepted.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            log.lock().unwrap().push(std::time::SystemTime::now());
            std::thread::spawn(move || {
                let began = std::time::Instant::now();
                let _ = stream.read(&mut [0; 4096]);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\n\
                      Content-Type: application/x-git-upload-pack-advertisement\r\n\r\n",
                );
                while began.elapsed() < DRIP && stream.write_all(&[b'0'; 4096]).is_ok() {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            });
        }
    });
    (format!("http://127.0.0.1:{port}/template.git"), accepted)
}

/// A [`dripping_origin`], named in a corpus's `.yidam.toml`.
struct Dripping {
    url: String,
    accepted: Accepted,
}

impl Dripping {
    fn origin_of(root: &Path) -> Self {
        let (url, accepted) = dripping_origin();
        std::fs::write(
            root.join(".yidam.toml"),
            format!("[yidam]\norigin = \"{url}\"\ncommit = \"abc\"\nrelease = \"cli/v0.1.0\"\n"),
        )
        .unwrap();
        Self { url, accepted }
    }

    /// The hook's one read of this origin ended within [`CUT_OFF`].
    ///
    /// The read is timed and not the hook around it, whose other work takes as long as the
    /// machine makes it (#2535): from the origin accepting the connection to the hook keeping
    /// the attempt, which is the first thing it does once the read is over. A machine slow
    /// enough to spend the whole deadline starting git never connects, or connects after the
    /// hook moved on, and that read was cut off too. That a hook's read does reach its origin is
    /// `no_process_a_read_started_outlives_its_deadline`'s to show.
    fn was_cut_off(&self, root: &Path) {
        let accepted = self.accepted.lock().unwrap();
        assert!(accepted.len() <= 1, "asked more than once: {accepted:?}");
        let kept = std::fs::metadata(crate::cmd::due::template::kept_path(root)).unwrap();
        let took = accepted
            .first()
            .and_then(|at| kept.modified().unwrap().duration_since(*at).ok())
            .unwrap_or_default();
        assert!(took < CUT_OFF, "the read took {took:?}");
    }
}

/// A template origin that never finishes answering is cut off at the hook's two-second deadline,
/// and the next hook reads the answer that was kept, asks nothing, and says what moved exactly as
/// it would otherwise (#2257).
#[test]
fn a_stalled_template_origin_costs_a_hook_its_bound_once_a_day() {
    use crate::cmd::due::template::load_kept;

    let tmp = repo();
    let root = tmp.path();
    let origin = Dripping::origin_of(root);

    assert!(start(root).unwrap().starts_with("yidam cycle --brief"));
    let kept = load_kept(root).expect("the attempt is kept");
    assert_eq!(kept.listing, None);
    origin.was_cut_off(root);

    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let msg = message(&stop(root, CC, &Value::Null, today(), &no_limit()).unwrap());
    assert!(msg.contains("stray.yml"), "{msg}");
    // Every ask is kept with its time, so an unchanged file is an origin not asked.
    assert_eq!(load_kept(root), Some(kept), "asked twice in a day");
    assert_eq!(
        stop(root, CC, &Value::Null, today(), &no_limit()),
        None,
        "the kept file moved nothing"
    );
    origin.was_cut_off(root);
}

/// A day after it was asked, a stalled origin is asked again, and cut off again (#2257).
#[test]
fn a_stalled_template_origin_is_asked_again_a_day_later() {
    use crate::cmd::due::template::{kept_path, load_kept, Kept, KEPT_SECS};

    let tmp = repo();
    let root = tmp.path();
    let origin = Dripping::origin_of(root);
    let keep = |asked_at: u64| {
        let kept = Kept {
            origin: origin.url.clone(),
            asked_at,
            listing: None,
        };
        std::fs::create_dir_all(kept_path(root).parent().unwrap()).unwrap();
        std::fs::write(kept_path(root), serde_json::to_string(&kept).unwrap()).unwrap();
        kept
    };

    let now = session::now_secs();
    let fresh = keep(now);
    start(root).unwrap();
    assert_eq!(
        load_kept(root),
        Some(fresh),
        "a fresh listing was asked for"
    );

    keep(now - KEPT_SECS);
    node(root, "concept/other.yml", "class: concept\nlabel: Other\n");
    let msg = message(&stop(root, CC, &Value::Null, today(), &no_limit()).unwrap());
    assert!(msg.contains("other.yml"), "{msg}");
    let asked_at = load_kept(root).unwrap().asked_at;
    assert!(asked_at >= now, "a stale listing was not refreshed");
    origin.was_cut_off(root);
}

/// Claude Code's output is pinned byte for byte (#2231): a SessionStart prints the brief as it
/// is, and a Stop prints one compact JSON object with a `systemMessage` and nothing else. With nothing to
/// say it prints no byte at all.
#[test]
fn claude_codes_output_is_the_bytes_it_always_was() {
    assert_eq!(
        Harness::ClaudeCode.session_start_output("yidam cycle --brief\nx".into()),
        "yidam cycle --brief\nx"
    );
    assert_eq!(
        Harness::ClaudeCode.stop_output("yidam: since \"a\"\n  + b"),
        Some(r#"{"systemMessage":"yidam: since \"a\"\n  + b"}"#.to_string())
    );

    assert_eq!(CC.silence(), None);

    let tmp = repo();
    let root = tmp.path();
    start(root).unwrap();
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");
    let out = stop(root, CC, &Value::Null, today(), &no_limit()).unwrap();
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

/// What Antigravity sends a SessionStart hook, as its hooks guide shows it.
fn ag_input(cwd: &str, workspaces: &[&Path]) -> Value {
    json!({
        "conversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "workspacePaths": workspaces,
        "transcriptPath": "/x/transcript.jsonl",
        "artifactDirectoryPath": "/x/artifacts",
        "modelName": "auto",
        "hookEventName": "SessionStart",
        "cwd": cwd,
    })
}

/// The flag decides; without it Antigravity is known by its camelCase keys, and anything else,
/// malformed input included, is Claude Code, whose scaffolded command names no harness.
#[test]
fn the_harness_is_named_or_recognised_or_claude_code() {
    let ag = ag_input("/x", &[]);
    let cc = json!({ "session_id": "a", "hook_event_name": "Stop", "cwd": "/x" });
    assert_eq!(Harness::choose(None, &ag), AG);
    // An Antigravity CLI before 1.5.4 sends no `hookEventName`.
    assert_eq!(Harness::choose(None, &json!({ "conversationId": "a" })), AG);
    for input in [&cc, &Value::Null, &json!([]), &json!("hookEventName")] {
        assert_eq!(Harness::choose(None, input), CC, "{input}");
        assert_eq!(Harness::choose(Some(AG), input), AG, "{input}");
    }
    assert_eq!(Harness::choose(Some(CC), &ag), CC);
}

/// Antigravity parses strictly, so the whole object is pinned: the brief is one injected
/// system message, and it is the brief Claude Code gets.
#[test]
fn antigravity_is_handed_the_same_brief_as_an_injected_step() {
    assert_eq!(
        AG.session_start_output("a \"b\"\nc".into()),
        r#"{"injectSteps":[{"systemMessage":{"systemMessage":"a \"b\"\nc"}}]}"#
    );
    let (one, two) = (repo(), repo());
    let env = crate::env::Env::default();
    let input = ag_input("", &[]);
    let out = session_start(one.path(), AG, &input, &env, today(), T0, &no_limit()).unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    let brief = v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert_eq!(brief, start(two.path()).unwrap());
    assert_eq!(out, AG.session_start_output(brief.to_string()));
    assert!(record(one.path()).fingerprint.is_some());
}

/// An Antigravity stop cannot tell the person anything without another model turn, so it says
/// nothing and records nothing, and the next session's brief carries what moved.
#[test]
fn antigravitys_delta_waits_for_the_next_session_start() {
    let tmp = repo();
    let root = tmp.path();
    let env = crate::env::Env::default();
    let input = ag_input("", &[]);
    session_start(root, AG, &input, &env, today(), T0, &no_limit()).unwrap();
    let before = record(root);
    node(root, "concept/stray.yml", "class: concept\nlabel: Stray\n");

    for input in [
        json!({ "conversationId": "a", "continuationActive": false }),
        json!({ "conversationId": "a", "continuationActive": true }),
        Value::Null,
    ] {
        assert_eq!(
            stop(root, AG, &input, today(), &no_limit()),
            None,
            "{input}"
        );
    }
    assert_eq!(record(root), before);
    assert_eq!(AG.silence().as_deref(), Some("{}"));

    let out = session_start(root, AG, &input, &env, today(), T0, &no_limit()).unwrap();
    assert!(out.contains("stray.yml"), "{out}");
}

/// Antigravity's root comes from its input, and never from Claude Code's variable. A hook runs
/// beside its `hooks.json`, so the working directory decides only when the input does not.
#[test]
fn antigravitys_root_comes_from_its_input() {
    use crate::env::Env;
    let (one, two) = (repo(), repo());
    let one = one.path().canonicalize().unwrap();
    let two = two.path().canonicalize().unwrap();
    let env = Env::of(&[("CLAUDE_PROJECT_DIR", one.as_os_str())]);
    let far = tempfile::TempDir::new().unwrap();
    let far = far.path().canonicalize().unwrap();
    let root = |input: &Value| hook_root(None, input, &env, AG).ok();

    let sub = two.join(".yidam/corpus");
    let sub = sub.to_str().unwrap();
    assert_eq!(root(&ag_input(sub, &[&one])), Some(two.clone()));
    // An empty `cwd`, or one that is no corpus, falls to the first workspace that is one.
    assert_eq!(root(&ag_input("", &[&far, &two])), Some(two.clone()));
    let far_cwd = far.to_str().unwrap();
    assert_eq!(root(&ag_input(far_cwd, &[&two])), Some(two.clone()));
    // Input that says nothing, or nonsense, never reaches `$CLAUDE_PROJECT_DIR`.
    for input in [
        Value::Null,
        json!({ "cwd": 3, "workspacePaths": "x" }),
        json!({ "workspacePaths": [null, 3, ""] }),
    ] {
        assert_ne!(root(&input), Some(one.clone()), "{input}");
    }
    // A named root still wins.
    let named = hook_root(Some(&one), &ag_input(sub, &[]), &env, AG).unwrap();
    assert_eq!(named, one);
}

/// A repository that is not a corpus, checked out inside one, is not that corpus's session,
/// whichever harness reports it.
#[test]
fn a_nested_repository_is_not_the_corpus_around_it() {
    use crate::env::Env;
    let outer = repo();
    let outer = outer.path().canonicalize().unwrap();
    let nested = outer.join("vendor/other");
    std::fs::create_dir_all(nested.join("src")).unwrap();
    init(&nested);
    let cwd = json!({ "cwd": nested.join("src") });
    let by_env = Env::of(&[("CLAUDE_PROJECT_DIR", nested.as_os_str())]);
    let none = Env::default();
    for (input, env, h) in [
        (&cwd, &none, CC),
        (&Value::Null, &by_env, CC),
        (&cwd, &none, AG),
    ] {
        let got = hook_root(None, input, env, h).ok();
        assert_ne!(got, Some(outer.clone()), "{h:?} {input}");
    }
    // A corpus inside another repository is still found.
    std::fs::create_dir_all(nested.join("examples/c/.yidam")).unwrap();
    let inner = json!({ "cwd": nested.join("examples/c") });
    assert_eq!(
        hook_root(None, &inner, &none, CC).unwrap(),
        nested.join("examples/c")
    );
}

/// The stand-down's walk (#2782): up from the event's directory to its repository's top, and a
/// hook counts only as a `SessionStart` command.
#[test]
fn the_repositorys_hook_is_found_up_to_the_repositorys_top() {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let below = root.join("a/b");
    std::fs::create_dir_all(&below).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join(".agents")).unwrap();
    let wired =
        |dir: &Path| repository_runs_it(&json!({ "cwd": dir }), &crate::env::Env::default(), AG);
    let write = |dir: &Path, text: &str| std::fs::write(dir.join(".agents/hooks.json"), text);
    let hook = |event: &str| {
        format!(r#"{{"y":{{"{event}":[{{"command":"yidam hook session-start"}}]}}}}"#)
    };

    assert!(!wired(&below), "no file");
    write(&root, &hook("SessionStart")).unwrap();
    assert!(wired(&below));
    assert!(wired(&root));

    write(&root, &hook("Stop")).unwrap();
    assert!(!wired(&below), "another event's command");
    write(&root, r#"{"note":"yidam hook session-start"}"#).unwrap();
    assert!(!wired(&below), "a mention");

    // A repository checked out inside a wired one is not wired by it.
    write(&root, &hook("SessionStart")).unwrap();
    std::fs::create_dir_all(below.join(".git")).unwrap();
    assert!(!wired(&below));
}
