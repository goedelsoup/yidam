//! What this repository knows about the git repository it sits in.
//!
//! Two layers, and the split is #929's: [`run`] owns *how* git is invoked — the directory,
//! the environment, the pinned config, where a revision may appear — and this module owns
//! *what is asked*, as functions whose names are questions a corpus has. Nothing outside
//! [`run`] spawns git, and `tests/suite/git_spawns.rs` holds that.

pub(crate) mod argument;
pub(crate) mod asked;
#[cfg(test)]
pub(crate) mod fixture;
mod listing;
pub mod run;
pub(crate) mod subjects;

use std::path::Path;

use anyhow::Result;

pub(crate) use listing::{named_changes, object_header, patch_path, raw_changes, RawChange};
pub use run::Git;
pub(crate) use run::GIT_LOCATION_VARS;

/// The identity a commit yidam writes for command `cmd` carries: `("yidam <cmd>", "<cmd>@yidam")`.
///
/// One definition of a format that was spelled out per command, so that what `cmd` is the
/// author of is the only thing a call site says.
pub(crate) fn author(cmd: &str) -> Author {
    Author {
        name: format!("yidam {cmd}"),
        email: format!("{cmd}@yidam"),
    }
}

/// An identity as [`author`] makes it. [`Author::pair`] lends it as the `(name, email)` pair
/// the commit writers take.
pub(crate) struct Author {
    pub name: String,
    pub email: String,
}

impl Author {
    pub(crate) fn pair(&self) -> (&str, &str) {
        (&self.name, &self.email)
    }
}

#[cfg(test)]
mod author_tests {
    #[test]
    fn author_is_name_and_email_per_command() {
        assert_eq!(
            super::author("propose").pair(),
            ("yidam propose", "propose@yidam")
        );
    }
}

/// Hash of the root (genesis) commit.
///
/// `git log --reverse --max-count=1` does NOT work for this: git applies the
/// count limit before reversing, returning the newest commit instead.
///
/// Public because it is the only identity every corpus has and no two corpora share. The RDF
/// export names its subjects with it — a declared package name would be readable and **zero of
/// sixteen corpora declare one**, so a subject built on it would have said `local` for all
/// sixteen and left RFC-0032 §2's collision exactly where it was.
///
/// **`None` unless `root` is the top of its own repository**, and that is the whole of #792.
/// Git walks *up*, so a corpus that is not itself a repository was described by whichever
/// repository encloses it — and every corpus nested in one host got the host's answer. All four
/// corpora under `examples/` minted subjects as `urn:yidam:094509a128f4`, which is this
/// template's own root commit, so their four `owl:Ontology` resources were one resource
/// asserting four different labels. A constant shared by every corpus inside a host is exactly
/// the conflation §2 exists to prevent, arriving through the code that implements it.
///
/// **Why refuse rather than fall back to the corpus's own first commit.** "The earliest commit
/// touching this directory" is available, is unique per corpus, and would have kept those four
/// exports working with four distinct identities. It also *changes* when the corpus is moved out
/// of its host into a repository of its own, and a published subject must not change — which is
/// the argument [`crate::model::Provenance::genesis_hash`] already makes against a declared
/// nickname. Refusing has the opposite shape: extracting a nested corpus gives it an identity it
/// did not have, and nothing that was already published moves.
///
/// Everything derived from this follows it. [`genesis_date`] and [`genesis_message`] both start
/// here, so a nested corpus no longer reports its host's genesis date as its own age, or the
/// host's genesis message as its domain.
///
/// **A shallow clone has no genesis to name**, and this refuses rather than naming the wrong one —
/// see [`is_shallow`] for what it answered before.
pub fn genesis_hash(root: &Path) -> Option<String> {
    if !is_repository_root(root) || is_shallow(root) {
        return None;
    }
    Git::new(root)
        .args(["rev-list", "--max-parents=0"])
        .rev("HEAD")
        .lines()?
        .into_iter()
        .next()
        .filter(|s| !s.is_empty())
}

/// Does this repository hold its whole history, or a truncated slice of it?
///
/// **The distinction is invisible in the answer git gives.** In a `--depth 1` clone,
/// `rev-list --max-parents=0 HEAD` reports the *boundary* commit — the one whose parents the
/// clone does not have — and that commit looks exactly like a root commit from the inside. So a
/// corpus asked for its genesis gets back the date of whatever was checked out, with no error and
/// no sentinel. Measured on `allen-county-ohio` at one commit: a full clone reported
/// `genesis 2026-08-28`, a `--depth 1` clone of the same commit reported `2026-09-07`.
///
/// That is worse than an absent value in two ways. It reads as plausible, and it is a *different*
/// answer in each checkout of one commit — which is what makes it fail the contract a REGEN block
/// is held to (#647). [`genesis_hash`] returns `None` here instead, so every consumer that already
/// handles an unknown genesis — the bundle manifest writes `null`, `doctor`'s shadow detection
/// stays silent, `genesis_date` says [`UNKNOWN_COMMIT`] — handles this too.
///
/// Asked through `rev-parse` rather than by looking for `.git/shallow`: a worktree's git dir is a
/// file and a submodule's is elsewhere again, so the path is not one this can construct.
pub fn is_shallow(root: &Path) -> bool {
    Git::new(root)
        .args(["rev-parse", "--is-shallow-repository"])
        .try_run()
        .is_some_and(|s| s == "true")
}

/// The parents of the commit about to be made: `HEAD`, and `MERGE_HEAD` while a merge is open.
///
/// A block committed by the merge is checked against the merge's history, so one read from
/// `HEAD` alone is stale the moment it lands (#2538).
pub(crate) fn next_parents(root: &Path) -> Vec<&'static str> {
    let merging = Git::new(root)
        .args(["rev-parse", "-q", "--verify", "MERGE_HEAD"])
        .succeeded();
    if merging {
        vec!["HEAD", "MERGE_HEAD"]
    } else {
        vec!["HEAD"]
    }
}

/// Does the repository at `root` hold the whole of its history: every commit and every blob?
///
/// What a reading of past revisions has to ask first, and `false` in the three places such a
/// reading would be wrong rather than merely slow.
///
/// - **Not a repository.** There is no history to read.
/// - **A shallow clone.** A boundary commit looks like a root, so it would be named as the
///   commit that wrote everything.
/// - **A partial clone.** It holds the commits and not every blob. An older revision's file
///   would be fetched one blob at a time, and where that fails it reads as a file that was
///   not there.
///
/// A repository with no commit is whole. Its history is empty, which a caller's walk finds
/// out for itself.
pub fn history_is_whole(root: &Path) -> bool {
    let in_repository = Git::new(root)
        .args(["rev-parse", "--git-dir"])
        .try_run()
        .is_some();
    let partial = Git::new(root)
        .args([
            "config",
            "--get-regexp",
            r"^(extensions\.partialclone|remote\..*\.promisor)$",
        ])
        .try_run()
        .is_some_and(|found| !found.is_empty());
    in_repository && !is_shallow(root) && !partial
}

/// Is `root` the top of the git repository it is in, rather than a directory inside one?
///
/// Both sides are canonicalised before comparing, because git answers with a resolved path and
/// the caller's may not be. On macOS `/tmp` is a symlink to `/private/tmp`, so a corpus under a
/// temporary directory compares unequal to itself without this — the test suite is entirely
/// built on such directories, so the naive comparison fails everywhere it is exercised and
/// nowhere a person would look.
///
/// `false` when there is no repository at all: nothing to be the top of.
pub(crate) fn is_repository_root(root: &Path) -> bool {
    let Some(top) = toplevel(Git::new(root)) else {
        return false;
    };
    match (std::fs::canonicalize(root), std::fs::canonicalize(top)) {
        (Ok(a), Ok(b)) => a == b,
        // A path that cannot be resolved is not one we can claim is the repository root.
        _ => false,
    }
}

/// ISO date of the corpus's own genesis commit, or [`UNKNOWN_COMMIT`] when it has none.
///
/// The sentinel used to read `"no commits"`, which was true of the only case that could reach
/// it. Since #792 a second case can: a corpus that is a directory inside a repository has no
/// genesis of *its own* while the tree it sits in has plenty, and telling its author there are
/// no commits would be false. `"unknown"` is true of both, and is the word
/// [`head_commit_short`] already uses for the same absence.
pub fn genesis_date(root: &Path) -> String {
    genesis_hash(root)
        .and_then(|hash| {
            Git::new(root)
                .args(["log", "-1", "--format=%as"])
                .rev(&hash)
                .try_run()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| UNKNOWN_COMMIT.to_string())
}

/// What [`head_commit_short`] answers where there is no commit to name — no git repository,
/// or one with no HEAD yet.
///
/// A named constant because two callers now branch on it: the MCP handshake reports staleness
/// as `null` rather than `false` when this is the commit, and a string literal compared in two
/// files is a contract nobody declared.
pub const UNKNOWN_COMMIT: &str = "unknown";

pub fn head_commit_short(root: &Path) -> String {
    Git::new(root)
        .args(["rev-parse", "--short"])
        .rev("HEAD")
        .try_run()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| UNKNOWN_COMMIT.to_string())
}

