//! The artifacts this repository computes, pushed and pulled: the index, its embeddings and the bundle.
//!
//! The derived pair, the lock they record into, and the flag-to-kind choice, with their tests.

use std::path::{Path, PathBuf};

use super::{
    cache, configured, describe_declared, fetch_into, human_size, require_declared, Log, Stores,
    Transport,
};
use crate::paths::{require_yidam_repo, resolve_root, resolve_root_in};
use crate::vault::{self, Cache, ContentHash, Route, Vaults, Verdict};
use anyhow::{bail, Context as _, Result};

// ── the artifacts this repository computes ───────────────────────────────────
//
// `push` and `pull` without a derived flag do the catalog and nothing else. With one, they
// do *only* what was named. An either/or rather than an addition, because an index is
// hundreds of megabytes and `--index` quietly also uploading a corpus of PDFs would be a
// surprise in the direction nobody wants.

/// The derived artifacts a pair of flags asked for, in a fixed order.
pub(super) fn chosen(index: bool, embeddings: bool, bundle: bool) -> Vec<vault::Derived> {
    [
        (index, vault::Derived::Index),
        (embeddings, vault::Derived::Embeddings),
        (bundle, vault::Derived::Bundle),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, d)| d)
    .collect()
}

/// Who an `index:` or `bundle:` commit is authored by. See [`crate::cmd::operational`].
fn who() -> crate::git::Author {
    crate::git::author("vault")
}

/// The lock's path relative to `root`, as a pathspec.
fn lock_rel(root: &Path) -> String {
    let path = vault::lock_path(root);
    crate::paths::slash(path.strip_prefix(root).unwrap_or(&path))
}

/// The subject an artifact's commit carries.
///
/// **Why the commit is here and not in `index-build` or `bundle` (#1215).** Both write
/// untracked bytes: `.yidam/index/` and `.yidam/bundle.yiz` are gitignored in every derived
/// repository, because the index stamps HEAD into its own `meta.json`, so a committed index
/// would be stale one commit later. The only tracked record of either artifact is its entry in
/// `.yidam/index.lock`, and this command writes it. So this command authors the commit. RFC-0023's
/// rule, *a vault stores bytes, git stores the record of them*, decides where the verb lives.
///
/// The index subject keeps the wording `index.yml` typed by hand before this existed, so a
/// corpus's history reads the same on either side of the change.
fn lock_subject(root: &Path, d: vault::Derived, entry: &vault::Entry) -> String {
    let short = &entry.sha256[..entry.sha256.len().min(12)];
    match d {
        vault::Derived::Index => match index_meta(root, "indexed_commit") {
            Some(at) => format!("index: store the index built at {at}"),
            None => format!("index: store the index {short}"),
        },
        vault::Derived::Embeddings => {
            format!("index: store the embeddings {short} the index is built from")
        }
        vault::Derived::Bundle => format!("bundle: store the bundle {short}"),
    }
}

/// What the commit says beyond its subject: the digest, the size, the store, and the model.
fn lock_body(entry: &vault::Entry) -> String {
    let model = entry
        .model
        .as_ref()
        .map(|m| format!("\nembedded with {m}"))
        .unwrap_or_default();
    format!(
        "sha256 {}\n{} in vault `{}`{model}",
        entry.sha256,
        human_size(entry.bytes),
        entry.vault
    )
}

/// A string field of the built index's `meta.json`, if there is one.
fn index_meta(root: &Path, key: &str) -> Option<String> {
    let path = vault::Derived::Index.path(root).join("meta.json");
    let text = std::fs::read_to_string(path).ok()?;
    let meta: serde_json::Value = serde_json::from_str(&text).ok()?;
    meta.get(key)?.as_str().map(str::to_string)
}

pub(super) fn push_derived(
    at: Option<&Path>,
    picked: &[vault::Derived],
    dry_run: bool,
    commit: bool,
    allow_uncommitted: bool,
    only: Option<&str>,
) -> Result<()> {
    // A commit is made in the repository this process stands in, never in a named one (#918).
    // A `--root` beside `--commit` is refused rather than ignored; `YIDAM_ROOT` is a shell's
    // default for reads, so it is passed over here as every committing command passes it over,
    // and refused only when it names a different corpus than the one the commit would go to.
    if commit && at.is_some() {
        bail!(
            "`--commit` writes a commit, and yidam commits only in the repository it is run \
             from (#918).\n  Run `yidam vault push --commit` from that repository, without \
             `--root`."
        );
    }
    let root = if commit {
        let here = crate::paths::working_corpus()?;
        // Passed over, but not without a word: the same push without `--commit` reads
        // `YIDAM_ROOT`, so a loop that sets it per site would otherwise pack this checkout's
        // artifacts on every iteration and exit 0 each time.
        let env = crate::env::Env::process();
        if env.path(&crate::env::ROOT).is_some() {
            let there = resolve_root_in(None, &env)?;
            let same = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if same(&there) != same(&here) {
                bail!(
                    "`--commit` writes a commit in the repository yidam is run from ({}), and \
                     `{}` names another ({}).\n  Run `yidam vault push --commit` from that \
                     repository, or unset `{}`.",
                    here.display(),
                    crate::env::ROOT.name,
                    there.display(),
                    crate::env::ROOT.name,
                );
            }
        }
        here
    } else {
        resolve_root(at)?
    };
    require_yidam_repo(&root)?;
    // Before anything is packed or sent: a lock with somebody's hand edit in it would be
    // committed under a subject that says only what this push recorded.
    if commit {
        crate::cmd::operational::require_clean(&root, &[lock_rel(&root)])?;
    }
    let vaults = configured(&root)?;
    if vaults.is_empty() {
        bail!("this repository declares no vault — `yidam vault list` shows the shape.");
    }
    require_declared(&vaults, only)?;
    let cache = cache()?;
    let private = vault::read_private_paths(&root).context("refusing to push to a vault")?;
    let mut policies = crate::policy::Policies::load(&root)?;
    let mut lock = vault::load_lock(&root)?;

    // Asked of the policy rather than computed here (RFC-0024). The rule is the same rule
    // `release.yml` applies to a bundle, and until #440 the two were separate implementations
    // kept agreeing by a test — which is how #443 happened.
    let plan = plan_push_derived(&vaults, picked, only, |d| {
        let verdict = policies.decide(
            "disclose/derived",
            &crate::policy::input::derived(&root, d, &private),
        )?;
        let mut why: Vec<String> = Vec::new();
        if !verdict.allow {
            why.extend(verdict.deny.iter().map(|x| x.msg.clone()));
        }
        let marked = match d {
            vault::Derived::Bundle if !allow_uncommitted => {
                crate::cmd::bundle::refuse_uncommitted(&root)
            }
            _ => None,
        };
        why.extend(marked);
        Ok((!verdict.allow || !why.is_empty()).then_some(why))
    })?;

    let outcome = match dry_run {
        true => rehearse_derived(&root, &plan, &cache, &lock, &mut render_derived_step),
        false => send_derived(
            &root,
            &plan,
            &Stores,
            &cache,
            &mut lock,
            commit,
            &mut render_derived_step,
        ),
    };
    match outcome.stopped {
        None => none_refused(&plan),
        Some(e) => Err(e),
    }
}

