//! What an unattended run of the loop may spend, and what it has spent (#2406).
//!
//! A round has a stopping rule — hand back when only a person's acts are left — and before
//! this it had nothing else. An agent working the loop unattended saw no elapsed time, no cap
//! on rounds and no wall clock, so it could start a round it had no time to verify, or hand
//! back with time it could have spent checking. A model paces work well when it is shown the
//! limits it runs under, and guesses when they are hidden.
//!
//! # Who sets it
//!
//! The runner, before it starts the agent: `YIDAM_BUDGET_ROUNDS` and `YIDAM_BUDGET_MINUTES`,
//! either or both. Unset is uncapped, and the ledger counts anyway, so what a run used can
//! always be said.
//!
//! # The ledger
//!
//! `.yidam/loop/session.ledger`, one per checkout, beside the round records and ignored with
//! them. No branch record can collide with it: those end `.json` or `.started`.
//!
//! - **The session-start hook opens it** on a fresh session, reading the budget once. After a
//!   compaction or a resume it keeps the one it has, because the session it counts goes on.
//! - **`cycle --record` counts a round**, and nothing else does. That is the round's Record
//!   step, so one count is one round; the hooks record on every turn and would count turns.
//! - **A ledger a later yidam wrote is never rewritten** (#3280). The session it counts is told
//!   that its rounds are not counted. A fresh session renames it, says so, and opens its own.
//! - **The budget is told, not enforced.** `cycle` exits as it did, and a hook still never
//!   fails. The skill makes the budget binding, and the runner's own timeout stays the hard
//!   limit behind it.

use anyhow::{Context as _, Result};
use std::path::{Path, PathBuf};

use super::round::{ignore_loop_dir, LOOP_DIR};
use crate::env::{Env, BUDGET_MINUTES, BUDGET_ROUNDS};
use crate::newer::PinAt;
use crate::record_format::{self, Answer};

/// The ledger's file name inside [`LOOP_DIR`].
pub const LEDGER: &str = "session.ledger";

/// The ledger's own format.
const FORMAT: u32 = 1;

/// What a run may spend. `None` is uncapped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Budget {
    pub rounds: Option<u32>,
    pub minutes: Option<u32>,
}

impl Budget {
    /// The budget the environment sets, and a sentence for each variable that did not parse.
    /// A variable that does not parse is read as unset: the hook that reads it never fails.
    pub fn from_env(env: &Env) -> (Self, Vec<String>) {
        let mut unread = Vec::new();
        let mut read = |var: &crate::env::Var| {
            env.count(var).unwrap_or_else(|e| {
                unread.push(format!("{e:#} — read as no cap"));
                None
            })
        };
        let rounds = read(&BUDGET_ROUNDS);
        let minutes = read(&BUDGET_MINUTES);
        (Self { rounds, minutes }, unread)
    }

    fn is_set(self) -> bool {
        self.rounds.is_some() || self.minutes.is_some()
    }
}

/// One session's spend.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ledger {
    pub format: u32,
    /// Unix seconds when the session opened.
    pub started_at: u64,
    /// Rounds recorded by `cycle --record` since.
    pub rounds: u32,
    pub budget: Budget,
    /// The budget variables that did not parse when the ledger opened, each as a sentence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
}

impl Ledger {
    /// A ledger opened at `now`, with no rounds and the environment's budget.
    pub fn open(env: &Env, now: u64) -> Self {
        let (budget, unread) = Budget::from_env(env);
        Self {
            format: FORMAT,
            started_at: now,
            rounds: 0,
            budget,
            unread,
        }
    }

    /// Whole minutes since the session opened.
    pub fn minutes(&self, now: u64) -> u64 {
        now.saturating_sub(self.started_at) / 60
    }

    /// Whether either cap has been reached.
    pub fn spent(&self, now: u64) -> bool {
        self.budget.rounds.is_some_and(|cap| self.rounds >= cap)
            || self
                .budget
                .minutes
                .is_some_and(|cap| self.minutes(now) >= u64::from(cap))
    }

    /// The lines the session brief carries: what the run may spend, and, after a compaction,
    /// what it has spent so far.
    pub fn brief_lines(&self, now: u64) -> Vec<String> {
        let mut out = Vec::new();
        let caps = caps(self.budget);
        if caps.is_empty() {
            out.push(
                "budget: none set — rounds and time are uncapped; say what you used when you \
                 hand back"
                    .to_string(),
            );
        } else {
            out.push(format!(
                "budget: {} — finish inside it, and say what you used",
                caps.join(" and ")
            ));
        }
        for why in &self.unread {
            out.push(format!("  {why}"));
        }
        let minutes = self.minutes(now);
        if self.rounds > 0 || minutes > 0 {
            out.push(format!(
                "  used so far: {} round(s), {minutes} minute(s){}",
                self.rounds,
                if self.spent(now) {
                    " — the budget is spent; hand back"
                } else {
                    ""
                }
            ));
        }
        out
    }