pub fn genesis_message(root: &Path) -> String {
    genesis_hash(root)
        .and_then(|hash| {
            Git::new(root)
                .args(["log", "-1", "--format=%B"])
                .rev(&hash)
                .try_run()
        })
        .unwrap_or_default()
}

/// What kind of thing a tracked ref is. The three namespaces are not interchangeable and
/// counting them as one is what [`active_phase_count`] used to do.
///
/// A derived repository reported **26 active phase(s)** while holding exactly one phase. The
/// 26 were three elector positions and twenty-three settled evolutions; its twenty-seven
/// `phase/*` refs — the namespace [`PHASES.md`] actually defines a phase in — were not read
/// at all. Two of those errors cancel into a plausible-looking number, which is why this is
/// typed rather than left to a prefix test at each call site.
///
/// [`PHASES.md`]: https://github.com/rigpai/yidam/blob/main/yidam/prelude/PHASES.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    /// `ma/<elector>` — a standing elector position. Long-lived by design: divergence from
    /// the baseline is its purpose, so it is never settled and never counted as a phase.
    Position,
    /// `rigpa/<evolution>` — a resolution branch. Bounded; settles onto the baseline.
    Evolution,
    /// `phase/<name>` — a bounded investigation. Settles onto the baseline, and PHASES.md
    /// prescribes deleting the ref afterwards.
    Phase,
}

impl RefKind {
    /// Whether this kind is bounded work that ends by settling onto the baseline.
    ///
    /// A position is not: an elector's ref is *meant* to sit ahead of the baseline forever,
    /// so asking whether it has been merged is a category error rather than a hygiene check.
    pub fn settles(self) -> bool {
        matches!(self, Self::Evolution | Self::Phase)
    }
}

/// A tracked inquiry ref: a branch under `ma/*`, `rigpa/*` or `phase/*`, wherever it lives.
#[derive(Debug, PartialEq, Eq)]
pub struct PhaseRef {
    /// The ref, with any remote prefix removed: `ma/substrate-survey`.
    pub name: String,
    /// The ref to read for it — the local branch when there is one, else the
    /// remote-tracking ref. Never assume this equals `name`.
    pub git_ref: String,
    /// Which namespace it belongs to.
    pub kind: RefKind,
}

fn kind_of(name: &str) -> Option<RefKind> {
    match name.split_once('/')? {
        ("ma", _) => Some(RefKind::Position),
        ("rigpa", _) => Some(RefKind::Evolution),
        ("phase", _) => Some(RefKind::Phase),
        _ => None,
    }
}

fn is_phase(name: &str) -> bool {
    kind_of(name).is_some()
}

/// The names of this repository's remotes. One may hold a slash: `team/origin`.
pub(crate) fn remotes(root: &Path) -> Vec<String> {
    Git::new(root).arg("remote").lines().unwrap_or_default()
}

/// The branch a remote-tracking ref holds: `ma/foo` for `origin/ma/foo`.
///
/// A ref does not say where its remote's name ends, so `remotes` does (#2921). The longest one
/// that fits is taken. A ref of no remote listed there, such as one `update-ref` wrote, is read
/// as if its remote's name were the first segment.
pub(crate) fn tracked_branch<'a>(tracking: &'a str, remotes: &[String]) -> Option<&'a str> {
    remotes
        .iter()
        .filter_map(|r| tracking.strip_prefix(r.as_str())?.strip_prefix('/'))
        .min_by_key(|branch| branch.len())
        .or_else(|| tracking.split_once('/').map(|(_, branch)| branch))
}

/// Reduce `git for-each-ref --format=%(refname:short) refs/heads refs/remotes` to phases.
/// `remotes` is [`remotes`].
///
/// Deduped by name, because `ma/foo` and `origin/ma/foo` are one phase seen from two
/// sides. Local wins: it is the ref whose tip somebody is actually moving. Sorted, because
/// this feeds a committed REGEN block and an unstable order is a diff on every run.
pub(crate) fn parse_phase_refs(out: &str, remotes: &[String]) -> Vec<PhaseRef> {
    let mut by_name: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        // A local branch is already its own name. A remote-tracking ref carries the remote
        // in front — `origin/ma/foo` — and names the same phase. `origin/HEAD`
        // and every ordinary branch fall through both arms and are skipped.
        let name = if is_phase(line) {
            line
        } else {
            match tracked_branch(line, remotes) {
                Some(branch) if is_phase(branch) => branch,
                _ => continue,
            }
        };
        let entry = by_name
            .entry(name.to_string())
            .or_insert_with(|| line.to_string());
        if line == name {
            *entry = line.to_string();
        }
    }
    by_name
        .into_iter()
        .filter_map(|(name, git_ref)| {
            let kind = kind_of(&name)?;
            Some(PhaseRef {
                name,
                git_ref,
                kind,
            })
        })
        .collect()
}

/// Every active phase, read from local **and** remote-tracking refs.
///
/// This read `git branch --list` — local only — and that made it unusable for the thing it
/// feeds. `actions/checkout` creates exactly one local branch, so CI counted 0 against a
/// repository holding 24, and [`crate::cmd::status`] writes that count into a REGEN block:
/// the committed block and the regenerated one disagreed on every push, and the graph gate
/// failed regardless of what the commit contained. A derived repository ran that way for an
/// extended period and shipped a local stopgap.
///
/// The contract this now keeps, which is the one anything feeding a REGEN block owes:
/// **the same bytes in a fresh clone as on a developer machine.**
///
/// Two consequences, both deliberate. A phase held only on an unpushed local branch is
/// still counted here but will not be counted in CI — push it, or accept the disagreement.
/// And a developer whose remote-tracking refs are stale sees what their last fetch saw.
pub fn phase_refs(root: &Path) -> Vec<PhaseRef> {
    read_phase_refs(root).unwrap_or_default()
}

/// A failure as a finding can carry it: the subcommand and git's own words.
///
/// The runner's error names the whole invocation, which holds the absolute path of the
/// corpus. A finding's text is written into the baseline, where that path would differ on
/// every machine. Where git died of an earlier failure, as a partial clone does when it cannot
/// fetch, the last thing it said is the one about this call.
pub(crate) fn said(call: &str, why: &anyhow::Error) -> anyhow::Error {
    let root = why.root_cause().to_string();
    let words = root
        .split_once(" failed: ")
        .map_or(root.as_str(), |(_, w)| w)
        .trim();
    let last = words.rfind("\nfatal: ").map_or(words, |at| &words[at..]);
    anyhow::anyhow!("`git {call}` failed: {}", last.trim())
}

/// [`phase_refs`], or why git could not list them (#3106).
///
/// Git leaves a ref it cannot read out of the listing, warns, and exits zero. Where that is an
/// inquiry branch the listing is short by it, and this is an error (#3138).
pub(crate) fn read_phase_refs(root: &Path) -> Result<Vec<PhaseRef>> {
    let out = Git::new(root)
        .args([
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
            "refs/remotes",
        ])
        .output()?;
    let heard = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        anyhow::bail!("git for-each-ref failed: {}", heard.trim());
    }
    let remotes = remotes(root);
    let broken = heard.lines().find(|line| {
        line.rsplit_once(" refs/").is_some_and(|(_, name)| {
            let short = name
                .strip_prefix("heads/")
                .or(name.strip_prefix("remotes/"));
            short.is_some_and(|short| !parse_phase_refs(short, &remotes).is_empty())
        })
    });
    if let Some(line) = broken {
        anyhow::bail!("git for-each-ref failed: {}", with_remedy(line.trim()));
    }
    Ok(parse_phase_refs(
        &String::from_utf8_lossy(&out.stdout),
        &remotes,
    ))
}

/// Git's warning about a ref it cannot read, and how to clear it.
///
/// `git update-ref -d`, `git branch -d` and `git fetch --prune` all fail on a ref file that is
/// empty, so the file is what to delete. It is named under the git common directory and not in
/// full, for the reason [`said`] leaves the corpus's path out. A local branch's own reflog
/// cannot be shown either while its ref is broken, so the message names the log's file.
fn with_remedy(warning: &str) -> String {
    let Some((_, name)) = warning.rsplit_once(" refs/") else {
        return warning.to_string();
    };
    let delete = format!("delete the file `refs/{name}`");
    let at = "in the directory `git rev-parse --git-common-dir` prints";
    if name.starts_with("remotes/") {
        return format!(
            "{warning}. To clear it, {delete} {at}. The next `git fetch` restores the branch if \
             the remote still has it"
        );
    }
    // The commit first: deleting the file is what loses the last pointer to it.
    format!(
        "{warning}. This is a local branch, so first look its commit up in the reflog: the last \
         line of `logs/refs/{name}` {at}, or `git reflog`. Then {delete} there to clear it"
    )
}

