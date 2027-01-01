//! A journey: ordered steps over one scratch repository, with the transcript kept (#2139).
//!
//! A test that chains eight commands and fails at the sixth used to print the sixth command's
//! output and nothing about the five before it. A journey records every step — the command,
//! where it ran, its exit code, stdout, stderr and how long it took — and any failure inside
//! it, whether one of its own assertions or a panic anywhere else in the test, prints the
//! whole transcript up to that point.
//!
//! ```ignore
//! #[test]
//! fn journey_smoke_a_renamed_node_keeps_its_edges() {
//!     let mut j = Journey::example("streamflow");
//!     j.ok(&["graph-check"]);
//!     j.act("move a node by hand", |root| { /* edit files under root */ });
//!     let r = j.fails(&["graph-check"]);
//!     j.expect(r.stdout.contains("broken link"), "the gate names the broken link");
//! }
//! ```
//!
//! ## The tag is the test's name
//!
//! A journey is `smoke` or `full`, and the only place that says which is the name of the
//! `#[test]` function it runs in: `journey_smoke_…` or `journey_full_…`. The helper reads
//! the name back from the test thread (libtest names it `module::function`, under `cargo
//! test` and under nextest alike) and refuses to start a journey in a function named neither
//! way, so a journey cannot exist untagged.
//!
//! The name is also what selects it. `.config/nextest.toml`'s `ci` profile — the one every
//! mise task runs under — carries `default-filter = "not test(/journey_full_/)"`, so `ci
//! (cli)`'s `ci-cli-cov`, and `ci-cli` and `test-cli` locally, run the smoke journeys with
//! the rest of the suite and skip the full ones. `ci-cli-full` passes
//! `--ignore-default-filter`, so `cli-full` runs them. Plain `cargo test` has no filter and
//! runs everything. There is no list of journeys anywhere to keep in step.
//!
//! ## The timing line
//!
//! A journey that finishes prints one line to stdout, the journey's name, tag, step count,
//! total time, and each step's time:
//!
//! ```text
//! journey example_corpus::journey_smoke_… [smoke] over examples/streamflow — 6 step(s) in 1.92s: setup 0.31s · graph-check 0.40s · …
//! ```
//!
//! The same `ci` profile shows journeys' success output (`success-output = "final"`), so the
//! line is in the nextest log and in the JUnit report, which is where the PR-budget decision
//! in #2138 reads its numbers from.
//!
//! ## Two repositories
//!
//! A journey is over one scratch repository, its [`root`](Journey::root). A journey over two
//! — two clones sharing a vault — keeps the second as a [`Scratch`] of its own, runs in it
//! with [`yidam_in`](Journey::yidam_in) / [`git_in`](Journey::git_in), and those steps are
//! recorded in the same transcript with the directory they ran in.

use std::any::Any;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{cleared, git, run, stage, yidam as binary, Example, Run};

/// Which CI job runs a journey: `smoke` in `ci (cli)` on every pull request, `full` in
/// `cli-full` on main and the schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Smoke,
    Full,
}

impl Tag {
    /// The prefix a test function's name carries for this tag.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Smoke => "journey_smoke_",
            Self::Full => "journey_full_",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Smoke => "smoke",
            Self::Full => "full",
        }
    }

    /// The tag a test path's last segment declares, if it declares one.
    pub fn of(test_path: &str) -> Option<Self> {
        let function = test_path.rsplit("::").next().unwrap_or(test_path);
        [Self::Smoke, Self::Full]
            .into_iter()
            .find(|t| function.starts_with(t.prefix()))
    }
}

/// A scratch directory and whatever keeps it alive.
pub struct Scratch {
    root: PathBuf,
    _keep: Box<dyn Any>,
}

impl Scratch {
    /// `examples/<name>`, materialised as a repository ([`Example::materialize`]).
    pub fn example(name: &str) -> Self {
        Self::of_example(Example::materialize(name))
    }

    /// An example someone already built, such as [`Example::materialize_runnable`].
    pub fn of_example(e: Example) -> Self {
        Self {
            root: e.path(),
            _keep: Box::new(e),
        }
    }

