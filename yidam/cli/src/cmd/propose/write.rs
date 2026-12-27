//! Writing proposals as commits, without touching the working tree.
//!
//! Plumbing against a temporary index rather than a checkout. The reason is not tidiness: a
//! command that stashed, branched, committed and switched back would fail halfway on a dirty
//! tree and leave somebody's work somewhere they did not put it. Nothing here reads or writes
//! `.git/index`, so `yidam propose` is safe to run mid-edit and changes nothing a person can
//! see — it writes objects and one ref.
//!
//! That is also what keeps `--help` honest. The `*` marker means a command *rewrites files in
//! the repository it is run against*; this one carries it, because it does write to the
//! repository, and its long help says which part.
//!
//! # Author and committer are different, on purpose
//!
//! git separates them and the distinction is exactly the one needed: the tool drafted the
//! commit, a person ran it, and a person will merge it or delete it. Recording both is a true
//! account of what happened without inventing an attestation mechanism — RFC-0012's elector
//! identity work is open (#274), and a proposal is not an elector's position, so it must not
//! borrow one's name.

use std::path::Path;

use anyhow::{bail, Result};

use super::draft::{Change, Proposal};

/// The author every proposed commit carries.
fn who() -> crate::git::Author {
    crate::git::author("propose")
}

/// What a run wrote.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Written {
    pub branch: String,
    /// Short shas, oldest first — the order `git log --reverse` prints them in.
    pub commits: Vec<String>,
}