/// An error naming every artifact the guard refused, once the walk has done the rest.
///
/// A catalog artifact that is refused leaves a push at 0: a corpus of papers holds some nobody
/// may host. Each of these was asked for by a flag, so a script that reads 0 would take it as
/// stored (#2666). What was allowed is sent, recorded and committed first, as it would be alone.
fn none_refused(plan: &[DerivedItem<'_>]) -> Result<()> {
    let refused: Vec<String> = plan
        .iter()
        .filter_map(|item| match item {
            DerivedItem::Refused(d, _) => Some(format!("`{}`", d.kind())),
            _ => None,
        })
        .collect();
    if refused.is_empty() {
        return Ok(());
    }
    Err(crate::report::GateFailed::saying(format!(
        "refused to push {}, for the reasons above. A refused artifact is neither sent nor \
         recorded in .yidam/index.lock.",
        refused.join(" and ")
    ))
    .into())
}

/// A derived artifact's staging file, removed when the guard goes out of scope.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What a derived push will do with one artifact it was asked for, settled before anything is
/// packed.
#[derive(Debug)]
enum DerivedItem<'a> {
    /// Routed to the local cache, so there is nothing to send.
    Local(vault::Derived),
    /// No vault takes it, and why.
    Unroutable(vault::Derived, String),
    /// Routed to this vault, which `--vault` leaves out (#1731).
    Elsewhere(vault::Derived, &'a str),
    /// The guard refuses it, with every reason.
    Refused(vault::Derived, Vec<String>),
    /// To be packed and sent to this vault.
    Send {
        d: vault::Derived,
        name: &'a str,
        cfg: &'a vault::VaultConfig,
    },
}

/// Route each derived artifact and ask the guard about the ones that have somewhere to go.
///
/// `refusal` is the guard, as in [`plan_push`]: `None` lets an artifact through, `Some(why)`
/// refuses it with every reason. It is asked before anything is packed. A refusal here is about
/// what the artifact *encodes*, not about where it is going, so it costs nothing to ask first
/// and avoids compressing a few hundred megabytes that were never going to be sent.
///
/// An artifact `--vault` excludes stays in the plan, naming the vault it routes to, and so does
/// one with no route: saying so is the only thing a push does about either. A push that printed
/// nothing for an index routed elsewhere read as one that had nothing new to send (#1731). The
/// guard is not asked about an artifact `--vault` excludes, because it is not going anywhere.
fn plan_push_derived<'a>(
    vaults: &'a Vaults,
    picked: &[vault::Derived],
    only: Option<&str>,
    mut refusal: impl FnMut(vault::Derived) -> Result<Option<Vec<String>>>,
) -> Result<Vec<DerivedItem<'a>>> {
    let mut items = Vec::new();
    for &d in picked {
        let item = match vaults.route(d.kind(), None) {
            Route::Local => DerivedItem::Local(d),
            Route::Unroutable(why) => DerivedItem::Unroutable(d, why),
            Route::To(name, _) if only.is_some_and(|o| o != name) => {
                DerivedItem::Elsewhere(d, name)
            }
            Route::To(name, cfg) => match refusal(d)? {
                Some(why) => DerivedItem::Refused(d, why),
                None => DerivedItem::Send { d, name, cfg },
            },
        };
        items.push(item);
    }
    Ok(items)
}

/// One thing a derived push walk did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DerivedStep {
    Local(vault::Derived),
    Unroutable(vault::Derived, String),
    /// Routed to this vault, which `--vault` leaves out.
    Elsewhere(vault::Derived, String),
    Refused(Vec<String>),
    /// A dry run's answer, and whether `.yidam/index.lock` already records these bytes.
    WouldSend {
        d: vault::Derived,
        hash: ContentHash,
        bytes: u64,
        vault: String,
        recorded: bool,
    },
    /// The store already holds it.
    Present {
        d: vault::Derived,
        hash: ContentHash,
        vault: String,
    },
    Sent {
        d: vault::Derived,
        hash: ContentHash,
        bytes: u64,
        vault: String,
    },
    /// `--commit` authored this commit.
    Committed {
        sha: String,
        subject: String,
    },
    /// The lock was written with what this run recorded. Its path, repository-relative.
    LockSaved(String),
}

/// What a derived push walk did.
#[derive(Debug, Default)]
struct DerivedOutcome {
    /// Rendered as each was taken; kept for a test to assert on.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "`push_derived` renders each step as the walk takes it"
        )
    )]
    steps: Vec<DerivedStep>,
    /// The error that ended the walk early, if one did.
    stopped: Option<anyhow::Error>,
}

/// The step for an artifact the plan already settled, or `None` for one still to be packed.
fn settled(item: &DerivedItem<'_>) -> Option<DerivedStep> {
    match item {
        DerivedItem::Local(d) => Some(DerivedStep::Local(*d)),
        DerivedItem::Unroutable(d, why) => Some(DerivedStep::Unroutable(*d, why.clone())),
        DerivedItem::Elsewhere(d, name) => Some(DerivedStep::Elsewhere(*d, name.to_string())),
        DerivedItem::Refused(_, why) => Some(DerivedStep::Refused(why.clone())),
        DerivedItem::Send { .. } => None,
    }
}

