//! `yidam propose list` — what every open proposal would change (#2537).
//!
//! Everything here is read off git: the `propose/*` heads, and the commits on each. A
//! proposal is a branch and nothing else, so there is no second record of one that could
//! disagree with it.
//!
//! Every writer of a `propose/*` branch ends its name with the commit it was drafted from:
//! `propose` itself, `run`, `import`, `gather`, `dispatch` and the MCP `doubt` tool. That is
//! where [`OpenProposal::base`] is read. A branch a person named otherwise has none, and is
//! listed by what it holds that `HEAD` does not.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;

use super::decline::Declines;
use super::write::{current_branch, short_of};
use crate::git::Git;

/// `yidam propose list`'s report.
#[derive(Debug, serde::Serialize)]
pub struct ListReport {
    /// The branch the proposals were read against. `null` on a detached `HEAD`.
    pub current: Option<String>,
    pub open: Vec<OpenProposal>,
}

/// One `propose/*` branch.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OpenProposal {
    pub branch: String,
    /// The commit it was drafted from. `null` where the branch's name does not end in one.
    pub base: Option<String>,
    /// Whether the current branch still holds `base`. `null` where there is no `base`.
    pub base_is_ancestor: Option<bool>,
    /// Oldest first, which is the order they build on one another.
    pub drafts: Vec<OpenDraft>,
}

/// One drafted commit.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OpenDraft {
    pub commit: String,
    #[serde(skip)]
    pub sha: String,
    pub verb: String,
    pub subject: String,
    /// The finding its `Finding:` trailer names, and the node. `null` on a draft that carries
    /// none, which is one `propose` did not draft.
    pub check: Option<String>,
    pub node: Option<String>,
    /// Every path the commit changes.
    pub paths: Vec<String>,
    /// Whether the current branch already holds this change.
    pub taken: bool,
    /// The decision record that declined this finding on this node.
    pub declined: Option<String>,
}

pub(super) fn report(root: &Path) -> Result<ListReport> {
    crate::paths::require_yidam_repo(root)?;
    let corpus = crate::corpus::Corpus::open(root);
    let declines = Declines::read(corpus.decisions(), &mut Vec::new());
    Ok(ListReport {
        current: current_branch(root),
        open: open(root, &declines)?,
    })
}

/// Every open proposal, in branch order.
pub(crate) fn open(root: &Path, declines: &Declines) -> Result<Vec<OpenProposal>> {
    Git::new(root)
        .args(["for-each-ref", "--format=%(refname:lstrip=2)"])
        .rev("refs/heads/propose/")
        .run()?
        .lines()
        .map(|branch| read(root, branch, declines))
        .collect()
}

fn read(root: &Path, branch: &str, declines: &Declines) -> Result<OpenProposal> {
    let tip = format!("refs/heads/{branch}");
    let base = base_of(root, branch, &tip);
    let range = format!("{}..{tip}", base.as_deref().unwrap_or("HEAD"));
    // A change the current branch holds under another sha is one a cherry-pick already took.
    let untaken: BTreeSet<String> = Git::new(root)
        .args(["rev-list", "--cherry-pick", "--right-only"])
        .rev(format!("HEAD...{tip}"))
        .run()?
        .lines()
        .map(str::to_string)
        .collect();
    let log = Git::new(root)
        .args([
            "log",
            "-z",
            "--reverse",
            "--topo-order",
            "--no-renames",
            "--name-only",
            "--format=%x1e%H%x1f%h%x1f%s%x1f%(trailers:key=Finding,valueonly,unfold)%x1f",
        ])
        .rev(range)
        .run()?;
    let drafts = log
        .split('\u{1e}')
        .filter_map(|row| draft(row, &untaken, declines))
        .collect();
    Ok(OpenProposal {
        branch: branch.to_string(),
        base_is_ancestor: base.as_deref().map(|b| is_ancestor(root, b, "HEAD")),
        base: base.map(|b| short_of(root, &b)),
        drafts,
    })
}

