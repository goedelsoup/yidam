//! `cluster land --drafts` — landing what a server off loopback drafted (RFC-0029 §2.2, #429).
//!
//! `yidam serve` off loopback has no key that moves a ref. It writes a proposal into the
//! vault's drafts area ([`crate::vault::Drafts`]) and answers. This runs on a schedule, in the
//! one pod that holds the write credential, and settles what is waiting there.
//!
//! # A draft
//!
//! A git bundle whose `refs/yidam/out` is the draft's last commit, and a [`Draft`] record
//! naming it. The bundle is written first, so a server that dies between the two leaves a
//! file nothing reads. The record's name is the digest of its own bytes: two servers cannot
//! write over each other, and the same draft written twice is one draft.
//!
//! # Settled by a second object
//!
//! A draft is waiting while `settled/` holds nothing under its id. Landing or refusing writes
//! a [`Settled`] there, which stops the retry and tells the caller what happened. Nothing is
//! deleted, and a server cannot write there.
//!
//! # Three answers
//!
//! - **landed** — the commits stand on `propose/<head>`, byte for byte. Never re-parented: a
//!   proposal is a proposal about the commit it was drafted at.
//! - **refused** — the draft is not one this will ever land. Recorded, and the sweep succeeds.
//! - **left** — nothing was decided. Either the corpus's own cap on open proposals is reached,
//!   which is ordinary, or something failed that is no fault of the draft's. Nothing is
//!   recorded in the vault, the next sweep tries again, and a failure fails this one once
//!   every other draft has been tried.
//!
//! # Safe to repeat
//!
//! The push is create-only, so a sweep never moves a branch that stands. One that died between
//! the push and the record finds its own commit on the branch next time, and records it. Two at
//! once push the same commit to the same name, or lose the race and read the branch again.
//!
//! # What it trusts
//!
//! The branch's own tip, for `[serve]`, `[propose]` and `[cluster]`. Of the draft, nothing. The
//! record is compared with the commits and never used in their place, and
//! [`crate::cmd::propose::verify`] holds each commit to an act `propose` drafts. What it
//! cannot tell is whether the person a draft is committed as asked for it: a server that lies
//! can draft as anyone it is mapped to, onto `propose/*`, and no further.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::github_app::{GitAuthArgs, PushAuth};
use super::land::{lost_the_race, ATTEMPTS};
use super::{clone_branch_as, deliver, RemoteArgs, VaultArgs, OUT_REF};
use crate::cmd::propose::verify;
use crate::cmd::propose::write::{branch_for, short_of};
use crate::cmd::run::exec::Scratch;
use crate::config::{Act, Committer, Config, YidamConfig};
use crate::deps::sha256_hex;
use crate::git::Git;
use crate::report::Format;
use crate::vault::{Area, Drafts, Found};

/// The version of a [`Draft`] and a [`Settled`].
///
/// Its own number, and not `CONTRACT_VERSION`: a workflow's pods run one image, but a server
/// and a sweep are two deployments that are upgraded apart.
pub(super) const DRAFT_FORMAT: u32 = 1;

/// A record is five short fields.
const MAX_RECORD: u64 = 64 * 1024;
/// A proposal is a few lines in each of some files.
const MAX_BUNDLE: u64 = 16 * 1024 * 1024;
const MAX_BLOB: u64 = 4 * 1024 * 1024;
/// Past this, checking one draft could outlast the pod's deadline on every sweep.
const MAX_COMMITS: usize = 1000;
/// The most one sweep tries. The rest wait for the next one.
const MAX_DRAFTS: usize = 200;

/// Under `settled/`, the id of the last draft a sweep took up. Not a record's name, so [`ids`]
/// passes over it, and no server can write it.
const CURSOR: &str = "cursor";

/// The ref a draft's bundle is fetched into, in the lander's scratch clone.
const INCOMING: &str = "refs/yidam/draft";

/// What a server says it drafted. Every field is compared with the commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    pub format_version: u32,
    /// The verified OAuth subject that asked, which `[serve.oauth.authors]` maps to a committer.
    pub subject: String,
    /// The commit it was drafted at, in full.
    pub base: String,
    /// The last commit of the draft, in full.
    pub commit: String,
    /// The digest of the bundle that carries it, which is that object's name.
    pub bundle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outcome {
    Landed,
    Refused,
}

