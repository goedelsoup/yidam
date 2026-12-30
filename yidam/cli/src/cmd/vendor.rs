//! `yidam vendor` — what this repository is pinned to, and what its origin has since (#2711).
//!
//! `mise run yidam-vendor-status` answered this in shell. It read `.yidam.toml` with `sed` and
//! ordered releases in awk, beside a CLI that has a parser for both. This is that report, over
//! [`Pin`] and [`parse_releases`]. The task calls it where the installed binary has it, and
//! runs its own shell where it does not: a repository runs the binary it pinned, which may be
//! older than this command.
//!
//! `tests/suite/vendor_status.rs` and `task_layer.rs` run the two over the same repositories
//! and compare what they print, so a change to a line here is a change to the task's too.
//!
//! # What it asks git, and when
//!
//! One `ls-remote` settles the common case, where the pin is current. Only a ref that is not
//! the pin costs a clone, blobless and without a checkout, because what a move means is a
//! question about history. The user's own git and ssh configuration is used as it stands, and a
//! prompt for credentials is allowed: a person asked. `due` reads the same origin unattended,
//! and bounds it.
//!
//! An origin that does not answer is a report and not an error. A ref the origin does not have
//! is an error, because nothing was compared.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::Serialize;

use super::due::template::parse_releases;
use super::run::exec::Scratch;
use super::vocabulary::parse_when_column;
use crate::env::Env;
use crate::git::Git;
use crate::provenance::{Pin, MANIFEST};

/// `yidam vendor`'s arguments.
#[derive(clap::Args, Debug)]
pub struct VendorArgs {
    #[command(subcommand)]
    sub: VendorCommand,
}

#[derive(Debug, Subcommand)]
enum VendorCommand {
    /// Show the pinned yidam commit, and whether the origin has a newer release
    ///
    /// Reads `.yidam.toml` and asks its origin. Writes nothing in the repository, and exits
    /// zero whatever the answer is: an old pin is not a fault. A ref the origin does not have
    /// is an error. `mise run yidam-vendor-status` runs this.
    Status(StatusArgs),
}

#[derive(clap::Args, Debug)]
struct StatusArgs {
    /// Compare the pin with this tag, branch or commit, not the newest `cli/v*` release
    #[arg(long = "ref", value_name = "REF")]
    git_ref: Option<String>,
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl VendorArgs {
    /// Run `yidam vendor` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.sub {
            VendorCommand::Status(args) => {
                let root = crate::paths::pinned_root(args.root.as_deref(), &Env::process())?;
                let asked = args.git_ref.filter(|r| !r.is_empty());
                let report = status(&root, asked.as_deref())?;
                crate::report::finish(&root, args.format.value, report, |r| {
                    print!("{}", render(&r.vendor));
                })
            }
        }
    }
}

/// Where the ref stands against the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum State {
    /// The ref is the pin.
    UpToDate,
    /// The ref contains the pin.
    Newer,
    /// The pin contains the ref. Usual for a pin on unreleased `main`.
    Ahead,
    /// Neither contains the other.
    Diverged,
    /// The origin does not hold the pinned commit, so the two cannot be ordered.
    PinNotHeld,
    /// The origin answered and could not be cloned, so what the move means is not known.
    NotFetched,
    /// The origin did not answer.
    Unreachable,
}

#[derive(Debug, Serialize)]
struct StatusReport {
    vendor: Status,
}

#[derive(Debug, Serialize)]
struct Status {
    pin: Recorded,
    /// What the pin was compared with. `None` where the origin did not answer.
    against: Option<Against>,
    state: State,
    /// How many commits the ref has that the pin does not.
    behind: Option<u64>,
    /// How many commits the pin has that the ref does not, where the two have diverged.
    left_behind: Option<u64>,
    /// How old the pinned commit is.
    pin_days: Option<i64>,
    /// How many prelude files differ between the two.
    prelude_files: Option<usize>,
    /// The commit verbs the move adds and removes, where it changes any.
    verbs: Option<Verbs>,
    /// The command that adopts the ref, where there is something to adopt.
    adopt: Option<String>,
    /// Whether the caller named the ref. The advice differs: a bare update takes a release.
    #[serde(skip)]
    named: bool,
}