fn draft(row: &str, untaken: &BTreeSet<String>, declines: &Declines) -> Option<OpenDraft> {
    let fields: Vec<&str> = row.split('\u{1f}').collect();
    let [sha, commit, subject, finding, paths] = fields[..] else {
        return None;
    };
    // `Finding: <check> <node>`, as `Proposal::message` writes it.
    let carried = finding.trim().split_once(' ');
    let (verb, rest) = subject.split_once(": ").unwrap_or(("", subject));
    Some(OpenDraft {
        commit: commit.into(),
        taken: !untaken.contains(sha),
        sha: sha.into(),
        verb: verb.into(),
        subject: rest.into(),
        declined: carried
            .and_then(|(check, node)| declines.finding(node, check))
            .map(str::to_string),
        check: carried.map(|(check, _)| check.into()),
        node: carried.map(|(_, node)| node.into()),
        // The NUL `-z` ends the header with, a newline, and each path with a NUL after it.
        paths: paths
            .strip_prefix("\0\n")
            .unwrap_or_default()
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
    })
}

/// The commit a proposal's branch name says it was drafted from, where its tip descends from it.
fn base_of(root: &Path, branch: &str, tip: &str) -> Option<String> {
    let named = branch.rsplit('/').next()?;
    let hex = named.len() >= 4 && named.bytes().all(|b| b.is_ascii_hexdigit());
    let base = hex.then(|| {
        Git::new(root)
            .args(["rev-parse", "--verify", "--quiet"])
            .rev(format!("{named}^{{commit}}"))
            .try_run()
    })??;
    is_ancestor(root, &base, tip).then_some(base)
}

fn is_ancestor(root: &Path, base: &str, of: &str) -> bool {
    Git::new(root)
        .args(["merge-base", "--is-ancestor"])
        .revs([base, of])
        .succeeded()
}

pub(super) fn render(r: &ListReport) -> String {
    let on = match &r.current {
        Some(branch) => format!("`{branch}`"),
        None => "the detached HEAD".into(),
    };
    if r.open.is_empty() {
        return "No open proposal: there is no `propose/*` branch here.".into();
    }
    let mut out = format!("{} open proposal(s), read against {on}.\n", r.open.len());
    for p in &r.open {
        let base = match (&p.base, p.base_is_ancestor) {
            (Some(b), Some(true)) => format!("drafted from {b}, which {on} still holds"),
            (Some(b), _) => format!("drafted from {b}, which {on} does NOT hold"),
            (None, _) => "its name gives no commit it was drafted from".into(),
        };
        let _ = write!(out, "\n{} — {base}\n", p.branch);
        if p.drafts.is_empty() {
            out.push_str("  no drafts\n");
        }
        for d in &p.drafts {
            let verb = match d.verb.as_str() {
                "" => String::new(),
                v => format!("{v}: "),
            };
            let taken = if d.taken { "  (already taken)" } else { "" };
            let _ = writeln!(out, "  {} {verb}{}{taken}", d.commit, d.subject);
            for path in &d.paths {
                let _ = writeln!(out, "      {path}");
            }
            if let Some(record) = &d.declined {
                let _ = writeln!(out, "      declined by {record}");
            }
        }
    }
    out.push_str(
        "\nTake drafts with `yidam propose accept <commit>...`. Refuse one by naming its node \
         and finding\nunder `declines:` in a decision record. Delete a branch once nothing on \
         it is wanted.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{commit, git, git_out, init, write};

    /// Two drafts, so that the second row's paths do not run into the first's.
    #[test]
    fn each_draft_lists_the_paths_it_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        init(root);
        commit(root, "genesis: nothing");
        let head = git_out(root, &["rev-parse", "--short", "HEAD"]);
        git(root, &["switch", "-q", "-c", &format!("propose/{head}")]);
        write(root, "one.yml", "x");
        commit(root, "open: one\n\nFinding: orphan-in one.yml");
        // git quotes the first of these (#2827).
        #[cfg(unix)]
        let second = ["a \"quote\".yml", "two words.yml"];
        #[cfg(not(unix))]
        let second = ["a.yml", "two words.yml"];
        second.iter().for_each(|p| write(root, p, "x"));
        commit(root, "open: two");
        git(root, &["switch", "-q", "main"]);

        let declines = Declines::default();
        let open = open(root, &declines).unwrap();
        let drafts = &open[0].drafts;
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].paths, ["one.yml"]);
        assert_eq!(drafts[0].node.as_deref(), Some("one.yml"));
        assert_eq!(drafts[1].paths, second);
    }
}
