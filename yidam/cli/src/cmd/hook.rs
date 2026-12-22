//! `yidam hook`: the loop's two session hooks for Claude Code (#1444).
//!
//! #1443 gave `cycle` a memory, and a memory nobody consults is the state #1438 started from:
//! the 2026-11-04 scan found 25 of 29 derived-repo sessions resuming after a compaction and,
//! in 1,681 calls after one, not one asking where the loop stood. The answer has to arrive
//! without being asked for, so it is a hook.
//!
//! - **`session-start`** prints `cycle --brief` — the delta since the last round included —
//!   and records the round. Claude Code adds a SessionStart hook's stdout to the session's
//!   context, on a fresh start and after a compaction alike. It also opens the session's
//!   ledger, which carries the budget the runner set (#2406); after a compaction it keeps it.
//! - **`stop`** records the round the turn ended on and, when anything moved since the last
//!   one, says what as a `systemMessage`. It answers *did that turn help* without the agent
//!   asking.
//!
//! # A hook never fails the session
//!
//! Every path exits zero, and every failure prints nothing: not a corpus, not bootstrapped,
//! git refusing, a record unread. A hook that errors is a hook a person removes, and a hook
//! removed is the state this exists to end. So the functions here return `Option`, and
//! `None` is silence.
//!
//! The Stop hook does not continue the conversation — no `decision: "block"`, no exit 2 —
//! and it returns at once when Claude Code reports `stop_hook_active`: what moved is told to
//! the person, and it is the next session's brief that tells the agent.
//!
//! # Cheap when nothing moved
//!
//! Stop fires after every turn, and a `cycle` read cost 0.6 s to 5.6 s on the corpora
//! measured. The round records [`round::fingerprint`]; a stop whose fingerprint matches the
//! last record's has nothing to report and reads nothing else.

use std::fmt::Write as _;
use std::io::{IsTerminal as _, Read as _};
use std::path::Path;

use super::cycle::round::{self, Round, SinceLast};
use super::cycle::session;
use super::cycle::{read_cycle_with, render_brief, BRIEF_BUDGET};

/// Which hook is firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum HookEvent {
    /// Claude Code's SessionStart: print the brief into the session's context.
    SessionStart,
    /// Claude Code's Stop: record the round and tell the person what moved.
    Stop,
}

/// The harness a hook speaks to: how its input is read and how an answer is worded for it.
///
/// The round logic — what a brief says, what moved, when to stay silent — is [`session_start`]
/// and [`stop_message`], and knows no harness. Everything a harness decides lives here, so
/// another one is one more variant and no change to the logic (#2231).
///
/// Claude Code is the only variant. Gemini CLI documents hooks of its own (`SessionStart`
/// takes `hookSpecificOutput.additionalContext`, `AfterAgent` a `systemMessage`), but its
/// reference gives no example output to pin a format against and says the CLI was replaced in
/// June 2026, so no format is written from it. The loop itself is every agent's contract, hook
/// or not (#2228).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Harness {
    ClaudeCode,
}

impl Harness {
    /// What a SessionStart hook prints for `brief`. Claude Code adds its stdout to the context.
    fn session_start_output(self, brief: String) -> String {
        match self {
            Self::ClaudeCode => brief,
        }
    }

    /// What a Stop hook prints for `message`, told to the person.
    fn stop_output(self, message: &str) -> String {
        match self {
            Self::ClaudeCode => serde_json::json!({ "systemMessage": message }).to_string(),
        }
    }

    /// Whether the harness is already continuing the conversation after an earlier stop hook.
    fn continuing(self, input: &serde_json::Value) -> bool {
        match self {
            Self::ClaudeCode => {
                input
                    .get("stop_hook_active")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
            }
        }
    }

    /// Why the session began: `startup`, `resume`, `clear` or `compact`.
    fn source(self, input: &serde_json::Value) -> Option<&str> {
        match self {
            Self::ClaudeCode => input.get("source").and_then(serde_json::Value::as_str),
        }
    }

    /// The directory the harness reports the session is in.
    fn cwd(self, input: &serde_json::Value) -> Option<std::path::PathBuf> {
        match self {
            Self::ClaudeCode => input
                .get("cwd")
                .and_then(serde_json::Value::as_str)
                .map(Into::into),
        }
    }
}