/// Report every artifact behind the one a walk stopped at that the plan settled without
/// sending.
///
/// A refusal, a local route, an unroutable kind and a route `--vault` leaves out are settled
/// before the walk begins, so they do not depend on how far the sends went: an aborted push
/// says about each of them what its dry run says (#1734). Nothing behind the failure is packed
/// or sent.
fn settled_behind(rest: &[DerivedItem<'_>], log: &mut Log<'_, DerivedStep>) {
    for step in rest.iter().filter_map(settled) {
        log.push(step);
    }
}

/// Pack a derived artifact into a staging file in the cache root, and hash it.
///
/// The staging file goes with its guard on every way out, an error from packing or hashing
/// included: it is named for this process, so one left behind is never looked for again.
fn pack(root: &Path, d: vault::Derived, cache: &Cache) -> Result<(Staging, ContentHash, u64)> {
    let staging = Staging(cache.root().join(format!(
        ".{}.{}.packing",
        d.kind(),
        std::process::id()
    )));
    vault::pack_to(root, d, &staging.0)?;
    let (hash, bytes) = vault::hash_file(&staging.0)?;
    Ok((staging, hash, bytes))
}

/// The entry that records a packed artifact in the vault `name`.
///
/// Refused where the lock would have to change for it and holds a key this binary does not know
/// (#3296). An entry the lock already has changes nothing, so it is not refused.
fn entry_of(
    root: &Path,
    d: vault::Derived,
    (hash, bytes): (&ContentHash, u64),
    name: &str,
    lock: &vault::DerivedLock,
) -> Result<vault::Entry> {
    let entry = vault::Entry {
        sha256: hash.as_str().to_string(),
        bytes,
        vault: name.to_string(),
        model: match d {
            vault::Derived::Index => index_meta(root, "model_name"),
            _ => None,
        },
    };
    if lock.get(d) != Some(&entry) {
        vault::refuse_unknown_keys(root)?;
    }
    Ok(entry)
}

/// `--dry-run` with a derived flag: pack and hash, to name the digest that would be sent, and
/// stop there. No store is opened and nothing is filed in the cache (#1615).
fn rehearse_derived(
    root: &Path,
    plan: &[DerivedItem<'_>],
    cache: &Cache,
    lock: &vault::DerivedLock,
    emit: &mut dyn FnMut(&DerivedStep),
) -> DerivedOutcome {
    let mut log = Log::new(emit);
    let mut reached = 0usize;
    let walked = (|| -> Result<()> {
        for item in plan {
            reached += 1;
            let DerivedItem::Send { d, name, .. } = *item else {
                if let Some(step) = settled(item) {
                    log.push(step);
                }
                continue;
            };
            let (staging, hash, bytes) = pack(root, d, cache)?;
            drop(staging);
            entry_of(root, d, (&hash, bytes), name, lock)?;
            let recorded = lock.get(d).is_some_and(|e| e.sha256 == hash.as_str());
            log.push(DerivedStep::WouldSend {
                d,
                hash,
                bytes,
                vault: name.to_string(),
                recorded,
            });
        }
        Ok(())
    })();
    if walked.is_err() {
        settled_behind(&plan[reached..], &mut log);
    }
    DerivedOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// Pack each artifact into the cache, send it where its store lacks it, and record it in the
/// lock.
///
/// The packed artifact is filed in the cache and pushed from there — the same path a catalog
/// artifact takes, so `yidam vault verify` covers an index too.
///
/// An entry is set only once its bytes are in the store, so what the lock holds after an abort
/// is true, and the lock is written whether or not the walk finished: dropping it would strand
/// bytes that are already sent where nothing can find them (#1615). With `commit`, it is
/// instead written and committed per artifact.
fn send_derived(
    root: &Path,
    plan: &[DerivedItem<'_>],
    transport: &dyn Transport,
    cache: &Cache,
    lock: &mut vault::DerivedLock,
    commit: bool,
    emit: &mut dyn FnMut(&DerivedStep),
) -> DerivedOutcome {
    let mut log = Log::new(emit);
    let mut changed = false;
    let mut reached = 0usize;
    let walked = (|| -> Result<()> {
        for item in plan {
            reached += 1;
            let DerivedItem::Send { d, name, cfg } = *item else {
                if let Some(step) = settled(item) {
                    log.push(step);
                }
                continue;
            };
            let (staging, hash, bytes) = pack(root, d, cache)?;
            // Before the send: bytes that no lock can name are bytes nothing finds.
            let entry = entry_of(root, d, (&hash, bytes), name, lock)?;
            cache.put_file(&staging.0, &hash)?;
            drop(staging);

            let store = transport.open(name, cfg)?;
            if store.has(&hash)? {
                log.push(DerivedStep::Present {
                    d,
                    hash: hash.clone(),
                    vault: name.to_string(),
                });
            } else {
                store.put(&hash, &cache.path_of(&hash))?;
                log.push(DerivedStep::Sent {
                    d,
                    hash: hash.clone(),
                    bytes,
                    vault: name.to_string(),
                });
            }
            if lock.get(d) != Some(&entry) {
                lock.set(d, entry.clone());
                changed = true;
                // One commit per artifact, so each carries one verb and one record. A re-run
                // that sends the same bytes never gets here, because the lock already holds
                // the entry. That keeps `author`'s contract that nothing changed means no
                // commit.
                if commit {
                    vault::save_lock(root, lock)?;
                    if let Some(c) = crate::cmd::operational::author(
                        root,
                        who().pair(),
                        &lock_subject(root, d, &entry),
                        &lock_body(&entry),
                        &[lock_rel(root)],
                    )? {
                        log.push(DerivedStep::Committed {
                            sha: c.sha,
                            subject: c.subject,
                        });
                    }
                }
            }
        }
        Ok(())
    })();
    if walked.is_err() {
        settled_behind(&plan[reached..], &mut log);
    }

    // Written whether or not the walk finished. The walk's own error is the one returned: it
    // is the cause, and a lock that then fails to write is its consequence.
    let saved = match changed && !commit {
        true => vault::save_lock(root, lock).map(|()| {
            let path = vault::lock_path(root);
            let rel = crate::paths::rel_to(root, &path);
            log.push(DerivedStep::LockSaved(rel));
        }),
        false => Ok(()),
    };
    DerivedOutcome {
        steps: log.steps,
        stopped: walked.and(saved).err(),
    }
}

fn render_derived_step(step: &DerivedStep) {
    match step {
        DerivedStep::Local(d) => {
            crate::stderr::log_line!("{}: routed to the local cache; nothing to send", d.kind());
        }
        DerivedStep::Unroutable(d, why) => crate::stderr::log_line!("{}: {why}", d.kind()),
        DerivedStep::Elsewhere(d, name) => crate::stderr::log_line!(
            "{}: routed to `{name}`, which `--vault` leaves out; nothing to send",
            d.kind()
        ),
        // Every reason, not the first. `derived_may_push` could name only one overlapping
        // path, and somebody about to fix this wants all of them.
        DerivedStep::Refused(why) => {
            for msg in why {
                println!("refused: {msg}");
            }
        }
        DerivedStep::WouldSend {
            d,
            hash,
            bytes,
            vault,
            recorded,
        } => println!(
            "would send {} {hash} ({}) to `{vault}`{}",
            d.kind(),
            human_size(*bytes),
            if *recorded {
                " — already recorded"
            } else {
                ""
            }
        ),
        DerivedStep::Present { d, hash, vault } => {
            println!("{} {hash} already in `{vault}`", d.kind());
        }
        DerivedStep::Sent {
            d,
            hash,
            bytes,
            vault,
        } => println!(
            "sent {} {hash} ({}) to `{vault}`",
            d.kind(),
            human_size(*bytes)
        ),
        DerivedStep::Committed { sha, subject } => println!("committed {sha} {subject}"),
        DerivedStep::LockSaved(path) => {
            println!();
            println!("{path} updated — commit it, or nothing else can find these bytes.");
        }
    }
}

/// What a derived pull will do with one artifact it was asked for, settled from the lock and
/// the configuration before the cache is read or a store is opened.
#[derive(Debug)]
enum DerivedPullItem<'a> {
    /// The lock records no such artifact. The lock's path, as it is printed.
    Unrecorded { d: vault::Derived, lock: String },
    /// Recorded in this vault, which `--vault` leaves out (#1751).
    Elsewhere(vault::Derived, String),
    /// The lock cannot be acted on for this artifact: it names a vault the configuration does
    /// not declare, or a digest that is not one. Raised only when the walk reaches it, so what
    /// was asked for ahead of it is still fetched and unpacked.
    Stop(anyhow::Error),
    /// To be fetched, if the cache lacks it, from the vault the lock records, and unpacked.
    Fetch {
        d: vault::Derived,
        hash: ContentHash,
        vault: String,
        cfg: &'a vault::VaultConfig,
    },
}

/// Read each derived artifact's record from the lock.
///
/// **The lock decides where to look, not the routing.** A `holds` edit made after the push
/// would otherwise send this to the wrong store, which is a mutable ref wearing a lock file's
/// clothes. The checks are made in the order a pull has always made them, so an artifact that
/// fails two says the same one.
fn plan_pull_derived<'a>(
    root: &Path,
    vaults: &'a Vaults,
    lock: &vault::DerivedLock,
    picked: &[vault::Derived],
    only: Option<&str>,
) -> Vec<DerivedPullItem<'a>> {
    let mut items = Vec::new();
    for &d in picked {
        let Some(entry) = lock.get(d) else {
            items.push(DerivedPullItem::Unrecorded {
                d,
                lock: vault::lock_path(root).display().to_string(),
            });
            continue;
        };
        let Some(cfg) = vaults.get(&entry.vault) else {
            items.push(DerivedPullItem::Stop(anyhow::anyhow!(
                "{} records the {} in vault `{}`, which `.yidam/config.toml` does not declare \
                 ({}).\n  \
                 The lock names the store the bytes were actually put in; re-push if the \
                 store has genuinely moved.",
                vault::lock_path(root).display(),
                d.kind(),
                entry.vault,
                describe_declared(vaults)
            )));
            continue;
        };
        // Said, not skipped: a pull that printed nothing read as one with nothing to do
        // (#1751). Not counted missing, so the exit code stays 0, as on the push.
        if only.is_some_and(|o| o != entry.vault) {
            items.push(DerivedPullItem::Elsewhere(d, entry.vault.clone()));
            continue;
        }
        items.push(match ContentHash::parse(&entry.sha256) {
            Err(e) => DerivedPullItem::Stop(e),
            Ok(hash) => DerivedPullItem::Fetch {
                d,
                hash,
                vault: entry.vault.clone(),
                cfg,
            },
        });
    }
    items
}

/// One thing a derived pull walk did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DerivedPullStep {
    Unrecorded {
        d: vault::Derived,
        lock: String,
    },
    Elsewhere(vault::Derived, String),
    /// Not in the vault the lock records, and where that store is.
    Absent {
        d: vault::Derived,
        hash: ContentHash,
        vault: String,
        store: String,
    },
    /// Verified in the cache and unpacked into the working tree, at this repository-relative
    /// path.
    Unpacked {
        d: vault::Derived,
        hash: ContentHash,
        path: String,
    },
}

