//! A line for the operator, which decides nothing else (#2779, #2797).
//!
//! `eprintln!` has two ways to cost more than the line.
//!
//! It **panics when the write fails**, and a write fails once nobody holds the other end of the
//! pipe. What that costs is whatever the panic ends: a client's answer, a tool call's result, or
//! the server while it starts. [`log_line!`] drops the failure instead.
//!
//! It **waits when the pipe is full**, and a pipe fills once nobody reads it. On the thread that
//! accepts connections that is every client's answer. So `main` calls [`never_wait`] for
//! `serve --http`, before it warns of anything, and from there on a line is put in a [`Queue`], which a thread of its own writes. Nothing else
//! in this program does: with no server there is nobody for a wait to hold up, and over stdio the
//! one client holds both ends.
//!
//! `main` writes with these too, so what it says before or after a command never changes the
//! command's exit code (#2796).
//!
//! So does a command, for a line of its own (#2944). The crate and its binary deny
//! `clippy::print_stderr`, so a new `eprintln!` or `eprint!` in either fails clippy. The tests
//! under `tests/` are crates of their own and may use both. The lint does not see a `writeln!`
//! to stderr: `export --format llms` has one whose failure is the command's error (#2984).
#![cfg_attr(
    not(feature = "serve-http"),
    allow(dead_code, reason = "only `serve --http` starts the queue")
)]

use std::fmt::Arguments;
use std::io::Write;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

/// `eprintln!`, with a failed write dropped, and with no wait under `serve --http`.
macro_rules! log_line {
    ($($arg:tt)*) => {
        $crate::stderr::log(format_args!($($arg)*))
    };
}
pub(crate) use log_line;

/// `eprint!` as [`log_line!`] is `eprintln!`: for text that ends its own last line.
macro_rules! log_text {
    ($($arg:tt)*) => {
        $crate::stderr::text(format_args!($($arg)*))
    };
}
pub(crate) use log_text;

/// The most a [`Queue`] holds for a reader who is behind, in bytes. It allocates two buffers of
/// this size, one filling and one being written. A full one is over a thousand refused tokens.
const HELD: usize = 64 * 1024;

/// The most a [`Queue`] takes of one line, in bytes. The rest is cut off, and the line says so. So
/// an empty queue has room for any line, and one is dropped only because others are waiting.
const LONGEST: usize = HELD / 2;

/// The longest that [`Queue::flush`] waits for a reader.
const LAST_WAIT: Duration = Duration::from_secs(2);

/// The queue in front of this process's stderr, once [`never_wait`] has made it.
static QUEUE: OnceLock<Queue> = OnceLock::new();

/// One line, through the queue if there is one.
pub(crate) fn log(line: Arguments<'_>) {
    match QUEUE.get() {
        Some(queue) => queue.push(line),
        None => write_line(&mut std::io::stderr(), line),
    }
}

/// Text with its own line ends, as it is. The queue ends each thing it is given with a newline, so
/// there the last one is taken off.
pub(crate) fn text(text: Arguments<'_>) {
    match QUEUE.get() {
        Some(queue) => {
            let text = text.to_string();
            queue.push(format_args!("{}", text.strip_suffix('\n').unwrap_or(&text)));
        }
        None => write_text(&mut std::io::stderr(), text),
    }
}

/// Whether [`never_wait`] has put a queue in front of stderr.
#[cfg(feature = "vector-read")]
pub(crate) fn is_queued() -> bool {
    QUEUE.get().is_some()
}

/// A line that is kept though the queue is full. For one that is said once and that someone may
/// be waiting to read, never for one that a client can cause.
pub(crate) fn log_always(line: Arguments<'_>) {
    match QUEUE.get() {
        Some(queue) => queue.push_always(line),
        None => write_line(&mut std::io::stderr(), line),
    }
}

/// Wait until no line is waiting to be written, for [`LAST_WAIT`] at most.
pub(crate) fn flush() {
    if let Some(queue) = QUEUE.get() {
        queue.flush(LAST_WAIT);
    }
}