/// Run git at `root`, with an optional temporary index and optional stdin.
///
/// `pub(crate)` for [`crate::cmd::run`], which needs exactly this plumbing and must not grow
/// a second copy of it — RFC-0026 §5 names the four properties a run inherits from here, and
/// two implementations of them would be two answers to whether a run is safe mid-edit.
pub(crate) fn git(
    root: &Path,
    index: Option<&Path>,
    args: &[&str],
    stdin: Option<&str>,
) -> Result<String> {
    // `GIT_INDEX_FILE` is set *through* the runner, which strips the inherited one first —
    // so a scratch index survives while a leaked one does not. That order is the whole
    // reason this can be a deliberate `.env()` rather than a hole.
    let mut cmd = crate::git::Git::new(root).args(args);
    if let Some(i) = index {
        cmd = cmd.env("GIT_INDEX_FILE", i);
    }
    if let Some(text) = stdin {
        cmd = cmd.stdin(text.as_bytes().to_vec());
    }
    let shown = args.join(" ");
    let out = cmd.output()?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            shown,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `HEAD` in full and short form.
///
/// Both, because they answer different questions. The full sha is the parent commit; the
/// short one names the branch, and its *length is git's choice* from this repository's object
/// count — so it is read rather than derived by truncating, exactly as `model.rs` reads the
/// bundle manifest's commit.
pub fn head(root: &Path) -> Result<(String, String)> {
    let full = git(root, None, &["rev-parse", "HEAD"], None)?;
    let short = git(root, None, &["rev-parse", "--short", "HEAD"], None)?;
    Ok((full, short))
}

/// Refuse to propose against a corpus that differs from the commit the proposals are built
/// on.
///
/// The findings come from the working tree — `lint` walks `.yidam/` on disk — and the commits
/// are built on `HEAD`'s tree, because that is what a temporary index can be seeded from
/// without touching the checkout. When those two disagree, every proposal is drafted from one
/// corpus and applied to another: a question is appended to a node whose committed text is
/// not the text it was read from, and a withdrawal removes a version nobody looked at.
///
/// This is the failure `fix(cli): the corpus at a commit was not the one the walk reads` was
/// about, in the other direction, and the answer is the same one: refuse rather than guess.
/// Only `.yidam/` is checked, because that is the whole of what these three acts read and
/// write — a repository with uncommitted application code is not the case at issue, and
/// gating on it would make this command unusable in exactly the repositories that also hold
/// code.
pub fn require_committed_corpus(root: &Path) -> Result<()> {
    let dirty = git(root, None, &["status", "--porcelain", "--", ".yidam"], None)?;
    if dirty.trim().is_empty() {
        return Ok(());
    }
    bail!(
        "`.yidam/` has uncommitted changes, and a proposal cannot be drafted from one \
         corpus and applied to another:\n{}\n\n  Findings are read from the working tree; \
         commits are built on HEAD. Commit or stash the corpus first.",
        dirty
            .lines()
            .map(|l| format!("  {}", l.trim()))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// The branch a run at this HEAD writes to.
///
/// Named after the commit rather than the clock, for the reason the residence clock is
/// counted in commits: a date is a function of when you ran the command and a commit is a
/// function of the repository. Two runs at the same HEAD address the same branch, and a
/// proposal branch left behind by an older HEAD is visibly stale.
pub fn branch_for(short_head: &str) -> String {
    format!("propose/{short_head}")
}

/// The local `propose/*` heads, counted the way `cluster admit` counts the remote's.
///
/// Every writer of a proposal branch writes under `propose/` — `propose` itself, `run`'s
/// proposal route, `import`, `gather` and `dispatch` — so one prefix is one population, and
/// every one of them is held to [`require_room`] and [`settle_room`] (#2225).
pub(crate) fn open_proposals(root: &Path) -> usize {
    crate::git::Git::new(root)
        .args(["for-each-ref", "--format=%(refname)", "refs/heads/propose/"])
        .run()
        .map(|out| out.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0)
}

/// Refuse to open `branch` when `[cluster] max_open_proposals` proposal branches already stand
/// here (#1452).
///
/// The cap was read only by `cluster admit`, so a local loop — `cycle` choosing `run`, an agent
/// calling `propose` — could pile up `propose/*` heads without limit, and the person the
/// branches wait on was the only brake. The count is of local heads, because a local loop
/// writes local heads and need not have pushed one.
///
/// **Only a new head is refused.** Writing onto a branch that already stands — a re-run at the
/// same `HEAD`, `--force` replacing it — leaves the count where it was. An unset cap refuses
/// nothing, which is the default.
///
/// **This check makes a refusal cheap; it does not hold the cap** (#2216). The count is read
/// before the write, so two writers at different HEADs can each see one slot free. What
/// holds the cap is [`settle_room`], which counts again once the new head has landed.
pub(crate) fn require_room(root: &Path, branch: &str) -> Result<()> {
    if branch_exists(root, branch) {
        return Ok(());
    }
    let Some(cap) = crate::config::Config::at(root)
        .strict()?
        .cluster
        .max_open_proposals
    else {
        return Ok(());
    };
    let open = open_proposals(root);
    if open >= cap {
        bail!(
            "{open} proposal branch{} open and [cluster] max_open_proposals is {cap}; merge or \
             delete one before another run may propose.\n  \
             `git branch --list 'propose/*'` lists them. Nothing was written to {branch}.",
            if open == 1 { " is" } else { "es are" }
        );
    }
    Ok(())
}

/// Count again after a new head landed at `tip`, and withdraw it if that left too many open
/// (#2216).
///
/// [`require_room`] counts before the write, so N writers at different HEADs can each see the
/// last slot free and leave the count N-1 over the cap. This count is taken after every one of
/// them has landed or is about to, and each writer that finds the cap exceeded deletes its own
/// head and refuses. Racing writers may all back off, so a race errs under the cap and never
/// over it.
///
/// The delete is a compare-and-swap on `tip`: a head that somebody else has moved since is
/// theirs now, and is left where it stands. Called only for a head this write created; a
/// replaced head did not change the count.
pub(crate) fn settle_room(root: &Path, branch: &str, tip: &str) -> Result<()> {
    let Some(cap) = crate::config::Config::at(root)
        .strict()?
        .cluster
        .max_open_proposals
    else {
        return Ok(());
    };
    let open = open_proposals(root);
    if open <= cap {
        return Ok(());
    }
    let withdrawn = git(
        root,
        None,
        &["update-ref", "-d", &format!("refs/heads/{branch}"), tip],
        None,
    )
    .is_ok();
    bail!(
        "{open} proposal branches were open once {branch} landed and [cluster] \
         max_open_proposals is {cap}: another writer took the last slot while this one was \
         writing. {}\n  `git branch --list 'propose/*'` lists them; merge or delete one before \
         another run may propose.",
        if withdrawn {
            format!("{branch} was withdrawn, so nothing this run wrote stands.")
        } else {
            format!("{branch} has moved since, so it was left where it stands.")
        }
    )
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    crate::git::Git::new(root)
        .args(["show-ref", "--verify", "--quiet"])
        .rev(format!("refs/heads/{branch}"))
        .succeeded()
}

/// A scratch index, inside the git directory and removed when the run ends.
///
/// Not a system temp file: the index must be on the same filesystem as the object store for
/// git's rename-into-place to work, and `$GIT_DIR` is where git puts its own. Named so that a
/// leftover after a crash is attributable rather than mysterious.
///
/// **One path per instance, not one per owner** (#1440). The name was `yidam-<owner>-index`,
/// and [`TempIndex::new`] removes whatever is at its path before using it — so two holders of
/// one owner deleted each other's index. That was harmless while every `run` owner was the
/// one process writing; it stopped being harmless when `cycle` began planning a dry run on
/// the checkout a person or a hook is running `yidam run` in, and a read-only report would
/// have removed a live run's index between its `read-tree` and its `ls-files`. The owner is
/// still the first part of the name, so a leftover is still attributable.
pub(crate) struct TempIndex(std::path::PathBuf);

impl TempIndex {
    pub(crate) fn new(root: &Path, owner: &str) -> Result<Self> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = git(root, None, &["rev-parse", "--absolute-git-dir"], None)?;
        let path = Path::new(&dir).join(format!("yidam-{owner}-{}-{n}-index", std::process::id()));
        // A leftover from an interrupted run would be read as the starting tree.
        let _ = std::fs::remove_file(&path);
        Ok(Self(path))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// [`write`]'s refusal of a `propose/<head>` that already stands (#2159).
///
/// Typed rather than a `bail!` because it has two readers who can do different things. Its
/// `Display` is the CLI's text, addressed to a person holding `--force`. The MCP `propose`
/// tool does not take `force` — replacing the branch discards commits nobody reviewed, and
/// that is a person's act — so it renders [`AlreadyProposed::for_agent`] instead, which names
/// only the repairs the caller can make or ask for. One string served to both told an agent to
/// re-run with a flag it cannot send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlreadyProposed {
    /// The `propose/<head>` branch that already exists.
    pub branch: String,
    /// What the review range starts from: the current branch, or `HEAD` when detached.
    pub base: String,
}

impl AlreadyProposed {
    /// The refusal for a caller that cannot replace the branch.
    pub fn for_agent(&self) -> String {
        let Self { branch, base } = self;
        format!(
            "{branch} already exists — this HEAD has been proposed on already.\n  \
             Review it with `git log --reverse {base}..{branch}`. Replacing or rejecting it is \
             a person's act: ask them to merge it or delete it."
        )
    }
}

impl std::fmt::Display for AlreadyProposed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { branch, base } = self;
        write!(
            f,
            "{branch} already exists — this HEAD has been proposed on already.\n  \
             Review it with `git log --reverse {base}..{branch}`, delete it to reject it, or \
             re-run with --force to replace it."
        )
    }
}

impl std::error::Error for AlreadyProposed {}

/// git's spelling of *must not exist*, as the expected value of a ref.
pub(crate) const ABSENT: &str = "0000000000000000000000000000000000000000";

/// The sha `branch` stands at, or `None` where it does not exist.
pub(crate) fn branch_tip(root: &Path, branch: &str) -> Option<String> {
    crate::git::Git::new(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(format!("refs/heads/{branch}"))
        .try_run()
        .filter(|sha| !sha.is_empty())
}

/// Write every proposal as one commit on `propose/<head>`.
///
/// Refuses an existing branch unless `force`. A re-run at the same HEAD produces the same
/// proposals in the same order but not byte-identical commits, because the committer date is
/// real and this will not falsify it to buy an idempotent sha. So the honest options are
/// refuse or replace, and refusing is the default.
///
/// **The refusal is the write, not the check before it** (#2201). The branch is read once,
/// here, and [`land`] moves the ref only if it still holds what was read: nothing by default,
/// and under `force` the commit a person could see when they asked to replace it. The early
/// return below is the same answer given before the commits are built; a writer that arrives
/// between it and the update gets that answer from `land`.
pub fn write(root: &Path, proposals: &[Proposal], force: bool) -> Result<Written> {
    let (full, short) = head(root)?;
    let branch = branch_for(&short);
    let standing = branch_tip(root, &branch);
    if standing.is_some() && !force {
        return Err(already_proposed(root, branch).into());
    }

    let shas = build(root, &full, &short, proposals, None)?;
    let commits = shas.iter().map(|sha| short_of(root, sha)).collect();
    let Some(tip) = shas.last() else {
        return Ok(Written { branch, commits });
    };
    land(root, &branch, tip, standing.as_deref())?;
    if standing.is_none() {
        settle_room(root, &branch, tip)?;
    }
    Ok(Written { branch, commits })
}

/// Build one commit per proposal on `base` in `repo`, and move no ref. The shas in full,
/// oldest first.
///
/// `committer` is the person the commits are committed as, or `None` for the one git resolves
/// in `repo`. A server drafting for a caller names one (RFC-0029 §2.2, #429), and there it
/// wins over the environment, where whoever runs the server may have named themself.
pub(crate) fn build(
    repo: &Path,
    base: &str,
    short: &str,
    proposals: &[Proposal],
    committer: Option<&crate::config::Committer>,
) -> Result<Vec<String>> {
    // Held for the whole function: dropping it deletes the index the commits are built from.
    let scratch = TempIndex::new(repo, "propose")?;
    let index = scratch.path().to_path_buf();
    git(repo, Some(&index), &["read-tree", base], None)?;
    // `--cacheinfo` names a path from the top of the repository, and `--force-remove` from `repo`.
    let prefix = crate::git::prefix(repo);

    let mut parent = base.to_string();
    let mut commits = Vec::new();
    for p in proposals {
        for change in &p.changes {
            match change {
                Change::Write { path, content } => {
                    let blob = git(
                        repo,
                        Some(&index),
                        &["hash-object", "-w", "--stdin"],
                        Some(content),
                    )?;
                    git(
                        repo,
                        Some(&index),
                        &[
                            "update-index",
                            "--add",
                            "--cacheinfo",
                            &format!("100644,{blob},{prefix}{path}"),
                        ],
                        None,
                    )?;
                }
                Change::Remove { path } => {
                    git(
                        repo,
                        Some(&index),
                        &["update-index", "--force-remove", path],
                        None,
                    )?;
                }
            }
        }
        let tree = git(repo, Some(&index), &["write-tree"], None)?;
        parent = commit_tree_as(
            repo,
            &tree,
            &parent,
            &p.message(short),
            who().pair(),
            committer,
        )?;
        commits.push(parent.clone());
    }
    Ok(commits)
}

fn already_proposed(root: &Path, branch: String) -> AlreadyProposed {
    AlreadyProposed {
        branch,
        base: current_branch(root).unwrap_or_else(|| "HEAD".into()),
    }
}

/// What [`swap_branch`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Swap {
    /// The branch held what was expected, and now holds the new tip.
    Moved,
    /// Somebody else wrote the branch since it was read. `now` is where it stands, or `None`
    /// where it was deleted. Nothing was written.
    Lost { now: Option<String> },
}

/// Move `branch` to `tip`, only if it still stands at `expected` (`None`: does not exist).
///
/// `update-ref <ref> <new> <old>` is a compare-and-swap, and the all-zero sha is git's
/// spelling of *must not exist* — the form `run` and `phase` land with. Every writer of a
/// `propose/*` branch ends in this (#2201, #2216), because a writer that reads the branch,
/// decides, and then updates unconditionally overwrites whoever arrived in between and tells
/// both callers they landed. It is the last thing a write does, because a second check placed
/// nearer the update would narrow the interval and leave it open.
///
/// Which failure it was is decided by reading the ref again rather than by git's wording: a
/// branch that no longer holds `expected` was written by somebody else, and is [`Swap::Lost`]
/// for the caller to answer in its own words. Any other failure is git's own and is passed on
/// as it came.
pub(crate) fn swap_branch(
    root: &Path,
    branch: &str,
    tip: &str,
    expected: Option<&str>,
) -> Result<Swap> {
    let moved = git(
        root,
        None,
        &[
            "update-ref",
            &format!("refs/heads/{branch}"),
            tip,
            expected.unwrap_or(ABSENT),
        ],
        None,
    );
    match moved {
        Ok(_) => Ok(Swap::Moved),
        Err(e) => {
            let now = branch_tip(root, branch);
            if now.as_deref() == expected {
                Err(e)
            } else {
                Ok(Swap::Lost { now })
            }
        }
    }
}

/// Whether a branch that won the race from a writer of `tree` holds `tree` itself.
///
/// The benign lost race (#2216): two writers that read the same inputs built the same tree,
/// and the one that landed second has nothing to add. `now` is [`Swap::Lost`]'s; a deleted
/// branch holds no tree.
pub(crate) fn holds_tree(root: &Path, now: Option<&str>, tree: &str) -> bool {
    now.and_then(|sha| git(root, None, &["rev-parse", &format!("{sha}^{{tree}}")], None).ok())
        .is_some_and(|t| t == tree)
}

/// Move `branch` to `tip`, only if it still stands where [`write`] read it.
///
/// A lost race answers [`AlreadyProposed`], the refusal the early check gives, so both
/// surfaces render it as they already do.
fn land(root: &Path, branch: &str, tip: &str, expected: Option<&str>) -> Result<()> {
    match swap_branch(root, branch, tip, expected)? {
        Swap::Moved => Ok(()),
        Swap::Lost { .. } => Err(already_proposed(root, branch.to_string()).into()),
    }
}

/// `git commit-tree`, with the tool as author and whoever ran it as committer.
///
/// The author is a parameter rather than a constant because a second tool now writes
/// commits: `yidam run` is not `yidam propose`, and a log that called them both the same
/// author would have lost the one distinction the split author/committer field exists to
/// make. Whoever ran it is still the committer, in both. In a pod nobody ran it, and
/// `cmd/cluster` writes the pod's own identity into its scratch clone before building.
pub(crate) fn commit_tree(
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    author: (&str, &str),
) -> Result<String> {
    commit_tree_as(root, tree, parent, message, author, None)
}

/// [`commit_tree`], committed as `committer` where one is named.
fn commit_tree_as(
    root: &Path,
    tree: &str,
    parent: &str,
    message: &str,
    author: (&str, &str),
    committer: Option<&crate::config::Committer>,
) -> Result<String> {
    let mut cmd = crate::git::Git::new(root)
        .args(["commit-tree", tree, "-p", parent, "-F", "-"])
        .env("GIT_AUTHOR_NAME", author.0)
        .env("GIT_AUTHOR_EMAIL", author.1);
    if let Some(c) = committer {
        cmd = cmd
            .env("GIT_COMMITTER_NAME", &c.name)
            .env("GIT_COMMITTER_EMAIL", &c.email);
    }
    cmd.stdin(message.as_bytes().to_vec()).run()
}

pub(crate) fn short_of(root: &Path, sha: &str) -> String {
    git(root, None, &["rev-parse", "--short", sha], None).unwrap_or_else(|_| sha.to_string())
}

/// The branch a reader is on, for the `git log` line the refusal prints.
pub(crate) fn current_branch(root: &Path) -> Option<String> {
    let name = git(root, None, &["rev-parse", "--abbrev-ref", "HEAD"], None).ok()?;
    (name != "HEAD").then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::propose::draft::Verb;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        crate::git::fixture::init(root);
        crate::git::fixture::write(root, ".yidam/corpus/concept/a.yml", "class: concept\n");
        crate::git::fixture::write(root, "README.md", "seed\n");
        crate::git::fixture::commit(root, "genesis: seed");
        dir
    }

    /// Two scratch indexes of one owner are two files, and dropping one leaves the other.
    ///
    /// The shape `cycle` reading a dry run beside a live `yidam run` reduces to: both hold a
    /// `run` index, and the reader's must not be the writer's.
    #[test]
    fn two_scratch_indexes_of_one_owner_do_not_share_a_path() {
        let dir = repo();
        let a = TempIndex::new(dir.path(), "run").unwrap();
        std::fs::write(a.path(), b"live").unwrap();
        let b = TempIndex::new(dir.path(), "run").unwrap();
        assert_ne!(a.path(), b.path());
        assert!(a.path().exists(), "the second index removed the first");
        drop(b);
        assert!(a.path().exists(), "dropping the second removed the first");
    }

    fn proposal(verb: Verb, changes: Vec<Change>) -> Proposal {
        Proposal {
            verb,
            subject: "a — something held".into(),
            body: "nothing links to this node\n\nbecause.".into(),
            check: "orphan-in".into(),
            node: ".yidam/corpus/concept/a.yml".into(),
            detail: "nothing links to this node".into(),
            changes,
        }
    }

    fn show(root: &Path, args: &[&str]) -> String {
        git(root, None, args, None).unwrap()
    }

    #[test]
    fn a_run_writes_a_branch_and_leaves_the_working_tree_exactly_as_it_was() {
        let dir = repo();
        let root = dir.path();
        let before = show(root, &["status", "--porcelain"]);
        let head_before = show(root, &["rev-parse", "HEAD"]);

        let w = write(
            root,
            &[proposal(
                Verb::Open,
                vec![Change::Write {
                    path: ".yidam/corpus/concept/a.yml".into(),
                    content: "class: concept\n# proposed\n".into(),
                }],
            )],
            false,
        )
        .unwrap();

        assert_eq!(w.commits.len(), 1);
        assert!(w.branch.starts_with("propose/"));
        assert_eq!(
            show(root, &["status", "--porcelain"]),
            before,
            "the tree moved"
        );
        assert_eq!(
            show(root, &["rev-parse", "HEAD"]),
            head_before,
            "HEAD moved"
        );
        assert_eq!(
            std::fs::read_to_string(root.join(".yidam/corpus/concept/a.yml")).unwrap(),
            "class: concept\n",
            "the file on disk was rewritten"
        );
        // But the branch has it.
        let blob = show(
            root,
            &["show", &format!("{}:.yidam/corpus/concept/a.yml", w.branch)],
        );
        assert_eq!(blob, "class: concept\n# proposed");
    }

    /// An uncommitted edit outside `.yidam/` is none of this command's business, and a
    /// repository that also holds application code is the common case rather than the
    /// exception.
    #[test]
    fn an_uncommitted_edit_outside_the_corpus_is_allowed_and_not_committed() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(root.join("README.md"), "edited, and not staged\n").unwrap();

        require_committed_corpus(root).expect("only .yidam/ is checked");
        let w = write(
            root,
            &[proposal(
                Verb::Open,
                vec![Change::Write {
                    path: ".yidam/corpus/concept/a.yml".into(),
                    content: "class: concept\n# proposed\n".into(),
                }],
            )],
            false,
        )
        .unwrap();

        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "edited, and not staged\n",
            "the edit is still there"
        );
        assert_eq!(
            show(root, &["show", &format!("{}:README.md", w.branch)]),
            "seed",
            "and the proposal is built on HEAD, so it did not sweep the edit in"
        );
    }

    /// A corpus that differs from HEAD means the findings and the tree disagree, and every
    /// proposal would be drafted from one and applied to the other.
    #[test]
    fn a_dirty_corpus_is_refused_and_says_which_file() {
        let dir = repo();
        let root = dir.path();
        std::fs::write(
            root.join(".yidam/corpus/concept/a.yml"),
            "class: concept\nlabel: edited\n",
        )
        .unwrap();
        let err = require_committed_corpus(root).unwrap_err().to_string();
        assert!(err.contains("uncommitted changes"), "{err}");
        assert!(err.contains("concept/a.yml"), "it names the file: {err}");
        assert!(err.contains("Commit or stash"), "and the way out: {err}");
    }

    #[test]
    fn the_tool_authors_and_the_person_who_ran_it_commits() {
        let dir = repo();
        let root = dir.path();
        let w = write(
            root,
            &[proposal(
                Verb::Open,
                vec![Change::Write {
                    path: ".yidam/corpus/concept/a.yml".into(),
                    content: "class: concept\n# p\n".into(),
                }],
            )],
            false,
        )
        .unwrap();
        let who = show(root, &["log", "-1", "--format=%an|%ae|%cn|%ce", &w.branch]);
        let (name, email) = (
            crate::git::fixture::FIXTURE_AUTHOR,
            crate::git::fixture::FIXTURE_EMAIL,
        );
        assert_eq!(who, format!("yidam propose|propose@yidam|{name}|{email}"));
    }

    #[test]
    fn a_withdrawal_removes_the_file_on_the_branch_only() {
        let dir = repo();
        let root = dir.path();
        let w = write(
            root,
            &[proposal(
                Verb::Withdraw,
                vec![Change::Remove {
                    path: ".yidam/corpus/concept/a.yml".into(),
                }],
            )],
            false,
        )
        .unwrap();
        assert!(
            root.join(".yidam/corpus/concept/a.yml").exists(),
            "still on disk"
        );
        let listed = show(root, &["ls-tree", "-r", "--name-only", &w.branch]);
        assert!(!listed.contains("concept/a.yml"), "{listed}");
        assert!(listed.contains("README.md"), "and everything else survived");
    }

    #[test]
    fn each_proposal_is_its_own_commit_in_order() {
        let dir = repo();
        let root = dir.path();
        let w = write(
            root,
            &[
                proposal(
                    Verb::Open,
                    vec![Change::Write {
                        path: "one.md".into(),
                        content: "1\n".into(),
                    }],
                ),
                proposal(
                    Verb::Close,
                    vec![Change::Write {
                        path: "two.md".into(),
                        content: "2\n".into(),
                    }],
                ),
            ],
            false,
        )
        .unwrap();
        assert_eq!(w.commits.len(), 2);
        let subjects = show(
            root,
            &[
                "log",
                "--reverse",
                "--format=%s",
                &format!("main..{}", w.branch),
            ],
        );
        let lines: Vec<&str> = subjects.lines().collect();
        assert!(lines[0].starts_with("open: "), "{subjects}");
        assert!(lines[1].starts_with("close: "), "{subjects}");
    }

    #[test]
    fn a_second_run_at_the_same_head_refuses_unless_forced() {
        let dir = repo();
        let root = dir.path();
        let one = vec![proposal(
            Verb::Open,
            vec![Change::Write {
                path: "one.md".into(),
                content: "1\n".into(),
            }],
        )];
        write(root, &one, false).unwrap();

        let refused = write(root, &one, false).unwrap_err();
        let typed = refused
            .downcast_ref::<AlreadyProposed>()
            .expect("the refusal is typed, so the MCP surface can render its own text");
        let err = refused.to_string();
        assert!(err.contains("already exists"), "{err}");
        assert!(err.contains("--force"), "the way out is named: {err}");

        let agent = typed.for_agent();
        assert!(agent.contains(&typed.branch), "{agent}");
        assert!(agent.contains("git log --reverse"), "{agent}");
        assert!(
            !agent.contains("--force"),
            "the MCP tool takes no force, so its refusal does not offer one: {agent}"
        );

        write(root, &one, true).expect("--force replaces it");
    }

    /// A commit on HEAD that is on no ref: what a writer holds just before it lands.
    fn loose_commit(root: &Path, note: &str) -> String {
        let head = show(root, &["rev-parse", "HEAD"]);
        let tree = show(root, &["rev-parse", "HEAD^{tree}"]);
        commit_tree(root, &tree, &head, note, who().pair()).unwrap()
    }

    fn point(root: &Path, branch: &str, sha: &str) {
        git(
            root,
            None,
            &["update-ref", &format!("refs/heads/{branch}"), sha],
            None,
        )
        .unwrap();
    }

    /// The race itself, with the other writer played by hand (#2201): the check found no
    /// branch, the commits were built, and a branch arrived before the update. A test that
    /// calls `write` twice in one process passes whether or not the update is conditional.
    #[test]
    fn a_branch_that_arrives_after_the_check_is_refused_and_left_as_it_is() {
        let dir = repo();
        let root = dir.path();
        let branch = branch_for(&head(root).unwrap().1);
        let theirs = loose_commit(root, "open: theirs");
        let ours = loose_commit(root, "open: ours");
        assert_ne!(theirs, ours);

        point(root, &branch, &theirs);
        let refused = land(root, &branch, &ours, None).unwrap_err();

        let typed = refused
            .downcast_ref::<AlreadyProposed>()
            .expect("a lost race is the refusal the check gives, typed the same way");
        assert_eq!(typed.branch, branch);
        assert_eq!(
            branch_tip(root, &branch).as_deref(),
            Some(theirs.as_str()),
            "the branch that got there first was overwritten"
        );
    }

    /// `--force` replaces the branch a person could see, and not one written since.
    #[test]
    fn force_replaces_the_branch_it_read_and_refuses_one_that_moved() {
        let dir = repo();
        let root = dir.path();
        let branch = branch_for(&head(root).unwrap().1);
        let seen = loose_commit(root, "open: seen");
        let since = loose_commit(root, "open: since");
        let ours = loose_commit(root, "open: ours");

        point(root, &branch, &since);
        let refused = land(root, &branch, &ours, Some(&seen)).unwrap_err();
        assert!(
            refused.downcast_ref::<AlreadyProposed>().is_some(),
            "{refused}"
        );
        assert_eq!(branch_tip(root, &branch).as_deref(), Some(since.as_str()));

        land(root, &branch, &ours, Some(&since)).expect("unmoved, so it is replaced");
        assert_eq!(branch_tip(root, &branch).as_deref(), Some(ours.as_str()));
    }

    /// A failure that is not a lost race is git's own, and is not dressed as one.
    #[test]
    fn a_failed_update_on_an_unmoved_branch_is_not_called_already_proposed() {
        let dir = repo();
        let root = dir.path();
        let branch = branch_for(&head(root).unwrap().1);
        let err = land(root, &branch, "not-a-sha", None).unwrap_err();
        assert!(err.downcast_ref::<AlreadyProposed>().is_none(), "{err}");
        assert!(!branch_exists(root, &branch));
    }

    /// The shared swap reports a lost race to its caller, and leaves the winner where it is
    /// (#2216). gather, dispatch and import answer it in their own words.
    #[test]
    fn a_swap_that_loses_the_race_says_where_the_branch_now_stands() {
        let dir = repo();
        let root = dir.path();
        let branch = "propose/gather/peer/abc";
        let theirs = loose_commit(root, "open: theirs");
        let ours = loose_commit(root, "open: ours");

        point(root, branch, &theirs);
        assert_eq!(
            swap_branch(root, branch, &ours, None).unwrap(),
            Swap::Lost {
                now: Some(theirs.clone())
            }
        );
        assert_eq!(branch_tip(root, branch).as_deref(), Some(theirs.as_str()));

        assert_eq!(
            swap_branch(root, branch, &ours, Some(&theirs)).unwrap(),
            Swap::Moved,
            "unmoved, so it is replaced"
        );
        assert_eq!(branch_tip(root, branch).as_deref(), Some(ours.as_str()));
    }

    /// A branch deleted since it was read is a lost race too, with nowhere to stand.
    #[test]
    fn a_swap_onto_a_branch_deleted_since_the_read_is_lost() {
        let dir = repo();
        let root = dir.path();
        let branch = "propose/import/notes/abc";
        let seen = loose_commit(root, "open: seen");
        let ours = loose_commit(root, "open: ours");
        assert_eq!(
            swap_branch(root, branch, &ours, Some(&seen)).unwrap(),
            Swap::Lost { now: None }
        );
        assert!(!branch_exists(root, branch));
    }

    /// Two writers that built the same tree: the second has nothing to add. Another tree is
    /// a lost write, and a deleted branch holds no tree.
    #[test]
    fn the_benign_lost_race_is_the_one_whose_winner_holds_the_same_tree() {
        let dir = repo();
        let root = dir.path();
        let tree = show(root, &["rev-parse", "HEAD^{tree}"]);
        let theirs = loose_commit(root, "open: theirs");
        assert!(holds_tree(root, Some(&theirs), &tree));

        crate::git::fixture::write(root, "README.md", "moved\n");
        crate::git::fixture::commit(root, "scaffold: another tree");
        let other = show(root, &["rev-parse", "HEAD"]);
        assert!(!holds_tree(root, Some(&other), &tree));
        assert!(!holds_tree(root, None, &tree));
    }

    fn cap(root: &Path, n: usize) {
        crate::git::fixture::write(
            root,
            ".yidam/config.toml",
            &format!("[cluster]\nmax_open_proposals = {n}\n"),
        );
    }

    /// Two writers each saw the last slot free and both landed. The one that counts after
    /// landing withdraws its own head, and the other's is left standing (#2216).
    #[test]
    fn a_head_that_lands_over_the_cap_is_withdrawn() {
        let dir = repo();
        let root = dir.path();
        cap(root, 1);
        let theirs = loose_commit(root, "open: theirs");
        let ours = loose_commit(root, "open: ours");
        point(root, "propose/aaa", &theirs);
        point(root, "propose/bbb", &ours);

        let err = settle_room(root, "propose/bbb", &ours)
            .unwrap_err()
            .to_string();
        assert!(err.contains("max_open_proposals is 1"), "{err}");
        assert!(err.contains("was withdrawn"), "{err}");
        assert!(!branch_exists(root, "propose/bbb"), "ours still stands");
        assert_eq!(
            branch_tip(root, "propose/aaa").as_deref(),
            Some(theirs.as_str())
        );
        assert_eq!(open_proposals(root), 1);
    }

    /// The withdrawal deletes only the commit this writer landed: a head moved since is
    /// somebody else's.
    #[test]
    fn a_head_moved_since_it_landed_is_not_withdrawn() {
        let dir = repo();
        let root = dir.path();
        cap(root, 1);
        let theirs = loose_commit(root, "open: theirs");
        let ours = loose_commit(root, "open: ours");
        let since = loose_commit(root, "open: since");
        point(root, "propose/aaa", &theirs);
        point(root, "propose/bbb", &since);

        let err = settle_room(root, "propose/bbb", &ours)
            .unwrap_err()
            .to_string();
        assert!(err.contains("left where it stands"), "{err}");
        assert_eq!(
            branch_tip(root, "propose/bbb").as_deref(),
            Some(since.as_str())
        );
    }

    /// At the cap, or with no cap, the head that landed stays.
    #[test]
    fn a_head_within_the_cap_is_kept() {
        let dir = repo();
        let root = dir.path();
        let ours = loose_commit(root, "open: ours");
        point(root, "propose/bbb", &ours);
        settle_room(root, "propose/bbb", &ours).expect("no cap refuses nothing");
        cap(root, 1);
        settle_room(root, "propose/bbb", &ours).expect("one open at a cap of one is room");
        assert!(branch_exists(root, "propose/bbb"));
    }

    /// Nothing to propose writes no ref. An empty branch would read as a run that found
    /// something and could not say what.
    #[test]
    fn no_proposals_writes_no_branch() {
        let dir = repo();
        let root = dir.path();
        let w = write(root, &[], false).unwrap();
        assert!(w.commits.is_empty());
        assert!(!branch_exists(root, &w.branch));
    }
}
