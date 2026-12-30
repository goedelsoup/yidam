//! `yidam hook`: the loop's two session hooks, for Claude Code (#1444) and Antigravity (#2231).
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
//! `None` is silence. Where a harness wants an answer even then, [`Harness::silence`] is it.
//!
//! The Stop hook does not continue the conversation — no `decision: "block"`, no exit 2 —
//! and it returns at once when Claude Code reports `stop_hook_active`: what moved is told to
//! the person, and it is the next session's brief that tells the agent.
//!
//! # Antigravity gets the delta at the next session start
//!
//! Its `Stop` accepts `decision` and `reason` and nothing else, and shows `reason` only with
//! `decision: "continue"`, which makes the model take another turn. So `stop` tells an
//! Antigravity session nothing, and leaves the round record alone: the next `session-start`
//! then reports everything that moved since the last one. Recording there would lose it.
//!
//! # Three more, around one tool call
//!
//! `vendor-guard`, `commit-subject` and `lint-edit` (#2555) answer a harness's `PreToolUse` and
//! `PostToolUse`. They share the harness formats here and nothing of the round. See [`tools`].
//!
//! # A slow read costs one part of a round
//!
//! A hook past its scaffolded timeout is killed, and the turn waits for all of it. So both hooks
//! stop reading at [`limit::READ_SECS`], record the round with what they have, and say which
//! part they did not read (#2724). Such a round keeps its fingerprint like any other: the next
//! stop is silent until something moves, and does not spend the same time on the same tree again.
//!
//! # Cheap when nothing moved
//!
//! Stop fires after every turn, and a `cycle` read cost 0.6 s to 5.6 s on the corpora
//! measured. The round records [`round::fingerprint`]; a stop whose fingerprint matches the
//! last record's has nothing to report and reads nothing else.

use std::fmt::Write as _;
use std::io::{IsTerminal as _, Read as _};
use std::path::{Path, PathBuf};

use super::cycle::limit::{self, Limit};
use super::cycle::round::{self, Round, SinceLast};
use super::cycle::session;
use super::cycle::{render_brief, CycleReport, BRIEF_BUDGET};

mod shell;
mod tools;

/// Which hook is firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum HookEvent {
    /// The harness's SessionStart: put the brief into the session's context.
    SessionStart,
    /// The harness's Stop: record the round and tell the person what moved.
    Stop,
    /// Before a file is written: refuse a path under `.yidam/.vendor/`.
    VendorGuard,
    /// Before a shell command runs: refuse a `git commit` subject outside the vocabulary.
    CommitSubject,
    /// After a file is edited: tell the agent what lint finds in it.
    LintEdit,
}

/// The harness a hook speaks to: how its input is read and how an answer is worded for it.
///
/// The round logic — what a brief says, what moved — is [`session_start`] and
/// [`stop_message`], and knows no harness. Everything a harness decides lives here (#2231).
///
/// Antigravity's format is its native `hooks.json` one, read from
/// <https://antigravity.google/docs/hooks.md> on 2026-12-22 and checked against the hooks guide
/// bundled with Antigravity 2.42.0. It parses a hook's stdout strictly: one key it does not
/// know and the whole answer is dropped.
///
/// Gemini CLI documents hooks of its own, but its reference gives no example output to pin a
/// format against and says the CLI was replaced in June 2026, so no format is written from it.
/// The loop itself is every agent's contract, hook or not (#2228).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Harness {
    ClaudeCode,
    Antigravity,
}

impl Harness {
    /// The harness that was named, else the one `input` is recognised as, else Claude Code.
    ///
    /// The flag decides, because input can be missing or malformed and the answer still has to
    /// be in the harness's format. Without it, Antigravity's camelCase `hookEventName` or
    /// `conversationId` gives it away; Claude Code sends neither (`hook_event_name`,
    /// `session_id`). Claude Code is the default because the command every scaffolded
    /// repository already runs names no harness.
    fn choose(named: Option<Self>, input: &serde_json::Value) -> Self {
        let antigravity = ["hookEventName", "conversationId"]
            .iter()
            .any(|key| input.get(key).is_some());
        match named {
            Some(harness) => harness,
            None if antigravity => Self::Antigravity,
            None => Self::ClaudeCode,
        }
    }

    /// What a SessionStart hook prints for `brief`. Claude Code adds its stdout to the context;
    /// Antigravity adds the steps a JSON object names.
    fn session_start_output(self, brief: String) -> String {
        match self {
            Self::ClaudeCode => brief,
            Self::Antigravity => serde_json::json!({
                "injectSteps": [{ "systemMessage": { "systemMessage": brief } }]
            })
            .to_string(),
        }
    }