    /// A copy of `src`, committed once as `message` ([`stage`]).
    pub fn staged(src: &Path, message: &str) -> Self {
        let dir = stage(src, message);
        Self {
            root: dir.path().to_path_buf(),
            _keep: Box::new(dir),
        }
    }

    /// A repository at `root` that the caller built, and what keeps it there.
    pub fn kept(root: PathBuf, keep: impl Any) -> Self {
        Self {
            root,
            _keep: Box::new(keep),
        }
    }

    /// An empty directory, for a journey that starts with `init` or `clone`.
    pub fn empty() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            root: dir.path().to_path_buf(),
            _keep: Box::new(dir),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// What a step was.
#[derive(Debug, Clone)]
pub enum Action {
    /// The built binary, with these arguments.
    Yidam(Vec<String>),
    /// The built binary, with `NAME=value` pairs added to its environment.
    YidamEnv(Vec<String>, Vec<String>),
    /// The fixture git, with these arguments.
    Git(Vec<String>),
    /// Something the test did itself — an edit, a rename — described in words.
    By(String),
}

/// One step of the transcript.
#[derive(Debug, Clone)]
pub struct Step {
    pub action: Action,
    /// Where it ran, relative to the journey's root when it is under it.
    pub dir: String,
    /// What it printed and how it exited. An [`Action::By`] step has empty streams and 0.
    pub run: Run,
    pub took: Duration,
}

impl Step {
    /// The step as one line: `$ yidam graph-check`, `$ git commit -m x`, `~ moved a file`.
    pub fn label(&self) -> String {
        match &self.action {
            Action::Yidam(args) => format!("$ yidam {}", args.join(" ")),
            Action::YidamEnv(env, args) => {
                format!("$ {} yidam {}", env.join(" "), args.join(" "))
            }
            Action::Git(args) => format!("$ git {}", args.join(" ")),
            Action::By(what) => format!("~ {what}"),
        }
    }

    /// The short name the timing line uses: the subcommand, or the description.
    fn short(&self) -> String {
        match &self.action {
            Action::Yidam(args) | Action::YidamEnv(_, args) | Action::Git(args) => args
                .iter()
                .find(|a| !a.starts_with('-'))
                .cloned()
                .unwrap_or_else(|| self.label()),
            Action::By(what) => what.clone(),
        }
    }
}

/// An ordered list of steps over one scratch repository. See the module documentation.
pub struct Journey {
    name: String,
    tag: Tag,
    over: String,
    scratch: Scratch,
    setup: Duration,
    started: Instant,
    steps: Vec<Step>,
    /// Set once a failure has printed the transcript, so [`Drop`] does not print it twice.
    reported: bool,
}

impl Journey {
    /// A journey over `examples/<name>`.
    pub fn example(name: &str) -> Self {
        let started = Instant::now();
        let scratch = Scratch::example(name);
        Self::begin(scratch, format!("examples/{name}"), started)
    }

    /// A journey over a scratch directory the caller built.
    pub fn over(scratch: Scratch, what: &str) -> Self {
        Self::begin(scratch, what.to_string(), Instant::now())
    }

    fn begin(scratch: Scratch, over: String, started: Instant) -> Self {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("").to_string();
        let tag = Tag::of(&name).unwrap_or_else(|| {
            panic!(
                "a journey runs in a #[test] function named `journey_smoke_…` or \
                 `journey_full_…`, and this one runs in `{name}`. The name is the journey's \
                 tag and how CI selects it (`.config/nextest.toml`'s `default-filter`); a \
                 journey started on a thread of its own has lost the name, so start it on \
                 the test's thread."
            )
        });
        Self {
            name,
            tag,
            over,
            setup: started.elapsed(),
            started,
            scratch,
            steps: Vec::new(),
            reported: false,
        }
    }

    /// The scratch repository every step runs in unless it says otherwise.
    pub fn root(&self) -> PathBuf {
        self.scratch.root().to_path_buf()
    }

    pub fn tag(&self) -> Tag {
        self.tag
    }

    /// Every step so far.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Run the binary in the root and record it, whatever it exits with.
    pub fn yidam(&mut self, args: &[&str]) -> Run {
        let root = self.root();
        self.yidam_in(&root, args)
    }

