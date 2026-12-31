//! `cluster land` — the one command that writes a ref, and what it checks before it does.
//!
//! The lander holds the write credential, so everything the invariant means on a cluster is
//! decided here, and the decisions are made from the commit rather than from the pod that
//! built it:
//!
//! - **Class is read off the commit's subject**, with `classify_commit`, the same parity
//!   function every other reader of the vocabulary uses. The step's record carries a `class`
//!   too, and it is compared and refused on mismatch, never used. A step that lied about its
//!   class would have to also forge its own subject line, and the subject line is what
//!   decides — so a lie in the record buys nothing.
//! - **The ref follows the class.** Operational lands on the branch; epistemic lands on
//!   `propose/<input>` and never on the branch. This is `Capability::route` restated over a
//!   commit rather than a declaration, and it is the whole of the manifest's say in where a
//!   commit goes: there is no field that moves an epistemic commit to the branch, because
//!   the lander does not read one.
//! - **The write is a compare-and-swap.** `--force-with-lease=<ref>:<expected>` is git's
//!   spelling of *only if nobody else moved it*, and an empty expected value is *only if it
//!   does not exist* — the two cases `run` handles with `update-ref <ref> <new> <old>` and
//!   the all-zero sha.
//!
//! # Retry on conflict is a re-parent, and it is refused when it should be
//!
//! Two runs can be in flight on one corpus, or a person can push while a step is computing.
//! Then the branch has moved since the pin, the lease fails, and the commit's parent is no
//! longer the tip. The commit is rebuilt on the new tip — same tree changes, same message,
//! same author — **only if the move did not touch what the step reads.** If it did, the
//! step's receipt would record an input state the commit's parent does not have, which is a
//! receipt that lies. So the lander lands nothing, says so, and the next admission finds the
//! step stale and runs it against the new tip. A step's result is a function of its inputs;
//! moving it under inputs that changed is not a retry, it is a different run.
//!
//! It is refused too where the new tip holds the step's receipt in a later format: rebuilding the
//! commit there would write this yidam's over it.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::github_app::{GitAuthArgs, PushAuth};
use super::{
    bundle, clone_branch_as, deliver, pin, read_step_output, Landed, RemoteArgs, StepOutput,
    VaultArgs, CONTRACT_VERSION,
};
use crate::capabilities::MANIFEST;
use crate::cmd::propose::write::{branch_for, commit_tree, git, short_of, TempIndex};
use crate::cmd::run::exec::Scratch;
use crate::git::Git;
use crate::report::Format;
use crate::vault::Store;

/// The ref a step's bundle is fetched into, in the lander's scratch clone.
const INCOMING: &str = "refs/yidam/incoming";

/// How many times the lease is retried before the lander gives up on a busy ref.
///
/// Each retry is a fetch and a re-parent, and a ref that moves faster than that for five
/// rounds is not a race, it is a corpus being pushed to continuously; landing into that
/// blind is not what this is for.
pub(super) const ATTEMPTS: u32 = 5;

/// Whether a refused push lost a race for the ref, which is answered by reading the remote
/// again rather than by passing git's words on.
///
/// `(stale info)` is the client's lease failing: the ref moved between the read and the write.
/// `cannot lock ref` is the remote's own ref lock refusing it, which is what the same race
/// looks like when the other writer's push lands while this one is in flight — an empty lease
/// is checked by the client against a ref that was absent when it looked (#2163). Anything else
/// is the remote's answer — a permission refused, a hook, a missing repository — and the
/// lander does not paraphrase it.
pub(super) fn lost_the_race(stderr: &str) -> bool {
    stderr.contains("stale info") || stderr.contains("cannot lock ref")
}