/// The last line before this process exits. `main` calls it with why a command failed.
///
/// The queue's thread ends with the process, so this waits for it. A write that fails is dropped,
/// so the process exits with the code it was going to and not with a panic's (#2796).
pub fn say_last(line: Arguments<'_>) {
    match QUEUE.get() {
        Some(queue) => queue.push_last(line, LAST_WAIT),
        None => write_line(&mut std::io::stderr(), line),
    }
}

/// As much of the start of `text` as `at_most` bytes hold, in whole characters.
pub(crate) fn start_of(text: &str, at_most: usize) -> &str {
    let mut end = text.len().min(at_most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// One line, to a writer that a test can break.
fn write_line(to: &mut impl Write, line: Arguments<'_>) {
    let _ = writeln!(to, "{line}");
}

/// Text, to a writer that a test can break.
fn write_text(to: &mut impl Write, text: Arguments<'_>) {
    let _ = write!(to, "{text}");
}

/// From here on, no thread of this process waits for whoever reads its stderr.
///
/// That takes in a panic. The standard hook writes to stderr on the thread that panicked, which
/// is the accepting thread when a connection's task does. The one set here queues the message,
/// and the backtrace where `RUST_BACKTRACE` asks for one.
/// Drop what this returns when the server is done, so a panic that ends the process is heard.
pub(crate) fn never_wait() -> std::io::Result<HeardOnPanic> {
    if QUEUE.get().is_none() {
        let queue = Queue::start(std::io::stderr())?;
        if QUEUE.set(queue).is_ok() {
            std::panic::set_hook(Box::new(|panic| {
                let thread = std::thread::current();
                let name = thread.name().unwrap_or("<unnamed>");
                let trace = std::backtrace::Backtrace::capture();
                match trace.status() {
                    std::backtrace::BacktraceStatus::Captured => {
                        log(format_args!("thread '{name}' {panic}\n{trace}"));
                    }
                    _ => log(format_args!("thread '{name}' {panic}")),
                }
            }));
        }
    }
    Ok(HeardOnPanic)
}

/// Waits for the queue when it is dropped by a panic. An error is [`say_last`]'s to wait for.
/// With no queue there is nothing to wait for.
#[must_use = "a panic after this is dropped may end the process before its message is written"]
pub struct HeardOnPanic;

impl Drop for HeardOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            flush();
        }
    }
}

/// Lines waiting for a thread that writes them.
///
/// The lock is held to copy a line in or to take the buffer out, and never across a write, so
/// pushing never waits for the reader. A line that does not fit is dropped and counted.
struct Queue {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    /// Told of each push, and each time a buffer has been written.
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// Whole lines, each with its newline.
    lines: Vec<u8>,
    /// Lines dropped since the last one in `lines`.
    dropped: u64,
    /// Whether the thread holds a buffer it has not finished writing.
    writing: bool,
}

impl State {
    fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.dropped == 0
    }

    fn append(&mut self, line: &str) {
        self.lines.extend_from_slice(line.as_bytes());
        self.lines.push(b'\n');
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Write whatever is pushed, for as long as the process lasts.
    fn write_all_of_it(&self, to: &mut impl Write) {
        let mut lines = Vec::with_capacity(HELD);
        loop {
            let dropped = {
                let mut state = self
                    .changed
                    .wait_while(self.state(), |s| s.is_empty())
                    .unwrap_or_else(PoisonError::into_inner);
                state.writing = true;
                std::mem::swap(&mut state.lines, &mut lines);
                std::mem::take(&mut state.dropped)
            };
            // One write for each line, which keeps it whole beside another process that writes
            // to the same pipe. A write that fails loses its line, and the next is still tried.
            for line in lines.split_inclusive(|b| *b == b'\n') {
                let _ = to.write_all(line);
            }
            if dropped > 0 {
                let _ = to.write_all(format!("{}\n", missing(dropped)).as_bytes());
            }
            let _ = to.flush();
            lines.clear();
            lines.shrink_to(HELD);
            self.state().writing = false;
            self.changed.notify_all();
        }
    }
}