/// What a derived pull walk did.
#[derive(Debug, Default)]
struct DerivedPullOutcome {
    steps: Vec<DerivedPullStep>,
    /// The error that ended the walk early, if one did.
    stopped: Option<anyhow::Error>,
}

impl DerivedPullOutcome {
    /// Asked for and not unpacked: unrecorded, or not in its store. An artifact `--vault`
    /// leaves out is not missing.
    fn missing(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    DerivedPullStep::Unrecorded { .. } | DerivedPullStep::Absent { .. }
                )
            })
            .count()
    }
}

/// Report every artifact behind the one a pull stopped at that the plan settled without a
/// store: one the lock does not record, and one `--vault` leaves out.
///
/// Neither depends on how far the fetches went, so an aborted pull says about each what a
/// finished one says, as an aborted push does through [`settled_behind`]. Another unusable
/// record behind the failure is not raised, and nothing behind it is fetched.
fn settled_behind_pull<'a>(
    rest: impl Iterator<Item = DerivedPullItem<'a>>,
    log: &mut Log<'_, DerivedPullStep>,
) {
    for item in rest {
        match item {
            DerivedPullItem::Unrecorded { d, lock } => {
                log.push(DerivedPullStep::Unrecorded { d, lock });
            }
            DerivedPullItem::Elsewhere(d, name) => log.push(DerivedPullStep::Elsewhere(d, name)),
            DerivedPullItem::Stop(_) | DerivedPullItem::Fetch { .. } => {}
        }
    }
}