/// What became of a draft, as `settled/<id>.json` holds it.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Settled {
    pub format_version: u32,
    /// The draft's id: the digest of its record.
    pub draft: String,
    pub outcome: Outcome,
    /// The branch it stands on. Absent where it was refused.
    pub target: Option<String>,
    pub commit: Option<String>,
    /// Why it was refused. Absent where it landed.
    pub reason: Option<String>,
}

/// A draft nothing was decided about.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Left {
    pub draft: String,
    pub because: String,
    /// Whether something failed, as opposed to the draft waiting its turn.
    pub fault: bool,
}

/// What a sweep did.
#[derive(Debug, Default, Serialize)]
pub(super) struct Swept {
    pub format_version: u32,
    pub settled: Vec<Settled>,
    pub left: Vec<Left>,
    /// What stopped the whole sweep, where something did.
    pub fault: Option<String>,
}

/// Why a draft did not land.
enum Stop {
    /// It never will.
    Refused(String),
    /// It may, and nothing is wrong.
    Waits(String),
    /// Something other than the draft failed.
    Fault(anyhow::Error),
}

impl From<anyhow::Error> for Stop {
    fn from(e: anyhow::Error) -> Self {
        Self::Fault(e)
    }
}

type Checked<T> = std::result::Result<T, Stop>;

fn refuse<T>(why: impl Into<String>) -> Checked<T> {
    Err(Stop::Refused(why.into()))
}

pub(super) fn run(
    remote: &RemoteArgs,
    auth: &GitAuthArgs,
    vault: &VaultArgs,
    out: Option<&Path>,
    format: Format,
) -> Result<()> {
    let scratch = Scratch::new("land-drafts")?;
    let mut swept = Swept {
        format_version: DRAFT_FORMAT,
        ..Swept::default()
    };
    if let Err(e) = sweep(scratch.path(), remote, auth, vault, &mut swept) {
        swept.fault = Some(format!("{e:#}"));
    }
    let failed = swept.left.iter().filter(|l| l.fault).count();
    let fault = swept.fault.clone();
    // Before the exit code is decided, so a sweep that failed still says what it settled.
    deliver(scratch.path(), format, out, swept, render)?;
    match (fault, failed) {
        (Some(why), _) => bail!("the sweep stopped: {why}"),
        (None, 0) => Ok(()),
        (None, n) => bail!(
            "{n} draft{} could not be tried, and will be on the next sweep",
            if n == 1 { "" } else { "s" }
        ),
    }
}

fn sweep(
    scratch: &Path,
    remote: &RemoteArgs,
    auth: &GitAuthArgs,
    vault: &VaultArgs,
    swept: &mut Swept,
) -> Result<()> {
    let store = vault.open()?;
    let drafts = store.drafts();
    let incoming = ids(drafts, Area::Incoming)?;
    let settled = ids(drafts, Area::Settled)?;
    let waiting: Vec<&String> = incoming.difference(&settled).collect();
    let last = match drafts.read(Area::Settled, CURSOR, MAX_RECORD)? {
        Found::Bytes(b) => String::from_utf8_lossy(&b).into_owned(),
        // Lost or expired: from the first id, which is where the first sweep starts.
        Found::Absent | Found::Unreadable(_) => String::new(),
    };
    let (waiting, later) = turn(&waiting, &last);
    for id in later {
        swept.left.push(Left {
            draft: id.clone(),
            because: format!(
                "a sweep tries {MAX_DRAFTS} drafts, and the next one goes on from where this \
                 one stopped"
            ),
            fault: false,
        });
    }
    // Before the credential is resolved: for an App that mints a token, and most sweeps find
    // nothing to land.
    if waiting.is_empty() {
        return Ok(());
    }
    // After the listing, so the branch holds every base a waiting draft could name.
    let (url, push) = auth.resolve(&remote.remote)?;
    let root = scratch.join("corpus");
    clone_branch_as(&url, &remote.branch, &root, &push)?;
    crate::projection::refuse_if_projection(&root, "cluster land")?;
    let config = Config::at(&root);
    let lander = Lander {
        root: &root,
        remote: &url,
        scratch,
        branch: &remote.branch,
        config: config.strict()?,
        push: &push,
        drafts,
    };
    for id in waiting {
        // Before it is tried and not after, so a draft that kills the pod is not the first one
        // the next sweep meets. A sweep that cannot write here could record no outcome either.
        drafts
            .write(Area::Settled, CURSOR, id.as_bytes())
            .context("recording which draft is being tried")?;
        lander.settle(id, swept);
    }
    Ok(())
}