/// What stands where lines were dropped.
fn missing(dropped: u64) -> String {
    format!("yidam: {dropped} line(s) were dropped here, because stderr did not take them in time")
}

impl Queue {
    fn start(mut to: impl Write + Send + 'static) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                lines: Vec::with_capacity(HELD),
                ..State::default()
            }),
            changed: Condvar::new(),
        });
        let writer = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("stderr".into())
            .spawn(move || writer.write_all_of_it(&mut to))?;
        Ok(Self { shared })
    }

    /// Put a line in, or count it if it does not fit. One past [`LONGEST`] is cut to it.
    ///
    /// After one is dropped, so is every later one until the thread takes the buffer, however
    /// short. So the lines that are missing are together, and one notice stands in their place.
    fn push(&self, line: Arguments<'_>) {
        // Written out before the lock: a `Display` may do anything, and may itself log.
        let mut line = line.to_string();
        if line.len() > LONGEST {
            let start = start_of(&line, LONGEST);
            line = format!("{start}… (cut short: {} bytes in all)", line.len());
        }
        let mut state = self.shared.state();
        if state.dropped > 0 || state.lines.len() + line.len() >= HELD {
            state.dropped += 1;
        } else {
            state.append(&line);
        }
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Put a line in whole, whether it fits or not, after the notice for any dropped before it.
    fn push_always(&self, line: Arguments<'_>) {
        let line = line.to_string();
        let mut state = self.shared.state();
        let dropped = std::mem::take(&mut state.dropped);
        if dropped > 0 {
            state.append(&missing(dropped));
        }
        state.append(&line);
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Put the last line in, and wait for it as [`Queue::flush`] does.
    fn push_last(&self, line: Arguments<'_>, longest: Duration) {
        self.push_always(line);
        self.flush(longest);
    }

    /// Wait until no line is waiting to be written, or for `longest`. Says which it was.
    fn flush(&self, longest: Duration) -> bool {
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(self.shared.state(), longest, |s| s.writing || !s.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        !state.writing && state.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver, Sender};

    /// The longest a test waits for what should happen at once.
    const SOON: Duration = Duration::from_secs(60);

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    /// A pipe nobody reads until the test does: each write says it has begun, then waits until
    /// `read` has a turn for it, or is gone.
    struct Unread {
        began: Sender<()>,
        read: Receiver<()>,
        heard: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for Unread {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.began.send(());
            let _ = self.read.recv();
            self.heard.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A queue whose thread is stuck writing `first`, what lets it go, and what it has written.
    fn stuck() -> (Queue, Sender<()>, Arc<Mutex<Vec<u8>>>) {
        let (began, has_begun) = channel();
        let (go, read) = channel();
        let heard = Arc::<Mutex<Vec<u8>>>::default();
        let queue = Queue::start(Unread {
            began,
            read,
            heard: Arc::clone(&heard),
        })
        .unwrap();
        queue.push(format_args!("first"));
        has_begun.recv_timeout(SOON).unwrap();
        (queue, go, heard)
    }

    fn lines(heard: &Mutex<Vec<u8>>) -> Vec<String> {
        let heard = String::from_utf8(heard.lock().unwrap().clone()).unwrap();
        heard.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_line_is_written_whole_and_a_failed_write_is_dropped() {
        let mut heard = Vec::new();
        write_line(&mut heard, format_args!("bound {}", 1));
        assert_eq!(heard, b"bound 1\n");
        write_line(&mut Broken, format_args!("bound {}", 2));
        heard.clear();
        write_text(&mut heard, format_args!("one\ntwo {}\n", 2));
        assert_eq!(heard, b"one\ntwo 2\n");
        write_text(&mut Broken, format_args!("one\n"));
    }

    #[test]
    fn a_queue_goes_on_after_a_write_that_fails() {
        let queue = Queue::start(Broken).unwrap();
        for n in 0..3 {
            queue.push(format_args!("{n}"));
            assert!(queue.flush(SOON), "line {n} is still waiting");
        }
    }

    #[test]
    fn what_does_not_fit_is_dropped_and_counted_where_it_is_missing() {
        let (queue, go, heard) = stuck();
        let line = "x".repeat(1000);
        let fit = HELD / (line.len() + 1);
        for _ in 0..fit + 7 {
            queue.push(format_args!("{line}"));
        }
        // It would fit, and it was said after lines that did not.
        queue.push(format_args!("short"));
        assert!(queue.shared.state().lines.len() <= HELD);

        drop(go);
        assert!(queue.flush(SOON));
        queue.push(format_args!("after"));
        assert!(queue.flush(SOON));

        let mut expected = vec!["first".to_string()];
        expected.extend(std::iter::repeat_n(line, fit));
        expected.push(missing(8));
        expected.push("after".into());
        assert!(lines(&heard) == expected, "{:?}", lines(&heard));
    }

    #[test]
    fn a_line_that_is_always_kept_comes_after_the_notice_for_those_before_it() {
        let (queue, go, heard) = stuck();
        let long = "x".repeat(LONGEST);
        queue.push(format_args!("{long}"));
        queue.push(format_args!("{long}"));
        queue.push_always(format_args!("address"));
        queue.push(format_args!("next"));
        drop(go);
        assert!(queue.flush(SOON));
        assert_eq!(
            lines(&heard),
            ["first", &long, &missing(1), "address", "next"]
        );
    }

    /// Nothing was waiting and somebody was reading, so nothing is missing but the line's end.
    #[test]
    fn a_line_too_long_for_the_queue_is_cut_and_not_dropped() {
        let (queue, go, heard) = stuck();
        drop(go);
        assert!(queue.flush(SOON));
        let whole = "x".repeat(LONGEST);
        // Two bytes to a character, and the limit falls inside one.
        let long = format!("x{}", "é".repeat(HELD));
        for line in [&whole, &long] {
            queue.push(format_args!("{line}"));
            assert!(queue.flush(SOON));
        }
        let cut = format!(
            "x{}… (cut short: {} bytes in all)",
            "é".repeat(LONGEST / 2 - 1),
            long.len()
        );
        assert!(lines(&heard) == ["first", &whole, &cut]);
    }

    #[test]
    fn a_flush_gives_up_on_a_reader_who_never_reads() {
        let (queue, _go, heard) = stuck();
        assert!(!queue.flush(Duration::from_millis(20)));
        assert!(lines(&heard).is_empty());
    }

    /// The reader comes back after the line was said, and before the wait for it is over.
    #[test]
    fn the_last_line_is_waited_for() {
        let (queue, go, heard) = stuck();
        let reader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(go);
        });
        queue.push_last(format_args!("why"), SOON);
        assert_eq!(lines(&heard), ["first", "why"]);
        reader.join().unwrap();
    }

    /// A panic reaches stderr through the queue. The harness keeps what the standard hook says
    /// for its own report, on stdout, so the message is on stderr only if [`never_wait`]'s hook
    /// put it there. In a child, because the hook and the queue are the whole process's.
    #[test]
    fn a_panic_is_said_through_the_queue_and_heard() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "stderr::tests::panics_once_it_never_waits"])
            .arg("--ignored")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains(" panicked at "), "{said}");
        assert!(said.contains("the reason"), "{said}");
    }

    #[test]
    #[ignore = "`a_panic_is_said_through_the_queue_and_heard` runs it in a child"]
    #[should_panic(expected = "the reason")]
    fn panics_once_it_never_waits() {
        let _heard = never_wait().unwrap();
        panic!("the reason");
    }
}