/// The branch bounded work settles onto: `main` if it exists, else `master`.
///
/// For the text of a hint, where `None` is a placeholder. What decides anything asks
/// [`read_base_branch`].
pub(crate) fn base_branch(root: &Path) -> Option<String> {
    ["main", "master"]
        .into_iter()
        .find(|name| names_commit(root, name).unwrap_or(false))
        .map(str::to_string)
}

/// [`base_branch`], or why git could not say which there is (#3106).
pub(crate) fn read_base_branch(root: &Path) -> Result<Option<String>> {
    for name in ["main", "master"] {
        if names_commit(root, name)? {
            return Ok(Some(name.to_string()));
        }
    }
    Ok(None)
}

/// Whether `rev` names an object here. `rev-parse --quiet` exits 1 where it names none, which
/// is an answer; any other failure is not one.
pub(crate) fn names_commit(root: &Path, rev: &str) -> Result<bool> {
    let out = Git::new(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(rev)
        .output()?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => anyhow::bail!(
            "git rev-parse failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

/// The baseline, and every ref already an ancestor of it, read in one `for-each-ref`.
///
/// This was a `merge-base --is-ancestor` per ref, which on a corpus of two hundred refs was
/// two hundred processes on every `cycle` (#2261). `--merged=<base>` asks the same question of
/// every ref at once, and it prints `%(refname:short)`, the spelling [`phase_refs`] gives
/// `git_ref`, so the answer is a lookup.
#[derive(Debug, Default)]
pub(crate) struct Baseline {
    /// The branch bounded work settles onto, from [`base_branch`].
    pub name: Option<String>,
    merged: std::collections::HashSet<String>,
    /// `git cherry`'s answer for each unsettled bounded ref, read in one pass by
    /// [`Baseline::read_cherries`]. A ref absent here is asked on its own (#2292).
    cherries: std::collections::HashMap<String, Cherry>,
}

impl Baseline {
    /// Read the baseline and its ancestry, or an empty one where there is no baseline. An error
    /// where git could not say: read as empty, every branch that landed is one in flight (#3138).
    pub fn read(root: &Path) -> Result<Self> {
        let base = read_base_branch(root).map_err(|why| said("rev-parse", &why))?;
        Self::at(root, base)
    }

    /// The same, of the branch `name`: an elector's position is a baseline too.
    fn at(root: &Path, name: Option<String>) -> Result<Self> {
        let merged = match name.as_deref() {
            Some(b) => Git::new(root)
                .arg("for-each-ref")
                .arg(format!("--merged={b}"))
                .args(["--format=%(refname:short)", "refs/heads", "refs/remotes"])
                .run()
                .map_err(|why| said("for-each-ref", &why))?,
            None => String::new(),
        };
        Ok(Self {
            name,
            merged: merged.lines().map(str::to_string).collect(),
            cherries: Default::default(),
        })
    }

    /// Answer [`is_rewritten`]'s `git cherry` for every ref of `refs` that will ask it, in one
    /// pass rather than one `cherry` each (#2292).
    ///
    /// Only where that pays: the pass is [`CHERRY_BATCH_PROCESSES`] processes whatever the
    /// count, and a `cherry` each is one. Below that a ref still asks on its own, and so does
    /// every ref when the pass cannot answer (no common ancestor, a ref that does not resolve).
    pub fn read_cherries<'a>(&mut self, root: &Path, refs: impl IntoIterator<Item = &'a PhaseRef>) {
        let Some(base) = self.name.clone() else {
            return;
        };
        let asking: Vec<&str> = refs
            .into_iter()
            .filter(|r| r.kind.settles() && !self.is_settled(&r.git_ref) && r.git_ref != base)
            .map(|r| r.git_ref.as_str())
            .collect();
        if asking.len() <= CHERRY_BATCH_PROCESSES {
            return;
        }
        if let Some(cherries) = cherry_batch(root, &base, &asking) {
            self.cherries = cherries;
        }
    }

    /// Whether `git_ref` is already an ancestor of the baseline — its work landed.
    ///
    /// A repository with no baseline branch has nothing to have settled onto, so everything
    /// reads as unsettled. That is the honest answer during bootstrap, before `main` exists.
    ///
    /// **Ancestry is the whole test, and it is only true of the merge PHASES.md prescribes.**
    /// Two of GitHub's three merge buttons write a single-parent commit onto the baseline and
    /// leave the branch tip where it was, so this is false for them permanently.
    /// [`is_rewritten`] is the second question, asked only when this one says no.
    fn is_settled(&self, git_ref: &str) -> bool {
        self.name.as_deref().is_some_and(|b| b != git_ref) && self.merged.contains(git_ref)
    }
}

/// The baseline of each inquiry ref: the one its phase record names, or the repository's (#2840).
///
/// In a collective repository a phase begins from an elector's `ma/<name>` and settles back onto
/// it, so one comparison with `main` reads a phase that landed where it should as still active.
#[derive(Debug, Default)]
pub(crate) struct Baselines {
    /// [`base_branch`]'s, for every ref whose record names no position.
    default: Baseline,
    /// Every other baseline a record names, by the ref it is read from.
    positions: std::collections::HashMap<String, Baseline>,
    /// A phase's ref to the position's, for those that have one.
    of: std::collections::HashMap<String, String>,
}

impl Baselines {
    /// Read the baseline of every ref of `refs`, where `recorded` maps a ref to the baseline its
    /// record names.
    ///
    /// A fixed number of processes for each distinct baseline, whatever the number of refs. The
    /// position is read where [`phase_refs`] found it, so a fresh clone that holds it only as
    /// `origin/ma/<name>` answers as the elector's own clone does. One that is nowhere, because
    /// it was renamed or deleted, leaves the repository's own baseline to compare with.
    pub fn read(
        root: &Path,
        refs: &[PhaseRef],
        recorded: &std::collections::HashMap<String, String>,
    ) -> Result<Self> {
        let of: std::collections::HashMap<String, String> = recorded
            .iter()
            .filter_map(|(phase, name)| {
                let position = refs
                    .iter()
                    .find(|r| r.kind == RefKind::Position && r.name == *name)?;
                Some((phase.clone(), position.git_ref.clone()))
            })
            .collect();
        let mut default = Baseline::read(root)?;
        default.read_cherries(root, refs.iter().filter(|r| !of.contains_key(&r.git_ref)));
        let mut positions = std::collections::HashMap::new();
        for name in of.values() {
            if positions.contains_key(name) {
                continue;
            }
            let mut base = Baseline::at(root, Some(name.clone()))?;
            let onto = |r: &&PhaseRef| of.get(&r.git_ref) == Some(name);
            base.read_cherries(root, refs.iter().filter(onto));
            positions.insert(name.clone(), base);
        }
        Ok(Self {
            default,
            positions,
            of,
        })
    }

    /// Whether `git_ref` is compared with the position its record names, and not by default.
    pub fn is_recorded(&self, git_ref: &str) -> bool {
        self.of.contains_key(git_ref)
    }

    /// The baseline `git_ref` settles onto.
    pub fn of(&self, git_ref: &str) -> &Baseline {
        self.of
            .get(git_ref)
            .and_then(|name| self.positions.get(name))
            .unwrap_or(&self.default)
    }
}

fn git_lines(root: &Path, args: &[&str]) -> Option<Vec<String>> {
    Git::new(root).args(args).lines()
}

/// Has `git_ref`'s work reached the baseline by a merge that rewrote its commits?
///
/// Asked only of a ref that failed [`Baseline::is_settled`], because **ancestry is only true of
/// the merge `PHASES.md` prescribes** — `--no-ff`, keeping the synthesis event. GitHub's *Rebase
/// and merge*
/// and *Squash and merge* both write a single-parent commit onto the baseline and leave the branch
/// tip untouched, so the ancestry test is false and stays false. The phase then reads `active`
/// forever, and nothing done inside the repository can change it: one derived repository reached
/// **22 phases** that way, every one of them complete, and a whole phase spent writing the
/// prescribed `phase:` commits did not move the number, because the number is computed over refs.
///
/// **Two tests, because the two strategies are not detectable the same way.** Measured on a
/// fixture built with each of git's three merges:
///
/// | strategy | ancestor of base | `git cherry` | touched files agree |
/// |---|---|---|---|
/// | `merge --no-ff` (prescribed) | **yes** | — | — |
/// | rebase merge | no | all `-` | yes |
/// | squash merge | no | all `+` | **yes** |
/// | genuinely in flight | no | `+` | no |
/// | partially merged | no | `-+` | no |
///
/// `git cherry` marks a commit `-` when the baseline already holds an equivalent patch, which
/// answers a rebase merge exactly and answers a squash merge **wrongly**: a squash *combines* the
/// patches, so no individual commit of the branch is upstream. That was the case the issue
/// flagged as unsettled, and it is why the second test exists — every file the branch touched
/// agreeing with the baseline is true of both strategies.
///
/// **The residue, stated rather than hidden.** A squash-merged branch whose files the baseline
/// then edits again satisfies neither test, and reads `active`. Closing that needs the branch's
/// *combined* patch-id searched for among the baseline's commits, which is exact and unbounded in
/// cost; this is the cheap 90% and it errs toward `active`, which is the safe direction — calling
/// finished work in-flight is a wrong number, and calling in-flight work finished hides it.
///
/// `known` is the `cherry` answer when [`Baseline::read_cherries`] has it, so the rebase arm
/// costs nothing here; without it this asks `git cherry` itself.
fn is_rewritten(root: &Path, git_ref: &str, base: Option<&str>, known: Option<Cherry>) -> bool {
    let Some(base) = base else { return false };
    if base == git_ref {
        return false;
    }
    let Some(cherry) = known.or_else(|| cherry_one(root, base, git_ref)) else {
        return false;
    };
    match cherry {
        // A ref with no commits of its own has nothing to have been rewritten. `ref_state`
        // cannot reach this — such a ref is an ancestor of the baseline, so `is_settled`
        // claimed it — but the arm is load-bearing rather than defensive: "every commit is
        // upstream" over no commits is **vacuously true**, so without it a ref carrying nothing
        // would report as settled.
        Cherry::Empty => return false,
        // Rebase merge: every commit on the branch has an equivalent patch upstream.
        Cherry::AllUpstream => return true,
        Cherry::SomeNew => {}
    }

    // Squash merge: the branch introduces no file content the baseline lacks. Only the files it
    // changed are compared, so other work on the baseline masks nothing. Named from the top.
    //
    // Two listings compared here, and not the files passed back to git as pathspecs: git would
    // read `a*.yml` as a pattern, an exported `GIT_LITERAL_PATHSPECS` would turn off what
    // escapes it, and enough files do not fit on a command line (#2915).
    let Some(merge_base) = git_lines(root, &["merge-base", base, git_ref])
        .and_then(|l| l.first().cloned())
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let differ = |from: &str, renames: &[&str]| {
        Git::new(root)
            .args(["diff", "--name-only", "--no-relative"])
            .args(renames)
            .revs([from, git_ref])
            .nul_fields()
    };
    let Ok(files) = differ(&merge_base, &[]) else {
        return false;
    };
    if files.is_empty() {
        return false;
    }
    // Without renames: one names the new path alone, and the old one differs too.
    let Ok(apart) = differ(base, &["--no-renames"]) else {
        return false;
    };
    let apart: std::collections::HashSet<String> = apart.into_iter().collect();
    !files.iter().any(|f| apart.contains(f))
}

/// What `git cherry <base> <ref>` says of a ref, as far as [`is_rewritten`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cherry {
    /// No commit of its own (merges aside): nothing listed.
    Empty,
    /// Every commit marked `-`: the baseline holds an equivalent patch for each.
    AllUpstream,
    /// At least one `+`.
    SomeNew,
}

/// `git cherry <base> <git_ref>` for one ref, or `None` when git refused.
fn cherry_one(root: &Path, base: &str, git_ref: &str) -> Option<Cherry> {
    let lines = git_lines(root, &["cherry", base, git_ref])?;
    Some(if lines.is_empty() {
        Cherry::Empty
    } else if lines.iter().all(|l| l.starts_with('-')) {
        Cherry::AllUpstream
    } else {
        Cherry::SomeNew
    })
}

/// How many processes [`cherry_batch`] starts: `rev-parse`, `merge-base`, `log` and
/// `patch-id`. A batch of more refs than this is cheaper than a `cherry` each.
const CHERRY_BATCH_PROCESSES: usize = 4;

/// `git cherry <base> <ref>` for every ref of `refs`, from one walk (#2292).
///
/// `cherry` compares the patch-id of each non-merge commit in `<base>..<ref>` against those of
/// the non-merge commits in `<ref>..<base>`. Both sides of every ref lie in the commits
/// reachable from the baseline or any ref and not from all of them, which is the one
/// `log <base> <refs> ^<octopus merge base>` here. That walk gives each commit's parents, so
/// each ref's two sides are computed from the graph, and `patch-id --stable` gives every
/// commit's id in one process. The diff options are `cherry`'s own: no rename detection, and
/// `--full-index --binary` so a binary file is compared by content rather than by name.
///
/// A commit `patch-id` prints nothing for changed nothing. `cherry` gives every such commit
/// the same id, so here they share one too.
///
/// `None` when any step fails, including histories with no common ancestor, where the walk
/// would be the whole of every history; the caller then asks each ref on its own.
fn cherry_batch(
    root: &Path,
    base: &str,
    refs: &[&str],
) -> Option<std::collections::HashMap<String, Cherry>> {
    use std::collections::{HashMap, HashSet};
    let named: Vec<&str> = std::iter::once(base).chain(refs.iter().copied()).collect();
    // `rev-parse` echoes the separator `revs` puts before the names, as if it were one.
    let tips: Vec<String> = Git::new(root)
        .arg("rev-parse")
        .revs(&named)
        .lines()?
        .into_iter()
        .filter(|l| l != run::END_OF_OPTIONS)
        .collect();
    if tips.len() != named.len() {
        return None;
    }
    let common: Vec<String> = Git::new(root)
        .args(["merge-base", "--octopus", "--all"])
        .revs(&tips)
        .lines()?
        .into_iter()
        .filter(|l| !l.is_empty())
        .map(|l| format!("^{l}"))
        .collect();
    if common.is_empty() {
        return None;
    }
    let log = Git::new(root)
        .args([
            "log",
            "-p",
            "--root",
            "--no-diff-merges",
            "--no-renames",
            "--full-index",
            "--binary",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--format=commit %H %P",
        ])
        .revs(tips.iter().chain(&common))
        .output()
        .ok()
        .filter(|o| o.status.success())?;

    // Every commit of the walk and its parents. A diff line cannot begin `commit `: each is
    // prefixed with ` `, `+` or `-`, or is a header or binary-patch line that never is.
    let mut parents: HashMap<String, Vec<String>> = HashMap::new();
    for line in String::from_utf8_lossy(&log.stdout).lines() {
        if let Some(rest) = line.strip_prefix("commit ") {
            let mut f = rest.split_whitespace();
            if let Some(sha) = f.next() {
                parents.insert(sha.to_string(), f.map(str::to_string).collect());
            }
        }
    }
    let ids: HashMap<String, String> = Git::new(root)
        .args(["patch-id", "--stable"])
        .stdin(log.stdout)
        .lines()?
        .into_iter()
        .filter_map(|l| {
            let (id, sha) = l.split_once(' ')?;
            Some((sha.to_string(), id.to_string()))
        })
        .collect();

    // What a tip reaches inside the walk. Exact: a commit outside it is reachable from the
    // common ancestor, so everything behind it is outside it too.
    let reach = |tip: &str| -> HashSet<&str> {
        let mut seen = HashSet::new();
        let mut stack = vec![tip];
        while let Some(sha) = stack.pop() {
            let Some((sha, ps)) = parents.get_key_value(sha) else {
                continue;
            };
            if seen.insert(sha.as_str()) {
                stack.extend(ps.iter().map(String::as_str));
            }
        }
        seen
    };
    let single = |sha: &&&str| parents.get(**sha).is_some_and(|p| p.len() <= 1);
    let id = |sha: &str| ids.get(sha).map_or("", String::as_str);

    let from_base = reach(&tips[0]);
    let mut out = HashMap::new();
    for (name, tip) in refs.iter().zip(&tips[1..]) {
        let from_ref = reach(tip);
        let upstream: HashSet<&str> = from_base
            .difference(&from_ref)
            .filter(single)
            .map(|c| id(c))
            .collect();
        let mut own = from_ref.difference(&from_base).filter(single).peekable();
        let answer = if own.peek().is_none() {
            Cherry::Empty
        } else if own.all(|c| upstream.contains(id(c))) {
            Cherry::AllUpstream
        } else {
            Cherry::SomeNew
        };
        out.insert((*name).to_string(), answer);
    }
    Some(out)
}

/// What the tracked refs actually hold, split by the four things they can be.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct PhaseTally {
    /// Bounded work not yet on the baseline — the only number that means "in flight".
    pub active: usize,
    /// Bounded work already merged, whose ref outlived its settlement. PHASES.md
    /// prescribes deleting these; leaving them is the drift this number makes visible.
    pub settled: usize,
    /// Settled by a merge that rewrote its commits, so the ref is not an ancestor of the
    /// baseline and never will be. The same drift as `settled` plus a second fact: the merge did
    /// not keep the synthesis event `PHASES.md` asks for, which is a repository *setting* rather
    /// than anything a phase did.
    ///
    /// Separate from `settled` so the report can say the useful thing. "22 phases were settled
    /// with a button that dissolved the merge commit" names a fix — change the merge strategy —
    /// where "22 settled" reads as ordinary drift and "22 active" is simply false.
    pub rewritten: usize,
    /// Standing elector positions. Neither active work nor drift — a third thing.
    pub positions: usize,
}