/// The pin's four fields, each as `.yidam.toml` has it.
#[derive(Debug, Serialize)]
struct Recorded {
    origin: Option<String>,
    commit: Option<String>,
    committed: Option<String>,
    release: Option<String>,
}

#[derive(Debug, Serialize)]
struct Against {
    #[serde(rename = "ref")]
    name: String,
    /// `None` where only a clone could resolve the ref, and there was none.
    commit: Option<String>,
}

#[derive(Debug, Serialize)]
struct Verbs {
    added: Vec<String>,
    removed: Vec<String>,
}

fn status(root: &Path, asked: Option<&str>) -> Result<StatusReport> {
    let path = root.join(MANIFEST);
    let Ok(text) = std::fs::read_to_string(&path) else {
        bail!(
            "no {MANIFEST} in {} — this repo has no recorded yidam provenance",
            root.display()
        );
    };
    let pin = Pin::parse(&text).with_context(|| format!("{} does not parse", path.display()))?;
    let written = |field: &Option<String>| field.clone().filter(|f| !f.is_empty());
    let recorded = Recorded {
        origin: written(&pin.origin),
        commit: written(&pin.commit),
        committed: written(&pin.committed),
        release: written(&pin.release),
    };
    Ok(StatusReport {
        vendor: compare(root, recorded, asked)?,
    })
}