    /// What a Stop hook prints for `message`, told to the person. `None` where the harness has
    /// no way to tell them without another model turn.
    fn stop_output(self, message: &str) -> Option<String> {
        match self {
            Self::ClaudeCode => Some(serde_json::json!({ "systemMessage": message }).to_string()),
            Self::Antigravity => None,
        }
    }

    /// What a hook with nothing to say prints. Antigravity asks for a JSON object from every
    /// hook, and an empty one injects nothing and lets a stop through.
    fn silence(self) -> Option<String> {
        match self {
            Self::ClaudeCode => None,
            Self::Antigravity => Some("{}".to_string()),
        }
    }

    /// Whether a stop is to be left alone, the round record included: the harness is already
    /// continuing after an earlier stop hook, or it is one [`Self::stop_output`] cannot reach.
    fn skips_stop(self, input: &serde_json::Value) -> bool {
        match self {
            Self::ClaudeCode => {
                input
                    .get("stop_hook_active")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
            }
            Self::Antigravity => true,
        }
    }

    /// Why the session began: `startup`, `resume`, `clear` or `compact`. Antigravity does not
    /// say; it documents SessionStart as firing once, for a new conversation.
    fn source(self, input: &serde_json::Value) -> Option<&str> {
        match self {
            Self::ClaudeCode => input.get("source").and_then(serde_json::Value::as_str),
            Self::Antigravity => None,
        }
    }

    /// Where to look for the corpus, best first. `None` is the process's working directory.
    ///
    /// Claude Code's scaffolded command `cd`s to the project, so the working directory leads,
    /// then `$CLAUDE_PROJECT_DIR`, then the `cwd` the input reports. Antigravity runs a hook
    /// in the directory of its `hooks.json`, which for a plugin is nowhere near the project, so
    /// the input leads: `cwd` (empty with no workspace, and absent before CLI 1.5.4), then each
    /// of `workspacePaths`. The working directory is last, and serves `.agents/hooks.json`.
    fn places(self, input: &serde_json::Value, env: &crate::env::Env) -> Vec<Option<PathBuf>> {
        let path = |v: &serde_json::Value| {
            v.as_str()
                .filter(|p| !p.is_empty())
                .map(|p| Some(PathBuf::from(p)))
        };
        let cwd = input.get("cwd").and_then(path);
        match self {
            Self::ClaudeCode => {
                let project = env.path(&crate::env::CLAUDE_PROJECT_DIR).map(Some);
                std::iter::once(None).chain(project).chain(cwd).collect()
            }
            Self::Antigravity => {
                let workspaces = input
                    .get("workspacePaths")
                    .and_then(serde_json::Value::as_array);
                cwd.into_iter()
                    .chain(workspaces.into_iter().flatten().filter_map(path))
                    .chain([None])
                    .collect()
            }
        }
    }
}

/// The corpus root a hook runs for (#2231): `--root`, then `YIDAM_ROOT`, which are what the
/// person said, then the first of [`Harness::places`] that is inside a corpus.
///
/// Not a corpus by every route is the working directory's own answer, or `Err`; the hook reads
/// both as silence.
pub(crate) fn hook_root(
    explicit: Option<&Path>,
    input: &serde_json::Value,
    env: &crate::env::Env,
    harness: Harness,
) -> anyhow::Result<PathBuf> {
    let here = || crate::paths::resolve_root_in(explicit, env);
    if explicit.is_some() || env.path(&crate::env::ROOT).is_some() {
        return here();
    }
    harness
        .places(input, env)
        .into_iter()
        .find_map(|place| match place {
            Some(dir) => corpus_holding(&dir),
            None => here().ok().filter(|root| root.join(".yidam").is_dir()),
        })
        .map_or_else(here, Ok)
}

/// The nearest corpus at or above `dir`, looking no higher than the git repository `dir` is in.
///
/// Nobody named `dir` as a corpus, so this is not `--root`'s walk: a repository that is not a
/// corpus, checked out inside one, is not that corpus's session.
fn corpus_holding(dir: &Path) -> Option<PathBuf> {
    let dir = crate::corpus::normalize(&std::path::absolute(dir).ok()?);
    dir.ancestors()
        .find(|d| d.join(".yidam").is_dir() || d.join(".git").exists())
        .filter(|d| d.join(".yidam").is_dir())
        .map(Path::to_path_buf)
}