/// Of the ids `waiting` in order, the ones this sweep tries and the ones it leaves.
///
/// It goes on from the id after `last`, and round to the start. In id order every time, the
/// same [`MAX_DRAFTS`] drafts that keep failing would be all that any sweep ever tried.
fn turn<'a>(waiting: &[&'a String], last: &str) -> (Vec<&'a String>, Vec<&'a String>) {
    let mut ids = waiting.to_vec();
    ids.rotate_left(waiting.partition_point(|id| id.as_str() <= last));
    let later = ids.split_off(ids.len().min(MAX_DRAFTS));
    (ids, later)
}

/// The ids of the records in `area`. Any other name is not a record.
fn ids(drafts: &dyn Drafts, area: Area) -> Result<BTreeSet<String>> {
    Ok(drafts
        .list(area)?
        .into_iter()
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|id| is_digest(id))
        .collect())
}

/// A sha256 as this tool writes one. Asked of whatever becomes part of an object's name.
fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn record_name(id: &str) -> String {
    format!("{id}.json")
}

#[derive(Clone, Copy)]
struct Lander<'a> {
    /// A clone of the branch: the sweep's own, or the one draft's that [`Lander::land`] makes.
    root: &'a Path,
    /// Where proposals are pushed. Named rather than `origin`, which in a draft's clone is the
    /// sweep's.
    remote: &'a str,
    scratch: &'a Path,
    branch: &'a str,
    config: &'a YidamConfig,
    push: &'a PushAuth,
    drafts: &'a dyn Drafts,
}