    /// Run the binary in `dir` — a second repository, a subdirectory — and record it.
    pub fn yidam_in(&mut self, dir: &Path, args: &[&str]) -> Run {
        let t = Instant::now();
        let r = run(dir, args);
        self.record(Action::Yidam(owned(args)), dir, r, t.elapsed())
    }

    /// Run the binary in `dir` with `env` added to its environment, and record it.
    ///
    /// For the one thing a second repository on the same machine needs of the environment: its
    /// own `YIDAM_CACHE_DIR`. Two clones sharing a vault share a machine's cache unless one
    /// says otherwise, and a pull into a cache the first clone already filled fetches nothing.
    pub fn yidam_env_in(&mut self, dir: &Path, env: &[(&str, &Path)], args: &[&str]) -> Run {
        let t = Instant::now();
        let r = Run::of(
            binary()
                .current_dir(dir)
                .envs(env.iter().map(|(k, v)| (*k, *v)))
                .args(args),
        );
        let env = env
            .iter()
            .map(|(k, v)| format!("{k}={}", v.display()))
            .collect();
        self.record(Action::YidamEnv(env, owned(args)), dir, r, t.elapsed())
    }

    /// Start the binary in `dir` and return without waiting: for two runs at once, or one the
    /// test interrupts. [`finish`](Self::finish) or [`kill`](Self::kill) records it; a
    /// [`Started`] dropped without either is killed.
    pub fn start_in(&mut self, dir: &Path, args: &[&str]) -> Started {
        let (out, err) = (tempfile::tempfile().unwrap(), tempfile::tempfile().unwrap());
        let child = binary()
            .current_dir(dir)
            .args(args)
            .stdout(out.try_clone().unwrap())
            .stderr(err.try_clone().unwrap())
            .spawn()
            .expect("starting the program under test");
        Started {
            child,
            args: owned(args),
            dir: dir.to_path_buf(),
            out,
            err,
            at: Instant::now(),
        }
    }