pub(super) fn run(
    step_output: &str,
    remote: &RemoteArgs,
    auth: &GitAuthArgs,
    vault: &VaultArgs,
    out: Option<&Path>,
    format: Format,
) -> Result<()> {
    let claim = read_step_output(step_output)?;
    let landed = (|| {
        let store = vault.open()?;
        // Before the clone, which needs the credential too. For an App this mints the token:
        // nothing else in the workflow ever holds it (#1233).
        let (url, push) = auth.resolve(&remote.remote)?;
        let scratch = Scratch::new("land")?;
        let root = scratch.path().join("corpus");
        clone_branch_as(&url, &remote.branch, &root, &push)?;
        crate::projection::refuse_if_projection(&root, "cluster land")?;
        // The landing ends by pinning the branch in the vault, which a declared private path
        // refuses (#2541). Asked here so that it refuses before a ref has moved.
        crate::publish::clear_repository(&root)?;
        super::commits_as_the_pod(&root)?;
        let record = land_in(&root, scratch.path(), &claim, remote, &push, store.as_ref())?;
        Ok::<_, anyhow::Error>((scratch, root, record))
    })();
    match landed {
        Ok((_scratch, root, record)) => deliver(&root, format, out, record, render),
        Err(e) => {
            // The lander's reason outranks the record of it: a failed write is added to the
            // error, never put in its place.
            if let Some(path) = out {
                if let Err(w) = write_refusal(path, &claim, &e) {
                    return Err(e.context(format!("and the refusal was not recorded: {w:#}")));
                }
            }
            Err(e)
        }
    }
}

/// What the lander writes when it lands nothing and fails: the reason, as a record.
///
/// Without it, a refusal's reason reached the pod's stderr and nowhere else, and a log is not
/// a record. Argo keeps a failed node's output parameter, so `cluster status` reads this where
/// it reads a landing (#1236). The pod still fails: a refusal stops the chain.
#[derive(Debug, serde::Serialize)]
pub(super) struct Refused {
    pub format_version: u32,
    pub step: String,
    /// The pinned commit the step ran against.
    pub input: String,
    /// The lander's reason, as it printed it.
    pub refused: String,
}