impl Lander<'_> {
    /// Land or refuse one draft and record which, or say why neither happened.
    fn settle(&self, id: &str, swept: &mut Swept) {
        let settled = Settled {
            format_version: DRAFT_FORMAT,
            draft: id.to_string(),
            outcome: Outcome::Refused,
            target: None,
            commit: None,
            reason: None,
        };
        let settled = match self.land(id) {
            Ok(Some((target, commit))) => Settled {
                outcome: Outcome::Landed,
                target: Some(target),
                commit: Some(commit),
                ..settled
            },
            // Another sweep settled it since the listing.
            Ok(None) => return,
            Err(Stop::Refused(reason)) => Settled {
                reason: Some(reason),
                ..settled
            },
            Err(Stop::Waits(because)) => {
                return swept.left.push(Left {
                    draft: id.to_string(),
                    because,
                    fault: false,
                })
            }
            Err(Stop::Fault(e)) => {
                return swept.left.push(Left {
                    draft: id.to_string(),
                    because: format!("{e:#}"),
                    fault: true,
                })
            }
        };
        match self.record(&settled) {
            Ok(()) => swept.settled.push(settled),
            // A landing not recorded is found on its branch by the next sweep, and recorded.
            Err(e) => swept.left.push(Left {
                draft: id.to_string(),
                because: format!(
                    "{}, and that could not be recorded: {e:#}",
                    match &settled.reason {
                        None => "it landed".to_string(),
                        Some(why) => format!("it was refused ({why})"),
                    }
                ),
                fault: true,
            }),
        }
    }

    fn record(&self, settled: &Settled) -> Result<()> {
        let json = serde_json::to_vec_pretty(settled).context("serializing the outcome")?;
        self.drafts
            .write(Area::Settled, &record_name(&settled.draft), &json)
    }

    /// The branch and commit draft `id` stands at, or `None` where it is settled already.
    fn land(&self, id: &str) -> Checked<Option<(String, String)>> {
        let name = record_name(id);
        // The listing is as old as the drafts before this one. Asked again, so a branch a
        // person has since deleted is not put back.
        if self.drafts.read(Area::Settled, &name, MAX_RECORD)? != Found::Absent {
            return Ok(None);
        }
        let draft = self.record_of(id, &name)?;
        // A clone of its own, sharing the sweep's objects and adding to none of them. In one
        // clone a draft could lean on commits an earlier one brought, and what became of it
        // would depend on what else was waiting.
        let repo = self.scratch.join("draft.git");
        Git::new(self.scratch)
            .args(["clone", "-q", "--bare", "--shared"])
            .arg(self.root)
            .arg(&repo)
            .run()
            .context("making the draft's scratch clone")?;
        let alone = Lander {
            root: &repo,
            ..*self
        };
        let stood = alone.stand(&draft);
        std::fs::remove_dir_all(&repo).context("removing the draft's scratch clone")?;
        stood.map(Some)
    }

    /// Check the draft in this clone, then create its branch.
    fn stand(&self, draft: &Draft) -> Checked<(String, String)> {
        self.fetch(draft)?;
        let (base, chain) = self.chain(draft)?;
        self.permitted(draft, &base, &chain)?;
        self.create(&base, &draft.commit)
    }

    // ── the record ────────────────────────────────────────────────────────────

    fn record_of(&self, id: &str, name: &str) -> Checked<Draft> {
        let bytes = match self.drafts.read(Area::Incoming, name, MAX_RECORD)? {
            Found::Bytes(b) => b,
            Found::Unreadable(why) => return refuse(why),
            Found::Absent => {
                return Err(Stop::Waits(
                    "its record was removed during the sweep".into(),
                ))
            }
        };
        if sha256_hex(&bytes) != id {
            return refuse("the record is not the bytes its name is a digest of");
        }
        // Read as a version first, so a draft from a newer server is refused for being one.
        #[derive(Deserialize)]
        struct Versioned {
            format_version: u32,
        }
        match serde_json::from_slice::<Versioned>(&bytes) {
            Ok(v) if v.format_version != DRAFT_FORMAT => {
                return refuse(format!(
                    "the record is format_version {}, and this lander reads {DRAFT_FORMAT}: the \
                     server and the sweep run different releases",
                    v.format_version
                ))
            }
            _ => {}
        }
        // Neither the parser's words nor the record's: both hold whatever was put there.
        let Ok(draft) = serde_json::from_slice::<Draft>(&bytes) else {
            return refuse("the record is not a draft's");
        };
        if !is_digest(&draft.bundle) {
            return refuse("the record names a bundle by something that is not a digest");
        }
        Ok(draft)
    }

    // ── the commits ───────────────────────────────────────────────────────────

    /// Bring the draft's commits into the clone, as [`INCOMING`].
    fn fetch(&self, draft: &Draft) -> Checked<()> {
        let name = format!("{}.bundle", draft.bundle);
        let bytes = match self.drafts.read(Area::Incoming, &name, MAX_BUNDLE)? {
            Found::Bytes(b) => b,
            Found::Unreadable(why) => return refuse(why),
            Found::Absent => return refuse("the bundle its record names is not in the vault"),
        };
        if sha256_hex(&bytes) != draft.bundle {
            return refuse("the bundle is not the bytes its name is a digest of");
        }
        let file = self.scratch.join("draft.bundle");
        std::fs::write(&file, bytes)
            .context("writing the draft's bundle to the scratch directory")?;
        // A prerequisite the branch does not hold fails here. The clone is of the branch alone.
        let verified = Git::new(self.root)
            .args(["bundle", "verify", "-q"])
            .arg(&file)
            .output()?;
        if !verified.status.success() {
            return refuse(format!(
                "its bundle does not verify against {}: it is damaged, or was drafted at a \
                 commit that is not on the branch",
                self.branch
            ));
        }
        let fetched = Git::new(self.root)
            .config("fetch.fsckObjects", "true")
            .args(["fetch", "-q", "--no-tags"])
            .arg(&file)
            .arg(format!("+{OUT_REF}:{INCOMING}"))
            .output()?;
        if !fetched.status.success() {
            let stderr = String::from_utf8_lossy(&fetched.stderr);
            // The one failure of this that is the pod's and not the bundle's.
            if stderr.contains("No space left") {
                return Err(anyhow!("unpacking the draft's bundle: {}", stderr.trim()).into());
            }
            return refuse(format!(
                "its bundle does not unpack, or carries no {OUT_REF}: it is truncated or was \
                 not made by a yidam server"
            ));
        }
        let tip = self.git(&["rev-parse", "--verify", &format!("{INCOMING}^{{}}")])?;
        if tip != draft.commit {
            return refuse("the record names a commit other than the one its bundle carries");
        }
        if self.git(&["cat-file", "-t", INCOMING])? != "commit" {
            return refuse(format!("its bundle's {OUT_REF} is not a commit"));
        }
        Ok(())
    }

    /// The commit the draft was made at, and its commits from the oldest.
    ///
    /// The base is where the chain leaves the branch, found by walking. The record's claim is
    /// then compared with it.
    fn chain(&self, draft: &Draft) -> Checked<(String, Vec<String>)> {
        let walked = self.git(&[
            "rev-list",
            "--reverse",
            "--topo-order",
            "--parents",
            &format!("--max-count={}", MAX_COMMITS + 1),
            INCOMING,
            &format!("^refs/heads/{}", self.branch),
        ])?;
        let lines: Vec<&str> = walked.lines().collect();
        if lines.is_empty() {
            return refuse(format!("its commits are already on {}", self.branch));
        }
        if lines.len() > MAX_COMMITS {
            return refuse(format!(
                "it is over the {MAX_COMMITS} commits a draft may hold"
            ));
        }
        let mut base = None;
        let mut chain: Vec<String> = Vec::new();
        for line in lines {
            let mut shas = line.split_whitespace();
            let (Some(commit), Some(parent), None) = (shas.next(), shas.next(), shas.next()) else {
                return refuse("its commits are not a single line: one is a merge or a root");
            };
            // Walked from one commit through one parent each, so every other line's parent is the
            // line before it. The first line's is the commit the branch already holds.
            base.get_or_insert_with(|| parent.to_string());
            chain.push(commit.to_string());
        }
        let base = base.context("a chain with a first commit has a base")?;
        if base != draft.base {
            return refuse(format!(
                "the record names a base other than {}, which is where its commits leave {}",
                short_of(self.root, &base),
                self.branch
            ));
        }
        Ok((base, chain))
    }

    // ── what the corpus permits ───────────────────────────────────────────────

    fn permitted(&self, draft: &Draft, base: &str, chain: &[String]) -> Checked<()> {
        if self.config.serve.act == Act::Off {
            return refuse(format!(
                "`[serve] act` is off on {}, so no server may write to this corpus",
                self.branch
            ));
        }
        let Some(committer) = self.config.serve.oauth.authors.get(&draft.subject) else {
            return refuse(format!(
                "`[serve.oauth.authors]` on {} maps no committer to the subject it was drafted \
                 for",
                self.branch
            ));
        };
        for commit in chain {
            self.commit(commit, base, committer)
                .map_err(|stop| match stop {
                    Stop::Refused(why) => {
                        Stop::Refused(format!("commit {}: {why}", short_of(self.root, commit)))
                    }
                    other => other,
                })?;
        }
        Ok(())
    }

    fn commit(&self, commit: &str, base: &str, committer: &Committer) -> Checked<()> {
        let raw = self.git(&[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%an <%ae>%x00%cn <%ce>%x00%B",
            commit,
        ])?;
        let mut fields = raw.splitn(3, '\0');
        let (Some(by), Some(as_), Some(message)) = (fields.next(), fields.next(), fields.next())
        else {
            return refuse("it does not read as a commit");
        };
        let is = |wrote: &str, who: (&str, &str)| {
            wrote
                .strip_suffix('>')
                .and_then(|w| w.rsplit_once(" <"))
                .is_some_and(|(n, e)| as_git(n) == as_git(who.0) && as_git(e) == as_git(who.1))
        };
        if !is(as_, (&committer.name, &committer.email)) {
            return refuse(
                "its committer is not the one `[serve.oauth.authors]` maps the subject to",
            );
        }
        let tool = crate::git::author("propose");
        if !is(by, tool.pair()) {
            return refuse(format!(
                "its author is not `{}`, which drafts it",
                tool.name
            ));
        }

        let (path, old, new) = self.one_path(commit)?;
        let before = self.text(&old)?;
        let after = new.map(|blob| self.text(&blob)).transpose()?;
        verify::check(
            &verify::Commit {
                message,
                base,
                path: &path,
                before: &before,
                after: after.as_deref(),
            },
            &self.config.propose,
        )
        .map_err(Stop::Refused)
    }

    /// The one file a commit changes or deletes: its path, the blob before and the one after.
    fn one_path(&self, commit: &str) -> Checked<(String, String, Option<String>)> {
        let out = Git::new(self.root)
            .args(["diff-tree", "-r", "-z", "--raw", "--no-renames"])
            .args(["--no-commit-id", "--ignore-submodules=none"])
            .rev(commit)
            .output()?;
        if !out.status.success() {
            return Err(anyhow!(
                "reading what {commit} changes: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )
            .into());
        }
        let Ok(raw) = String::from_utf8(out.stdout) else {
            return refuse("it touches a path that is not UTF-8");
        };
        let mut parts = raw.split_terminator('\0');
        let (Some(meta), Some(path), None) = (parts.next(), parts.next(), parts.next()) else {
            return refuse("it does not change exactly one file, and a proposal's commit does");
        };
        let meta: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        let [was, is, old, new, status] = meta[..] else {
            return Err(anyhow!("git described a change as {} fields", meta.len()).into());
        };
        // Before anything reads the old blob. A submodule's is a commit no clone here holds, and
        // failing to read it would leave the draft for the next sweep, and the one after.
        if matches!(status, "M" | "D") && !was.starts_with("100") {
            return refuse(format!("{path:?} was not a plain file"));
        }
        let new = match status {
            "M" if is == "100644" => Some(new.to_string()),
            "D" => None,
            "A" => {
                return refuse(format!(
                    "it adds {path:?}, and a proposal over the server adds no file"
                ))
            }
            _ => {
                return refuse(format!(
                    "it makes {path:?} something other than a plain file"
                ))
            }
        };
        Ok((path.to_string(), old.to_string(), new))
    }

    /// A blob's bytes as text, exactly: the checks compare what a file ends in too.
    fn text(&self, blob: &str) -> Checked<String> {
        let size = self.git(&["cat-file", "-s", blob])?;
        if size.parse::<u64>().map_or(true, |n| n > MAX_BLOB) {
            return refuse(format!("it touches a file of over {MAX_BLOB} bytes"));
        }
        let out = Git::new(self.root)
            .args(["cat-file", "blob"])
            .rev(blob)
            .output()?;
        if !out.status.success() {
            return Err(anyhow!("reading blob {blob} from the scratch clone").into());
        }
        String::from_utf8(out.stdout)
            .or_else(|_| refuse("it touches a file that is not UTF-8 text"))
    }

    // ── the branch ────────────────────────────────────────────────────────────

    /// Create `propose/<base>` at `commit`, or find it there.
    fn create(&self, base: &str, commit: &str) -> Checked<(String, String)> {
        let target = branch_for(&short_of(self.root, base));
        let mut attempts = 0;
        loop {
            attempts += 1;
            let open = self.open_proposals()?;
            // By prefix, since another clone may abbreviate the same commit to another length.
            let standing = open.iter().find(|(_, name)| {
                name.strip_prefix("propose/").is_some_and(|short| {
                    short.len() >= 4
                        && short.bytes().all(|b| b.is_ascii_hexdigit())
                        && base.starts_with(short)
                })
            });
            if let Some((tip, name)) = standing {
                if tip == commit {
                    return Ok((name.clone(), commit.to_string()));
                }
                return refuse(format!(
                    "{name} already stands, with other proposals drafted at the same commit. A \
                     person merges or deletes it before that commit is proposed about again"
                ));
            }
            if let Some(cap) = self.config.cluster.max_open_proposals {
                if open.len() >= cap {
                    return Err(Stop::Waits(format!(
                        "{} proposal branches are open and [cluster] max_open_proposals is \
                         {cap}. It lands once one is merged or deleted",
                        open.len()
                    )));
                }
            }
            let out = self
                .push
                .git(self.root)
                .args(["push", "-q", self.remote])
                .arg(format!("{commit}:refs/heads/{target}"))
                .arg(format!("--force-with-lease=refs/heads/{target}:"))
                .output()?;
            if out.status.success() {
                return Ok((target, commit.to_string()));
            }
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // Somebody else wrote the branch first. The next round reads what they wrote.
            if attempts < ATTEMPTS && lost_the_race(&stderr) {
                continue;
            }
            // Never a refusal: a key that expired is not something wrong with the draft.
            return Err(
                anyhow!("the lander could not write refs/heads/{target}:\n{stderr}").into(),
            );
        }
    }

    /// Every `propose/*` branch on the remote, as `(tip, name)`.
    fn open_proposals(&self) -> Result<Vec<(String, String)>> {
        Ok(self
            .push
            .git(self.root)
            .args(["ls-remote", "--heads", self.remote, "refs/heads/propose/*"])
            .run()?
            .lines()
            .filter_map(|l| {
                let (sha, name) = l.split_once('\t')?;
                Some((
                    sha.to_string(),
                    name.strip_prefix("refs/heads/")?.to_string(),
                ))
            })
            .collect())
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        Git::new(self.root).args(args).run()
    }
}