fn compare(root: &Path, pin: Recorded, asked: Option<&str>) -> Result<Status> {
    let origin = pin.origin.clone().unwrap_or_default();
    let commit = pin.commit.clone().unwrap_or_default();
    let mut out = Status {
        pin,
        against: None,
        state: State::Unreachable,
        behind: None,
        left_behind: None,
        pin_days: None,
        prelude_files: None,
        verbs: None,
        adopt: None,
        named: asked.is_some(),
    };
    let mut clone = Clone::of(root, &origin);

    let (name, target) = match asked {
        Some(name) => {
            let Some(refs) = Refs::read(root, &origin) else {
                return Ok(out);
            };
            let target = match refs.commit(name) {
                Some(sha) => sha,
                None if name == commit => commit.clone(),
                // Not a ref name: a sha, or an expression such as `<tag>~1`, which only
                // history answers.
                None => {
                    let Some(dir) = clone.dir()? else {
                        out.against = Some(Against {
                            name: name.to_string(),
                            commit: None,
                        });
                        out.state = State::NotFetched;
                        return Ok(out);
                    };
                    let Some(sha) = resolve(dir, name) else {
                        bail!("{origin} has no branch, tag or commit named {name}.");
                    };
                    sha
                }
            };
            (name.to_string(), target)
        }
        None => match newest_release(root, &origin) {
            Some(release) => release,
            // An origin with no release at all, a fork for one, has only HEAD to offer.
            None => match Refs::read(root, &origin).and_then(|refs| refs.commit("HEAD")) {
                Some(head) => ("HEAD".to_string(), head),
                None => return Ok(out),
            },
        },
    };
    out.against = Some(Against {
        name: name.clone(),
        commit: Some(target.clone()),
    });
    if target == commit {
        out.state = State::UpToDate;
        return Ok(out);
    }

    let update = "mise run yidam-vendor-update";
    let by_name = format!("YIDAM_REF={name} {update}");
    let adopt = match asked {
        Some(_) => by_name.clone(),
        None => update.to_string(),
    };
    let Some(dir) = clone.dir()? else {
        out.state = State::NotFetched;
        out.adopt = Some(adopt);
        return Ok(out);
    };
    // The order the update task's own checks ask in, so the advice is what it does (#2857).
    if contains(dir, &commit, &target) {
        out.state = State::Ahead;
        return Ok(out);
    }
    if !holds(dir, &commit) {
        out.state = State::PinNotHeld;
        out.adopt = Some(adopt);
        return Ok(out);
    }
    if contains(dir, &target, &commit) {
        out.state = State::Newer;
        out.adopt = Some(adopt);
    } else {
        out.state = State::Diverged;
        out.left_behind = count(dir, &target, &commit);
        out.adopt = Some(by_name);
    }
    out.behind = count(dir, &commit, &target);
    out.pin_days = Git::new(dir)
        .args(["log", "-1", "--format=%at"])
        .rev(&commit)
        .try_run()
        .and_then(|at| at.parse::<i64>().ok())
        .map(|at| (now_secs() - at) / 86_400);
    out.prelude_files = changed(dir, &commit, &target, "yidam/prelude/").map(|files| files.len());
    out.verbs = verbs_moved(dir, &commit, &target);
    Ok(out)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ── the origin, asked without a clone ─────────────────────────────────────────

/// The newest `cli/vX.Y.Z` at `origin`, with the commit it names.
fn newest_release(root: &Path, origin: &str) -> Option<(String, String)> {
    let listing = Git::new(root)
        .args(["ls-remote", "--tags"])
        .revs([origin, "refs/tags/cli/v*"])
        .try_run()?;
    let newest = parse_releases(&listing).pop()?;
    Some((newest.tag, newest.commit))
}

/// An origin's `ls-remote --symref` listing.
struct Refs {
    /// What `HEAD` points at: `refs/heads/main`.
    trunk: Option<String>,
    commits: HashMap<String, String>,
}

impl Refs {
    /// `None` when the origin does not answer.
    fn read(root: &Path, origin: &str) -> Option<Self> {
        let listing = Git::new(root)
            .args(["ls-remote", "--symref"])
            .rev(origin)
            .try_run()?;
        Some(Self::parse(&listing))
    }

    fn parse(listing: &str) -> Self {
        let mut refs = Self {
            trunk: None,
            commits: HashMap::new(),
        };
        for line in listing.lines() {
            match line.split_whitespace().collect::<Vec<_>>()[..] {
                ["ref:", target, "HEAD"] => refs.trunk = Some(target.to_string()),
                [sha, name] => {
                    refs.commits.insert(name.to_string(), sha.to_string());
                }
                _ => {}
            }
        }
        refs
    }

    /// The commit `git checkout <want>` gives in a clone of the origin (#2742).
    ///
    /// By full name, because a pattern given to `ls-remote` matches any path suffix, and
    /// `cli/v0.26.0` answered for `v0.26.0`. A tag beats a branch of the same name, except the
    /// default branch, which a clone holds locally.
    fn commit(&self, want: &str) -> Option<String> {
        let held = |name: &str| self.commits.contains_key(name);
        let (full, tag) = (format!("refs/{want}"), format!("refs/tags/{want}"));
        let branch = format!("refs/heads/{want}");
        let name = if want == "HEAD" || want.starts_with("refs/") {
            want.to_string()
        } else if want.starts_with("heads/") && held(&full) {
            full
        } else if self.trunk.as_deref() != Some(branch.as_str()) && held(&tag) {
            tag
        } else {
            branch
        };
        // An annotated tag's own line names the tag object, and its `^{}` line the commit.
        self.commits
            .get(&format!("{name}^{{}}"))
            .or_else(|| self.commits.get(&name))
            .cloned()
    }
}

// ── the origin's history ──────────────────────────────────────────────────────

/// A clone of the origin, made once and only when the listing is not enough.
struct Clone<'a> {
    root: &'a Path,
    origin: &'a str,
    /// `None` before it was asked for, and `Some(None)` where the clone failed.
    made: Option<Option<Scratch>>,
}

impl<'a> Clone<'a> {
    fn of(root: &'a Path, origin: &'a str) -> Self {
        Self {
            root,
            origin,
            made: None,
        }
    }

    /// The clone's directory, or `None` where the origin could not be cloned.
    fn dir(&mut self) -> Result<Option<&Path>> {
        if self.made.is_none() {
            self.made = Some(self.fetch()?);
        }
        Ok(self
            .made
            .as_ref()
            .and_then(Option::as_ref)
            .map(Scratch::path))
    }

    fn fetch(&self) -> Result<Option<Scratch>> {
        if self.shallow() {
            return Ok(None);
        }
        let scratch = Scratch::new("vendor-status")?;
        let cloned = Git::new(self.root)
            .for_scratch()
            .args(["clone", "--quiet", "--filter=blob:none", "--no-checkout"])
            .revs([self.origin.as_ref(), scratch.path().as_os_str()])
            .succeeded();
        Ok(cloned.then_some(scratch))
    }

