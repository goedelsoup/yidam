//! A line for the operator, which decides nothing else (#2779).
//!
//! `eprintln!` panics when the write fails, and a write fails once nobody holds the other end of
//! the pipe. What that costs is whatever the panic ends. In a connection's task it is that
//! client's answer: a refused token got a closed connection instead of its 401. In a tool call it
//! is the call's result, and while `serve` starts it is the server.
//!
//! [`log_line!`] drops the failure instead. A caller nobody is reading loses the line, and that
//! is all it loses.
//!
//! `cmd/serve/`, `model.rs` and `tiers.rs` deny `clippy::print_stderr`, so an `eprintln!` in any
//! of them fails clippy. The last two are there because loading a corpus runs them, which a
//! server does while it answers probes and again after each write. A module that starts to run
//! during a request has to be added by hand: the lint does not follow a call.

use std::io::Write;

/// `eprintln!`, with a failed write dropped.
macro_rules! log_line {
    ($($arg:tt)*) => {
        $crate::stderr::write_line(&mut std::io::stderr(), format_args!($($arg)*))
    };
}
pub(crate) use log_line;

/// One line, to a writer that a test can break.
pub(crate) fn write_line(to: &mut impl Write, line: std::fmt::Arguments<'_>) {
    let _ = writeln!(to, "{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn a_line_is_written_whole_and_a_failed_write_is_dropped() {
        let mut heard = Vec::new();
        write_line(&mut heard, format_args!("bound {}", 1));
        assert_eq!(heard, b"bound 1\n");
        write_line(&mut Broken, format_args!("bound {}", 2));
    }
}