/// A name or an email without what git may drop when it writes one into a commit: some
/// characters anywhere, and some punctuation at either end. Which punctuation has changed
/// between git releases, and `Ada Lovelace Jr.` keeps or loses its full stop by it, so both
/// sides of a comparison are read through this.
fn as_git(s: &str) -> String {
    let crud =
        |c: char| c <= ' ' || matches!(c, '.' | ',' | ':' | ';' | '<' | '>' | '"' | '\\' | '\'');
    s.trim_matches(crud)
        .chars()
        .filter(|c| !matches!(c, '\n' | '<' | '>'))
        .collect()
}

fn render(s: &Swept) -> String {
    let short = |id: &str| id.get(..12).unwrap_or(id).to_string();
    let mut out = String::new();
    if s.settled.is_empty() && s.left.is_empty() && s.fault.is_none() {
        return "no draft is waiting\n".to_string();
    }
    for d in &s.settled {
        let _ = match (&d.target, &d.reason) {
            (Some(target), _) => writeln!(out, "landed {}  on {target}", short(&d.draft)),
            (None, why) => writeln!(
                out,
                "refused {}  {}",
                short(&d.draft),
                why.as_deref().unwrap_or("")
            ),
        };
    }
    for l in &s.left {
        let word = if l.fault { "failed" } else { "waiting" };
        let _ = writeln!(out, "{word} {}  {}", short(&l.draft), l.because);
    }
    if let Some(why) = &s.fault {
        let _ = writeln!(out, "the sweep stopped: {why}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What git wrote is compared with what the corpus maps, and git does not write a name as
    /// it was given.
    #[test]
    fn a_mapped_name_is_compared_as_git_commits_it() {
        let dir = tempfile::tempdir().unwrap();
        crate::git::fixture::init(dir.path());
        for name in [
            "Ada Lovelace",
            "Ada Lovelace Jr.",
            "\"Ada\", of London",
            "Åsa Ö",
        ] {
            let tree = Git::new(dir.path())
                .args(["mktree"])
                .stdin(Vec::new())
                .run()
                .unwrap();
            let commit = Git::new(dir.path())
                .args(["commit-tree", &tree, "-m", "x"])
                .env("GIT_COMMITTER_NAME", name)
                .env("GIT_COMMITTER_EMAIL", "ada@example.org")
                .env("GIT_AUTHOR_NAME", "x")
                .env("GIT_AUTHOR_EMAIL", "x@example.org")
                .run()
                .unwrap();
            let wrote = Git::new(dir.path())
                .args(["log", "-1", "--format=%cn", &commit])
                .run()
                .unwrap();
            assert_eq!(as_git(name), as_git(&wrote), "{wrote}");
        }
    }

    /// Drafts that are never settled do not keep the others from their turn.
    #[test]
    fn every_draft_is_tried_however_many_before_it_keep_failing() {
        let ids: Vec<String> = (0..MAX_DRAFTS * 2 + 50)
            .map(|n| sha256_hex(n.to_string().as_bytes()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let waiting: Vec<&String> = ids.iter().collect();
        let (mut tried, mut last) = (BTreeSet::new(), String::new());
        for _ in 0..3 {
            let (now, later) = turn(&waiting, &last);
            assert_eq!(now.len(), MAX_DRAFTS);
            assert_eq!(now.len() + later.len(), ids.len());
            last = now[now.len() - 1].clone();
            tried.extend(now);
        }
        assert_eq!(tried.len(), ids.len());
        // Fewer than a turn: all of them, from wherever the last one stopped.
        let (now, later) = turn(&waiting[..3], &ids[0]);
        assert_eq!(now, [&ids[1], &ids[2], &ids[0]]);
        assert!(later.is_empty());
        assert!(turn(&[], &last).0.is_empty());
    }

    #[test]
    fn a_digest_is_sixty_four_lowercase_hex() {
        assert!(is_digest(&sha256_hex(b"x")));
        assert!(!is_digest(&sha256_hex(b"x").to_uppercase()));
        assert!(!is_digest("../../etc/passwd"));
        assert!(!is_digest(&sha256_hex(b"x")[1..]));
    }
}