/// Whether the repository's own hook will hand this conversation its brief (#2782): its
/// `.agents/hooks.json` runs `yidam hook session-start`, at or above a directory the event names
/// and no higher than that directory's git repository.
///
/// Every such place is asked, not only the one the corpus is found from: the repository's hook is
/// handed this same input, so wherever it is wired it reaches the same corpus. The working
/// directory, which for a plugin is its own folder, is asked only when the event names none. An
/// entry switched off with `"enabled": false` still counts.
fn repository_runs_it(input: &serde_json::Value, env: &crate::env::Env, harness: Harness) -> bool {
    let mut places = harness.places(input, env);
    if places.iter().any(Option::is_some) {
        places.retain(Option::is_some);
    }
    places.into_iter().any(|place| {
        let Ok(dir) = std::path::absolute(place.unwrap_or_else(|| ".".into())) else {
            return false;
        };
        for d in dir.ancestors() {
            if std::fs::read_to_string(d.join(super::migrate_scaffold::ANTIGRAVITY_HOOKS))
                .is_ok_and(|text| super::migrate_scaffold::antigravity_has_hook(&text))
            {
                return true;
            }
            if d.join(".git").exists() {
                break;
            }
        }
        false
    })
}

/// Whether the only corpus left for a plugin's hook is the one around its own folder: the event
/// names directories, none of them is in a corpus, and nobody named a root.
///
/// [`hook_root`] would fall back to the working directory there, which the repository's own hook
/// needs: it runs at the repository's top, above a conversation in a nested checkout.
fn names_no_corpus(
    explicit: Option<&Path>,
    input: &serde_json::Value,
    env: &crate::env::Env,
    harness: Harness,
) -> bool {
    if explicit.is_some() || env.path(&crate::env::ROOT).is_some() {
        return false;
    }
    let named: Vec<PathBuf> = harness.places(input, env).into_iter().flatten().collect();
    !named.is_empty() && named.iter().all(|dir| corpus_holding(dir).is_none())
}

/// Lines of the delta a stop shows before counting the rest. A `systemMessage` is read in
/// passing; the full delta is `yidam cycle --since-last`.
const STOP_LINES: usize = 5;