/// Fetch what the cache lacks, verify it, and unpack it into the working tree.
///
/// The walk ends at the first failure, a [`DerivedPullItem::Stop`] included. What it unpacked
/// before then stays unpacked, and nothing behind it is fetched. What the plan settled behind
/// it without a store is still reported, as a finished pull reports it (#1784).
fn fetch_derived(
    root: &Path,
    plan: Vec<DerivedPullItem<'_>>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&DerivedPullStep),
) -> DerivedPullOutcome {
    let mut log = Log::new(emit);
    let mut rest = plan.into_iter();
    let walked = (|| -> Result<()> {
        for item in rest.by_ref() {
            let (d, hash, name, cfg) = match item {
                DerivedPullItem::Unrecorded { d, lock } => {
                    log.push(DerivedPullStep::Unrecorded { d, lock });
                    continue;
                }
                DerivedPullItem::Elsewhere(d, name) => {
                    log.push(DerivedPullStep::Elsewhere(d, name));
                    continue;
                }
                DerivedPullItem::Stop(e) => return Err(e),
                DerivedPullItem::Fetch {
                    d,
                    hash,
                    vault,
                    cfg,
                } => (d, hash, vault, cfg),
            };

            if !cache.contains(&hash) {
                let store = transport.open(&name, cfg)?;
                if !store.has(&hash)? {
                    log.push(DerivedPullStep::Absent {
                        d,
                        hash,
                        vault: name,
                        store: store.describe(),
                    });
                    continue;
                }
                fetch_into(store.as_ref(), cache, &hash, false, |found| {
                    anyhow::anyhow!(
                        "vault `{name}` returned bytes that are not {hash} for the {}.\n  \
                         received {found}\n  Nothing was cached and nothing was unpacked.",
                        d.kind()
                    )
                })?;
            }

            // Verified before it is allowed anywhere near the working tree. A cached artifact
            // is re-hashed rather than trusted, because the local copy is the one that can be
            // wrong in a way nothing else would notice.
            if !matches!(cache.verify(&hash)?, Verdict::Intact) {
                bail!(
                    "the cached {} does not hash to {hash}. Delete it and pull again.",
                    d.kind()
                );
            }
            vault::unpack_from(root, d, &cache.path_of(&hash))?;
            let dest = d.path(root);
            let path = crate::paths::rel_to(root, &dest);
            log.push(DerivedPullStep::Unpacked { d, hash, path });
        }
        Ok(())
    })();
    if walked.is_err() {
        settled_behind_pull(rest, &mut log);
    }
    DerivedPullOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

fn render_derived_pull_step(step: &DerivedPullStep) {
    match step {
        DerivedPullStep::Unrecorded { d, lock } => crate::stderr::log_line!(
            "{lock} names no {} — `yidam vault push --{}` on a machine that has one records \
             it.",
            d.kind(),
            d.kind()
        ),
        DerivedPullStep::Elsewhere(d, name) => crate::stderr::log_line!(
            "{}: recorded in `{name}`, which `--vault` leaves out; nothing to fetch",
            d.kind()
        ),
        DerivedPullStep::Absent {
            d,
            hash,
            vault,
            store,
        } => crate::stderr::log_line!("{} {hash} is not in `{vault}` ({store})", d.kind()),
        DerivedPullStep::Unpacked { d, hash, path } => println!("{} {hash} → {path}", d.kind()),
    }
}

pub(super) fn pull_derived(
    at: Option<&Path>,
    picked: &[vault::Derived],
    only: Option<&str>,
) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    // Before the lock is read: a name nothing declares would otherwise match no vault the
    // lock records, and read as a narrowing that left everything out (#1783).
    require_declared(&vaults, only)?;
    let cache = cache()?;
    let lock = vault::load_lock(&root)?;
    let plan = plan_pull_derived(&root, &vaults, &lock, picked, only);
    let mut outcome = fetch_derived(&root, plan, &Stores, &cache, &mut render_derived_pull_step);
    if let Some(e) = outcome.stopped.take() {
        return Err(e);
    }
    crate::report::verdict(outcome.missing() == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::tests::{cfg, files_under, h8, quiet, two_vaults, vaults, Fake};

    /// A repository with a bundle and nothing else, and one vault that takes everything.
    fn bundled(tmp: &Path, bytes: &str) -> (PathBuf, Cache, Vaults) {
        let root = tmp.join("repo");
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        std::fs::write(root.join(".yidam").join("bundle.yiz"), bytes).unwrap();
        let cache = Cache::at(tmp.join("cache"));
        std::fs::create_dir_all(cache.root()).unwrap();
        (root, cache, vaults(&[("default", "anyone", &[])]))
    }

    #[test]
    fn a_derived_plan_routes_and_asks_the_guard_only_about_what_has_somewhere_to_go() {
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let picked = [vault::Derived::Index, vault::Derived::Bundle];
        let mut asked = Vec::new();
        let plan = plan_push_derived(&v, &picked, None, |d| {
            asked.push(d);
            Ok(Some(vec!["one".to_string(), "two".to_string()]))
        })
        .unwrap();
        assert_eq!(asked, [vault::Derived::Index]);
        assert!(
            matches!(&plan[0], DerivedItem::Refused(vault::Derived::Index, why) if why.len() == 2)
        );
        assert!(matches!(
            &plan[1],
            DerivedItem::Unroutable(vault::Derived::Bundle, _)
        ));

        // `--vault` settles what it excludes, before the guard is asked about it.
        let mut asked = 0;
        let plan = plan_push_derived(&v, &picked, Some("default"), |_| {
            asked += 1;
            Ok(None)
        })
        .unwrap();
        assert_eq!(asked, 0);
        assert_eq!(plan.len(), 2, "the unroutable bundle is still said");
    }

    /// **An artifact `--vault` excludes is said, naming where it goes (#1731).** Before, it was
    /// dropped from the plan, so `--index --vault default` printed nothing and exited 0.
    #[test]
    fn a_derived_plan_names_the_vault_of_each_artifact_the_vault_flag_leaves_out() {
        let v = vaults(&[
            ("default", "anyone", &["catalog", "bundle"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let plan =
            plan_push_derived(&v, &[vault::Derived::Index], Some("default"), |_| Ok(None)).unwrap();
        assert!(
            matches!(
                &plan[..],
                [DerivedItem::Elsewhere(vault::Derived::Index, "sources")]
            ),
            "{plan:?}"
        );

        // One asked-for artifact in the named vault, one not: the one is sent, the other said.
        let picked = [vault::Derived::Index, vault::Derived::Bundle];
        let plan = plan_push_derived(&v, &picked, Some("default"), |_| Ok(None)).unwrap();
        assert!(
            matches!(
                &plan[..],
                [
                    DerivedItem::Elsewhere(vault::Derived::Index, "sources"),
                    DerivedItem::Send {
                        d: vault::Derived::Bundle,
                        name: "default",
                        ..
                    },
                ]
            ),
            "{plan:?}"
        );
    }

    #[test]
    fn a_derived_dry_run_opens_no_store_and_files_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = bundled(tmp.path(), "a bundle");
        let picked = [vault::Derived::Bundle];
        let plan = plan_push_derived(&v, &picked, None, |_| Ok(None)).unwrap();
        let outcome = rehearse_derived(
            &root,
            &plan,
            &cache,
            &vault::DerivedLock::default(),
            &mut quiet,
        );

        assert!(outcome.stopped.is_none());
        let want = ContentHash::of_bytes(b"a bundle");
        assert!(matches!(
            &outcome.steps[..],
            [DerivedStep::WouldSend { hash, recorded: false, .. }] if *hash == want
        ));
        assert!(files_under(cache.root()).is_empty(), "nothing is filed");
        assert!(!vault::lock_path(&root).exists(), "the lock is not written");
    }

    #[test]
    fn a_derived_push_records_what_it_sent_and_a_rerun_records_nothing_new() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = bundled(tmp.path(), "a bundle");
        let picked = [vault::Derived::Bundle];
        let plan = plan_push_derived(&v, &picked, None, |_| Ok(None)).unwrap();
        let fake = Fake::default();
        let mut lock = vault::DerivedLock::default();
        let first = send_derived(&root, &plan, &fake, &cache, &mut lock, false, &mut quiet);

        assert!(first.stopped.is_none());
        let hash = ContentHash::of_bytes(b"a bundle");
        assert!(matches!(&first.steps[0], DerivedStep::Sent { hash: h, .. } if *h == hash));
        assert!(matches!(&first.steps[1], DerivedStep::LockSaved(p) if p == ".yidam/index.lock"));
        assert!(cache.contains(&hash), "pushed from the cache");
        assert_eq!(
            lock.get(vault::Derived::Bundle).map(|e| e.sha256.as_str()),
            Some(hash.as_str())
        );
        assert_eq!(vault::load_lock(&root).unwrap(), lock);

        let again = send_derived(&root, &plan, &fake, &cache, &mut lock, false, &mut quiet);
        assert!(matches!(&again.steps[..], [DerivedStep::Present { .. }]));
        let puts = fake.calls().iter().filter(|c| c.starts_with("put")).count();
        assert_eq!(puts, 1, "{:?}", fake.calls());
    }

    #[test]
    fn a_derived_push_that_stops_keeps_the_lock_true() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = bundled(tmp.path(), "a bundle");
        let picked = [vault::Derived::Bundle];
        let plan = plan_push_derived(&v, &picked, None, |_| Ok(None)).unwrap();
        let fake = Fake {
            refuse: Some(ContentHash::of_bytes(b"a bundle")),
            ..Fake::default()
        };
        let mut lock = vault::DerivedLock::default();
        let outcome = send_derived(&root, &plan, &fake, &cache, &mut lock, false, &mut quiet);

        assert!(outcome.stopped.is_some());
        assert!(outcome.steps.is_empty(), "{:?}", outcome.steps);
        assert!(lock.get(vault::Derived::Bundle).is_none());
        assert!(!vault::lock_path(&root).exists());
    }

    /// A plan with one artifact to send between settled ones: an unroutable kind ahead of it,
    /// and a refusal, a local route and a route `--vault` leaves out behind it.
    fn settled_around_a_send(cfg: &vault::VaultConfig) -> Vec<DerivedItem<'_>> {
        vec![
            DerivedItem::Unroutable(vault::Derived::Embeddings, "no vault holds it".to_string()),
            DerivedItem::Send {
                d: vault::Derived::Bundle,
                name: "default",
                cfg,
            },
            DerivedItem::Refused(
                vault::Derived::Index,
                vec!["one".to_string(), "two".to_string()],
            ),
            DerivedItem::Local(vault::Derived::Index),
            DerivedItem::Elsewhere(vault::Derived::Index, "sources"),
        ]
    }

    /// The steps a walk over [`settled_around_a_send`] takes for what the plan settled.
    fn the_settled_steps() -> Vec<DerivedStep> {
        vec![
            DerivedStep::Unroutable(vault::Derived::Embeddings, "no vault holds it".to_string()),
            DerivedStep::Refused(vec!["one".to_string(), "two".to_string()]),
            DerivedStep::Local(vault::Derived::Index),
            DerivedStep::Elsewhere(vault::Derived::Index, "sources".to_string()),
        ]
    }

    #[test]
    fn an_aborted_derived_push_reports_what_its_dry_run_reports_about_every_settled_artifact() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, _) = bundled(tmp.path(), "a bundle");
        let c = cfg("anyone", &[]);
        let plan = settled_around_a_send(&c);

        let rehearsed = rehearse_derived(
            &root,
            &plan,
            &cache,
            &vault::DerivedLock::default(),
            &mut quiet,
        );
        assert!(rehearsed.stopped.is_none());
        let dry: Vec<_> = rehearsed
            .steps
            .into_iter()
            .filter(|s| !matches!(s, DerivedStep::WouldSend { .. }))
            .collect();
        assert_eq!(dry, the_settled_steps());

        let fake = Fake {
            refuse: Some(ContentHash::of_bytes(b"a bundle")),
            ..Fake::default()
        };
        let mut lock = vault::DerivedLock::default();
        let outcome = send_derived(&root, &plan, &fake, &cache, &mut lock, false, &mut quiet);

        assert!(outcome.stopped.is_some());
        // Each settled artifact is reported once, the one ahead of the failure where the walk
        // reached it and the three behind it after the walk stopped, as the dry run reports them.
        assert_eq!(outcome.steps, dry);
        let puts = fake.calls().iter().filter(|c| c.starts_with("put")).count();
        assert_eq!(puts, 1, "nothing more is sent: {:?}", fake.calls());
        assert!(lock.get(vault::Derived::Bundle).is_none());
    }

    #[test]
    fn a_derived_dry_run_that_cannot_pack_still_reports_every_settled_artifact() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, _) = bundled(tmp.path(), "a bundle");
        std::fs::remove_file(root.join(".yidam").join("bundle.yiz")).unwrap();
        let c = cfg("anyone", &[]);
        let plan = settled_around_a_send(&c);

        let outcome = rehearse_derived(
            &root,
            &plan,
            &cache,
            &vault::DerivedLock::default(),
            &mut quiet,
        );

        assert!(outcome.stopped.is_some());
        assert_eq!(outcome.steps, the_settled_steps());
    }

    // ── derived pull ─────────────────────────────────────────────────────────

    fn recorded(hash: &str, vault: &str) -> vault::Entry {
        vault::Entry {
            sha256: hash.to_string(),
            bytes: 1,
            vault: vault.to_string(),
            model: None,
        }
    }

    /// An empty repository, its cache, and the two vaults.
    fn pulling(tmp: &Path) -> (PathBuf, Cache, Vaults) {
        let root = tmp.join("repo");
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        let cache = Cache::at(tmp.join("cache"));
        std::fs::create_dir_all(cache.root()).unwrap();
        (root, cache, two_vaults())
    }

    fn bundle_at(root: &Path) -> PathBuf {
        vault::Derived::Bundle.path(root)
    }

    #[test]
    fn a_derived_pull_plan_reads_the_lock_not_the_routing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, _, _) = pulling(tmp.path());
        // The routing would send an index to `default`; the lock says it went to `sources`.
        let v = vaults(&[
            ("default", "anyone", &["catalog", "index"]),
            ("sources", "the sangha", &["bundle"]),
        ]);
        let index = ContentHash::of_bytes(b"an index");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Index, recorded(index.as_str(), "sources"));
        lock.set(
            vault::Derived::Bundle,
            recorded(ContentHash::of_bytes(b"b").as_str(), "archive"),
        );
        let picked = [
            vault::Derived::Index,
            vault::Derived::Embeddings,
            vault::Derived::Bundle,
        ];
        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);

        let lock_shown = vault::lock_path(&root).display().to_string();
        assert!(
            matches!(
                &plan[..],
                [
                    DerivedPullItem::Fetch { d: vault::Derived::Index, hash, vault, .. },
                    DerivedPullItem::Unrecorded { d: vault::Derived::Embeddings, lock },
                    DerivedPullItem::Stop(_),
                ] if *hash == index && vault == "sources" && *lock == lock_shown
            ),
            "{plan:?}"
        );
        let DerivedPullItem::Stop(e) = &plan[2] else {
            unreachable!()
        };
        assert_eq!(
            e.to_string(),
            format!(
                "{lock_shown} records the bundle in vault `archive`, which `.yidam/config.toml` \
                 does not declare (declared: `default`, `sources`).\n  The lock names the store \
                 the bytes were actually put in; re-push if the store has genuinely moved."
            )
        );
    }

    #[test]
    fn a_derived_pull_plan_says_what_the_vault_flag_leaves_out_before_reading_its_digest() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, _, v) = pulling(tmp.path());
        let index = ContentHash::of_bytes(b"an index");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Index, recorded(index.as_str(), "sources"));
        lock.set(vault::Derived::Bundle, recorded("not-a-digest", "default"));
        let picked = [vault::Derived::Index, vault::Derived::Bundle];

        let plan = plan_pull_derived(&root, &v, &lock, &picked, Some("default"));
        assert!(
            matches!(
                &plan[..],
                [
                    DerivedPullItem::Elsewhere(vault::Derived::Index, s),
                    DerivedPullItem::Stop(e),
                ] if s == "sources" && e.to_string().starts_with("not a sha256")
            ),
            "{plan:?}"
        );
        // The malformed digest is in the vault `--vault` leaves out, so it is never read.
        let plan = plan_pull_derived(&root, &v, &lock, &picked, Some("sources"));
        assert!(
            matches!(
                &plan[..],
                [
                    DerivedPullItem::Fetch { d: vault::Derived::Index, .. },
                    DerivedPullItem::Elsewhere(vault::Derived::Bundle, s),
                ] if s == "default"
            ),
            "{plan:?}"
        );
    }

    /// **A `--vault` that excludes every artifact says so for each, and touches nothing
    /// (#1751).** The plan does not check the name against the declared vaults; `pull_derived`
    /// refuses `archive`, declared nowhere, before it plans (#1783), as `plan` does for the
    /// catalog pull.
    #[test]
    fn a_derived_pull_vault_flag_that_excludes_everything_opens_nothing_and_misses_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let mut lock = vault::DerivedLock::default();
        let bundle = ContentHash::of_bytes(b"a bundle");
        lock.set(vault::Derived::Bundle, recorded(bundle.as_str(), "default"));
        lock.set(vault::Derived::Index, recorded(bundle.as_str(), "sources"));
        let picked = [vault::Derived::Index, vault::Derived::Bundle];
        let fake = Fake::default();
        fake.hold(&bundle, b"a bundle");

        let plan = plan_pull_derived(&root, &v, &lock, &picked, Some("archive"));
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                DerivedPullStep::Elsewhere(vault::Derived::Index, "sources".to_string()),
                DerivedPullStep::Elsewhere(vault::Derived::Bundle, "default".to_string()),
            ]
        );
        assert_eq!(outcome.missing(), 0);
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert!(files_under(cache.root()).is_empty());
        assert!(!bundle_at(&root).exists());
    }

    #[test]
    fn a_derived_pull_fetches_verifies_and_unpacks_and_a_rerun_asks_no_store() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        let fake = Fake::default();
        fake.hold(&hash, b"a bundle");
        let picked = [vault::Derived::Bundle];

        let mut seen = Vec::new();
        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut |s: &DerivedPullStep| {
            seen.push(s.clone())
        });

        assert!(outcome.stopped.is_none());
        assert_eq!(seen, outcome.steps, "every step is rendered as it is taken");
        let unpacked = DerivedPullStep::Unpacked {
            d: vault::Derived::Bundle,
            hash: hash.clone(),
            path: ".yidam/bundle.yiz".to_string(),
        };
        assert_eq!(outcome.steps, std::slice::from_ref(&unpacked));
        assert_eq!(outcome.missing(), 0);
        assert_eq!(std::fs::read(bundle_at(&root)).unwrap(), b"a bundle");
        assert!(cache.contains(&hash));
        let asked = [
            "open default".to_string(),
            format!("has default {}", h8(&hash)),
            format!("get default {}", h8(&hash)),
        ];
        assert_eq!(fake.calls(), asked);

        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let again = fetch_derived(&root, plan, &fake, &cache, &mut quiet);
        assert_eq!(again.steps, [unpacked]);
        assert_eq!(fake.calls(), asked, "a cached artifact asks no store");
    }

    #[test]
    fn a_derived_pull_counts_the_unrecorded_and_what_its_store_lacks_as_missing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        let fake = Fake::default();
        let picked = [vault::Derived::Embeddings, vault::Derived::Bundle];

        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                DerivedPullStep::Unrecorded {
                    d: vault::Derived::Embeddings,
                    lock: vault::lock_path(&root).display().to_string(),
                },
                DerivedPullStep::Absent {
                    d: vault::Derived::Bundle,
                    hash: hash.clone(),
                    vault: "default".to_string(),
                    store: "fake://default".to_string(),
                },
            ]
        );
        assert_eq!(outcome.missing(), 2);
        assert!(!cache.contains(&hash) && !bundle_at(&root).exists());
    }

    #[test]
    fn a_derived_pull_refuses_wrong_bytes_and_unpacks_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        let fake = Fake::default();
        fake.hold(&hash, b"other bytes");

        let plan = plan_pull_derived(&root, &v, &lock, &[vault::Derived::Bundle], None);
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut quiet);

        let e = outcome.stopped.expect("the walk stops");
        assert_eq!(
            e.to_string(),
            format!(
                "vault `default` returned bytes that are not {hash} for the bundle.\n  \
                 received {}\n  Nothing was cached and nothing was unpacked.",
                ContentHash::of_bytes(b"other bytes")
            )
        );
        assert!(outcome.steps.is_empty());
        assert!(
            files_under(cache.root()).is_empty(),
            "nothing is left staged"
        );
        assert!(!bundle_at(&root).exists());
    }

    #[test]
    fn a_derived_pull_rehashes_a_cached_artifact_before_unpacking_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let src = tmp.path().join("src");
        std::fs::write(&src, b"a bundle").unwrap();
        let cached = cache.put_file(&src, &hash).unwrap();
        std::fs::remove_file(&cached).unwrap();
        std::fs::write(&cached, b"rotted").unwrap();
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        let fake = Fake::default();

        let plan = plan_pull_derived(&root, &v, &lock, &[vault::Derived::Bundle], None);
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut quiet);

        let e = outcome.stopped.expect("the walk stops");
        assert_eq!(
            e.to_string(),
            format!("the cached bundle does not hash to {hash}. Delete it and pull again.")
        );
        assert!(fake.calls().is_empty(), "a cached artifact asks no store");
        assert!(!bundle_at(&root).exists());
    }

    #[test]
    fn a_derived_pull_stops_at_an_unusable_record_after_unpacking_what_came_before() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        lock.set(
            vault::Derived::Embeddings,
            recorded(hash.as_str(), "archive"),
        );
        let fake = Fake::default();
        fake.hold(&hash, b"a bundle");
        let picked = [vault::Derived::Bundle, vault::Derived::Embeddings];

        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let outcome = fetch_derived(&root, plan, &fake, &cache, &mut quiet);

        let e = outcome.stopped.expect("the walk stops");
        assert!(e.to_string().contains("in vault `archive`"), "{e}");
        assert!(matches!(
            &outcome.steps[..],
            [DerivedPullStep::Unpacked {
                d: vault::Derived::Bundle,
                ..
            }]
        ));
        assert_eq!(std::fs::read(bundle_at(&root)).unwrap(), b"a bundle");
    }

    /// **An aborted derived pull says about every artifact behind the failure that needs no
    /// store what a finished one says (#1784)**: unrecorded, or left out by `--vault`. Nothing
    /// behind it is fetched, and an unusable record behind it is not raised; the derived push
    /// has done the same since #1734.
    #[test]
    fn an_aborted_derived_pull_reports_what_a_finished_one_does_about_every_settled_artifact() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (root, cache, v) = pulling(tmp.path());
        let hash = ContentHash::of_bytes(b"a bundle");
        let index = ContentHash::of_bytes(b"an index");
        let mut lock = vault::DerivedLock::default();
        lock.set(vault::Derived::Bundle, recorded(hash.as_str(), "default"));
        lock.set(vault::Derived::Index, recorded(index.as_str(), "sources"));
        lock.set(
            vault::Derived::Embeddings,
            recorded(hash.as_str(), "archive"),
        );
        let picked = [
            vault::Derived::Bundle,
            vault::Derived::Embeddings,
            vault::Derived::Index,
        ];
        let healthy = Fake::default();
        healthy.hold(&hash, b"a bundle");
        let failing = Fake {
            refuse: Some(hash.clone()),
            ..Fake::default()
        };
        failing.hold(&hash, b"a bundle");
        let only = Some("default");

        let plan = plan_pull_derived(&root, &v, &lock, &picked, only);
        let mut seen = Vec::new();
        let aborted = fetch_derived(&root, plan, &failing, &cache, &mut |s: &DerivedPullStep| {
            seen.push(s.clone())
        });
        let e = aborted.stopped.expect("the walk stops");
        assert_eq!(
            e.to_string(),
            "the store is down",
            "the first failure is the one raised"
        );
        let behind = [DerivedPullStep::Elsewhere(
            vault::Derived::Index,
            "sources".to_string(),
        )];
        assert_eq!(aborted.steps, behind);
        assert_eq!(seen, aborted.steps, "what is behind is rendered too");
        assert!(!cache.contains(&hash) && !bundle_at(&root).exists());
        assert!(
            failing.calls().iter().all(|c| !c.contains("sources")),
            "{:?}",
            failing.calls()
        );

        // The lock recording no embeddings: what is behind is said as a finished pull says it.
        lock.embeddings = None;
        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let aborted = fetch_derived(&root, plan, &failing, &cache, &mut quiet);
        assert!(aborted.stopped.is_some());
        let plan = plan_pull_derived(&root, &v, &lock, &picked, None);
        let finished = fetch_derived(&root, plan, &healthy, &cache, &mut quiet);
        assert!(finished.stopped.is_none());
        assert!(
            matches!(
                &finished.steps[..],
                [
                    DerivedPullStep::Unpacked { .. },
                    DerivedPullStep::Unrecorded {
                        d: vault::Derived::Embeddings,
                        ..
                    },
                    DerivedPullStep::Absent {
                        d: vault::Derived::Index,
                        ..
                    },
                ]
            ),
            "{:?}",
            finished.steps
        );
        assert_eq!(aborted.steps, finished.steps[1..2]);
    }
}