    /// Wait for a started run for at most `bound` from its start, kill it if it is still
    /// running then, and record it. A killed run exits -1 and says so on stderr.
    pub fn finish(&mut self, mut s: Started, bound: Duration) -> Run {
        let exited = loop {
            match s.child.try_wait().unwrap() {
                Some(status) => break Some(status),
                None if s.at.elapsed() >= bound => break None,
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        let killed = exited
            .is_none()
            .then(|| format!("still running after {bound:?}"));
        self.reap(s, killed)
    }

    /// Kill a started run now, and record it.
    pub fn kill(&mut self, s: Started, why: &str) -> Run {
        self.reap(s, Some(why.to_string()))
    }

    fn reap(&mut self, mut s: Started, killed: Option<String>) -> Run {
        use std::io::{Read as _, Seek as _};
        if killed.is_some() {
            let _ = s.child.kill();
        }
        let status = s.child.wait().unwrap();
        let read = |f: &mut std::fs::File| {
            let mut text = String::new();
            f.rewind().unwrap();
            f.read_to_string(&mut text).unwrap();
            text
        };
        let (stdout, mut stderr) = (read(&mut s.out), read(&mut s.err));
        if let Some(why) = killed {
            let _ = write!(stderr, "\n[killed by the test: {why}]");
        }
        let run = Run {
            stdout,
            stderr,
            code: status.code().unwrap_or(-1),
        };
        let (args, dir, took) = (std::mem::take(&mut s.args), s.dir.clone(), s.at.elapsed());
        self.record(Action::Yidam(args), &dir, run, took)
    }

    /// Run the binary in the root; fail the journey unless it exits 0.
    #[track_caller]
    pub fn ok(&mut self, args: &[&str]) -> Run {
        let r = self.yidam(args);
        if r.code != 0 {
            self.fail(&format!("`yidam {}` exited {}", args.join(" "), r.code));
        }
        r
    }

    /// [`ok`](Self::ok), and the CPU time the run took: its own and its children's, user and
    /// system together.
    ///
    /// What a bound on a step's cost is held against, because the wall clock of a step is
    /// mostly a reading of what else the machine was doing (#2684). The shell is here for its
    /// `times`, the one portable way to ask that needs neither `unsafe` nor a second program.
    #[track_caller]
    pub fn ok_cpu(&mut self, args: &[&str]) -> (Run, Duration) {
        let root = self.root();
        let t = Instant::now();
        let mut r = Run::of(
            cleared("sh")
                .current_dir(&root)
                .args(["-c", r#""$@"; code=$?; times >&2; exit $code"#, "sh"])
                .arg(binary().get_program())
                .args(args),
        );
        let took = t.elapsed();
        // `times` ends stderr with two lines, the shell's own and its children's.
        let lines: Vec<&str> = r.stderr.lines().collect();
        let (said, times) = lines.split_at(lines.len().saturating_sub(2));
        let cpu = times.last().and_then(|line| children_cpu(line));
        let said = said.join("\n");
        let printed = std::mem::replace(&mut r.stderr, said);
        let r = self.record(Action::Yidam(owned(args)), &root, r, took);
        if r.code != 0 {
            self.fail(&format!("`yidam {}` exited {}", args.join(" "), r.code));
        }
        match cpu {
            Some(cpu) => (r, cpu),
            None => self.fail(&format!("no `times` at the end of:\n{printed}")),
        }
    }

    /// Run the binary in the root; fail the journey unless it exits nonzero.
    #[track_caller]
    pub fn fails(&mut self, args: &[&str]) -> Run {
        let r = self.yidam(args);
        if r.code == 0 {
            self.fail(&format!(
                "`yidam {}` exited 0 and was expected to fail",
                args.join(" ")
            ));
        }
        r
    }

    /// Run the fixture git in the root at [`git::FIXTURE_DATE`]; fail the journey unless it
    /// succeeds.
    #[track_caller]
    pub fn git(&mut self, args: &[&str]) -> Run {
        let root = self.root();
        self.git_in(&root, args)
    }

    /// The same, in `dir`.
    #[track_caller]
    pub fn git_in(&mut self, dir: &Path, args: &[&str]) -> Run {
        let t = Instant::now();
        let r = Run::from(git::raw_at(dir, args, git::FIXTURE_DATE));
        let r = self.record(Action::Git(owned(args)), dir, r, t.elapsed());
        if r.code != 0 {
            self.fail(&format!("`git {}` exited {}", args.join(" "), r.code));
        }
        r
    }

    /// A step the test performs itself, given the root: an edit, a rename, a deletion. It is
    /// recorded under `what`, so the transcript shows where the tree changed by hand.
    pub fn act<T>(&mut self, what: &str, f: impl FnOnce(&Path) -> T) -> T {
        let root = self.root();
        let t = Instant::now();
        let out = f(&root);
        let none = Run {
            stdout: String::new(),
            stderr: String::new(),
            code: 0,
        };
        self.record(Action::By(what.to_string()), &root, none, t.elapsed());
        out
    }

    /// Record something that happened outside any command this helper ran, with the text it
    /// produced: the exchanges of a long-lived child — an MCP session's requests and replies,
    /// an HTTP server's answers — which a step that runs to completion cannot hold. It lands
    /// in the transcript as a `~` step with `output` as its stdout, so a failure prints what
    /// the child said, not only that the test gave up.
    pub fn note(&mut self, what: &str, output: &str, took: Duration) {
        let root = self.root();
        let run = Run {
            stdout: output.to_string(),
            stderr: String::new(),
            code: 0,
        };
        self.record(Action::By(what.to_string()), &root, run, took);
    }

    /// Assert something about the journey's state; on failure, print the transcript.
    #[track_caller]
    pub fn expect(&mut self, holds: bool, what: &str) {
        if !holds {
            self.fail(what);
        }
    }

    /// Fail the journey now, with `why` and the transcript.
    #[track_caller]
    pub fn fail(&mut self, why: &str) -> ! {
        self.reported = true;
        panic!("{}\n\n{}", why, self.transcript());
    }

    fn record(&mut self, action: Action, dir: &Path, run: Run, took: Duration) -> Run {
        let root = self.root();
        let dir = match dir.strip_prefix(&root) {
            Ok(rel) if rel.as_os_str().is_empty() => ".".to_string(),
            Ok(rel) => rel.display().to_string(),
            Err(_) => dir.display().to_string(),
        };
        self.steps.push(Step {
            action,
            dir,
            run: run.clone(),
            took,
        });
        run
    }

    fn header(&self) -> String {
        format!(
            "journey {} [{}] over {}",
            self.name,
            self.tag.name(),
            self.over
        )
    }

    /// Every step so far, with its output, as the failure prints it.
    pub fn transcript(&self) -> String {
        let mut out = format!(
            "── {} — {} step(s), {:.2}s ──\n",
            self.header(),
            self.steps.len(),
            self.started.elapsed().as_secs_f64()
        );
        let _ = writeln!(out, "[setup] {:.2}s", self.setup.as_secs_f64());
        for (i, s) in self.steps.iter().enumerate() {
            let at = if s.dir == "." {
                String::new()
            } else {
                format!("  (in {})", s.dir)
            };
            let _ = writeln!(
                out,
                "[{}] {}{}  → exit {}, {:.2}s",
                i + 1,
                s.label(),
                at,
                s.run.code,
                s.took.as_secs_f64()
            );
            for (stream, text) in [("stdout", &s.run.stdout), ("stderr", &s.run.stderr)] {
                if text.trim().is_empty() {
                    continue;
                }
                let _ = writeln!(out, "    {stream}:");
                for line in text.lines() {
                    let _ = writeln!(out, "      {line}");
                }
            }
        }
        out
    }

    /// The one line a finished journey prints.
    pub fn timing(&self) -> String {
        let mut parts = vec![format!("setup {:.2}s", self.setup.as_secs_f64())];
        parts.extend(
            self.steps
                .iter()
                .map(|s| format!("{} {:.2}s", s.short(), s.took.as_secs_f64())),
        );
        format!(
            "{} — {} step(s) in {:.2}s: {}",
            self.header(),
            self.steps.len(),
            self.started.elapsed().as_secs_f64(),
            parts.join(" · ")
        )
    }
}

impl Drop for Journey {
    /// A finished journey prints its timing line. One that panicked somewhere the journey did
    /// not see — a plain `assert!` in the test, an `unwrap` inside [`Journey::act`] — prints
    /// its transcript, so no failure inside a journey reaches the log without one.
    fn drop(&mut self) {
        if std::thread::panicking() {
            if !self.reported {
                eprintln!("\n{}", self.transcript());
            }
        } else {
            println!("{}", self.timing());
            // Asked for by name: the whole transcript of a journey that passed, for the one
            // that is meant to be read (#2143's MCP session, which #2098 wants as a README
            // block). Off by default, so a passing run still prints one line.
            if super::flag(
                "YIDAM_JOURNEY_TRANSCRIPT",
                std::env::var("YIDAM_JOURNEY_TRANSCRIPT").ok(),
            ) {
                println!("{}", self.transcript());
            }
        }
    }
}

/// A run of the binary started by [`Journey::start_in`] and not yet waited for.
pub struct Started {
    child: std::process::Child,
    args: Vec<String>,
    dir: PathBuf,
    out: std::fs::File,
    err: std::fs::File,
    at: Instant,
}

impl Started {
    /// Whether it has exited, without waiting.
    pub fn exited(&mut self) -> bool {
        self.child.try_wait().unwrap().is_some()
    }
}

impl Drop for Started {
    /// A run the test lost track of, because it panicked first, does not outlive it.
    fn drop(&mut self) {
        if !self.args.is_empty() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The sum of a `times` line, `0m1.250s 0m0.340s`: minutes and seconds of user, then system.
fn children_cpu(line: &str) -> Option<Duration> {
    let mut total = 0.0;
    let mut parts = 0;
    for part in line.split_whitespace() {
        let (minutes, seconds) = part.strip_suffix('s')?.split_once('m')?;
        total += minutes.parse::<f64>().ok()? * 60.0 + seconds.parse::<f64>().ok()?;
        parts += 1;
    }
    (parts == 2).then(|| Duration::from_secs_f64(total))
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}