/// `yidam hook <event>`. Always `Ok`: see the module's first rule.
pub(crate) fn hook(
    root: Option<&Path>,
    event: HookEvent,
    named: Option<Harness>,
    unless_wired: bool,
) -> anyhow::Result<()> {
    // Counted from here, because the harness has been counting since before it.
    let limit = Limit::hook();
    let input = read_input();
    let env = crate::env::Env::process();
    let harness = Harness::choose(named, &input);
    let mut read = None;
    let mut session =
        |event: &dyn Fn(&Path, &serde_json::Value, &crate::env::Env) -> Option<String>| {
            let root = read.insert(hook_root(root, &input, &env, harness).ok()?);
            event(root, &input, &env)
        };
    let out = match event {
        HookEvent::SessionStart
            if unless_wired
                && (repository_runs_it(&input, &env, harness)
                    || names_no_corpus(root, &input, &env, harness)) =>
        {
            None
        }
        HookEvent::SessionStart => session(&|root, input, env| {
            let today = crate::dates::today_days();
            session_start(
                root,
                harness,
                input,
                env,
                today,
                super::cycle::session::now_secs(),
                &limit,
            )
        }),
        HookEvent::Stop => session(&|root, input, _| {
            stop(root, harness, input, crate::dates::today_days(), &limit)
        }),
        HookEvent::VendorGuard => tools::vendor_guard(harness, &input),
        HookEvent::CommitSubject => tools::commit_subject(harness, &input),
        HookEvent::LintEdit => tools::lint_edit(harness, &input),
    };
    if let Some(out) = out.or_else(|| harness.silence()) {
        println!("{out}");
    }
    if let Some(root) = read {
        limit::clear_scratch(&root);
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

/// The round as read now, as much of it as `limit` allows.
///
/// `fingerprint` is the caller's, taken **before** the read: a file changed mid-read then makes
/// the next stop's fingerprint differ, never match a round that missed it.
///
/// The template clock reads the listing the hooks kept, refreshed at most once a day and then
/// for two seconds at most (#2257): the one network read in a `cycle` is the one part of it
/// whose cost the machine does not decide, and a hook killed at its timeout prints nothing.
fn read_round(
    root: &Path,
    today: i64,
    fingerprint: Option<String>,
    limit: &Limit,
) -> Option<(CycleReport, Round)> {
    let origin = crate::cmd::due::TemplateRead::Kept {
        now_secs: session::now_secs(),
    };
    let report = limit::read_within(root, today, origin, limit)?;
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
    harness: Harness,
    input: &serde_json::Value,
    env: &crate::env::Env,
    today: i64,
    now_secs: u64,
    limit: &Limit,
) -> Option<String> {
    crate::paths::require_yidam_repo(root).ok()?;
    let fingerprint = round::fingerprint(root, today);
    let (mut report, mut now) = read_round(root, today, fingerprint, limit)?;
    let source = harness.source(input);
    let ledger = session::begin(root, env, now_secs, source);
    let last = round::load(root, now.branch.as_deref());
    now.carry(last.as_ref().ok().and_then(Option::as_ref));
    report.compare(last, &now);
    // A record that cannot be written costs the next stop its comparison, not this brief.
    let _ = round::store(root, &now);
    Some(harness.session_start_output(render_brief(
        &report,
        &now,
        BRIEF_BUDGET,
        &ledger.brief_lines(now_secs),
    )))
}

/// What moved this turn and what was not read, worded for the harness, and the round recorded.
/// `None` when nothing moved or there was no round to compare with, and all of it was read; and
/// when the harness skips this stop.
pub(crate) fn stop(
    root: &Path,
    harness: Harness,
    input: &serde_json::Value,
    today: i64,
    limit: &Limit,
) -> Option<String> {
    if harness.skips_stop(input) {
        return None;
    }
    stop_message(root, today, limit).and_then(|m| harness.stop_output(&m))
}

/// The plain text of what moved since the last round, with the round recorded: the logic
/// every harness shares.
fn stop_message(root: &Path, today: i64, limit: &Limit) -> Option<String> {
    crate::paths::require_yidam_repo(root).ok()?;
    let branch = crate::cmd::propose::write::current_branch(root);
    let last = round::load(root, branch.as_deref()).ok().flatten();
    let fingerprint = round::fingerprint(root, today);
    if last
        .as_ref()
        .is_some_and(|last| last.fingerprint.is_some() && last.fingerprint == fingerprint)
    {
        return None;
    }
    // A kill at the scaffolded timeout leaves this marker and nothing else (#2217); `yidam doctor`
    // reads it. Cleared on every path that returns from the read.
    round::mark_started(root, branch.as_deref());
    let mut read = read_round(root, today, fingerprint, limit);
    if let Some((_, now)) = &mut read {
        now.carry(last.as_ref());
        let _ = round::store(root, now);
    }
    round::clear_started(root, branch.as_deref());
    let (report, now) = read?;
    let moved = last
        .and_then(|last| SinceLast::of(&last, &now).ok())
        .and_then(|delta| moved_message(&delta, &report));
    let unread = (!now.unread.is_empty()).then(|| round::not_read(&now.unread));
    match (moved, unread) {
        (Some(moved), Some(unread)) => Some(format!("{moved}\n{unread}")),
        (None, Some(unread)) => Some(format!("yidam: {unread}")),
        (moved, None) => moved,
    }
}

/// The delta as a stop words it. `None` when nothing moved.
fn moved_message(delta: &SinceLast, report: &CycleReport) -> Option<String> {
    let lines = delta.lines();
    if lines.is_empty() {
        return None;
    }
    let mut msg = format!("yidam: since the round at {}", delta.since());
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
    /// The agent harness running the hook; read from the hook's input when not given.
    #[arg(long, value_enum)]
    harness: Option<Harness>,
    /// For a plugin's `session-start`: say nothing where the repository's `.agents/hooks.json`
    /// already runs it.
    #[arg(long)]
    unless_wired: bool,
}

impl HookArgs {
    /// Run `yidam hook` as these arguments ask.
    pub fn run(self) -> anyhow::Result<()> {
        hook(
            self.root.as_deref(),
            self.event,
            self.harness,
            self.unless_wired,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{Harness, HookArgs, HookEvent};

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
    fn hook_declares_its_event_root_and_harness() {
        assert_eq!(
            crate::cmd::args::declared::<HookArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                "<EVENT> required [possible: session-start (The harness's SessionStart: put \
                 the brief into the session's context) | stop (The harness's Stop: record the \
                 round and tell the person what moved) | vendor-guard (Before a file is written: \
                 refuse a path under `.yidam/.vendor/`) | commit-subject (Before a shell command \
                 runs: refuse a `git commit` subject outside the vocabulary) | lint-edit (After \
                 a file is edited: tell the agent what lint finds in it)] — Which hook is firing",
                "--harness <HARNESS> [possible: claude-code | antigravity] — The agent harness \
                 running the hook; read from the hook's input when not given",
                "--unless-wired [default: false] — For a plugin's `session-start`: say nothing where the \
                 repository's `.agents/hooks.json` already runs it",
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
        assert_eq!(a.harness, None);
        let a = hook_args(&["stop", "--harness", "antigravity"]).unwrap();
        assert_eq!(a.harness, Some(Harness::Antigravity));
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
