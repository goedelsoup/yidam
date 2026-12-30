//! Ending a child together with every process it started (#2646).
//!
//! `Child::kill` ends one process. `git ls-remote` over https is three: git, `git remote-http`
//! and `git-remote-http`, and the last one reads the network. Killing the first leaves the
//! last reading for as long as the origin keeps sending.
//!
//! # Why not a process group
//!
//! A group of its own is the usual answer, and it costs a person at a terminal two things that
//! work today. Ctrl-C and a hangup reach the terminal's foreground group only, so `yidam` would
//! die and leave git running. And a program outside that group is stopped when it reads the
//! terminal, so an ssh wrapper that asks for a passphrase could not hear the answer. So the
//! child stays in the caller's group, and is ended by walking the process table instead.
//!
//! # What it does not reach
//!
//! A process whose parent has already exited belongs to init, and nothing in the table ties it
//! to the child. A daemon is one, such as the master that ssh's `ControlPersist` leaves behind.
//!
//! # A step does get a group of its own (#2698)
//!
//! [`own_group`] and [`end_group`] are the other answer, for a capability's process. Neither
//! cost above falls on it. A step is handed no terminal to read: its stdin is the null device and
//! its output is a pipe. And [`Watch`] gives back what Ctrl-C lost, by ending the group when this
//! process dies. A group is what reaches a process whose parent has exited, which a step that
//! starts a job in the background and returns leaves behind, holding the step's output open.
//!
//! What a group does not reach is a process that left it, with `setsid` or a group of its own.

use std::process::Child;