    /// Whether the origin is a local repository cloned with `--depth`, said on stderr.
    ///
    /// `git clone --filter=blob:none` against one never finishes: each promisor fetch starts
    /// another, until the machine runs out of processes (#2175).
    fn shallow(&self) -> bool {
        let path = self.origin.strip_prefix("file://").unwrap_or(self.origin);
        let dir: PathBuf = self.root.join(path);
        let shallow = !path.is_empty() && dir.is_dir() && crate::git::is_shallow(&dir);
        if shallow {
            crate::stderr::log_line!(
                "{} is a shallow clone, and cloning it with --filter=blob:none never finishes \
                 (#2175).\n  Fetch its full history first: git -C {path} fetch --unshallow",
                self.origin
            );
        }
        shallow
    }
}

/// `name` as a commit of the clone: a sha, an expression, or a branch of the origin.
fn resolve(dir: &Path, name: &str) -> Option<String> {
    [name.to_string(), format!("refs/remotes/origin/{name}")]
        .iter()
        .find_map(|n| {
            Git::new(dir)
                .args(["rev-parse", "--verify", "--quiet"])
                .rev(format!("{n}^{{commit}}"))
                .try_run()
        })
}

fn holds(dir: &Path, commit: &str) -> bool {
    Git::new(dir)
        .args(["cat-file", "-e"])
        .rev(format!("{commit}^{{commit}}"))
        .succeeded()
}

/// Whether `whole`'s history has `part` in it.
fn contains(dir: &Path, whole: &str, part: &str) -> bool {
    Git::new(dir)
        .args(["merge-base", "--is-ancestor"])
        .revs([part, whole])
        .succeeded()
}

/// How many commits `to` has that `from` does not.
fn count(dir: &Path, from: &str, to: &str) -> Option<u64> {
    Git::new(dir)
        .args(["rev-list", "--count"])
        .rev(format!("{from}..{to}"))
        .try_run()?
        .parse()
        .ok()
}

fn changed(dir: &Path, from: &str, to: &str, under: &str) -> Option<Vec<String>> {
    Git::new(dir)
        .args(["diff", "--name-only"])
        .revs([from, to])
        .paths([under])
        .nul_fields()
        .ok()
}

/// The verbs the closed commit vocabulary gains and loses between two commits.
///
/// The one part of a move that costs a repository something it cannot take back: it has written
/// history against the old list. `None` where the list is the same.
fn verbs_moved(dir: &Path, from: &str, to: &str) -> Option<Verbs> {
    const GRAPH: &str = "yidam/prelude/GRAPH.md";
    if changed(dir, from, to, GRAPH)?.is_empty() {
        return None;
    }
    let at = |commit: &str| -> BTreeSet<String> {
        let text = Git::new(dir)
            .args(["cat-file", "blob"])
            .rev(format!("{commit}:{GRAPH}"))
            .try_run()
            .unwrap_or_default();
        let rows = parse_when_column(&text);
        rows.into_iter().map(|(verb, _)| verb).collect()
    };
    let (before, after) = (at(from), at(to));
    let verbs = Verbs {
        added: after.difference(&before).cloned().collect(),
        removed: before.difference(&after).cloned().collect(),
    };
    (!verbs.added.is_empty() || !verbs.removed.is_empty()).then_some(verbs)
}

// ── the text ──────────────────────────────────────────────────────────────────