    /// The line `cycle --record` closes with: this round's number, the time spent, and each
    /// against its cap where there is one.
    pub fn round_line(&self, now: u64) -> String {
        let minutes = self.minutes(now);
        let rounds = match self.budget.rounds {
            Some(cap) => format!("round {} of {cap}", self.rounds),
            None => format!("round {}", self.rounds),
        };
        let time = match self.budget.minutes {
            Some(cap) => format!("{minutes} of {cap} minute(s)"),
            None => format!("{minutes} minute(s)"),
        };
        if !self.budget.is_set() {
            format!("session: {rounds} · {time} (no budget set)")
        } else if self.spent(now) {
            format!("session: budget spent at {rounds} · {time} — hand back")
        } else {
            format!("session: {rounds} · {time}")
        }
    }
}

/// What a checkout's session is to this binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    Open(Ledger),
    /// A later yidam keeps the ledger, as this sentence says. Neither the budget nor the spend
    /// can be told, and nothing is counted.
    Newer(String),
}

impl Session {
    /// [`Ledger::brief_lines`], or that the budget is not known.
    pub fn brief_lines(&self, now: u64) -> Vec<String> {
        match self {
            Self::Open(ledger) => ledger.brief_lines(now),
            Self::Newer(why) => vec![format!("budget: not known — {why}")],
        }
    }

    /// [`Ledger::round_line`], or that the round was not counted.
    pub fn round_line(&self, now: u64) -> String {
        match self {
            Self::Open(ledger) => ledger.round_line(now),
            Self::Newer(why) => format!("session: this round was not counted — {why}"),
        }
    }
}

/// Each cap, in words.
fn caps(budget: Budget) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(n) = budget.rounds {
        out.push(format!("{n} round(s)"));
    }
    if let Some(n) = budget.minutes {
        out.push(format!("{n} minute(s)"));
    }
    out
}

/// The ledger file, absolute.
pub fn path(root: &Path) -> PathBuf {
    root.join(LOOP_DIR).join(LEDGER)
}

/// The session, or `None` when there is no ledger or it is damaged. The next open replaces a
/// damaged one.
pub fn load(root: &Path) -> Option<Session> {
    match read(root)? {
        Answer::Current(ledger) => Some(Session::Open(ledger)),
        Answer::Newer(newer) => {
            let pin = PinAt::Disk(root.to_path_buf());
            let why = crate::newer::explain(newer.into(), &pin);
            Some(Session::Newer(format!("{why:#}")))
        }
        Answer::Older(_) | Answer::Unreadable(_) => None,
    }
}

fn read(root: &Path) -> Option<Answer<Ledger>> {
    let text = std::fs::read(path(root)).ok()?;
    let file = format!("{LOOP_DIR}/{LEDGER}");
    Some(record_format::json(&file, &text, FORMAT))
}

/// Rename a ledger a later yidam wrote, and say where it went. `Ok(None)` where there is none.
fn set_aside(root: &Path) -> std::io::Result<Option<String>> {
    let Some(Answer::Newer(newer)) = read(root) else {
        return Ok(None);
    };
    let name = format!("{LEDGER}.format-{}", newer.found);
    std::fs::rename(path(root), root.join(LOOP_DIR).join(&name))?;
    Ok(Some(format!(
        "the last session's ledger is in format {}, and this yidam reads format {}: it was kept \
         as {LOOP_DIR}/{name}",
        newer.found, newer.reads
    )))
}

/// Write `ledger`, through a temporary file and a rename.
pub fn store(root: &Path, ledger: &Ledger) -> Result<()> {
    let dir = root.join(LOOP_DIR);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {LOOP_DIR}"))?;
    ignore_loop_dir(root)?;
    let p = path(root);
    let tmp = p.with_extension(format!("ledger.{}.tmp", std::process::id()));
    let mut text = serde_json::to_string_pretty(ledger)?;
    text.push('\n');
    std::fs::write(&tmp, text).with_context(|| format!("writing {LOOP_DIR}/{LEDGER}"))?;
    std::fs::rename(&tmp, &p).with_context(|| format!("writing {LOOP_DIR}/{LEDGER}"))?;
    Ok(())
}

/// The ledger a session starts with. `source` is Claude Code's SessionStart `source`: after a
/// `resume` or a `compact` the session goes on and so does its ledger; anything else, a run by
/// hand included, opens a fresh one. Best effort: a ledger that cannot be written is still
/// returned, and still told.
///
/// A ledger a later yidam wrote is renamed first. Where it cannot be, it stays, and this session
/// is not counted.
pub fn begin(root: &Path, env: &Env, now: u64, source: Option<&str>) -> Session {
    if matches!(source, Some("resume" | "compact")) {
        if let Some(kept) = load(root) {
            return kept;
        }
    }
    let Ok(aside) = set_aside(root) else {
        return load(root).unwrap_or_else(|| Session::Open(Ledger::open(env, now)));
    };
    let mut ledger = Ledger::open(env, now);
    let _ = store(root, &ledger);
    // Told once, so not stored.
    ledger.unread.extend(aside);
    Session::Open(ledger)
}

/// Count one round, opening a ledger first when no session-start did.
pub fn count_round(root: &Path, env: &Env, now: u64) -> Result<Session> {
    let mut ledger = match load(root) {
        Some(Session::Open(ledger)) => ledger,
        Some(newer @ Session::Newer(_)) => return Ok(newer),
        None => Ledger::open(env, now),
    };
    ledger.rounds = ledger.rounds.saturating_add(1);
    store(root, &ledger)?;
    Ok(Session::Open(ledger))
}

/// Unix seconds now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests;
