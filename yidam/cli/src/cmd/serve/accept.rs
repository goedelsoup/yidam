//! The next connection, whatever `accept()` said about the last one (#2778).
//!
//! One failed `accept()` used to end `serve --http`, and every connection on it. Almost none of
//! those failures is about the listener: the process is short of descriptors, or a client left
//! before it was accepted. [`meaning`] tells them apart, and [`Accepting`] goes on listening.

use std::future::Future;
use std::io;
use std::time::{Duration, Instant};

/// The first wait after a failure that would come straight back, and the longest. Each failure
/// in a row doubles it. The longest is short because a client in the backlog waits with it.
const SHORTEST_WAIT: Duration = Duration::from_millis(10);
const LONGEST_WAIT: Duration = Duration::from_secs(1);

/// How long without one error ends a burst of it.
const QUIET: Duration = Duration::from_secs(10);

/// How often a burst that goes on is said again. So a shortage that lasts for days is in the
/// recent log, and one that is not said again is over.
const REMIND: Duration = Duration::from_secs(5 * 60);

/// `EBADF`, `EINVAL` and `ENOTSOCK`: no descriptor, a socket that is not listening, and no
/// socket. Numbers, since `std` names no kind for the first and the last.
#[cfg(any(target_os = "linux", target_os = "android"))]
const GONE: [i32; 3] = [9, 22, 88];
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const GONE: [i32; 3] = [9, 22, 38];
#[cfg(windows)]
const GONE: [i32; 3] = [10009, 10022, 10038];

/// What a failed `accept()` says.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Meaning {
    /// The listener is not one any more, so no later call can succeed.
    Gone,
    /// One client left before it was accepted. The failure took it off the queue, so the next
    /// call is about another one, and a wait here would let one client slow every other.
    OneClient,
    /// Anything else: short of descriptors or memory, or an error nobody listed. The client may
    /// still be queued, so the same call straight away would fail the same way.
    Passing,
}

/// Only a listed error ends the server. An unlisted one is taken as passing, since going on
/// costs a call a second and stopping costs every connection.
fn meaning(e: &io::Error) -> Meaning {
    match (e.raw_os_error(), e.kind()) {
        (Some(code), _) if GONE.contains(&code) => Meaning::Gone,
        (_, io::ErrorKind::ConnectionAborted)
        | (_, io::ErrorKind::ConnectionReset)
        | (_, io::ErrorKind::Interrupted) => Meaning::OneClient,
        // No system error behind it: macOS gives a client that already left no address, and
        // `mio` reports that as this.
        (None, io::ErrorKind::InvalidInput) => Meaning::OneClient,
        _ => Meaning::Passing,
    }
}

/// What the accept loop remembers from one failure to the next.
#[derive(Debug, Default)]
pub(super) struct Accepting {
    wait: Duration,
    /// The bursts not known to be over, one for each system code.
    bursts: Vec<Burst>,
}

/// One error that keeps coming back. Each has its own clock, so a client that keeps leaving
/// early cannot hold open the burst of a shortage that ended (#2778).
#[derive(Debug)]
struct Burst {
    code: Option<i32>,
    last: Instant,
    said: Instant,
    /// Failures since it was last said.
    unsaid: u64,
}

impl Accepting {
    /// The next connection, or the error that says there will be no other.
    ///
    /// `accept` is a parameter so a test can fail it, and `say` takes the line for the operator.
    /// Dropping this future loses no connection, as `accept` promises, so it can sit in a
    /// `select!`.
    pub(super) async fn next<T, F>(
        &mut self,
        mut accept: impl FnMut() -> F,
        mut say: impl FnMut(String),
    ) -> io::Result<T>
    where
        F: Future<Output = io::Result<T>>,
    {
        loop {
            if !self.wait.is_zero() {
                tokio::time::sleep(self.wait).await;
            }
            let e = match accept().await {
                Ok(connection) => {
                    self.wait = Duration::ZERO;
                    return Ok(connection);
                }
                Err(e) => e,
            };
            match meaning(&e) {
                Meaning::Gone => return Err(e),
                Meaning::OneClient => {}
                Meaning::Passing => self.wait = (self.wait * 2).clamp(SHORTEST_WAIT, LONGEST_WAIT),
            }
            if let Some(line) = self.line(&e, Instant::now()) {
                say(line);
            }
        }
    }