/// The report as `yidam-vendor-status`'s own shell prints it, line for line.
fn render(s: &Status) -> String {
    let mut out = String::new();
    let or = |field: &Option<String>| field.clone().unwrap_or_else(|| "unrecorded".to_string());
    let origin = or(&s.pin.origin);
    let _ = writeln!(out, "origin    {origin}");
    let _ = writeln!(
        out,
        "pinned    {} (release {}, committed {})",
        or(&s.pin.commit),
        or(&s.pin.release),
        or(&s.pin.committed)
    );
    let Some(Against { name, commit }) = &s.against else {
        out.push_str("remote    unreachable — cannot compare\n");
        return out;
    };
    let Some(commit) = commit else {
        let _ = writeln!(
            out,
            "remote    could not fetch {origin} to resolve {name} — cannot compare"
        );
        return out;
    };
    let _ = writeln!(out, "{name}  {commit}\n");
    let adopt = s.adopt.as_deref().unwrap_or_default();
    let mut since = "changed since the pin";
    match s.state {
        State::UpToDate => out.push_str("up to date\n"),
        State::Ahead => {
            let _ = writeln!(
                out,
                "pinned ahead of {name} — nothing to adopt until a newer release"
            );
        }
        State::NotFetched | State::Unreachable => {
            let _ = writeln!(out, "{name} is not the pin — run '{adopt}' to adopt it");
            let _ = writeln!(out, "(could not fetch {origin} for detail)");
        }
        State::PinNotHeld => {
            let _ = writeln!(
                out,
                "cannot compare {name} with the pin — {origin} does not hold the pinned commit"
            );
            let _ = writeln!(
                out,
                "run '{adopt}' to adopt {name}; it cannot tell whether that moves this \
                 repository back"
            );
        }
        State::Newer => {
            let _ = writeln!(
                out,
                "{name} is newer than the pin — run '{adopt}' to adopt it"
            );
        }
        State::Diverged => {
            since = "differ from the pin";
            let _ = writeln!(
                out,
                "{name} has diverged from the pin — the pin has {} commit(s) that {name} does \
                 not contain",
                s.left_behind.unwrap_or(0)
            );
            let _ = writeln!(out, "run '{adopt}' to adopt it and leave them behind");
            if !s.named {
                out.push_str("(without YIDAM_REF the update task refuses this move)\n");
            }
        }
    }
    if let Some(days) = s.pin_days {
        let _ = writeln!(
            out,
            "\nbehind    {} commit(s), pinned {days} day(s) ago",
            s.behind.unwrap_or(0)
        );
    }
    if let Some(files) = s.prelude_files {
        let _ = writeln!(out, "prelude   {files} file(s) {since}");
    }
    if let Some(verbs) = &s.verbs {
        out.push_str("\nthe closed commit vocabulary moved:\n");
        for (sign, list) in [("+", &verbs.added), ("-", &verbs.removed)] {
            for verb in list {
                let _ = writeln!(out, "  {sign} {verb}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Refs;

    #[test]
    fn a_ref_is_read_by_full_name_and_a_tag_by_its_commit() {
        let refs = Refs::parse(
            "ref: refs/heads/main\tHEAD\n\
             c3\tHEAD\n\
             c2\trefs/heads/both\n\
             c3\trefs/heads/main\n\
             c1\trefs/tags/both\n\
             t9\trefs/tags/cli/v0.9.0\n\
             c2\trefs/tags/cli/v0.9.0^{}\n\
             c1\trefs/tags/main\n",
        );
        for (want, commit) in [
            ("HEAD", Some("c3")),
            // The default branch beats a tag of its name, and any other branch loses to one.
            ("main", Some("c3")),
            ("both", Some("c1")),
            ("heads/both", Some("c2")),
            ("refs/heads/both", Some("c2")),
            ("cli/v0.9.0", Some("c2")),
            ("refs/tags/cli/v0.9.0", Some("c2")),
            // A suffix of a name is not the name.
            ("v0.9.0", None),
            ("nope", None),
        ] {
            assert_eq!(refs.commit(want).as_deref(), commit, "{want}");
        }
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;

    use super::{StatusArgs, VendorArgs, VendorCommand};
    use crate::cmd::args::{declared, FORMAT_DECLARED, ROOT_DECLARED};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: VendorArgs,
    }

    #[derive(Parser)]
    struct StatusHarness {
        #[command(flatten)]
        args: StatusArgs,
    }

    #[test]
    fn status_parses_under_the_group_and_the_group_alone_is_refused() {
        let parse = |argv: &[&str]| {
            Harness::try_parse_from(std::iter::once("vendor").chain(argv.iter().copied()))
                .map(|h| h.args.sub)
        };
        let VendorCommand::Status(args) = parse(&["status", "--ref=-x"]).unwrap();
        assert_eq!(args.git_ref.as_deref(), Some("-x"));
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn status_declares_these_and_no_more() {
        let own = "--ref <REF> — Compare the pin with this tag, branch or commit, not the newest \
                   `cli/v*` release";
        assert_eq!(
            declared::<StatusHarness>(),
            [own, ROOT_DECLARED, FORMAT_DECLARED]
        );
        let _ = |h: StatusHarness| h.args;
    }
}