/// The corpus root a hook runs for (#2231), from the first of these that names one:
///
/// 1. `--root`, then `YIDAM_ROOT`: what the person said.
/// 2. The working directory, when it is inside a corpus (it has a `.yidam/`). The scaffolded command `cd`s to the
///    project first, and a harness that starts hooks in the project needs nothing more.
/// 3. `$CLAUDE_PROJECT_DIR`, for a hook started elsewhere.
/// 4. The `cwd` the harness's input reports.
///
/// Not a corpus by every route is `Err`, which the hook reads as silence.
pub(crate) fn hook_root(
    explicit: Option<&Path>,
    input: &serde_json::Value,
    env: &crate::env::Env,
    harness: Harness,
) -> anyhow::Result<std::path::PathBuf> {
    if explicit.is_some() || env.path(&crate::env::ROOT).is_some() {
        return crate::paths::resolve_root_in(explicit, env);
    }
    let dirs = [
        None,
        env.path(&crate::env::CLAUDE_PROJECT_DIR),
        harness.cwd(input),
    ];
    let mut first = None;
    for dir in dirs {
        if dir.is_none() && first.is_some() {
            continue;
        }
        let found = crate::paths::resolve_root_in(dir.as_deref(), env);
        match found {
            Ok(root) if root.join(".yidam").is_dir() => return Ok(root),
            found => {
                first.get_or_insert(found);
            }
        }
    }
    first.unwrap_or_else(|| crate::paths::resolve_root_in(None, env))
}

/// Lines of the delta a stop shows before counting the rest. A `systemMessage` is read in
/// passing; the full delta is `yidam cycle --since-last`.
const STOP_LINES: usize = 5;

/// `yidam hook <event>`. Always `Ok`: see the module's first rule.
pub fn hook(root: Option<&Path>, event: HookEvent) -> anyhow::Result<()> {
    let input = read_input();
    let env = crate::env::Env::process();
    let Ok(root) = hook_root(root, &input, &env, Harness::ClaudeCode) else {
        return Ok(());
    };
    let today = crate::dates::today_days();
    let out = match event {
        HookEvent::SessionStart => session_start(&root, &input, &env, today, session::now_secs()),
        HookEvent::Stop => stop(&root, &input, today),
    };
    if let Some(out) = out {
        println!("{out}");
    }
    Ok(())
}

/// The harness's hook input, or `Null`. Never waits on a terminal: run by hand, there is no
/// input coming.
fn read_input() -> serde_json::Value {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return serde_json::Value::Null;
    }
    let mut text = String::new();
    if stdin.lock().read_to_string(&mut text).is_err() {
        return serde_json::Value::Null;
    }
    serde_json::from_str(&text).unwrap_or(serde_json::Value::Null)
}

/// The round as read now, with the fingerprint taken **before** the read: a file changed
/// mid-read then makes the next stop's fingerprint differ, never match a round that missed it.
///
/// The template clock reads the listing the hooks kept, refreshed at most once a day and then
/// for two seconds at most (#2257): the one network read in a `cycle` is the one part of it
/// whose cost the machine does not decide, and a hook killed at its timeout prints nothing.
fn read_round(root: &Path, today: i64) -> Option<(super::cycle::CycleReport, Round)> {
    crate::paths::require_yidam_repo(root).ok()?;
    let fingerprint = round::fingerprint(root, today);
    let origin = crate::cmd::due::TemplateRead::Kept {
        now_secs: session::now_secs(),
    };
    let report = read_cycle_with(root, false, today, origin).ok()?;
    let mut now = Round::of(root, &report);
    now.fingerprint = fingerprint;
    Some((report, now))
}