fn write_refusal(path: &Path, claim: &StepOutput, e: &anyhow::Error) -> Result<()> {
    let record = Refused {
        format_version: CONTRACT_VERSION,
        step: claim.step.clone(),
        input: claim.input.clone(),
        refused: format!("{e:#}"),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(&record).context("serializing the refusal")?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

/// Land `claim`'s commit from the clone at `root`, whose `origin` is the remote. Every git
/// call that reaches `origin` carries `push`.
pub(super) fn land_in(
    root: &Path,
    scratch: &Path,
    claim: &StepOutput,
    remote: &RemoteArgs,
    push: &PushAuth,
    store: &dyn Store,
) -> Result<Landed> {
    let branch = &remote.branch;
    let (Some(sha), Some(digest)) = (&claim.sha, &claim.bundle) else {
        // Fresh or unchanged: nothing to land, and the next step reads the branch as it is.
        let next = pin::pin_of(root, branch, store, scratch)?;
        return Ok(Landed {
            format_version: CONTRACT_VERSION,
            step: claim.step.clone(),
            landed: None,
            target: None,
            class: claim.class.clone(),
            reparented: false,
            attempts: 0,
            next,
        });
    };

    // ── the commit, as the bundle carries it ──────────────────────────────────
    let file = scratch.join("in.bundle");
    bundle::fetch(store, digest, &file)?;
    Git::new(root)
        .args(["bundle", "verify", "-q"])
        .arg(&file)
        .run()
        .with_context(|| {
            format!(
                "the bundle for `{}` does not verify against this clone",
                claim.step
            )
        })?;
    Git::new(root)
        .args(["fetch", "-q"])
        .arg(&file)
        .arg(format!("{}:{INCOMING}", super::OUT_REF))
        .run()?;
    let incoming = git(root, None, &["rev-parse", INCOMING], None)?;
    if incoming != *sha {
        bail!("the bundle carries {incoming} and the step record claims {sha}; nothing was landed");
    }

    if let Some(name) = claim.step.strip_prefix("gather/") {
        return land_gather(root, scratch, claim, name, sha, remote, push, store);
    }
    if let Some(name) = claim.step.strip_prefix(super::intersect::PREFIX) {
        return land_intersect(root, scratch, claim, name, sha, remote, push, store);
    }

    // ── what the commit says about itself, which is what decides ──────────────
    let subject = git(root, None, &["log", "-1", "--format=%s", sha], None)?;
    let event = yidam_core::git::classify_commit(sha, &subject);
    let class = format!("{:?}", event.kind).to_lowercase();
    if class != claim.class {
        bail!(
            "the step record says `{}` and the commit says `{class}` — its subject is \
             `{subject}`.\n  \
             A claim in a pod's output is not a permission either; the class is read off the \
             commit, and nothing was landed.",
            claim.class
        );
    }
    let parent = git(root, None, &["rev-parse", &format!("{sha}^")], None)?;
    if parent != claim.input {
        bail!(
            "the commit's parent is {parent} and the step record says it ran against {}; \
             nothing was landed",
            claim.input
        );
    }
    if !Git::new(root)
        .args(["cat-file", "-e"])
        .rev(format!("{sha}:{}", claim.receipt))
        .succeeded()
    {
        bail!(
            "the commit carries no receipt at {}; a commit without one is not a run's, and \
             nothing was landed",
            claim.receipt
        );
    }

    // What the step reads, as declared at the tip — the re-parent check needs it.
    // A built-in's declaration is compiled in; anything else is the manifest's.
    let cap = &super::builtin::capability(root, &claim.step)?;

    let input_short = short_of(root, &claim.input);
    let target = match class.as_str() {
        "operational" => branch.clone(),
        _ => branch_for(&input_short),
    };

    // ── the compare-and-swap, retried by re-parenting ─────────────────────────
    let mut candidate = sha.clone();
    let mut reparented = false;
    let mut attempts = 0;
    let landed = loop {
        attempts += 1;
        let tip = remote_tip(root, &target, push)?;
        let wanted_parent = tip.clone().unwrap_or_else(|| claim.input.clone());
        // The pod asked this of its pin. A later yidam may have landed the step since (#3331).
        crate::cmd::run::refuse_later(
            root,
            &[format!("{wanted_parent}:{}", claim.receipt)],
            "nothing was landed",
            &crate::newer::PinAt::Commit(root.to_path_buf(), wanted_parent.clone()),
        )?;
        let candidate_parent = git(root, None, &["rev-parse", &format!("{candidate}^")], None)?;
        if candidate_parent != wanted_parent {
            let reads = |path: &str| {
                path == MANIFEST
                    || path == ".yidam/config.toml"
                    || cap.reads.iter().any(|g| crate::kuten::glob_covers(g, path))
            };
            match reparent(
                root,
                &candidate,
                &wanted_parent,
                &reads,
                crate::cmd::run::who().pair(),
                &claim.step,
            )? {
                Some(moved) => candidate = moved,
                // The tip already holds this result: an earlier attempt landed it and this
                // record was handed to the lander twice, or the same proposal was made on two
                // pins. Stacking an identical commit would say something happened. Nothing did.
                None => break None,
            }
            reparented = true;
        }
        let out = push
            .git(root)
            .args(["push", "-q", "origin"])
            .arg(format!("{candidate}:refs/heads/{target}"))
            .arg(format!(
                "--force-with-lease=refs/heads/{target}:{}",
                tip.as_deref().unwrap_or("")
            ))
            .output()?;
        if out.status.success() {
            break Some(candidate.clone());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        // A lost race goes round again; anything else is the remote's answer, in its words.
        if attempts < ATTEMPTS && lost_the_race(&stderr) {
            continue;
        }
        bail!(
            "the lander could not write refs/heads/{target} on {}:\n{stderr}",
            remote.remote
        );
    };

    let next = next_pin(root, branch, push, store, scratch)?;
    Ok(Landed {
        format_version: CONTRACT_VERSION,
        step: claim.step.clone(),
        landed,
        target: Some(target),
        class,
        reparented,
        attempts,
        next,
    })
}

/// The branch after landing, as the next step reads it.
///
/// A proposal leaves the branch where it was, but "where it was" is where the remote says it
/// is, not where this clone was taken; refresh before pinning.
fn next_pin(
    root: &Path,
    branch: &str,
    push: &PushAuth,
    store: &dyn Store,
    scratch: &Path,
) -> Result<super::Pinned> {
    push.git(root)
        .args(["fetch", "-q", "origin"])
        .arg(format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"))
        .run()?;
    git(
        root,
        None,
        &[
            "update-ref",
            &format!("refs/heads/{branch}"),
            &format!("refs/remotes/origin/{branch}"),
        ],
        None,
    )?;
    pin::pin_of(root, branch, store, scratch)
}

/// Land a gather's chain on `propose/gather/<name>/<input>` (#1217).
///
/// A gather is one `open:` commit per question node, so its record names the chain's tip and
/// not a single commit on the pin. What the lander holds it to is what `yidam gather` holds
/// its own branch to, read off the commits and never off the record:
///
/// - every commit from the pin to the tip is linear and an `open:`, the first on the pin;
/// - together they add nothing but this gather's question nodes and its receipts;
/// - the target is the gather's own proposal branch, which is never the branch. It is written
///   only when absent — an empty lease — and a branch already holding exactly this tree is
///   an unchanged repeat, which lands nothing. One holding something else is refused, for the
///   reason `yidam gather` refuses it without `--force`: it may be a review in progress.
#[allow(clippy::too_many_arguments)]
fn land_gather(
    root: &Path,
    scratch: &Path,
    claim: &StepOutput,
    name: &str,
    sha: &str,
    remote: &RemoteArgs,
    push: &PushAuth,
    store: &dyn Store,
) -> Result<Landed> {
    if !crate::cmd::gather::valid_name(name) {
        bail!("`{}` is not a gather step; nothing was landed", claim.step);
    }
    let chain = git(
        root,
        None,
        &[
            "rev-list",
            "--reverse",
            "--parents",
            &format!("{}..{sha}", claim.input),
        ],
        None,
    )?;
    let mut expected_parent = claim.input.clone();
    for line in chain.lines() {
        let mut shas = line.split_whitespace();
        let (Some(commit), Some(parent), None) = (shas.next(), shas.next(), shas.next()) else {
            bail!("the gather's chain is not linear at `{line}`; nothing was landed");
        };
        if parent != expected_parent {
            bail!(
                "the gather's chain does not run from the pin {} to {sha}; nothing was landed",
                claim.input
            );
        }
        let subject = git(root, None, &["log", "-1", "--format=%s", commit], None)?;
        let event = yidam_core::git::classify_commit(commit, &subject);
        // Held to the verb and not only to the class: every verb outside the vocabulary
        // classifies as epistemic, so a class check alone would land a `chore:`.
        if event.verb != "open" {
            let class = format!("{:?}", event.kind).to_lowercase();
            bail!(
                "the gather's commit {} is `{}:` ({class}) — its subject is `{subject}`.\n  \
                 A gather only opens questions; nothing was landed.",
                short_of(root, commit),
                event.verb
            );
        }
        expected_parent = commit.to_string();
    }
    if expected_parent != sha {
        bail!(
            "the gather's chain does not run from the pin {} to {sha}; nothing was landed",
            claim.input
        );
    }
    let receipts = format!(".yidam/runs/gather/{name}/");
    for (status, path) in changed_between(root, &claim.input, sha)? {
        let file = path.rsplit('/').next().unwrap_or(&path);
        let node = path.starts_with(".yidam/corpus/")
            && file.starts_with(&format!("gather-{name}"))
            && file.ends_with(".yml");
        if status != "A" || !(node || path.starts_with(&receipts)) {
            bail!(
                "the gather writes `{status} {path}`, and a gather only adds its own question \
                 nodes and receipts; nothing was landed"
            );
        }
    }
    if !Git::new(root)
        .args(["cat-file", "-e"])
        .rev(format!("{sha}:{}", claim.receipt))
        .succeeded()
    {
        bail!(
            "the gather carries no receipts at {}; nothing was landed",
            claim.receipt
        );
    }

    let target = crate::cmd::gather::branch_for(name, &short_of(root, &claim.input));
    let tree = |rev: &str| git(root, None, &["rev-parse", &format!("{rev}^{{tree}}")], None);
    let mut attempts = 0;
    let landed = loop {
        attempts += 1;
        if let Some(tip) = remote_tip(root, &target, push)? {
            if tree(&tip)? == tree(sha)? {
                break None;
            }
            bail!(
                "{target} already exists on {} and holds a different answer — the peers moved, \
                 or it was edited. Nothing was landed; delete it to gather again at this pin.",
                remote.remote
            );
        }
        let out = push
            .git(root)
            .args(["push", "-q", "origin"])
            .arg(format!("{sha}:refs/heads/{target}"))
            .arg(format!("--force-with-lease=refs/heads/{target}:"))
            .output()?;
        if out.status.success() {
            break Some(sha.to_string());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        // Another lander wrote the branch while this push was in flight: the next round's
        // read finds it, and the tree decides between an unchanged repeat and a refusal.
        if attempts < ATTEMPTS && lost_the_race(&stderr) {
            continue;
        }
        bail!(
            "the lander could not write refs/heads/{target} on {}:\n{stderr}",
            remote.remote
        );
    };
    let next = next_pin(root, &remote.branch, push, store, scratch)?;
    Ok(Landed {
        format_version: CONTRACT_VERSION,
        step: claim.step.clone(),
        landed,
        target: Some(target),
        class: "epistemic".to_string(),
        reparented: false,
        attempts,
        next,
    })
}

/// Land an intersection's record on the branch, as `intersect run --land` would have (#2286).
///
/// The pod built one commit on the pin; what the lander holds it to is what `--land` writes,
/// read off the commit and never off the record:
///
/// - exactly one commit, whose parent is the pin;
/// - a `compute:` subject, authored by `yidam intersect`;
/// - one path added or changed, and that path is this binding's record.
///
/// It goes to the branch, since `compute:` is operational. When the branch moved since the
/// pin, the commit is rebuilt on the tip only if nothing the record rests on moved with it —
/// the binding as the pin holds it says what that is, by [`held_paths`]. A record whose
/// inputs moved would be stale the moment it landed, so nothing lands and the next run
/// builds it again.
///
/// A record the tip holds in a later format is refused too (#3301): the pod read its pin, and a
/// later yidam may have landed there since.
///
/// [`held_paths`]: crate::cmd::intersect::land::held_paths
#[allow(clippy::too_many_arguments)]
fn land_intersect(
    root: &Path,
    scratch: &Path,
    claim: &StepOutput,
    name: &str,
    sha: &str,
    remote: &RemoteArgs,
    push: &PushAuth,
    store: &dyn Store,
) -> Result<Landed> {
    use crate::cmd::intersect::land::{held_paths, one_segment, record_path, refuse_later, who};
    let refuse = |why: String| -> Result<Landed> {
        bail!("{why}\n  An intersection lands its record and nothing else; nothing was landed.")
    };
    if !one_segment(name) {
        return refuse(format!("`{}` is not an intersection step", claim.step));
    }
    let record = record_path(name);
    if claim.receipt != record {
        return refuse(format!(
            "the step record names {} and `{}` keeps its record at {record}",
            claim.receipt, claim.step
        ));
    }
    let parents = git(root, None, &["rev-list", "--parents", "-n", "1", sha], None)?;
    let parents: Vec<&str> = parents.split_whitespace().skip(1).collect();
    if parents != [claim.input.as_str()] {
        return refuse(format!(
            "the commit's parents are {} and the step record says it ran against {}; an \
             intersection is one commit on its pin",
            match parents.is_empty() {
                true => "none".to_string(),
                false => parents.join(", "),
            },
            claim.input
        ));
    }
    let subject = git(root, None, &["log", "-1", "--format=%s", sha], None)?;
    let event = yidam_core::git::classify_commit(sha, &subject);
    if event.verb != "compute" || claim.class != "operational" {
        let class = format!("{:?}", event.kind).to_lowercase();
        return refuse(format!(
            "the commit is `{}:` ({class}) — its subject is `{subject}` — and the step record \
             says `{}`; an intersection's record is a `compute:` commit",
            event.verb, claim.class
        ));
    }
    let author = git(root, None, &["log", "-1", "--format=%an <%ae>", sha], None)?;
    let record_author = who();
    if author != format!("{} <{}>", record_author.name, record_author.email) {
        return refuse(format!(
            "the commit is authored by {author}, and a landed record is authored by `{}`",
            record_author.name
        ));
    }
    let changed = changed_between(root, &claim.input, sha)?;
    let only_the_record = matches!(
        changed.as_slice(),
        [(status, path)] if matches!(status.as_str(), "A" | "M") && path == &record
    );
    if !only_the_record {
        return refuse(format!(
            "the commit writes {}, and `{}` writes {record} alone",
            match changed.is_empty() {
                true => "nothing".to_string(),
                false => changed
                    .iter()
                    .map(|(status, path)| format!("`{status} {path}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            },
            claim.step
        ));
    }

    // What the record rests on, as the binding at the pin names it.
    let binding = crate::cmd::intersect::binding_file(name);
    let text = git(
        root,
        None,
        &["show", &format!("{}:{binding}", claim.input)],
        None,
    )
    .with_context(|| format!("reading {binding} at the pin {}", claim.input))?;
    let pin = crate::newer::PinAt::Commit(root.to_path_buf(), claim.input.clone());
    let seats = crate::cmd::intersect::Seats::of(name, &text, &pin).with_context(|| {
        format!(
            "reading {binding} at the pin {}; nothing was landed",
            claim.input
        )
    })?;
    let held = held_paths(&binding, &seats);
    let reads = |path: &str| {
        held.iter().any(|h| {
            path == h
                || path
                    .strip_prefix(h.as_str())
                    .is_some_and(|r| r.starts_with('/'))
        })
    };

    let target = remote.branch.clone();
    let mut candidate = sha.to_string();
    let mut reparented = false;
    let mut attempts = 0;
    let landed = loop {
        attempts += 1;
        let tip = remote_tip(root, &target, push)?;
        let wanted_parent = tip.clone().unwrap_or_else(|| claim.input.clone());
        let there = format!("{wanted_parent}:{record}");
        let held = crate::cmd::lint::history::files_at(root, std::slice::from_ref(&there))?;
        if let Some(text) = held.get(&there) {
            let pin = crate::newer::PinAt::Commit(root.to_path_buf(), wanted_parent.clone());
            refuse_later(&there, text.as_bytes(), &pin)?;
        }
        let candidate_parent = git(root, None, &["rev-parse", &format!("{candidate}^")], None)?;
        if candidate_parent != wanted_parent {
            match reparent(
                root,
                &candidate,
                &wanted_parent,
                &reads,
                who().pair(),
                &claim.step,
            )? {
                Some(moved) => candidate = moved,
                // The tip already holds these bytes: another landing of this record got there.
                None => break None,
            }
            reparented = true;
        }
        let out = push
            .git(root)
            .args(["push", "-q", "origin"])
            .arg(format!("{candidate}:refs/heads/{target}"))
            .arg(format!(
                "--force-with-lease=refs/heads/{target}:{}",
                tip.as_deref().unwrap_or("")
            ))
            .output()?;
        if out.status.success() {
            break Some(candidate.clone());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if attempts < ATTEMPTS && lost_the_race(&stderr) {
            continue;
        }
        bail!(
            "the lander could not write refs/heads/{target} on {}:\n{stderr}",
            remote.remote
        );
    };
    let next = next_pin(root, &remote.branch, push, store, scratch)?;
    Ok(Landed {
        format_version: CONTRACT_VERSION,
        step: claim.step.clone(),
        landed,
        target: Some(target),
        class: "operational".to_string(),
        reparented,
        attempts,
        next,
    })
}

/// The remote's tip of `refs/heads/<name>`, fetched so its objects are here, or `None`.
fn remote_tip(root: &Path, name: &str, push: &PushAuth) -> Result<Option<String>> {
    let out = push
        .git(root)
        .args(["ls-remote", "--exit-code", "origin"])
        .arg(format!("refs/heads/{name}"))
        .output()?;
    // `--exit-code` is 2 for "no such ref", which is an answer; anything else is a failure.
    if out.status.code() == Some(2) {
        return Ok(None);
    }
    if !out.status.success() {
        bail!(
            "asking origin for refs/heads/{name}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let Some(sha) = stdout.split_whitespace().next() else {
        return Ok(None);
    };
    push.git(root)
        .args(["fetch", "-q", "origin"])
        .arg(format!("+refs/heads/{name}:refs/remotes/origin/{name}"))
        .run()?;
    Ok(Some(sha.to_string()))
}

/// Rebuild `sha`'s change on `new_parent`, or refuse if the move touched what the step reads.
///
/// `None` when the rebuilt tree is `new_parent`'s own tree: the change is already there, and
/// a commit that changes nothing is not a landing.
///
/// Not a merge and not a rebase: the commit's changed paths are applied as blobs onto the new
/// parent's tree, with the same message and the same author, which is what the step would
/// have produced had it been pinned there — **provided its inputs are the same there**. That
/// proviso is checked first, over every path `reads` admits: for a capability, the
/// declaration's `reads` plus the manifest and config, which are the three things the
/// receipt's input state is a digest of; for an intersection, what its record rests on.
/// `who` authors the rebuilt commit.
pub(super) fn reparent(
    root: &Path,
    sha: &str,
    new_parent: &str,
    reads: &dyn Fn(&str) -> bool,
    who: crate::cmd::operational::Who,
    step: &str,
) -> Result<Option<String>> {
    let old_parent = git(root, None, &["rev-parse", &format!("{sha}^")], None)?;
    if read_set(root, &old_parent, reads)? != read_set(root, new_parent, reads)? {
        bail!(
            "refs moved under `{step}`: {} → {} touched what it reads, so its result does not \
             hold there.\n  \
             Nothing was landed. The next admission sees the step stale at the new tip and \
             runs it there.",
            short_of(root, &old_parent),
            short_of(root, new_parent)
        );
    }

    let changed = changed_between(root, &old_parent, sha)?;
    let scratch = TempIndex::new(root, "land")?;
    let index = scratch.path().to_path_buf();
    git(root, Some(&index), &["read-tree", new_parent], None)?;
    for (status, path) in &changed {
        if status.starts_with('D') {
            // Mode 0 removes. `--force-remove` would read the path from `root`.
            let gone = format!("0 {}\t{path}\0", "0".repeat(old_parent.len()));
            git(
                root,
                Some(&index),
                &["update-index", "-z", "--index-info"],
                Some(&gone),
            )?;
            continue;
        }
        let entry = crate::git::Git::new(root)
            .args(["ls-tree", "--full-tree", sha])
            .paths([path])
            .run()?;
        let Some((meta, _)) = entry.split_once('\t') else {
            bail!("`{path}` is in {sha}'s diff and not in its tree");
        };
        let mut parts = meta.split(' ');
        let (Some(mode), Some(_), Some(blob)) = (parts.next(), parts.next(), parts.next()) else {
            bail!("unreadable ls-tree entry for `{path}`: {entry}");
        };
        git(
            root,
            Some(&index),
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("{mode},{blob},{path}"),
            ],
            None,
        )?;
    }
    let tree = git(root, Some(&index), &["write-tree"], None)?;
    if tree
        == git(
            root,
            None,
            &["rev-parse", &format!("{new_parent}^{{tree}}")],
            None,
        )?
    {
        return Ok(None);
    }
    let message = git(root, None, &["log", "-1", "--format=%B", sha], None)?;
    commit_tree(root, &tree, new_parent, &message, who).map(Some)
}

/// Each path that differs between two trees, with its status letter first. Paths are named from
/// the top of the repository, so a change outside `root` is carried too.
fn changed_between(root: &Path, from: &str, to: &str) -> Result<Vec<(String, String)>> {
    let listing = Git::new(root)
        .args(["diff-tree", "-r", "--name-status", from, to])
        .nul_fields()?;
    Ok(listing
        .chunks_exact(2)
        .map(|entry| (entry[0].clone(), entry[1].clone()))
        .collect())
}

/// Every `(path, blob)` at `commit` that `reads` admits: what the step's result is a function of.
///
/// Paths are named from the root, which is how `reads` names them, so no `--full-tree`. With
/// it a root below the top of its repository admitted nothing on either side, and the two
/// empty sets let any re-parent through (#2338).
fn read_set(
    root: &Path,
    commit: &str,
    reads: &dyn Fn(&str) -> bool,
) -> Result<BTreeSet<(String, String)>> {
    let listing = Git::new(root)
        .args(["ls-tree", "-r", commit])
        .nul_fields()?;
    Ok(listing
        .iter()
        .filter_map(|l| {
            let (meta, path) = l.split_once('\t')?;
            let blob = meta.split(' ').nth(2)?;
            reads(path).then(|| (path.to_string(), blob.to_string()))
        })
        .collect())
}

pub(super) fn render(l: &Landed) -> String {
    let mut s = match (&l.landed, &l.target) {
        (Some(sha), Some(target)) => format!(
            "{}: landed {} ({}) on {target}{}, {} attempt{}\n",
            l.step,
            &sha[..sha.len().min(12)],
            l.class,
            if l.reparented { ", re-parented" } else { "" },
            l.attempts,
            if l.attempts == 1 { "" } else { "s" }
        ),
        (None, Some(target)) => format!(
            "{}: {target} already holds this result; nothing landed\n",
            l.step
        ),
        _ => format!("{}: nothing to land\n", l.step),
    };
    s.push_str(&pin::render(&l.next).replace("pinned", "  next: pinned"));
    s
}

#[cfg(test)]
mod tests {
    use super::lost_the_race;

    #[test]
    fn a_push_that_loses_the_race_goes_round_again() {
        // The remote's ref lock, as the loser of two gather landers saw it (#2163).
        let locked = "remote: error: cannot lock ref 'refs/heads/propose/gather/units/01ce4ea': \
                      reference already exists\n\
                      ! [remote rejected] 344cf46 -> propose/gather/units/01ce4ea \
                      (failed to update ref)\n\
                      error: failed to push some refs to '/tmp/remote.git'";
        assert!(lost_the_race(locked));
        // The client's lease.
        let stale = " ! [rejected]        abc -> main (stale info)\n\
                     error: failed to push some refs to 'origin'";
        assert!(lost_the_race(stale));
    }

    #[test]
    fn the_remotes_other_answers_are_passed_on() {
        let hook = " ! [remote rejected] abc -> main (pre-receive hook declined)\n\
                    error: failed to push some refs to 'origin'";
        assert!(!lost_the_race(hook));
        let denied = "remote: Permission to o/r.git denied to someone.\n\
                      fatal: unable to access 'https://github.com/o/r.git/': \
                      The requested URL returned error: 403";
        assert!(!lost_the_race(denied));
    }

    /// What a step reads is compared by path, so a quoted name was admitted on neither side and
    /// any change to it let the result through (#2827).
    #[cfg(unix)]
    #[test]
    fn a_path_git_quotes_is_read_and_carried() {
        use crate::git::fixture::{commit, git, git_out, init, write, ODD};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        for name in ODD {
            write(root, &format!("in/{name}"), "one");
            write(root, &format!("gone/{name}"), "one");
        }
        commit(root, "genesis: inputs");
        git(root, &["switch", "-q", "-c", "step"]);
        for name in ODD {
            write(root, &format!("out/{name}"), "result");
            std::fs::remove_file(root.join("gone").join(name)).unwrap();
        }
        commit(root, "compute: a result");
        let sha = git_out(root, &["rev-parse", "HEAD"]);
        git(root, &["switch", "-q", "main"]);
        write(root, "unread", "x");
        commit(root, "feat: something else");

        let reads = |p: &str| p.starts_with("in/");
        assert_eq!(
            super::read_set(root, "HEAD", &reads).unwrap().len(),
            ODD.len()
        );
        let who = ("T", "t@t.co");
        let land = |step| super::reparent(root, &sha, "HEAD", &reads, who, step);
        let landed = land("s").unwrap().unwrap();
        let tree = crate::git::Git::new(root)
            .args(["ls-tree", "-r", "--name-only", &landed])
            .nul_fields()
            .unwrap();
        for name in ODD {
            assert!(tree.contains(&format!("out/{name}")), "{tree:?}");
            assert!(!tree.contains(&format!("gone/{name}")), "{tree:?}");
        }

        write(root, &format!("in/{}", ODD[0]), "two");
        commit(root, "feat: an input moves");
        let refused = land("s").unwrap_err().to_string();
        assert!(refused.contains("touched what it reads"), "{refused}");
    }

    /// A re-parented step keeps each path where its commit had it, for a root below the top of
    /// its repository, and one outside that root too (#2951).
    #[test]
    fn a_step_below_the_top_is_carried_to_the_same_paths() {
        use crate::git::fixture::{commit, git, git_out, init, write};
        let tmp = tempfile::TempDir::new().unwrap();
        let top = tmp.path();
        init(top);
        for at in ["", "sub/"] {
            write(top, &format!("{at}out/kept"), "one");
            write(top, &format!("{at}out/gone"), "one");
        }
        write(top, "beside", "one");
        commit(top, "genesis: two corpora");
        git(top, &["switch", "-q", "-c", "step"]);
        write(top, "sub/out/kept", "two");
        write(top, "sub/out/new", "two");
        std::fs::remove_file(top.join("sub/out/gone")).unwrap();
        std::fs::remove_file(top.join("beside")).unwrap();
        commit(top, "compute: a result");
        let sha = git_out(top, &["rev-parse", "HEAD"]);
        git(top, &["switch", "-q", "main"]);
        write(top, "unread", "x");
        commit(top, "feat: something else");

        let root = &top.join("sub");
        let landed = super::reparent(root, &sha, "HEAD", &|_| false, ("T", "t@t.co"), "s")
            .unwrap()
            .unwrap();
        assert_eq!(
            git_out(top, &["diff", "--name-status", "HEAD", &landed]),
            "D\tbeside\nD\tsub/out/gone\nM\tsub/out/kept\nA\tsub/out/new"
        );
    }
}