/// Every value a phase row's `state` can carry — **not** every value [`ref_state`] returns.
///
/// The roster exists because `report.schema.json` declares `state` as a **closed enum**, and
/// nothing compared the two. Adding `rewritten` widened a vocabulary a validating consumer would
/// have rejected, and every test stayed green — the report golden's fixture has no phase in that
/// state, so the enum was never exercised. A state the code can emit and the schema does not name
/// is a rejected report; one the schema names and the code cannot emit is a branch nobody can
/// take. `report_goldens.rs` reads this and compares both ways.
///
/// `interrupted` is the one member this function cannot produce, and the gap is the shape of
/// RFC-0028 §3 rather than an oversight. A ref's namespace and its relation to the baseline
/// say what a ref *is*; only a phase record says a run resolved a plan and did not finish it.
/// [`crate::cmd::phases::state_of`] ranks the two and emits from both, so the roster a
/// validating consumer is held to is the union — and it is named here, beside the four, so
/// the one test that compares it to the schema keeps reading one list.
pub const REF_STATES: [&str; 5] = ["active", "interrupted", "settled", "rewritten", "position"];

/// The subset of [`REF_STATES`] that [`ref_state`] itself can return.
///
/// Named rather than left implicit because the roster above stopped having one producer. A
/// test asserting *the fixture reaches every state on the roster* was true while there was one
/// source and became a false premise the moment there were two — and the failure it then
/// reports is "your fixture is incomplete", which is not what went wrong. Splitting them keeps
/// both halves closed: this is what a ref's shape can say, and
/// `every_state_on_the_roster_has_a_producer`, beside the phase record, is what stops a member
/// existing that nothing emits.
pub const REF_DERIVED_STATES: [&str; 4] = ["active", "settled", "rewritten", "position"];