/// Start `command`'s process in a process group of its own, so [`end_group`] can end it with
/// everything it started.
#[cfg(unix)]
pub(crate) fn own_group(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Nothing: Windows has no process group to signal. See [`end_group`].
#[cfg(not(unix))]
pub(crate) fn own_group(_command: &mut std::process::Command) {}

/// End every process in the group `child` leads, and reap `child`.
///
/// `child` must have been started by a command [`own_group`] prepared. The group outlives its
/// leader, so this reaches a process `child` started even after `child` itself has exited.
#[cfg(unix)]
pub(crate) fn end_group(child: &mut Child) {
    signal_group("KILL", child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// End `child`, and **only** `child`: the narrower promise [`end`] makes on Windows, for the
/// same reason. What `child` started runs on, and may hold its output open.
#[cfg(not(unix))]
pub(crate) fn end_group(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Send `name` to every process in `group`, through the shell's own `kill` as [`signal`] does.
#[cfg(unix)]
fn signal_group(name: &str, group: u32) {
    use std::process::{Command, Stdio};
    let _ = Command::new("sh")
        .args(["-c", r#"kill -s "$1" -- "-$2""#, "sh", name])
        .arg(group.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Ends a child's group if this process dies before it lets go (#2698).
///
/// A child in a group of its own is not in the terminal's foreground group, so Ctrl-C and a
/// hangup end this process and leave the child running. This is a second process in the child's
/// group, holding the read end of a pipe whose write end is here. Told to let go, it exits. If
/// the pipe closes with nothing said, this process is gone: it asks the group to stop, waits two
/// seconds, and kills it.
///
/// Where it cannot be started (no `sh`, or the child has already been reaped) there is no watch,
/// and the child is as Ctrl-C leaves it.
pub(crate) struct Watch(#[cfg_attr(not(unix), allow(dead_code))] Option<Child>);

impl Watch {
    /// Watch the group `child` leads. `child` must come from a command [`own_group`] prepared.
    #[cfg(unix)]
    pub(crate) fn over(child: &Child) -> Self {
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        let Ok(group) = i32::try_from(child.id()) else {
            return Self(None);
        };
        Self(
            Command::new("sh")
                .args(["-c", WATCH, "sh"])
                .arg(group.to_string())
                .process_group(group)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        )
    }

    /// Nothing is watched on Windows, where Ctrl-C reaches every process on the console.
    #[cfg(not(unix))]
    pub(crate) fn over(_child: &Child) -> Self {
        Self(None)
    }
}

/// The watcher: let go on a line, and end the group on a pipe that closed without one. It
/// ignores the `TERM` it sends, which reaches it as a member of the group.
#[cfg(unix)]
const WATCH: &str = r#"trap '' TERM; if read -r _; then exit 0; fi; kill -s TERM -- "-$1"; sleep 2; kill -s KILL -- "-$1""#;

impl Drop for Watch {
    /// Let go: the child is finished with, by its own exit or by [`end_group`].
    fn drop(&mut self) {
        if let Some(mut watcher) = self.0.take() {
            if let Some(mut stdin) = watcher.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(b"done\n");
            }
            let _ = watcher.wait();
        }
    }
}

/// End `child` and every process below it, and reap `child`.
///
/// Each process is stopped before any is killed. A stopped process cannot start another, so once
/// a reading of the table finds nobody new, the list is whole. Where the table cannot be read,
/// `child` alone is ended.
#[cfg(unix)]
pub(crate) fn end(child: &mut Child) {
    let root = child.id();
    let mut found = vec![root];
    signal("STOP", &found);
    // Read again until nobody is new: a process can start another between a reading and its stop.
    for _ in 0..ROUNDS {
        let Some(table) = table() else { break };
        let new: Vec<u32> = below(root, &table)
            .into_iter()
            .filter(|pid| !found.contains(pid))
            .collect();
        if new.is_empty() {
            break;
        }
        signal("STOP", &new);
        found.extend(new);
    }
    signal("KILL", &found);
    let _ = child.kill();
    let _ = child.wait();
}

/// End `child`, and **only** `child`: whatever it started runs on until it finishes by itself.
///
/// Windows has no parent to walk up to once a process exits, and its answer is a job object the
/// child is started in. The Windows release (#1673) ships with this: a timeout there can leave a
/// `git` transport helper running until its own connection ends.
#[cfg(not(unix))]
pub(crate) fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// How many times the table is read before what was found is killed.
#[cfg(unix)]
const ROUNDS: usize = 16;

/// Send `name` to each of `pids`, through the shell's own `kill`: a slim image has no `kill`
/// program, and calling the system directly is `unsafe` here.
#[cfg(unix)]
fn signal(name: &str, pids: &[u32]) {
    use std::process::{Command, Stdio};
    let _ = Command::new("sh")
        .args(["-c", r#"s=$1; shift; kill -s "$s" "$@""#, "sh", name])
        .args(pids.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Every process as `(pid, parent)`: from `/proc` where there is one, since a slim Linux image
/// has no `ps`, and from `ps` elsewhere.
#[cfg(unix)]
fn table() -> Option<Vec<(u32, u32)>> {
    if std::path::Path::new("/proc/self/stat").exists() {
        let entries = std::fs::read_dir("/proc").ok()?;
        return Some(
            entries
                .flatten()
                .filter_map(|e| std::fs::read(e.path().join("stat")).ok())
                .filter_map(|stat| parse_stat(&String::from_utf8_lossy(&stat)))
                .collect(),
        );
    }
    let out = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=,ppid="])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let pairs = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
        })
        .collect();
    out.status.success().then_some(pairs)
}

/// `(pid, parent)` from Linux's `/proc/<pid>/stat`: `pid (name) state parent …`. The name is the
/// program's to choose and may hold spaces and parentheses, so the fields start after the last one.
#[cfg(unix)]
fn parse_stat(stat: &str) -> Option<(u32, u32)> {
    let pid = stat.split_whitespace().next()?.parse().ok()?;
    let (_, fields) = stat.rsplit_once(')')?;
    Some((pid, fields.split_whitespace().nth(1)?.parse().ok()?))
}

/// Every process below `root` in `table`, at any depth.
#[cfg(unix)]
fn below(root: u32, table: &[(u32, u32)]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let mut parents = vec![root];
    while let Some(parent) = parents.pop() {
        for &(pid, above) in table {
            if above == parent && pid != root && !out.contains(&pid) {
                out.push(pid);
                parents.push(pid);
            }
        }
    }
    out
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// The pid and process group of every live process whose command line holds `marker`.
    pub(crate) fn running(marker: &str) -> Vec<(u32, u32)> {
        let out = Command::new("ps")
            .args(["-A", "-ww", "-o", "pid=,pgid=,stat=,command="])
            .output()
            .unwrap();
        assert!(out.status.success(), "ps could not be read");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|line| line.contains(marker))
            .filter_map(|line| {
                let mut f = line.split_whitespace();
                let (pid, group) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
                (!f.next()?.starts_with('Z')).then_some((pid, group))
            })
            .collect()
    }

    /// What is left of `marker`'s processes once they have had `patience` to go. A killed process
    /// stays in the table until the system gets to it.
    pub(crate) fn left_after(marker: &str, patience: Duration) -> Vec<(u32, u32)> {
        let start = Instant::now();
        loop {
            let left = running(marker);
            if left.is_empty() || start.elapsed() > patience {
                return left;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A child whose own child starts processes the whole time it is being ended leaves none of
    /// them. Without the stop, those started between reading the table and the kill run on. Were
    /// the table read once, so would those started between the reading and the stop.
    ///
    /// The sleeps carry this test's own number of seconds, which is how they are told apart, and
    /// end by themselves in 40 s should this fail. The child starts 1500 at most.
    #[test]
    fn a_child_that_keeps_starting_processes_leaves_none() {
        let sleep = format!("sleep 40.{:07}", std::process::id());
        let script = format!(
            "(i=0; while [ $i -lt 1500 ]; do {sleep} & i=$((i+1)); /bin/sleep 0.002; done) & wait"
        );
        let mut child = Command::new("sh")
            .args(["-c", &script])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while running(&sleep).len() < 5 {
            assert!(start.elapsed() < Duration::from_secs(30), "nothing started");
        }
        end(&mut child);
        assert_eq!(left_after(&sleep, Duration::from_secs(5)), []);
    }

    /// A step in a group of its own is ended by its watcher when this process goes without
    /// letting go, which is what Ctrl-C does to `yidam run`. Closing the pipe with nothing said
    /// is how that looks from the watcher's side. Let go of, the watcher leaves the group alone.
    #[test]
    fn a_watched_group_ends_when_its_watcher_is_abandoned_and_not_when_let_go() {
        let start = |n: u32| {
            let sleep = format!("sleep 41.{:07}{n}", std::process::id());
            let mut command = Command::new("sh");
            command
                .args(["-c", &format!("{sleep} & wait")])
                .stdin(Stdio::null())
                .stdout(Stdio::null());
            own_group(&mut command);
            let child = command.spawn().unwrap();
            let began = Instant::now();
            while running(&sleep).len() < 2 {
                assert!(began.elapsed() < Duration::from_secs(30), "nothing started");
            }
            (sleep, child)
        };

        let (kept, mut child) = start(1);
        drop(Watch::over(&child));
        // The shell and its sleep both carry the marker.
        assert_eq!(
            running(&kept).len(),
            2,
            "a watcher that let go ended the group"
        );
        end_group(&mut child);
        assert_eq!(left_after(&kept, Duration::from_secs(5)), []);

        let (abandoned, mut child) = start(2);
        let mut watch = Watch::over(&child);
        let mut watcher = watch.0.take().expect("no watcher started");
        drop(watcher.stdin.take());
        assert_eq!(left_after(&abandoned, Duration::from_secs(10)), []);
        let _ = watcher.wait();
        let _ = child.wait();
    }

    #[test]
    fn a_stat_line_is_read_past_a_name_with_parentheses() {
        assert_eq!(parse_stat("42 (a) b (c) S 7 42 42 0"), Some((42, 7)));
        assert_eq!(parse_stat("42 (sh) S 7 42"), Some((42, 7)));
        assert_eq!(parse_stat(""), None);
    }

    #[test]
    fn below_is_every_depth_and_nobody_else() {
        let table = [(1, 0), (10, 1), (11, 10), (12, 11), (13, 10), (20, 1)];
        let mut found = below(10, &table);
        found.sort_unstable();
        assert_eq!(found, [11, 12, 13]);
        assert!(below(20, &table).is_empty());
    }
}