    /// What to say of this failure, if anything: the first of a burst, and then one in each
    /// [`REMIND`].
    ///
    /// By time and not by the last success, because a server short of descriptors accepts one
    /// connection for each that closes, and fails between them.
    fn line(&mut self, e: &io::Error, now: Instant) -> Option<String> {
        self.bursts.retain(|b| now - b.last < QUIET);
        let code = e.raw_os_error();
        let Some(burst) = self.bursts.iter_mut().find(|b| b.code == code) else {
            self.bursts.push(Burst {
                code,
                last: now,
                said: now,
                unsaid: 0,
            });
            return Some(format!(
                "could not accept a connection: {e}. Still listening, and this is said again \
                 every {} minutes while it lasts",
                REMIND.as_secs() / 60
            ));
        };
        burst.last = now;
        burst.unsaid += 1;
        if now - burst.said < REMIND {
            return None;
        }
        burst.said = now;
        let failures = std::mem::take(&mut burst.unsaid);
        Some(format!(
            "could not accept a connection: {e}. Still listening, after {failures} more \
             failure(s) since this was last said"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[cfg(unix)]
    const EMFILE: i32 = 24;
    #[cfg(windows)]
    const EMFILE: i32 = 10024;

    /// Run [`Accepting::next`] over these answers: what it came to, and what it said.
    fn over(answers: Vec<io::Result<u8>>) -> (io::Result<u8>, Vec<String>) {
        let mut answers = VecDeque::from(answers);
        let mut said = Vec::new();
        let next = crate::runtime::block_on_local(async {
            let mut accepting = Accepting::default();
            let accept = || std::future::ready(answers.pop_front().unwrap());
            let next = accepting.next(accept, |line| said.push(line));
            tokio::time::timeout(Duration::from_secs(30), next).await
        });
        (next.expect("it gave up on neither"), said)
    }

    fn os(code: i32) -> io::Error {
        io::Error::from_raw_os_error(code)
    }

    #[test]
    fn a_failure_that_passes_is_said_once_and_the_next_connection_is_taken() {
        let (next, said) = over(vec![
            Err(os(EMFILE)),
            Err(os(EMFILE)),
            Err(io::ErrorKind::ConnectionAborted.into()),
            Err(os(EMFILE)),
            Ok(7),
        ]);
        assert_eq!(next.unwrap(), 7);
        assert_eq!(said.len(), 2, "one line for each error: {said:?}");
        assert!(said[0].contains("Still listening"), "{said:?}");
    }

    #[test]
    fn a_listener_that_is_gone_is_given_up_on() {
        for code in GONE {
            let (next, said) = over(vec![Err(os(code)), Ok(7)]);
            assert_eq!(next.unwrap_err().raw_os_error(), Some(code));
            assert!(said.is_empty(), "the caller says it: {said:?}");
        }
    }

    /// The codes in [`GONE`] are the ones this system gives, asked of two things that are not
    /// listeners. `EBADF` is left out: a closed descriptor here could be another test's.
    #[cfg(unix)]
    #[test]
    fn what_is_not_a_listener_answers_with_a_listed_code() {
        use std::net::{TcpListener, TcpStream};
        use std::os::fd::OwnedFd;

        let file = std::fs::File::open("/dev/null").unwrap();
        let real = TcpListener::bind("127.0.0.1:0").unwrap();
        let connected = TcpStream::connect(real.local_addr().unwrap()).unwrap();
        for (what, fd) in [
            ("a file", OwnedFd::from(file)),
            ("a connected socket", OwnedFd::from(connected)),
        ] {
            let e = TcpListener::from(fd).accept().unwrap_err();
            assert_eq!(meaning(&e), Meaning::Gone, "{what}: {e:?}");
        }
    }

    #[test]
    fn one_client_leaving_costs_the_others_no_wait() {
        for kind in [
            io::ErrorKind::ConnectionAborted,
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::Interrupted,
            io::ErrorKind::InvalidInput,
        ] {
            assert_eq!(meaning(&kind.into()), Meaning::OneClient, "{kind:?}");
        }
        assert_eq!(meaning(&os(EMFILE)), Meaning::Passing);
        assert_eq!(meaning(&io::Error::other("new")), Meaning::Passing);
    }

    #[test]
    fn a_burst_ends_when_the_failures_stop_for_a_while() {
        let mut accepting = Accepting::default();
        let start = Instant::now();
        assert!(accepting.line(&os(EMFILE), start).is_some());
        assert!(accepting.line(&os(EMFILE), start + QUIET / 2).is_none());
        // Measured from the last failure and not from the first.
        assert!(accepting.line(&os(EMFILE), start + QUIET).is_none());
        assert!(accepting.line(&os(EMFILE), start + QUIET * 2).is_some());
    }

    /// Clients that keep leaving early, for as long as it takes, do not hide a second shortage.
    #[test]
    fn one_error_going_on_does_not_hide_another_that_stopped_and_came_back() {
        let mut accepting = Accepting::default();
        let left = io::Error::from(io::ErrorKind::InvalidInput);
        let start = Instant::now();
        assert!(accepting.line(&os(EMFILE), start).is_some());
        assert!(accepting.line(&left, start).is_some());
        for half in 1..=4 {
            assert!(accepting.line(&left, start + QUIET / 2 * half).is_none());
        }
        assert!(accepting.line(&os(EMFILE), start + QUIET * 2).is_some());
    }

    #[test]
    fn a_burst_that_goes_on_is_said_again_with_what_it_came_to() {
        let mut accepting = Accepting::default();
        let start = Instant::now();
        let seconds = u32::try_from(REMIND.as_secs()).unwrap();
        let said: Vec<(u32, String)> = (0..=2 * seconds)
            .filter_map(|s| {
                let now = start + Duration::from_secs(1) * s;
                accepting.line(&os(EMFILE), now).map(|line| (s, line))
            })
            .collect();
        let at: Vec<u32> = said.iter().map(|(s, _)| *s).collect();
        assert_eq!(at, [0, seconds, 2 * seconds]);
        assert!(said[0].1.contains("every 5 minutes"), "{said:?}");
        for (_, line) in &said[1..] {
            assert!(line.contains("after 300 more"), "{said:?}");
        }
    }

    #[test]
    fn the_wait_grows_to_its_longest_and_a_connection_resets_it() {
        crate::runtime::block_on_local(async {
            let mut accepting = Accepting {
                wait: LONGEST_WAIT / 2,
                ..Accepting::default()
            };
            let mut answers = VecDeque::from([Err(os(EMFILE)), Err(os(GONE[0]))]);
            let accept = || std::future::ready(answers.pop_front().unwrap());
            let ended: io::Result<()> = accepting.next(accept, |_| {}).await;
            assert!(ended.is_err());
            assert_eq!(accepting.wait, LONGEST_WAIT);
            let accept = || std::future::ready(Ok(()));
            accepting.next(accept, |_| {}).await.unwrap();
            assert_eq!(accepting.wait, Duration::ZERO);
        });
    }
}