/// What a ref currently is, in one word: `active`, `settled`, `rewritten`, or `position`.
///
/// The single classifier. `yidam status` counts these and `yidam phases` prints them, and
/// they must not be able to disagree — a derived repository once held three separate
/// implementations of "does this node cite that source" and only two of them agreed.
///
/// `rewritten` is asked only after `settled` says no, so the prescribed merge costs no extra git
/// invocation. A ref that asks pays one `git cherry`, or nothing when
/// [`Baseline::read_cherries`] answered it, and a genuinely in-flight phase three more for the
/// squash check.
pub(crate) fn ref_state(root: &Path, r: &PhaseRef, base: &Baseline) -> &'static str {
    if !r.kind.settles() {
        "position"
    } else if base.is_settled(&r.git_ref) {
        "settled"
    } else if is_rewritten(
        root,
        &r.git_ref,
        base.name.as_deref(),
        base.cherries.get(&r.git_ref).copied(),
    ) {
        "rewritten"
    } else {
        "active"
    }
}

/// Classify every tracked ref against its baseline, from the same reading `yidam phases` makes.
///
/// This replaced a plain `phase_refs(root).len()`, which counted all three namespaces as
/// active phases while reading none of `phase/*`. See [`RefKind`] for what that cost.
///
/// `refs` and `base` are the caller's: which baseline a ref settles onto is in its phase record,
/// and reading one belongs to the command layer.
pub(crate) fn phase_tally(root: &Path, refs: &[PhaseRef], base: &Baselines) -> PhaseTally {
    let mut tally = PhaseTally::default();
    for r in refs {
        match ref_state(root, r, base.of(&r.git_ref)) {
            "position" => tally.positions += 1,
            "settled" => tally.settled += 1,
            "rewritten" => tally.rewritten += 1,
            _ => tally.active += 1,
        }
    }
    tally
}