/// The brief, the round recorded and the session's ledger opened. `None` outside a corpus.
///
/// The harness's `source` says whether the session goes on: after a `compact` or a `resume`
/// the ledger is kept, so the brief says what the run has spent as well as what it may.
pub(crate) fn session_start(
    root: &Path,
    input: &serde_json::Value,
    env: &crate::env::Env,
    today: i64,
    now_secs: u64,
) -> Option<String> {
    let (mut report, now) = read_round(root, today)?;
    let source = Harness::ClaudeCode.source(input);
    let ledger = session::begin(root, env, now_secs, source);
    match round::load(root, now.branch.as_deref()) {
        Ok(Some(last)) => report.since_last = Some(SinceLast::between(&last, &now)),
        Ok(None) => report.since_last_unread = Some(round::no_record(now.branch.as_deref())),
        Err(why) => report.since_last_unread = Some(why),
    }
    // A record that cannot be written costs the next stop its comparison, not this brief.
    let _ = round::store(root, &now);
    Some(Harness::ClaudeCode.session_start_output(render_brief(
        &report,
        &now,
        BRIEF_BUDGET,
        &ledger.brief_lines(now_secs),
    )))
}

/// What moved this turn, worded for the harness, and the round recorded. `None` when nothing
/// moved, when there was no round to compare with, or when the harness is already continuing.
pub(crate) fn stop(root: &Path, input: &serde_json::Value, today: i64) -> Option<String> {
    let harness = Harness::ClaudeCode;
    if harness.continuing(input) {
        return None;
    }
    stop_message(root, today).map(|m| harness.stop_output(&m))
}

/// The plain text of what moved since the last round, with the round recorded: the logic
/// every harness shares.
fn stop_message(root: &Path, today: i64) -> Option<String> {
    crate::paths::require_yidam_repo(root).ok()?;
    let branch = crate::cmd::propose::write::current_branch(root);
    let last = round::load(root, branch.as_deref()).ok().flatten();
    if let Some(last) = &last {
        if last.fingerprint.is_some() && last.fingerprint == round::fingerprint(root, today) {
            return None;
        }
    }
    // A kill at the scaffolded timeout leaves this marker and nothing else (#2217); `yidam doctor`
    // reads it. Cleared on every path that returns from the read.
    round::mark_started(root, branch.as_deref());
    let read = read_round(root, today);
    if let Some((_, now)) = &read {
        let _ = round::store(root, now);
    }
    round::clear_started(root, branch.as_deref());
    let (report, now) = read?;
    let delta = SinceLast::between(last.as_ref()?, &now);
    let lines = delta.lines();
    if lines.is_empty() {
        return None;
    }
    let mut msg = format!("yidam: since the round at {}", delta.short_head());
    for l in lines.iter().take(STOP_LINES) {
        msg.push_str("\n  ");
        msg.push_str(l);
    }
    if lines.len() > STOP_LINES {
        let _ = write!(
            msg,
            "\n  …and {} more — `yidam cycle --since-last`",
            lines.len() - STOP_LINES
        );
    }
    if !report.blocked.is_empty() {
        let _ = write!(
            msg,
            "\n{} finding(s) would fail a gate — `yidam cycle`",
            report.blocked.len()
        );
    }
    Some(msg)
}

/// `yidam hook`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct HookArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Which hook is firing.
    #[arg(value_enum)]
    event: HookEvent,
}

impl HookArgs {
    /// Run `yidam hook` as these arguments ask.
    pub fn run(self) -> anyhow::Result<()> {
        hook(self.root.as_deref(), self.event)
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{HookArgs, HookEvent};

    #[derive(Parser)]
    struct HookArgsHarness {
        #[command(flatten)]
        args: HookArgs,
    }

    fn hook_args(argv: &[&str]) -> Result<HookArgs, clap::Error> {
        HookArgsHarness::try_parse_from(std::iter::once("hook").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn hook_declares_its_event_and_root() {
        assert_eq!(
            crate::cmd::args::declared::<HookArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                "<EVENT> required [possible: session-start (Claude Code's SessionStart: print \
                 the brief into the session's context) | stop (Claude Code's Stop: record the \
                 round and tell the person what moved)] — Which hook is firing",
            ]
        );
    }

    #[test]
    fn hook_event_reads_here() {
        let a = hook_args(&["session-start"]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert_eq!(a.event, HookEvent::SessionStart);
    }

    #[test]
    fn hook_flags_land_in_their_own_fields() {
        let a = hook_args(&["--root", "there", "stop"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert_eq!(a.event, HookEvent::Stop);
    }

    #[test]
    fn hook_needs_an_event() {
        let e = hook_args(&[]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn hook_refuses_an_event_it_does_not_have() {
        let e = hook_args(&["start"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
