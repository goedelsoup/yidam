//! The time a hook gives itself to read a round (#2724).
//!
//! The scaffold gives each hook [`HOOK_TIMEOUT_SECS`], and a hook that runs past it is killed:
//! the turn is held for all of it, nothing is printed and the round is lost. Nothing the hook
//! reads has a cost it can know beforehand, so it stops waiting first. What it has by then is the
//! round, and the halves it does not have are recorded as not read.
//!
//! # The read is left behind, not stopped
//!
//! The halves are read on a thread of their own. A half can be one long `git log`, so a check
//! between two halves would come too late. When the time runs out the hook stops listening,
//! writes what it heard, and exits, which ends the thread. A `git` the thread had started ends
//! when it next writes to a pipe nobody holds.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::round::{Half, Unread};
use super::{read_halves, CycleReport, Halves};
use crate::cmd::due::TemplateRead;
use crate::cmd::migrate_scaffold::HOOK_TIMEOUT_SECS;

/// How long a hook reads: two thirds of the timeout it is scaffolded with.
///
/// The rest is for what the limit does not cover. That is the shell and this process starting,
/// a few `git` calls that name the round, and writing it down, on a machine that is by then
/// known to be slow. It is also how long a person waits at the end of a turn.
pub(crate) const READ_SECS: u64 = HOOK_TIMEOUT_SECS * 2 / 3;

/// How much time is left to read in.
pub(crate) struct Limit {
    secs: u64,
    /// Told the half being read, so a test can run the time out at one of them without waiting.
    left: Box<dyn Fn(Option<Half>) -> Duration>,
}

impl Limit {
    /// A hook's limit, counted from now.
    pub(crate) fn hook() -> Self {
        Self::of(Duration::from_secs(READ_SECS))
    }

    /// `time`, counted from now.
    pub(crate) fn of(time: Duration) -> Self {
        let began = Instant::now();
        Self {
            secs: time.as_secs(),
            left: Box::new(move |_| time.saturating_sub(began.elapsed())),
        }
    }

    /// A clock that stands still until `half` begins to be read, and has then run out.
    #[cfg(test)]
    pub(crate) fn out_at(half: Half) -> Self {
        Self {
            secs: READ_SECS,
            left: Box::new(move |reading| {
                if reading == Some(half) {
                    Duration::ZERO
                } else {
                    Duration::from_secs(3600)
                }
            }),
        }
    }
}

/// Whether this process has left a read behind.
static LEFT_BEHIND: AtomicBool = AtomicBool::new(false);

/// The report, over as much as could be read within `limit`. The halves that could not are named
/// in [`CycleReport::unread`]. `None` where `yidam cycle` would have been an error.
pub(crate) fn read_within(
    root: &Path,
    today: i64,
    origin: TemplateRead,
    limit: &Limit,
) -> Option<CycleReport> {
    let (say, heard) = mpsc::channel();
    let at = root.to_path_buf();
    let reader = std::thread::Builder::new()
        .name("hook-read".to_string())
        // The main thread's size on the systems this ships for. A spawned one gets a quarter.
        .stack_size(8 << 20)
        .spawn(move || {
            read_halves(&at, today, origin, &mut |read| {
                // Nobody is listening once the time is out, and the process is on its way out.
                let _ = say.send(read);
            })
        })
        .ok()?;

    let mut halves = Halves::default();
    loop {
        let left = (limit.left)(halves.reading);
        if left.is_zero() {
            LEFT_BEHIND.store(true, Ordering::Relaxed);
            break;
        }
        match heard.recv_timeout(left) {
            Ok(read) => halves.take(read),
            Err(RecvTimeoutError::Timeout) => {}
            // The thread is done, with every half or with an error.
            Err(RecvTimeoutError::Disconnected) => {
                reader.join().ok()?.ok()?;
                break;
            }
        }
    }
    let unread = halves
        .unread()
        .into_iter()
        .map(|half| Unread {
            half,
            why: if halves.reading == Some(half) {
                format!("still being read after {} s", limit.secs)
            } else {
                format!("not started after {} s", limit.secs)
            },
            last_read: None,
        })
        .collect();
    let mut report = halves.report(root, false);
    report.unread.extend::<Vec<_>>(unread);
    Some(report)
}

/// Remove the scratch files of a read this process left behind. The thread that made them never
/// gets to: one plan checks the whole catalog out, and a copy of it per slow turn adds up.
///
/// Only for a process about to exit, once its answer is out.
pub(crate) fn clear_scratch(root: &Path) {
    if LEFT_BEHIND.load(Ordering::Relaxed) {
        crate::cmd::run::exec::clear_own_scratch(root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::migrate_scaffold::{antigravity_scaffold, codex_scaffold, settings_scaffold};

    /// Every `"timeout"` in a scaffolded hooks file, at any depth.
    fn timeouts(value: &serde_json::Value, out: &mut Vec<u64>) {
        match value {
            serde_json::Value::Object(map) => {
                out.extend(map.get("timeout").and_then(serde_json::Value::as_u64));
                map.values().for_each(|v| timeouts(v, out));
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| timeouts(v, out)),
            _ => {}
        }
    }

    /// The limit is two thirds of every timeout a hook is scaffolded with, read from the files
    /// themselves. A timeout changed in one of them, or a limit changed here, fails.
    #[test]
    fn the_limit_is_two_thirds_of_every_scaffolded_timeout() {
        for (file, text) in [
            (".claude/settings.json", settings_scaffold()),
            (".codex/hooks.json", codex_scaffold()),
            (".agents/hooks.json", antigravity_scaffold()),
        ] {
            let mut found = Vec::new();
            timeouts(&serde_json::from_str(&text).unwrap(), &mut found);
            assert!(!found.is_empty(), "{file} gives its hooks no timeout");
            for timeout in found {
                assert_eq!(READ_SECS * 3, timeout * 2, "{file}: {timeout} s");
            }
        }
    }
}