/// The top of the repository `git` asks about, or `None` outside one.
///
/// Only the newline git ends its answer with is taken off: a directory name may end in a space
/// (#2952).
pub(crate) fn toplevel(git: Git) -> Option<std::path::PathBuf> {
    let out = git.args(["rev-parse", "--show-toplevel"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let top = text.strip_suffix('\n').unwrap_or(&text);
    (out.status.success() && !top.is_empty()).then(|| top.into())
}

/// Where `root` sits in its git repository: `sub/`, and empty at the top.
///
/// Git reads `<rev>:<path>` from the top of the repository, so this goes in front of a path
/// named from `root`. It is this and not a `./`, because git takes no relative path in a bare
/// repository (#2818). For the paths git prints, `--relative` does the same.
pub(crate) fn prefix(root: &Path) -> String {
    // `.lines()`, not `.run()`: a directory name may start with a space.
    Git::new(root)
        .args(["rev-parse", "--show-prefix"])
        .lines()
        .and_then(|lines| lines.into_iter().next())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::fixture::{git, git_out};
    use super::*;

    // ── #773: a phase merged with a rewriting button is not in flight ─────────

    /// A baseline with one commit, and three phase branches each carrying two commits.
    ///
    /// `merge.ff = true` explicitly: this machine's global config sets it to `false`, which makes
    /// `git merge --squash` refuse with "options '--squash' and '--no-ff' cannot be used
    /// together" — a fixture that silently did not squash, and read as evidence for a while.
    fn phases_repo() -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        super::fixture::init(root);
        git(root, &["config", "merge.ff", "true"]);
        commit_file(root, "base.txt", "one", "genesis: base");
        for name in ["ff", "rebase", "squash", "active", "partial"] {
            git(
                root,
                &["checkout", "-q", "-b", &format!("phase/{name}"), "main"],
            );
            commit_file(
                root,
                &format!("{name}-a"),
                "A",
                &format!("establish: {name} first"),
            );
            commit_file(
                root,
                &format!("{name}-b"),
                "B",
                &format!("establish: {name} second"),
            );
            git(root, &["checkout", "-q", "main"]);
        }
        // Unrelated baseline work, so the file comparison cannot pass by the trees being equal.
        commit_file(root, "other.txt", "x", "chore: unrelated work on main");
        tmp
    }

    fn commit_file(root: &Path, name: &str, body: &str, msg: &str) {
        super::fixture::write(root, name, &format!("{body}\n"));
        super::fixture::commit(root, msg);
    }

    fn rev(root: &Path, r: &str) -> String {
        git_out(root, &["rev-parse", r])
    }

    /// What GitHub's **Rebase and merge** does: rebase onto the baseline, fast-forward the
    /// baseline to it, and **leave the branch tip where it was**. The last part is the defect —
    /// a fixture that rebases the branch itself makes it an ancestor and tests nothing.
    fn rebase_merge(root: &Path, branch: &str) {
        let tip = rev(root, branch);
        git(root, &["checkout", "-q", "--detach", branch]);
        git(root, &["rebase", "-q", "main"]);
        let rebased = rev(root, "HEAD");
        git(root, &["checkout", "-q", "main"]);
        git(root, &["merge", "-q", "--ff-only", &rebased]);
        git(root, &["branch", "-f", branch, &tip]);
    }

    /// What **Squash and merge** does: one commit carrying the combined patch, branch untouched.
    fn squash_merge(root: &Path, branch: &str, msg: &str) {
        git(root, &["merge", "-q", "--squash", branch]);
        git(root, &["commit", "-q", "--no-gpg-sign", "-m", msg]);
    }

    fn state(root: &Path, branch: &str) -> &'static str {
        let r = PhaseRef {
            name: branch.to_string(),
            git_ref: branch.to_string(),
            kind: RefKind::Phase,
        };
        ref_state(root, &r, &Baseline::read(root).unwrap())
    }

    /// The whole of #773 in one table, over the three merges git can perform.
    ///
    /// `is_settled` asks whether the ref is an ancestor of the baseline, which is true only of
    /// the `--no-ff` merge `PHASES.md` prescribes. GitHub's other two buttons write a
    /// single-parent commit and leave the tip alone, so the phase read `active` — the number
    /// `PhaseTally` documents as *"the only number that means 'in flight'"* — permanently. One
    /// derived repository reached 22 that way, every one complete, and a whole phase spent
    /// writing the prescribed `phase:` commits could not move it, because it is computed over
    /// refs.
    #[test]
    fn a_phase_merged_by_any_of_the_three_buttons_is_not_in_flight() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-edit",
                "-m",
                "phase: ff",
                "phase/ff",
            ],
        );
        rebase_merge(root, "phase/rebase");
        squash_merge(root, "phase/squash", "phase: squash");
        squash_merge(root, "phase/partial", "chore: only the first half");
        // Undo half of the squashed `partial` work, so its branch still holds content the
        // baseline lacks — merged in part is in flight.
        std::fs::remove_file(root.join("partial-b")).unwrap();
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "commit",
                "-q",
                "--no-gpg-sign",
                "-m",
                "chore: drop the second half",
            ],
        );

        assert_eq!(state(root, "phase/ff"), "settled", "the prescribed merge");
        assert_eq!(
            state(root, "phase/rebase"),
            "rewritten",
            "GitHub's rebase button"
        );
        assert_eq!(
            state(root, "phase/squash"),
            "rewritten",
            "GitHub's squash button"
        );
        assert_eq!(state(root, "phase/active"), "active", "never merged");
        assert_eq!(
            state(root, "phase/partial"),
            "active",
            "merged in part only"
        );
    }

    /// The two strategies are not detectable the same way, which is the question the issue left
    /// open. `git cherry` marks a commit `-` when the baseline holds an equivalent patch — exact
    /// for a rebase merge, and **wrong for a squash**, which combines the patches so no
    /// individual commit is upstream. Asserted on the git primitives rather than on
    /// `is_rewritten`, so the measurement the design rests on is itself a test.
    #[test]
    fn cherry_answers_a_rebase_merge_and_not_a_squash() {
        let tmp = phases_repo();
        let root = tmp.path();
        rebase_merge(root, "phase/rebase");
        squash_merge(root, "phase/squash", "phase: squash");

        let marks = |b: &str| {
            git_lines(root, &["cherry", "main", b])
                .unwrap()
                .iter()
                .filter_map(|l| l.chars().next())
                .collect::<String>()
        };
        assert_eq!(
            marks("phase/rebase"),
            "--",
            "a rebase merge is patch-equivalent upstream"
        );
        assert_eq!(
            marks("phase/squash"),
            "++",
            "a squash combines the patches, so no commit of the branch is upstream — this is why \
             `git cherry` alone cannot answer #773"
        );
        // Both are nonetheless settled, by the second test.
        assert_eq!(state(root, "phase/rebase"), "rewritten");
        assert_eq!(state(root, "phase/squash"), "rewritten");
    }

    /// The residue, asserted so it cannot be mistaken for a fix. A squash-merged branch whose
    /// files the baseline then edits again satisfies neither test and reads `active`. Closing it
    /// needs the branch's combined patch-id searched among the baseline's commits — exact and
    /// unbounded in cost. This test is here to make the limit visible and to go red if someone
    /// closes it, which is the moment to delete it.
    #[test]
    fn a_squash_the_baseline_then_edits_is_the_known_residue() {
        let tmp = phases_repo();
        let root = tmp.path();
        squash_merge(root, "phase/squash", "phase: squash");
        assert_eq!(state(root, "phase/squash"), "rewritten", "before the edit");
        commit_file(
            root,
            "squash-a",
            "edited",
            "chore: main edits the same file again",
        );
        assert_eq!(
            state(root, "phase/squash"),
            "active",
            "known residue: with the file changed again neither test can see the merge"
        );
    }

    /// A rebase-merged branch the baseline then edits is **not** in the residue: `git cherry`
    /// still marks its commits `-`, because patch equivalence is a fact about history rather than
    /// about the current tree.
    #[test]
    fn a_rebase_merge_survives_the_baseline_moving_on() {
        let tmp = phases_repo();
        let root = tmp.path();
        rebase_merge(root, "phase/rebase");
        commit_file(
            root,
            "rebase-a",
            "edited",
            "chore: main edits the same file again",
        );
        assert_eq!(state(root, "phase/rebase"), "rewritten");
    }

    /// An elector position is a third thing and must not be swept up by either test. `ma/*` is
    /// *meant* to sit ahead of the baseline forever, so asking whether it settled is a category
    /// error — and its files agreeing with the baseline would otherwise make it `rewritten`.
    #[test]
    fn an_elector_position_is_never_rewritten() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(root, &["branch", "ma/auditor", "phase/rebase"]);
        rebase_merge(root, "phase/rebase");
        let r = PhaseRef {
            name: "ma/auditor".to_string(),
            git_ref: "ma/auditor".to_string(),
            kind: RefKind::Position,
        };
        assert_eq!(
            ref_state(root, &r, &Baseline::read(root).unwrap()),
            "position"
        );
    }

    /// Every state `ref_state` actually returns is on the roster the schema is checked against.
    /// A literal added at the `match` and not to `REF_STATES` would leave the schema comparison
    /// passing over a value it has never seen — the same defect as the enum, one level in.
    #[test]
    fn every_state_ref_state_returns_is_on_the_roster() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-edit",
                "-m",
                "phase: ff",
                "phase/ff",
            ],
        );
        rebase_merge(root, "phase/rebase");
        git(root, &["branch", "ma/auditor", "main"]);
        let mut seen: Vec<&str> = Vec::new();
        for r in phase_refs(root) {
            let st = ref_state(root, &r, &Baseline::read(root).unwrap());
            assert!(
                REF_STATES.contains(&st),
                "`{st}` is not on REF_STATES, so the schema comparison cannot see it"
            );
            if !seen.contains(&st) {
                seen.push(st);
            }
        }
        seen.sort_unstable();
        let mut all = REF_DERIVED_STATES;
        all.sort_unstable();
        assert_eq!(
            seen, all,
            "the fixture must reach every state ref shape can say, or this proves nothing about \
             the ones it misses"
        );
    }

    /// **Half a phase landed is still in flight.** `git cherry` then reports a *mixture* — `-`
    /// for the commit whose patch is upstream, `+` for the one that is not — and the test has to
    /// be `all`, not `any`. With `any` this branch reads `rewritten`, which is the one direction
    /// that matters: it would hide work still in progress behind a count of finished work.
    ///
    /// Built by cherry-picking only the branch's first commit onto the baseline, which is what a
    /// partly-landed phase looks like. An earlier fixture squash-merged the whole branch and then
    /// reverted half, and that produces `++` rather than `-+` — so it left the `all`/`any`
    /// mutation alive.
    #[test]
    fn a_branch_with_only_some_commits_upstream_is_in_flight() {
        let tmp = phases_repo();
        let root = tmp.path();
        let first = rev(root, "phase/partial~1");
        // `cherry-pick` has no `-q`; passing one fails the command rather than quieting it.
        git(root, &["cherry-pick", "--no-gpg-sign", &first]);

        let marks = git_lines(root, &["cherry", "main", "phase/partial"])
            .unwrap()
            .iter()
            .filter_map(|l| l.chars().next())
            .collect::<String>();
        assert_eq!(
            marks, "-+",
            "the fixture must produce a mixture, or it cannot measure `all` against `any`"
        );
        assert_eq!(state(root, "phase/partial"), "active");
    }

    /// The `cherry.is_empty()` guard, exercised directly because `ref_state` cannot reach it: a
    /// ref with no commits of its own is an ancestor of the baseline, so `is_settled` claims it
    /// first. The guard is still load-bearing — `all()` over an empty iterator is **vacuously
    /// true**, so without it a ref carrying nothing would report as settled-by-rewrite.
    #[test]
    fn a_ref_with_no_commits_of_its_own_is_not_rewritten() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(root, &["branch", "alias", "main"]);
        assert!(
            git_lines(root, &["cherry", "main", "alias"])
                .unwrap()
                .is_empty(),
            "the fixture must produce an empty cherry, or the guard is not under test"
        );
        assert!(!is_rewritten(root, "alias", Some("main"), None));
    }

    /// A branch carrying only empty commits has produced nothing, and is in flight rather than
    /// settled. It is the case the `files.is_empty()` guard is for: with no touched files the
    /// file comparison is vacuously true, and without the guard such a branch would read
    /// `rewritten` — finished work — on the strength of having changed nothing.
    #[test]
    fn a_branch_of_only_empty_commits_is_still_in_flight() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(root, &["checkout", "-q", "-b", "phase/empty", "main"]);
        git(
            root,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "--no-gpg-sign",
                "-m",
                "scope: nothing yet",
            ],
        );
        git(root, &["checkout", "-q", "main"]);
        assert_eq!(state(root, "phase/empty"), "active");
    }

    /// The batch is `git cherry` read a different way, so it is held to `cherry` itself, ref by
    /// ref, over every shape the per-ref tests use and three they do not: a branch carrying a
    /// merge, one rebase-merged before the baseline moved on and another after, and a pair of
    /// empty commits, one on each side (#2292).
    #[test]
    fn the_cherry_batch_answers_what_cherry_answers_per_ref() {
        let tmp = phases_repo();
        let root = tmp.path();
        rebase_merge(root, "phase/rebase");
        squash_merge(root, "phase/squash", "phase: squash");
        let first = rev(root, "phase/partial~1");
        git(root, &["cherry-pick", "--no-gpg-sign", &first]);

        // A branch whose history includes a merge of its own.
        git(
            root,
            &["checkout", "-q", "-b", "phase/merged-in", "phase/active"],
        );
        git(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-edit",
                "-m",
                "merge",
                "phase/ff",
            ],
        );
        // An empty commit on a branch, and another on the baseline.
        git(root, &["checkout", "-q", "-b", "phase/empty", "main"]);
        let empty = ["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m"];
        git(root, &[&empty[..], &["scope: nothing yet"]].concat());
        git(root, &["checkout", "-q", "main"]);
        git(root, &[&empty[..], &["chore: nothing either"]].concat());
        // Rebase-merged, then the baseline edits the same file.
        git(root, &["checkout", "-q", "-b", "phase/late", "main"]);
        commit_file(root, "late", "L", "establish: late");
        git(root, &["checkout", "-q", "main"]);
        rebase_merge(root, "phase/late");
        commit_file(root, "late", "edited", "chore: main edits late");
        git(root, &["branch", "alias", "main~1"]);

        let refs = [
            "phase/ff",
            "phase/rebase",
            "phase/squash",
            "phase/active",
            "phase/partial",
            "phase/merged-in",
            "phase/empty",
            "phase/late",
            "alias",
        ];
        let batch = cherry_batch(root, "main", &refs).expect("the batch answers");
        for r in refs {
            assert_eq!(
                batch.get(r).copied(),
                cherry_one(root, "main", r),
                "{r}: the batch and `git cherry` disagree"
            );
        }
        // The fixture reaches every answer, or the comparison proves nothing about the missing one.
        for want in [Cherry::Empty, Cherry::AllUpstream, Cherry::SomeNew] {
            assert!(
                batch.values().any(|c| *c == want),
                "no ref answers {want:?}"
            );
        }
    }

    /// The batch is read only where it is cheaper, and where it is read, every ref takes the
    /// state the per-ref read gives it.
    #[test]
    fn the_tally_reads_the_same_with_and_without_the_batch() {
        let tmp = phases_repo();
        let root = tmp.path();
        rebase_merge(root, "phase/rebase");
        squash_merge(root, "phase/squash", "phase: squash");
        let refs = phase_refs(root);

        let mut base = Baseline::read(root).unwrap();
        base.read_cherries(root, &refs);
        assert_eq!(
            base.cherries.len(),
            5,
            "five unsettled refs is more than the batch costs, so it is read"
        );
        let plain = Baseline::read(root).unwrap();
        for r in &refs {
            assert_eq!(
                ref_state(root, r, &base),
                ref_state(root, r, &plain),
                "{}",
                r.git_ref
            );
        }

        git(root, &["branch", "-D", "phase/active", "phase/partial"]);
        let refs = phase_refs(root);
        let mut base = Baseline::read(root).unwrap();
        base.read_cherries(root, &refs);
        assert!(
            base.cherries.is_empty(),
            "three refs is fewer than the batch costs, so each asks on its own"
        );
    }

    /// The tally splits all four, and its total is the ref count. A state that stopped being
    /// counted would leave the numbers summing to less than the refs and nothing would say so.
    #[test]
    fn the_tally_accounts_for_every_ref_it_reads() {
        let tmp = phases_repo();
        let root = tmp.path();
        git(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-edit",
                "-m",
                "phase: ff",
                "phase/ff",
            ],
        );
        rebase_merge(root, "phase/rebase");
        squash_merge(root, "phase/squash", "phase: squash");
        git(root, &["branch", "ma/auditor", "main"]);
        let refs = phase_refs(root);
        let base = Baselines::read(root, &refs, &std::collections::HashMap::new()).unwrap();
        let t = phase_tally(root, &refs, &base);
        assert_eq!(t.settled, 1, "{t:?}");
        assert_eq!(t.rewritten, 2, "{t:?}");
        assert_eq!(t.positions, 1, "{t:?}");
        assert_eq!(t.active, 2, "{t:?}");
        assert_eq!(
            t.active + t.settled + t.rewritten + t.positions,
            phase_refs(root).len(),
            "the four states must partition the refs: {t:?}"
        );
    }

    // ── #792: a corpus's identity is its own, or it has none ──────────────────

    /// A git repository with one commit at `dir`, whose content is `mark`.
    ///
    /// **`mark` has to differ between fixtures.** A commit hash is a function of the tree, the
    /// message, the author and the second — so two repositories built identically in the same
    /// second get the *same* hash, and a test asserting that two corpora have different
    /// identities then fails against correct code. That happened here, which is the
    /// clearer form of the lesson: a fixture uniform in the dimension under test cannot
    /// measure it. (`git` is defined further down, beside the test that first needed it.)
    fn repo_at(dir: &std::path::Path, mark: &str) {
        std::fs::create_dir_all(dir).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        git(dir, &["config", "user.email", "t@t.com"]);
        git(dir, &["config", "user.name", "T"]);
        git(dir, &["config", "commit.gpgsign", "false"]);
        std::fs::write(dir.join("a.txt"), format!("{mark}\n")).unwrap();
        git(dir, &["add", "-A"]);
        git(
            dir,
            &[
                "commit",
                "-q",
                "--no-gpg-sign",
                "-m",
                &format!("genesis: {mark}"),
            ],
        );
    }

    /// The case that must keep working, and the one that proves the comparison is
    /// canonicalising: a `TempDir` on macOS sits under `/var`, which is a symlink to
    /// `/private/var`, so git's resolved answer and the caller's path are different strings
    /// for the same directory. Without `canonicalize` on both sides this fails here and
    /// nowhere a person would think to look.
    #[test]
    fn a_repository_root_answers_with_its_own_genesis() {
        let tmp = tempfile::TempDir::new().unwrap();
        repo_at(tmp.path(), "host");
        let hash = genesis_hash(tmp.path()).expect("a repository root has a genesis commit");
        assert_eq!(hash.len(), 40, "expected a full SHA, got {hash:?}");
        assert_ne!(genesis_date(tmp.path()), UNKNOWN_COMMIT);
    }

    /// The defect. Git walks *up*, so a corpus that is a directory inside a repository used to
    /// be handed the enclosing repository's genesis — which names a different corpus, and is
    /// the same string for every corpus nested in that host.
    #[test]
    fn a_directory_inside_a_repository_has_no_genesis_of_its_own() {
        let tmp = tempfile::TempDir::new().unwrap();
        repo_at(tmp.path(), "host");
        let nested = tmp.path().join("examples/one");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(
            genesis_hash(tmp.path()).is_some(),
            "the host still has one, or this test proves nothing"
        );
        assert_eq!(
            genesis_hash(&nested),
            None,
            "a nested directory must not claim its host's identity"
        );
    }

    /// The consequence, stated as the property rather than as the mechanism: two corpora
    /// nested in one host must not end up with **one** identity between them. Before #792 both
    /// answered with the host's hash, so `urn:yidam:<host>` named both — which is the
    /// conflation RFC-0032 §2 exists to prevent.
    #[test]
    fn two_corpora_in_one_host_never_share_an_identity() {
        let tmp = tempfile::TempDir::new().unwrap();
        repo_at(tmp.path(), "host");
        let (a, b) = (tmp.path().join("ex/a"), tmp.path().join("ex/b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        match (genesis_hash(&a), genesis_hash(&b)) {
            (Some(x), Some(y)) => assert_ne!(x, y, "two corpora minted one identity"),
            (None, None) => {}
            other => {
                panic!("one of two nested corpora was identified and the other was not: {other:?}")
            }
        }
    }

    /// The repair the RDF refusal advises, held to actually working: give the nested corpus a
    /// repository of its own and it has an identity, distinct from its former host's. An error
    /// message that recommends a fix is a claim about that fix.
    #[test]
    fn giving_a_nested_corpus_its_own_repository_gives_it_an_identity() {
        let tmp = tempfile::TempDir::new().unwrap();
        repo_at(tmp.path(), "host");
        let nested = tmp.path().join("ex/one");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(genesis_hash(&nested), None);

        repo_at(&nested, "the extracted corpus");
        let own = genesis_hash(&nested).expect("its own repository has a genesis commit");
        assert_ne!(
            Some(own),
            genesis_hash(tmp.path()),
            "the extracted corpus must not still answer with the host's hash"
        );
    }

    /// No repository at all is the case that already worked, and must keep working.
    #[test]
    fn a_directory_in_no_repository_has_no_genesis() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert_eq!(genesis_hash(tmp.path()), None);
    }

    /// Everything derived from the hash follows it. A nested corpus reporting its host's
    /// genesis *date* as its own age is the same defect one field over, and the sentinel says
    /// `unknown` rather than `no commits` because the tree it sits in has plenty of commits.
    #[test]
    fn the_date_and_the_domain_follow_the_hash() {
        let tmp = tempfile::TempDir::new().unwrap();
        repo_at(tmp.path(), "host");
        let nested = tmp.path().join("ex/one");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(genesis_date(&nested), UNKNOWN_COMMIT);
        assert_eq!(genesis_message(&nested), "");
        // And the host, which does have one, is unaffected.
        assert!(genesis_message(tmp.path()).starts_with("genesis: host"));
    }

    fn names(out: &str) -> Vec<String> {
        parse_phase_refs(out, &[])
            .into_iter()
            .map(|p| p.name)
            .collect()
    }

    /// The shape a fresh clone has: one local branch, everything else remote-tracking.
    /// This is what CI sees, and reading `refs/heads` alone scored it 0.
    #[test]
    fn phases_are_found_in_a_fresh_clone() {
        let out = "\
main
origin/HEAD
origin/main
origin/ma/auditor
origin/ma/advocate
origin/rigpa/payload-budget
";
        assert_eq!(
            names(out),
            ["ma/advocate", "ma/auditor", "rigpa/payload-budget"]
        );
    }

    /// A branch on both sides is one phase, not two.
    #[test]
    fn a_phase_on_both_sides_is_counted_once_and_read_locally() {
        let out = "ma/auditor\norigin/ma/auditor\n";
        let refs = parse_phase_refs(out, &[]);
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].name, "ma/auditor");
        // Local wins: it is the ref whose tip is actually moving.
        assert_eq!(refs[0].git_ref, "ma/auditor");
    }

    /// Order does not depend on which side git listed first — the rendered table is
    /// committed, so an unstable order is a diff on every run.
    #[test]
    fn remote_first_and_local_first_agree() {
        assert_eq!(
            parse_phase_refs("origin/ma/auditor\nma/auditor\n", &[]),
            parse_phase_refs("ma/auditor\norigin/ma/auditor\n", &[])
        );
    }

    /// A phase that exists only on a remote is read through the remote-tracking ref.
    #[test]
    fn a_remote_only_phase_carries_the_ref_that_resolves() {
        let refs = parse_phase_refs("origin/rigpa/schema-reach\n", &[]);
        assert_eq!(refs[0].name, "rigpa/schema-reach");
        assert_eq!(refs[0].git_ref, "origin/rigpa/schema-reach");
    }

    /// A remote's name may hold a slash, and one remote's name may begin another's.
    #[test]
    fn a_remote_whose_name_has_a_slash_is_taken_off_whole() {
        let remotes = ["team", "team/origin"].map(String::from);
        let refs = parse_phase_refs("team/ma/auditor\nteam/origin/ma/clerk\n", &remotes);
        let read: Vec<_> = refs.iter().map(|r| (&*r.name, &*r.git_ref)).collect();
        assert_eq!(
            read,
            [
                ("ma/auditor", "team/ma/auditor"),
                ("ma/clerk", "team/origin/ma/clerk")
            ]
        );
        assert_eq!(tracked_branch("teammate/ma/x", &remotes), Some("ma/x"));
        assert_eq!(tracked_branch("team/x/ma/y", &remotes), Some("x/ma/y"));
    }

    /// Ordinary branches are not phases, on either side, and `origin/HEAD` is not a
    /// branch at all.
    #[test]
    fn non_phase_refs_are_ignored() {
        let out = "main\ndevelop\nfeat/ma-something\norigin/HEAD\norigin/main\nmalformed\n";
        assert!(names(out).is_empty(), "{:?}", names(out));
    }

    /// `malformed` starts with the letters of `ma` and is not a phase; the boundary is
    /// the slash.
    #[test]
    fn the_prefix_boundary_is_a_slash() {
        assert!(names("malformed\nrigpaX\n").is_empty());
        assert_eq!(names("ma/x\n"), ["ma/x"]);
    }

    /// The namespace PHASES.md defines a phase in. It was read by nothing: a derived
    /// repository held twenty-seven of these and `yidam status` counted none of them.
    #[test]
    fn the_phase_namespace_is_read() {
        let refs = parse_phase_refs("phase/outcome-axis\norigin/phase/the-local-half\n", &[]);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].name, "phase/outcome-axis");
        assert_eq!(refs[0].kind, RefKind::Phase);
        assert_eq!(refs[1].git_ref, "origin/phase/the-local-half");
    }

    /// Each namespace is a different thing, and the count that conflated them reported 26
    /// active phases for a repository holding one.
    #[test]
    fn each_namespace_carries_its_own_kind() {
        let refs = parse_phase_refs("ma/auditor\nphase/outcome-axis\nrigpa/term-of-art\n", &[]);
        let kinds: Vec<RefKind> = refs.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [RefKind::Position, RefKind::Phase, RefKind::Evolution]
        );
    }

    /// A standing position never settles. Divergence from the baseline is what it is *for*,
    /// so asking whether it merged is a category error rather than a hygiene check.
    #[test]
    fn only_bounded_work_settles() {
        assert!(!RefKind::Position.settles());
        assert!(RefKind::Evolution.settles());
        assert!(RefKind::Phase.settles());
    }

    /// A remote is not always called `origin`.
    #[test]
    fn any_remote_name_works() {
        assert_eq!(names("upstream/rigpa/bar\n"), ["rigpa/bar"]);
    }

    #[test]
    fn genesis_message_returns_root_commit_not_newest() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        super::fixture::init(root);
        commit_file(root, "a", "a", "chore: genesis — my-domain");
        commit_file(root, "b", "b", "establish: something newer");

        assert_eq!(genesis_message(root), "chore: genesis — my-domain");
        assert!(!genesis_date(root).is_empty());
    }

    // ── #647: a shallow clone has no genesis, and does not say so ─────────────

    /// A repository with a real root, and a `--depth 1` clone of its tip.
    ///
    /// Cloned through a `file://` URL, because git treats a plain path as local and hardlinks the
    /// object store — `--depth` is then silently ignored and the fixture is not shallow at all.
    fn shallow_clone_of(source: &Path, dest: &Path) {
        let url = format!("file://{}", source.display());
        let dest_arg = dest.display().to_string();
        git(
            dest.parent().unwrap(),
            &["clone", "-q", "--depth", "1", &url, &dest_arg],
        );
        assert!(
            is_shallow(dest),
            "the fixture is not shallow, so it proves nothing about shallow clones"
        );
    }

    /// The trap, asserted before the guard that answers it — so this test says *why* the guard
    /// exists and goes red if it is removed.
    ///
    /// git reports the boundary commit of a truncated history as a root commit, because from the
    /// inside it is one: its parents are not there. Nothing in the answer distinguishes the two.
    #[test]
    fn git_calls_the_boundary_commit_of_a_shallow_clone_a_root() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        std::fs::create_dir_all(&source).unwrap();
        super::fixture::init(&source);
        commit_file(&source, "a", "a", "chore: genesis — my-domain");
        commit_file(&source, "b", "b", "establish: something newer");

        let clone = tmp.path().join("clone");
        shallow_clone_of(&source, &clone);

        // What git says, and it is not the root.
        assert_eq!(rev(&clone, "HEAD"), first_root_commit(&clone));
        assert_ne!(rev(&source, "HEAD"), first_root_commit(&source));
    }

    /// `rev-list --max-parents=0 HEAD`, which is what [`genesis_hash`] asks git before deciding
    /// whether to believe the answer. Here so the test above can show the raw answer.
    fn first_root_commit(root: &Path) -> String {
        git_out(root, &["rev-list", "--max-parents=0", "HEAD"])
            .lines()
            .next()
            .unwrap()
            .to_string()
    }

    /// So the corpus reports no genesis rather than the wrong one.
    ///
    /// The full clone is asserted in the same test, not a separate one: "returns None" is also
    /// what a guard that always returns None does, and that guard would pass a test that only
    /// looked at the shallow side.
    #[test]
    fn a_shallow_clone_reports_no_genesis_rather_than_the_boundary_commit() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        std::fs::create_dir_all(&source).unwrap();
        super::fixture::init(&source);
        commit_file(&source, "a", "a", "chore: genesis — my-domain");
        commit_file(&source, "b", "b", "establish: something newer");

        let clone = tmp.path().join("clone");
        shallow_clone_of(&source, &clone);

        assert_eq!(genesis_hash(&source), Some(rev(&source, "HEAD~1")));
        assert_eq!(genesis_hash(&clone), None);

        // Every value derived from it follows, which is the whole reason to fix it here rather
        // than at each reader. The date is the one a REGEN block commits.
        assert_eq!(genesis_date(&clone), UNKNOWN_COMMIT);
        assert_eq!(genesis_date(&source), genesis_date(&source));
        assert_ne!(genesis_date(&source), UNKNOWN_COMMIT);
        assert_eq!(genesis_message(&clone), "");
    }

    /// `rev-parse --quiet` says by its exit code whether there is no such branch or no answer.
    #[test]
    fn a_base_branch_git_cannot_look_up_is_not_one_that_is_absent() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        fixture::init(root);
        assert_eq!(read_base_branch(root).unwrap(), None);
        fixture::write(root, "a", "a");
        fixture::commit(root, "genesis");
        assert_eq!(read_base_branch(root).unwrap().as_deref(), Some("main"));

        fixture::write(root, ".git/packed-refs", "garbage\n");
        let why = read_base_branch(root).unwrap_err().to_string();
        assert!(why.contains("packed-refs"), "{why}");
        assert_eq!(base_branch(root), None);
    }
}
