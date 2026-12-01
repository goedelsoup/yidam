//! `yidam vault` — the artifact store, from the command line.
//!
//! # Which of these need a repository
//!
//! The rule is one sentence: **a command that reads the vault configuration needs a
//! repository; a command that only touches the cache does not.**
//!
//! `list`, `get`, `push`, `pull` and `status` read `.yidam/config.toml`, so they require one.
//! `put`, `path` and `verify` work entirely against the machine-wide cache, which belongs to
//! no repository — demanding one would be friction with nothing behind it, and would make the
//! cache harder to inspect exactly when something has gone wrong with it.
//!
//! # Routing happens once, before anything opens a store
//!
//! Every command that moves bytes builds the same plan first: each artifact the corpus names,
//! paired with the vault it goes to. That plan is a function of two committed files and
//! nothing else — no credentials, no network, no cache — so it answers identically in every
//! clone, and `--dry-run` shows the real one rather than a rehearsal of it.
//!
//! **Stores are then opened lazily, one per vault that has work.** This is not an
//! optimisation. Opening an S3 store resolves that vault's credentials, and a runner that has
//! keys for `default` and none for `sources` must be able to push to `default` — which is the
//! whole reason `--vault` exists. Opening every declared store up front would make the flag
//! useless in the situation it was added for.
//!
//! # `--vault` narrows and never re-routes
//!
//! An artifact routed to `sources` is not pushed to `default` because somebody typed a flag.
//! Moving an artifact between stores is an edit to its record, in a commit, like every other
//! assertion this repository makes.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;

use crate::config::load_yidam_config;
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash, Route, Vaults, Verdict};

#[derive(Debug, Subcommand)]
pub enum VaultCommand {
    /// List the stores this repository declares, what each holds, and who can read it
    List,
    /// Hash a file and keep it in the local cache, printing its content address
    Put {
        /// The file to take in
        path: PathBuf,
    },
    /// Fetch an artifact by content address — from the cache, else from the vault
    Get {
        /// The artifact's sha256, as 64 lowercase hex characters
        sha256: String,
        /// Write a copy here as well, with a name a person can use
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Print where an artifact sits locally, or exit nonzero if it does not
    Path {
        /// The artifact's sha256, as 64 lowercase hex characters
        sha256: String,
    },
    /// Re-hash every cached artifact and report anything that is not what it claims
    Verify,
    /// Upload what the corpus names and the vault lacks
    Push {
        /// Show what would be sent — including the exact string that would be signed — and
        /// send nothing
        #[arg(long)]
        dry_run: bool,
        /// Restrict to one artifact, by content address. It must still be named by a catalog
        /// entry: `--artifact` narrows what is pushed, it never bypasses the guard.
        #[arg(long)]
        artifact: Option<String>,
        /// Restrict to one vault. Narrows what is sent; never re-routes an artifact into a
        /// store its record did not send it to.
        #[arg(long)]
        vault: Option<String>,
        /// Send the built index (`.yidam/index/`) instead of the catalog's artifacts, and
        /// record it in `.yidam/index.lock`
        #[arg(long)]
        index: bool,
        /// Send the embeddings the index was built from
        #[arg(long)]
        embeddings: bool,
        /// Send `.yidam/bundle.yiz`
        #[arg(long)]
        bundle: bool,
        /// Commit `.yidam/index.lock` once it records what was sent: an `index:` commit for the
        /// index or its embeddings, a `bundle:` commit for the bundle, one per artifact.
        /// Only with `--index`, `--embeddings` or `--bundle`.
        #[arg(long, conflicts_with = "dry_run")]
        commit: bool,
    },
    /// Fetch what the corpus names and the cache lacks
    Pull {
        /// Restrict to one vault — useful where one store is reachable and another is not
        #[arg(long)]
        vault: Option<String>,
        /// Fetch the index `.yidam/index.lock` records and unpack it into `.yidam/index/`
        #[arg(long)]
        index: bool,
        /// Fetch the recorded embeddings
        #[arg(long)]
        embeddings: bool,
        /// Fetch the recorded bundle
        #[arg(long)]
        bundle: bool,
    },
    /// Drop cached artifacts no committed file names
    Gc {
        /// Actually delete. Without it this reports and removes nothing.
        #[arg(long)]
        yes: bool,
    },
    /// Put cached artifacts in the working tree under names a person can use
    Materialize {
        /// Restrict to one catalog entry, by slug
        #[arg(long)]
        entry: Option<String>,
    },
    /// What the corpus names, where each artifact goes, and where it is
    ///
    /// Read-only, and reports what *this machine* holds. The hyphenated `yidam vault-status`
    /// is a different command: it writes the README's REGEN block, from committed files only.
    Status {
        /// Ask each vault about the artifacts routed to it. One HEAD per record — bounded by
        /// the catalog, never by the bucket, because nothing here lists a store.
        #[arg(long)]
        remote: bool,
        /// Restrict to one vault
        #[arg(long)]
        vault: Option<String>,
    },
}

/// `at` is `--root`: the corpus whose catalog and vaults are meant. Subcommands that only
/// address the local cache (`put`, `path`, `verify`) never resolve it.
pub fn run(sub: VaultCommand, at: Option<&Path>) -> Result<()> {
    match sub {
        VaultCommand::List => list(at),
        VaultCommand::Put { path } => put(&path),
        VaultCommand::Get { sha256, out } => get(at, &sha256, out.as_deref()),
        VaultCommand::Path { sha256 } => path_of(&sha256),
        VaultCommand::Verify => verify(),
        VaultCommand::Push {
            dry_run,
            artifact,
            vault,
            index,
            embeddings,
            bundle,
            commit,
        } => match chosen(index, embeddings, bundle) {
            picked if picked.is_empty() && commit => bail!(
                "`--commit` records what `.yidam/index.lock` gained, and a catalog push writes \
                 nothing there — the catalog entry already names the artifact.\n  \
                 Use it with `--index`, `--embeddings` or `--bundle`."
            ),
            picked if picked.is_empty() => push(at, dry_run, artifact.as_deref(), vault.as_deref()),
            picked => push_derived(at, &picked, dry_run, commit, vault.as_deref()),
        },
        VaultCommand::Pull {
            vault,
            index,
            embeddings,
            bundle,
        } => match chosen(index, embeddings, bundle) {
            picked if picked.is_empty() => pull(at, vault.as_deref()),
            picked => pull_derived(at, &picked, vault.as_deref()),
        },
        VaultCommand::Gc { yes } => gc(at, yes),
        VaultCommand::Materialize { entry } => materialize(at, entry.as_deref()),
        VaultCommand::Status { remote, vault } => status(at, remote, vault.as_deref()),
    }
}

/// Where one artifact goes, resolved.
enum Dest {
    /// A declared vault, by name.
    Vault(String),
    /// The local cache and nowhere else — `vault: none`.
    Local,
    /// Nowhere, and why.
    Nowhere(String),
}

/// Artifacts grouped by the vault they go to.
type ByVault = BTreeMap<String, Vec<vault::Named>>;

/// Artifacts that reach no store, each under a heading saying why not. A `vault: none` one
/// carries its digest, so a pull or a status can ask the cache it is routed to whether it is
/// there (#1782, #1822).
type Aside = Vec<(&'static str, String, Option<ContentHash>)>;

/// One artifact with its destination settled.
struct Routed {
    a: vault::Named,
    dest: Dest,
}

/// The artifacts the corpus names, each paired with where it goes.
///
/// **`--artifact` narrows and never widens.** A digest the catalog does not name is refused
/// rather than pushed from the cache: an artifact with no record has no `redistributable`, no
/// path to check against `.yidam/private-paths`, and therefore nothing for the guard to read.
/// Allowing it would be a hole in the guard that looked like a convenience flag.
///
/// **`--vault` narrows too, and by *destination* rather than by name.** The filter is applied
/// after routing, so a flag can only ever remove artifacts from the plan. There is no code
/// path by which typing a vault's name puts something into it.
fn plan(
    root: &Path,
    vaults: &Vaults,
    artifact: Option<&str>,
    only: Option<&str>,
) -> Result<Vec<Routed>> {
    require_declared(vaults, only)?;

    let mut all = vault::named_artifacts(root);
    if let Some(want) = artifact {
        let hash = ContentHash::parse(want)?;
        all.retain(|a| a.hash == hash);
        if all.is_empty() {
            bail!(
                "no catalog entry names {hash}.\n  \
                 `--artifact` narrows what is pushed; it does not push something the corpus \
                 has not recorded. An artifact with no record carries no `redistributable` \
                 and no path to check for privacy, so there would be nothing for the guard \
                 to read."
            );
        }
    }

    let mut out = Vec::new();
    for a in all {
        let dest = match vaults.route(&a.kind, a.vault.as_deref()) {
            Route::Local => Dest::Local,
            Route::To(name, _) => Dest::Vault(name.to_string()),
            Route::Unroutable(why) => Dest::Nowhere(why),
        };
        if let Some(name) = only {
            if !matches!(&dest, Dest::Vault(v) if v == name) {
                continue;
            }
        }
        out.push(Routed { a, dest });
    }
    Ok(out)
}

/// Refuse a `--vault` name no `[vault.<name>]` declares. Every form of the flag asks this one
/// question, the catalog forms through `plan` and the derived forms directly, so a typo is
/// refused in the same words whichever artifact it was meant to narrow (#1783).
fn require_declared(vaults: &Vaults, only: Option<&str>) -> Result<()> {
    if let Some(name) = only {
        if vaults.get(name).is_none() {
            bail!(
                "`--vault {name}` names no declared vault ({}).\n  \
                 The flag narrows what this command touches; it does not create a route.",
                describe_declared(vaults)
            );
        }
    }
    Ok(())
}

fn describe_declared(vaults: &Vaults) -> String {
    if vaults.is_empty() {
        return "this repository declares none".to_string();
    }
    format!(
        "declared: {}",
        vaults
            .names()
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Group a plan by the vault each artifact goes to, keeping the refusals aside.
///
/// The vault map is a `BTreeMap` so the output is ordered by vault name — which makes a run
/// over several stores diffable, and means the section a person is looking for is where it
/// was last time.
fn group(plan: Vec<Routed>) -> (ByVault, Aside) {
    let mut by_vault: ByVault = BTreeMap::new();
    let mut aside: Aside = Vec::new();
    for r in plan {
        match r.dest {
            Dest::Vault(name) => by_vault.entry(name).or_default().push(r.a),
            // Kept apart from the unroutable ones on purpose. `vault: none` is a decision
            // somebody made, and listing it under the same heading as a broken route would
            // report a deliberate choice as a defect.
            Dest::Local => aside.push((
                KEPT_LOCAL,
                format!(
                    "{} — the local cache and nowhere else ({})",
                    r.a.hash, r.a.rel
                ),
                Some(r.a.hash),
            )),
            Dest::Nowhere(why) => aside.push((
                NO_ROUTE,
                format!("{} — {why} ({})", r.a.hash, r.a.rel),
                None,
            )),
        }
    }
    (by_vault, aside)
}

const KEPT_LOCAL: &str = "kept local (`vault: none`)";
const NO_ROUTE: &str = "no route";

/// How to describe the set a summary line counted.
///
/// A narrowed run has counted a subset, and calling that subset "named by the corpus" would
/// report a smaller corpus than the one on disk — the kind of number that looks true.
fn scope(only: Option<&str>) -> String {
    match only {
        Some(n) => format!("routed to `{n}`"),
        None => "named by the corpus".to_string(),
    }
}

/// Identity of one planned artifact, for looking its verdict back up.
///
/// The digest alone is not enough: two catalog entries may name the same bytes with different
/// records, and it is the record that a disclosure decision is about.
fn verdict_key(a: &vault::Named) -> String {
    format!("{}|{}", a.rel, a.hash)
}

/// A store and who reads it, on one line. The same shape in `push` and in `status`, because
/// a person comparing the two outputs is looking for the same store in both.
fn heading(name: &str, cfg: &vault::VaultConfig) -> String {
    format!("{name} — {}", cfg.audience())
}

// ── push: decide, then act, then say (#1643) ─────────────────────────────────
//
// Each push is three steps. A **plan** says which artifacts go to which store and why each of
// the rest does not; it reads committed files and nothing else, so it can be asserted on
// without a store. A **walk** carries the plan out through a [`Transport`], the one way this
// command reaches a store, and returns what it did as a value. **Rendering** prints that
// value: each step as the walk takes it, so a long upload still shows its progress, and then
// the summary.
//
// A dry run is a second walk over the same plan, never the sending one. For a catalog push it
// opens each store to say where it is and what a `PUT` would sign, and asks it nothing; for a
// derived artifact it packs and hashes, and opens no store at all.

/// How a push reaches a store. The seam a test replaces with one that records what it was
/// asked.
trait Transport {
    /// Open the store a vault names. For S3 this resolves that vault's credentials, which is
    /// why a walk opens a store only when something is going to it.
    fn open(&self, name: &str, cfg: &vault::VaultConfig) -> Result<Box<dyn vault::Store>>;
}

/// The stores the configuration declares, opened for real.
struct Stores;

impl Transport for Stores {
    fn open(&self, name: &str, cfg: &vault::VaultConfig) -> Result<Box<dyn vault::Store>> {
        vault::open(name, cfg)
    }
}

/// The steps a walk has taken, each rendered as it is recorded.
struct Log<'e, S> {
    steps: Vec<S>,
    emit: &'e mut dyn FnMut(&S),
}

impl<'e, S> Log<'e, S> {
    fn new(emit: &'e mut dyn FnMut(&S)) -> Self {
        Self {
            steps: Vec::new(),
            emit,
        }
    }

    fn push(&mut self, step: S) {
        (self.emit)(&step);
        self.steps.push(step);
    }
}

/// What a catalog push will do, settled before any store is opened.
struct PushPlan<'a> {
    /// Every artifact the plan counted, sent or not: the summary's denominator.
    total: usize,
    /// One section per vault that has artifacts routed to it, in name order.
    vaults: Vec<VaultPush<'a>>,
    /// The artifacts that reach no store, each under the heading that says why.
    aside: Aside,
}

/// One vault's share of a catalog push.
struct VaultPush<'a> {
    name: &'a str,
    cfg: &'a vault::VaultConfig,
    /// The store and who reads it: the heading over its section and over its refusals.
    heading: String,
    /// What the guard allows, in catalog order.
    allowed: Vec<vault::Named>,
    /// What the guard refuses, one line each: the digest and every reason.
    refused: Vec<String>,
}

/// Pair each routed artifact with the guard's verdict on it, by vault.
///
/// `refusal` is the guard: `None` lets an artifact through, `Some(why)` refuses it. It is asked
/// once per artifact, those kept aside included, before anything is grouped — asking once per
/// artifact keeps a refusal's reason attached to the artifact it is about.
///
/// Refusals are kept with the vault they were headed for, and each section carries that
/// store's own audience. A reader learns what they were about to publish *to*, which is the
/// fact that makes a refusal reassuring rather than merely obstructive — and with several
/// vaults it is the only way to tell which boundary held.
fn plan_push<'a>(
    vaults: &'a Vaults,
    planned: Vec<Routed>,
    mut refusal: impl FnMut(&vault::Named) -> Result<Option<String>>,
) -> Result<PushPlan<'a>> {
    let mut verdicts: BTreeMap<String, Option<String>> = BTreeMap::new();
    for r in &planned {
        verdicts.insert(verdict_key(&r.a), refusal(&r.a)?);
    }
    let total = planned.len();
    let (mut by_vault, aside) = group(planned);

    // `vaults.iter()` is in name order, as `by_vault` is, and every key of `by_vault` is a
    // name `vaults.route` returned, so walking the declared vaults visits every section.
    let mut sections = Vec::new();
    for (name, cfg) in vaults.iter() {
        let Some(artifacts) = by_vault.remove(name) else {
            continue;
        };
        let heading = heading(name, cfg);
        let (mut allowed, mut refused) = (Vec::new(), Vec::new());
        for a in artifacts {
            match verdicts.get(&verdict_key(&a)).and_then(Option::as_deref) {
                None => allowed.push(a),
                Some(why) => refused.push(format!("{} — {why}", a.hash)),
            }
        }
        sections.push(VaultPush {
            name,
            cfg,
            heading,
            allowed,
            refused,
        });
    }
    Ok(PushPlan {
        total,
        vaults: sections,
        aside,
    })
}

/// One thing a catalog push walk did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PushStep {
    /// A vault's store was opened: its section's heading, and where the store is.
    Opened { heading: String, store: String },
    /// Allowed, and not in this machine's cache, so there is nothing to send.
    Uncached(vault::Named),
    /// A dry run's answer: this would be sent, and here is what its `PUT` would sign.
    WouldSend(vault::Named, Option<String>),
    /// The store already holds it.
    Present(vault::Named),
    /// Sent.
    Sent(vault::Named),
    /// The end of one vault's section.
    Closed,
}

/// What a catalog push walk did.
#[derive(Debug, Default)]
struct PushOutcome {
    steps: Vec<PushStep>,
    /// The error that ended the walk early, if one did.
    stopped: Option<anyhow::Error>,
}

impl PushOutcome {
    fn count(&self, which: impl Fn(&PushStep) -> bool) -> usize {
        self.steps.iter().filter(|s| which(s)).count()
    }

    /// Sent, or for a dry run, would be.
    fn sent(&self) -> usize {
        self.count(|s| matches!(s, PushStep::Sent(_) | PushStep::WouldSend(..)))
    }

    fn present(&self) -> usize {
        self.count(|s| matches!(s, PushStep::Present(_)))
    }

    fn uncached(&self) -> usize {
        self.count(|s| matches!(s, PushStep::Uncached(_)))
    }
}

/// What to do with one allowed, cached artifact, given its store.
type Act<'f> = &'f mut dyn FnMut(&dyn vault::Store, &vault::Named) -> Result<PushStep>;

/// Walk a plan vault by vault, opening a store only where something is going to it.
///
/// A transport failure part-way through leaves the store in a well-defined state — what was
/// sent is stored, and a re-run sends the rest, because each artifact is asked about before it
/// is sent. So the walk does not return early past its own record: the steps already taken
/// come back with the error, and the summary can state how far it got.
fn walk_push(
    plan: &PushPlan<'_>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&PushStep),
    act: Act<'_>,
) -> PushOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for v in &plan.vaults {
            // Only what the licence and the private paths allow is worth opening a store for. A
            // run in which every artifact is refused must not ask for credentials it will not use.
            if v.allowed.is_empty() {
                continue;
            }
            let store = transport.open(v.name, v.cfg)?;
            // The audience first, the destination under it. Somebody about to move bytes should
            // read who will be able to see them before they read where they are going.
            log.push(PushStep::Opened {
                heading: v.heading.clone(),
                store: store.describe(),
            });
            let mut section = Ok(());
            for a in &v.allowed {
                // Nothing to send. Not an error: a clone that has never fetched an artifact is a
                // normal state, and reporting it as a failure would make `push` red on every
                // fresh checkout.
                let step = match cache.contains(&a.hash) {
                    false => PushStep::Uncached(a.clone()),
                    true => match act(store.as_ref(), a) {
                        Ok(step) => step,
                        Err(e) => {
                            section = Err(e);
                            break;
                        }
                    },
                };
                log.push(step);
            }
            // A section that stopped is closed like one that finished, so whatever is printed
            // next is set off from it by the same blank line.
            log.push(PushStep::Closed);
            section?;
        }
        Ok(())
    })();
    PushOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// `--dry-run`: say what would be sent and what its request would sign. A store is opened for
/// that and asked nothing, and nothing is written anywhere.
fn rehearse_push(
    plan: &PushPlan<'_>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&PushStep),
) -> PushOutcome {
    walk_push(plan, transport, cache, emit, &mut |store, a| {
        Ok(PushStep::WouldSend(a.clone(), store.explain_put(&a.hash)))
    })
}

/// Send what each store lacks.
fn send_push(
    plan: &PushPlan<'_>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&PushStep),
) -> PushOutcome {
    walk_push(plan, transport, cache, emit, &mut |store, a| {
        if store.has(&a.hash)? {
            return Ok(PushStep::Present(a.clone()));
        }
        store.put(&a.hash, &cache.path_of(&a.hash))?;
        Ok(PushStep::Sent(a.clone()))
    })
}

fn render_push_step(step: &PushStep) {
    match step {
        PushStep::Opened { heading, store } => {
            println!("{heading}");
            println!("  → {store}");
        }
        PushStep::Uncached(a) => {
            eprintln!("  not cached, nothing to send: {} ({})", a.hash, a.rel);
        }
        PushStep::WouldSend(a, explain) => {
            println!("  would send {} ({})", a.hash, a.rel);
            for line in explain.iter().flat_map(|e| e.lines()) {
                println!("      {line}");
            }
            println!();
        }
        PushStep::Present(_) => {}
        PushStep::Sent(a) => println!("  sent {} ({})", a.hash, a.rel),
        PushStep::Closed => println!(),
    }
}

/// The lines after the walk: the counts, then every refusal under the store it was headed for.
///
/// Every refusal is reported, whether or not the walk got as far as the vault it was headed
/// for: a refusal is settled in the plan before any store is opened, so it does not depend on
/// how far the sends went.
fn push_summary(
    plan: &PushPlan<'_>,
    outcome: &PushOutcome,
    dry_run: bool,
    only: Option<&str>,
) -> String {
    let mut refused: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (heading, line, _) in &plan.aside {
        refused.entry(heading).or_default().push(line);
    }
    for v in &plan.vaults {
        for line in &v.refused {
            refused.entry(&v.heading).or_default().push(line);
        }
    }
    let refused_count: usize = refused.values().map(Vec::len).sum();

    let total = plan.total;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{total} artifact{} {}; {} {}; {} already stored; {} not cached; \
         {refused_count} refused",
        if total == 1 { "" } else { "s" },
        scope(only),
        outcome.sent(),
        if dry_run { "would be sent" } else { "sent" },
        outcome.present(),
        outcome.uncached(),
    );
    if !refused.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Refused:");
        for (heading, lines) in &refused {
            let _ = writeln!(out, "  {heading}");
            for l in lines {
                let _ = writeln!(out, "    {l}");
            }
        }
    }
    out
}

fn push(
    at: Option<&Path>,
    dry_run: bool,
    artifact: Option<&str>,
    only: Option<&str>,
) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    if vaults.is_empty() {
        bail!("this repository declares no vault — `yidam vault list` shows the shape.");
    }
    let cache = cache()?;
    let private = vault::read_private_paths(&root)?;
    let planned = plan(&root, &vaults, artifact, only)?;
    if planned.is_empty() {
        println!("Nothing to push.");
        return Ok(());
    }

    // The rule moved out of this file in #440 and into `.yidam/policy/` (RFC-0024). What it
    // says is unchanged — `tests/gates/policy_equivalence.rs` holds the policy to `may_push` over
    // every combination of licence and path — and a repository may now disagree with it in a
    // file `yidam policy check` will name.
    let mut policies = crate::policy::Policies::load(&root)?;
    let plan = plan_push(&vaults, planned, |a| {
        let v = policies.decide(
            "disclose/record",
            &crate::policy::input::record(&root, a, &private),
        )?;
        Ok((!v.allow).then(|| {
            v.deny
                .iter()
                .map(|d| d.msg.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        }))
    })?;

    let outcome = match dry_run {
        true => rehearse_push(&plan, &Stores, &cache, &mut render_push_step),
        false => send_push(&plan, &Stores, &cache, &mut render_push_step),
    };
    // Printed on the error path too. The per-artifact `sent …` lines scroll past, and before
    // the walk returned its record a script saw a non-zero exit and a human saw a bare
    // transport error, and neither could tell that eighteen artifacts had landed.
    print!("{}", push_summary(&plan, &outcome, dry_run, only));
    // Said on the error path because it is the one place it is not obvious. The transport has
    // already retried this request and given up on it, so what is left is a store that is
    // down or a network that is gone — and the useful thing to know then is that the work
    // already done is kept, not lost.
    let sent = outcome.sent();
    let total = plan.total;
    match outcome.stopped {
        None => Ok(()),
        Some(e) => Err(e.context(format!(
            "vault push stopped with {sent} of {total} artifact{} sent. The run is \
             resumable: `yidam vault push` again continues from here, sending only what \
             the store does not already hold.",
            if total == 1 { "" } else { "s" },
        ))),
    }
}

// ── pull: decide, then fetch, then say (#1643) ───────────────────────────────
//
// The same three steps as a push. A **plan** says which artifacts each store is asked for and
// which reach no store; it reads nothing but the configuration and what the corpus names. A
// **walk** is the only code that opens a store, reads or writes the cache, or writes the
// working tree, and it returns what it did as a value. **Rendering** prints that value, each
// step as the walk takes it, and then the summary.

/// What a catalog pull will ask for, settled before the cache is read or a store is opened.
struct PullPlan<'a> {
    /// Every artifact the plan counted, fetched or not: the summary's denominator.
    total: usize,
    /// One section per vault that has artifacts routed to it, in name order.
    vaults: Vec<VaultPull<'a>>,
    /// The artifacts that reach no store, each under the heading that says why.
    aside: Aside,
}

/// One vault's share of a catalog pull.
struct VaultPull<'a> {
    name: &'a str,
    cfg: &'a vault::VaultConfig,
    /// What the corpus routes to this vault, in catalog order.
    artifacts: Vec<vault::Named>,
}

/// Group a plan by the vault each artifact is fetched from.
fn plan_pull<'a>(vaults: &'a Vaults, planned: Vec<Routed>) -> PullPlan<'a> {
    let total = planned.len();
    let (mut by_vault, aside) = group(planned);
    // `vaults.iter()` is in name order, as `by_vault` is, and every key of `by_vault` is a
    // name `vaults.route` returned, so walking the declared vaults visits every section.
    let mut sections = Vec::new();
    for (name, cfg) in vaults.iter() {
        let Some(artifacts) = by_vault.remove(name) else {
            continue;
        };
        sections.push(VaultPull {
            name,
            cfg,
            artifacts,
        });
    }
    PullPlan {
        total,
        vaults: sections,
        aside,
    }
}

/// One thing a catalog pull walk did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PullStep {
    /// Reaches no store, under the heading that says why. Settled in the plan.
    Aside(&'static str, String),
    /// Kept local (`vault: none`) and already in this machine's cache, which is the only place
    /// it is routed to: said as an uncached one is, and counted as held (#1782).
    Kept(String),
    /// Already in this machine's cache, so nothing is asked of a store for it.
    Held(vault::Named),
    /// Not in the vault it routes to.
    Absent { vault: String, a: vault::Named },
    /// Fetched from this vault, verified, and filed in the cache.
    Fetched { vault: String, a: vault::Named },
}

/// What a catalog pull walk did.
#[derive(Debug, Default)]
struct PullOutcome {
    steps: Vec<PullStep>,
    /// The error that ended the walk early, if one did.
    stopped: Option<anyhow::Error>,
}

impl PullOutcome {
    fn count(&self, which: impl Fn(&PullStep) -> bool) -> usize {
        self.steps.iter().filter(|s| which(s)).count()
    }

    fn fetched(&self) -> usize {
        self.count(|s| matches!(s, PullStep::Fetched { .. }))
    }

    fn held(&self) -> usize {
        self.count(|s| matches!(s, PullStep::Held(_) | PullStep::Kept(_)))
    }

    /// Kept aside by the plan, or not in the store it routes to.
    fn unavailable(&self) -> usize {
        self.count(|s| matches!(s, PullStep::Aside(..) | PullStep::Absent { .. }))
    }
}

/// Fetch one artifact into the cache, refusing bytes that are not the digest asked for.
///
/// Verified before it may count as present, for the reason `get` gives: a store that hands
/// back the wrong bytes is what content addressing exists to catch, and catching it later
/// means a corrupt artifact was already readable. `wrong` says what a mismatch means to the
/// command that asked, given the digest that was received.
///
/// The staged `<digest>.incoming` is removed on every way out, a failure as well as a success
/// (#1889): `gc` does not sweep it, because its name carries no process to ask about. A removal
/// that fails is ignored, so the error a person reads is the fetch's own. `put_file`'s `.part`
/// is its own to keep; `gc` sweeps that one.
fn fetch_into(
    store: &dyn vault::Store,
    cache: &Cache,
    hash: &ContentHash,
    wrong: impl FnOnce(&ContentHash) -> anyhow::Error,
) -> Result<()> {
    let staged = cache.path_of(hash).with_extension("incoming");
    let filed = (|| -> Result<()> {
        store.get(hash, &staged)?;
        let found = ContentHash::of_file(&staged)?;
        if found != *hash {
            return Err(wrong(&found));
        }
        cache.put_file(&staged, hash)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&staged);
    filed
}

/// Fetch what the cache lacks, vault by vault, opening a store only where something is
/// outstanding.
///
/// The cache is read for a whole section before its store is opened, so a vault whose every
/// artifact is cached is never opened, and its credentials are never asked for. A failure ends
/// the walk where it happened: what was fetched before it is in the cache, and nothing after it
/// is asked about.
fn fetch_pull(
    plan: &PullPlan<'_>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&PullStep),
) -> PullOutcome {
    let mut log = Log::new(emit);
    for (heading, line, kept) in &plan.aside {
        // The cache is where a `vault: none` artifact is routed, so one it holds is there. An
        // unroutable one carries no digest here and stays aside, cached or not.
        let held = kept.as_ref().is_some_and(|h| cache.contains(h));
        log.push(match held {
            true => PullStep::Kept(line.clone()),
            false => PullStep::Aside(heading, line.clone()),
        });
    }
    let walked = (|| -> Result<()> {
        for v in &plan.vaults {
            let (held, outstanding): (Vec<_>, Vec<_>) =
                v.artifacts.iter().partition(|a| cache.contains(&a.hash));
            for a in held {
                log.push(PullStep::Held(a.clone()));
            }
            if outstanding.is_empty() {
                continue;
            }
            let store = transport.open(v.name, v.cfg)?;
            for a in outstanding {
                if !store.has(&a.hash)? {
                    log.push(PullStep::Absent {
                        vault: v.name.to_string(),
                        a: a.clone(),
                    });
                    continue;
                }
                // A store's own error names the paths it copied between and not the record
                // that asked for them, so it is told which, as a fetched line is (#1784). A
                // mismatch already names its record.
                let mut mismatched = false;
                fetch_into(store.as_ref(), cache, &a.hash, |found| {
                    mismatched = true;
                    anyhow::anyhow!(
                        "vault `{}` returned bytes that are not {} for {}.\n  \
                         received {found}\n  Nothing was cached.",
                        v.name,
                        a.hash,
                        a.rel
                    )
                })
                .map_err(|e| match mismatched {
                    true => e,
                    false => {
                        e.context(format!("fetching {} from `{}` ({})", a.hash, v.name, a.rel))
                    }
                })?;
                log.push(PullStep::Fetched {
                    vault: v.name.to_string(),
                    a: a.clone(),
                });
            }
        }
        Ok(())
    })();
    PullOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

fn render_pull_step(step: &PullStep) {
    match step {
        PullStep::Aside(heading, line) => eprintln!("{heading}: {line}"),
        PullStep::Kept(line) => eprintln!("{KEPT_LOCAL}: {line}"),
        PullStep::Held(_) => {}
        PullStep::Absent { vault, a } => eprintln!("{} is not in `{vault}` ({})", a.hash, a.rel),
        PullStep::Fetched { vault, a } => {
            println!("fetched {} from `{vault}` ({})", a.hash, a.rel);
        }
    }
}

/// The lines after the walk, whether or not it finished: a blank line, then the counts.
fn pull_summary(plan: &PullPlan<'_>, outcome: &PullOutcome, only: Option<&str>) -> String {
    let total = plan.total;
    format!(
        "\n{total} artifact{} {}; {} fetched; {} already cached; {} unavailable\n",
        if total == 1 { "" } else { "s" },
        scope(only),
        outcome.fetched(),
        outcome.held(),
        outcome.unavailable()
    )
}

fn pull(at: Option<&Path>, only: Option<&str>) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    if vaults.is_empty() {
        bail!("this repository declares no vault — `yidam vault list` shows the shape.");
    }
    let cache = cache()?;
    let planned = plan(&root, &vaults, None, only)?;
    if planned.is_empty() {
        println!("Nothing to pull.");
        return Ok(());
    }
    let plan = plan_pull(&vaults, planned);
    let outcome = fetch_pull(&plan, &Stores, &cache, &mut render_pull_step);
    // Printed on the error path too, as the push prints its own (#1784): each artifact is
    // cached as it lands, so what was fetched before the failure is kept, and saying so is
    // what tells a second run apart from starting over.
    print!("{}", pull_summary(&plan, &outcome, only));
    let (fetched, total) = (outcome.fetched(), plan.total);
    match outcome.stopped {
        None => crate::report::verdict(outcome.unavailable() == 0),
        Some(e) => Err(e.context(format!(
            "vault pull stopped with {fetched} of {total} artifact{} fetched. The run is \
             resumable: `yidam vault pull` again fetches only what the cache still lacks.",
            if total == 1 { "" } else { "s" },
        ))),
    }
}

fn status(at: Option<&Path>, remote: bool, only: Option<&str>) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let cache = cache()?;
    let vaults = configured(&root)?;
    if remote && vaults.is_empty() {
        bail!("`--remote` needs a vault, and this repository declares none.");
    }
    let planned = plan(&root, &vaults, None, only)?;
    if planned.is_empty() {
        println!("{}", status_nothing(only));
        return Ok(());
    }
    let plan = plan_status(&vaults, planned);
    let outcome = ask_status(&plan, remote, &Stores, &cache, &mut render_status_step);
    // A failure to read the cache or to reach a store ends the command where it happened, with
    // the rows already asked about printed and no total under them.
    if let Some(e) = outcome.stopped {
        return Err(e);
    }
    print!("{}", status_summary(&plan, only));
    outcome.verdict()
}

// ── status: decide, then ask, then say (#1643) ───────────────────────────────
//
// The same three steps as a pull. A **plan** says which artifacts are asked about under which
// heading; it reads nothing but the configuration and what the corpus names. An **ask** is the
// only code in this path that reads the cache or, with `--remote`, opens a store, and it
// returns each answer as a value. **Rendering** prints each answer as it is given, one line
// each, and then the total.

/// What a `vault status` will ask about, settled before the cache is read or a store is opened.
struct StatusPlan<'a> {
    /// Every artifact the plan counted, routed or not: the total line.
    total: usize,
    /// One section per vault that has artifacts routed to it, in name order.
    vaults: Vec<VaultStatus<'a>>,
    /// The artifacts that reach no store, grouped under the heading that says why, in heading
    /// order. A `vault: none` one carries its digest, for the cache it is routed to.
    aside: Vec<(&'static str, Vec<AsideLine>)>,
}

/// One line kept aside, and the digest the cache is asked about when it is kept local.
type AsideLine = (String, Option<ContentHash>);

/// One vault's share of a `vault status`.
struct VaultStatus<'a> {
    name: &'a str,
    cfg: &'a vault::VaultConfig,
    /// The store and who reads it, as `push` heads the same store.
    heading: String,
    /// What the corpus routes to this vault, in catalog order.
    artifacts: Vec<vault::Named>,
}

/// Group a plan by the vault each artifact is routed to, and the rest by why it is not.
fn plan_status<'a>(vaults: &'a Vaults, planned: Vec<Routed>) -> StatusPlan<'a> {
    let total = planned.len();
    let (mut by_vault, aside) = group(planned);
    // `vaults.iter()` is in name order, as `by_vault` is, and every key of `by_vault` is a
    // name `vaults.route` returned, so walking the declared vaults visits every section.
    let mut sections = Vec::new();
    for (name, cfg) in vaults.iter() {
        let Some(artifacts) = by_vault.remove(name) else {
            continue;
        };
        sections.push(VaultStatus {
            name,
            cfg,
            heading: heading(name, cfg),
            artifacts,
        });
    }
    let mut by_heading: BTreeMap<&'static str, Vec<AsideLine>> = BTreeMap::new();
    for (heading, line, kept) in aside {
        by_heading.entry(heading).or_default().push((line, kept));
    }
    StatusPlan {
        total,
        vaults: sections,
        aside: by_heading.into_iter().collect(),
    }
}

/// What this machine's cache holds under one digest, re-hashed rather than trusted: the local
/// answer is the one that can be wrong in a way nothing else would notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Here {
    Cached,
    Absent,
    Corrupt,
}

impl Here {
    fn ask(cache: &Cache, hash: &ContentHash) -> Result<Self> {
        Ok(match cache.verify(hash)? {
            Verdict::Intact => Self::Cached,
            Verdict::Absent => Self::Absent,
            Verdict::Corrupt { .. } => Self::Corrupt,
        })
    }

    fn word(self) -> &'static str {
        match self {
            Self::Cached => "cached",
            Self::Absent => "-",
            Self::Corrupt => "CORRUPT",
        }
    }
}

/// What a vault's store said about one digest: nothing, without `--remote`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum There {
    Unasked,
    Stored,
    Absent,
}

/// One answer a `vault status` was given, in the order it was given: one line each.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StatusStep {
    /// A vault's section begins: the store and who reads it. Taken before its store is opened.
    Heading(String),
    /// One artifact routed to that vault: what the cache holds, and what the store said.
    Row {
        here: Here,
        there: There,
        a: vault::Named,
    },
    /// The end of a section, a vault's or an aside heading's.
    Closed,
    /// The heading over a group of artifacts that reach no store.
    Aside(&'static str),
    /// Kept local (`vault: none`): its only copy is the cache, so the cache is asked (#1822).
    Kept { here: Here, line: String },
    /// No route at all, so there is nothing to ask.
    Unrouted(String),
}

/// What a `vault status` was told.
#[derive(Debug, Default)]
struct StatusOutcome {
    steps: Vec<StatusStep>,
    /// The error that ended the asking early, if one did.
    stopped: Option<anyhow::Error>,
}

impl StatusOutcome {
    /// How many cached artifacts are not the bytes the corpus records, routed or kept local.
    fn corrupt(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    StatusStep::Row {
                        here: Here::Corrupt,
                        ..
                    } | StatusStep::Kept {
                        here: Here::Corrupt,
                        ..
                    }
                )
            })
            .count()
    }

    /// An error naming how many cached artifacts do not match their digest.
    fn verdict(&self) -> Result<()> {
        let mismatched = self.corrupt();
        if mismatched > 0 {
            bail!(
                "{mismatched} cached {} the digest the corpus records.",
                if mismatched == 1 {
                    "artifact does not match"
                } else {
                    "artifacts do not match"
                }
            );
        }
        Ok(())
    }
}

/// Ask the cache about every artifact the plan names and, with `remote`, each vault's store
/// about the artifacts routed to it.
///
/// A store is opened after its heading is said and before any of its rows, and each row asks
/// the cache and then the store. A failure ends the asking where it happened: the answers
/// already given come back with the error, and nothing after it is asked.
fn ask_status(
    plan: &StatusPlan<'_>,
    remote: bool,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&StatusStep),
) -> StatusOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for v in &plan.vaults {
            log.push(StatusStep::Heading(v.heading.clone()));
            let store = match remote {
                true => Some(transport.open(v.name, v.cfg)?),
                false => None,
            };
            for a in &v.artifacts {
                let here = Here::ask(cache, &a.hash)?;
                let there = match &store {
                    None => There::Unasked,
                    Some(s) => match s.has(&a.hash)? {
                        true => There::Stored,
                        false => There::Absent,
                    },
                };
                log.push(StatusStep::Row {
                    here,
                    there,
                    a: a.clone(),
                });
            }
            log.push(StatusStep::Closed);
        }
        for (heading, lines) in &plan.aside {
            log.push(StatusStep::Aside(heading));
            for (line, kept) in lines {
                log.push(match kept {
                    Some(h) => StatusStep::Kept {
                        here: Here::ask(cache, h)?,
                        line: line.clone(),
                    },
                    None => StatusStep::Unrouted(line.clone()),
                });
            }
            log.push(StatusStep::Closed);
        }
        Ok(())
    })();
    StatusOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// The one line a step says on stdout, without its newline.
fn status_step_text(step: &StatusStep) -> String {
    match step {
        StatusStep::Heading(heading) => heading.clone(),
        StatusStep::Row { here, there, a } => {
            let there = match there {
                There::Unasked => "",
                There::Stored => "  stored",
                There::Absent => "  absent",
            };
            format!("  {:<8}{there:<10}  {}  {}", here.word(), a.hash, a.rel)
        }
        StatusStep::Closed => String::new(),
        StatusStep::Aside(heading) => heading.to_string(),
        StatusStep::Kept { here, line } => format!("  {:<8}  {line}", here.word()),
        StatusStep::Unrouted(line) => format!("  {line}"),
    }
}

fn render_status_step(step: &StatusStep) {
    println!("{}", status_step_text(step));
}

/// The line for a plan with nothing in it, without its newline. A narrowed plan is empty when
/// nothing routes to that vault, which says nothing about whether the corpus names any
/// artifact at all (#1823).
fn status_nothing(only: Option<&str>) -> String {
    match only {
        Some(_) => format!("No artifact the corpus names is {}.", scope(only)),
        None => "The corpus names no artifacts.".to_string(),
    }
}

/// The line after every answer: how many artifacts were asked about.
fn status_summary(plan: &StatusPlan<'_>, only: Option<&str>) -> String {
    let total = plan.total;
    format!(
        "{total} artifact{} {}\n",
        if total == 1 { "" } else { "s" },
        scope(only)
    )
}

/// The cache this machine uses.
fn cache() -> Result<Cache> {
    Cache::resolve(|k| std::env::var(k).ok())
}

/// The vaults this repository declares, checked for coherence.
///
/// Empty is the common case and is not an error: it is every corpus until somebody configures
/// a store.
fn configured(root: &Path) -> Result<Vaults> {
    let config = load_yidam_config(root)?;
    vault::resolve(&config.vault)
}

fn list(at: Option<&Path>) -> Result<()> {
    let cache = cache()?;
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    if vaults.is_empty() {
        print!("{}", list_unconfigured(cache.root()));
        return Ok(());
    }

    // What actually routes where, rather than what each vault claims. The two differ wherever
    // a record names a vault itself, and the claim alone would not show that.
    let routed = plan(&root, &vaults, None, None).unwrap_or_default();
    let plan = plan_list(&vaults, &routed);
    open_list(&plan, &Stores, &mut render_list_step);
    println!("{}", list_cache_line(cache.root()));
    Ok(())
}

// ── list: decide, then open, then say (#1643) ────────────────────────────────
//
// The same three steps as a status. A **plan** says which vaults are listed and how many
// artifacts the corpus routes to each; it reads nothing but the configuration and what the
// corpus names. An **open** is the only code in this path that opens a store, and it says
// whether each one opened as a value, handed on as each vault is done. **Rendering** prints
// each vault's block as it is handed on, and then the cache.

/// What a `vault list` lists, settled before any store is opened.
struct ListPlan<'a> {
    /// Every declared vault, in name order.
    vaults: Vec<VaultList<'a>>,
}

/// One declared vault, and what the corpus routes to it.
struct VaultList<'a> {
    name: &'a str,
    cfg: &'a vault::VaultConfig,
    /// How many artifacts the corpus routes here, by record or by kind.
    routed: usize,
}

/// Count what routes to each declared vault. Reads nothing; opens nothing.
fn plan_list<'a>(vaults: &'a Vaults, routed: &[Routed]) -> ListPlan<'a> {
    ListPlan {
        vaults: vaults
            .iter()
            .map(|(name, cfg)| VaultList {
                name,
                cfg,
                routed: routed
                    .iter()
                    .filter(|r| matches!(&r.dest, Dest::Vault(v) if v == name))
                    .count(),
            })
            .collect(),
    }
}

/// Whether a vault's store could be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Opened {
    Ready,
    /// It could not, and the error, whole, in its own words.
    Unusable(String),
}

/// One vault a `vault list` has opened: what it declares, what routes to it, and whether its
/// store opened.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListStep {
    name: String,
    url: String,
    audience: String,
    holds: String,
    routed: usize,
    store: Opened,
}

/// Open each vault's store in name order and hand on what each declares and whether it opened.
///
/// Whether the store can actually be opened is worth knowing here, because the alternative is
/// learning it from the first `get` that needed it. A store that cannot be opened is reported,
/// not fatal: the vaults after it are still opened.
fn open_list(
    plan: &ListPlan<'_>,
    transport: &dyn Transport,
    emit: &mut dyn FnMut(&ListStep),
) -> Vec<ListStep> {
    let mut log = Log::new(emit);
    for v in &plan.vaults {
        let store = match transport.open(v.name, v.cfg) {
            Ok(_) => Opened::Ready,
            Err(e) => Opened::Unusable(e.to_string()),
        };
        log.push(ListStep {
            name: v.name.to_string(),
            url: v.cfg.url.clone(),
            audience: v.cfg.audience().to_string(),
            holds: v.cfg.holds_display(),
            routed: v.routed,
            store,
        });
    }
    log.steps
}

/// The block a vault's step prints, every newline included: the name, what it declares, what
/// routes to it, whether its store opened, and a blank line under it.
///
/// The url is already on its own line, so the store line says only whether it worked — and
/// when it did not, says why, at the width the rest of the block uses.
fn list_step_text(step: &ListStep) -> String {
    let mut out = String::new();
    let n = step.routed;
    let _ = writeln!(out, "{}", step.name);
    let _ = writeln!(out, "  url       {}", step.url);
    let _ = writeln!(out, "  audience  {}", step.audience);
    let _ = writeln!(out, "  holds     {}", step.holds);
    let _ = writeln!(
        out,
        "  routed    {n} artifact{} the corpus names",
        if n == 1 { "" } else { "s" }
    );
    match &step.store {
        Opened::Ready => {
            let _ = writeln!(out, "  store     ready");
        }
        Opened::Unusable(why) => {
            let mut lines = why.lines();
            let _ = writeln!(
                out,
                "  store     unusable — {}",
                lines.next().unwrap_or_default()
            );
            for rest in lines {
                let _ = writeln!(out, "            {}", rest.trim());
            }
        }
    }
    let _ = writeln!(out);
    out
}

fn render_list_step(step: &ListStep) {
    print!("{}", list_step_text(step));
}

/// The line under every vault's block: where this machine's cache is, without its newline.
fn list_cache_line(cache: &Path) -> String {
    format!("  cache     {}", cache.display())
}

/// What `vault list` prints when no vault is declared, every newline included: where
/// artifacts are kept instead, and the shape of a declaration.
fn list_unconfigured(cache: &Path) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "No vault configured.");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "  Artifacts are kept in the local cache at {} and go nowhere else.",
        cache.display()
    );
    let _ = writeln!(
        out,
        "  Declare a store in `.yidam/config.toml` to keep them somewhere durable:"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    [vault.{}]", vault::DEFAULT_VAULT);
    let _ = writeln!(out, "    url      = \"file:///mnt/archive/yidam\"");
    let _ = writeln!(
        out,
        "    audience = \"Who can read this store, and why that is acceptable.\""
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "  A second vault declares `holds` — one of {} — and so does the first.",
        vault::ARTIFACT_KINDS.join(", ")
    );
    out
}

fn put(path: &Path) -> Result<()> {
    let plan = plan_put(path)?;
    let cache = cache()?;
    let outcome = store_put(&plan, &cache)?;
    render_put(&outcome);
    Ok(())
}

// ── put: decide, then store, then say (#1643) ────────────────────────────────
//
// The same three steps as a get, for one artifact. A **plan** says which file is taken in; it
// reads only whether the path is a file. A **store** is the only code in this path that hashes
// the file or writes the cache, and it says what it did as a value. **Rendering** prints that
// value: the line a person reads on stderr, and the digest alone on stdout.

/// What a `vault put` takes in, settled from its argument before the cache is resolved.
struct PutPlan<'a> {
    path: &'a Path,
}

/// Refuse a path that is not a file.
fn plan_put(path: &Path) -> Result<PutPlan<'_>> {
    if !path.is_file() {
        bail!("{} is not a file", path.display());
    }
    Ok(PutPlan { path })
}

/// What a `vault put` did.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PutOutcome {
    /// The file that was taken in, as the person named it.
    path: PathBuf,
    /// What its bytes hash to: the name the cache files them under.
    hash: ContentHash,
    /// The source file's size, read after the cache write; none when it could no longer be read.
    size: Option<u64>,
}

/// Hash the file and keep it in the cache. The size is read after the write, so a source that
/// vanished meanwhile says "unknown size".
fn store_put(plan: &PutPlan<'_>, cache: &Cache) -> Result<PutOutcome> {
    let hash = ContentHash::of_file(plan.path)
        .with_context(|| format!("hashing {}", plan.path.display()))?;
    cache.put_file(plan.path, &hash)?;
    let size = std::fs::metadata(plan.path).ok().map(|m| m.len());
    Ok(PutOutcome {
        path: plan.path.to_path_buf(),
        hash,
        size,
    })
}

/// The line a person reads, without its newline.
fn put_stderr_text(outcome: &PutOutcome) -> String {
    let size = outcome
        .size
        .map_or_else(|| "unknown size".to_string(), human_size);
    format!("cached {} ({size})", outcome.path.display())
}

/// The digest alone, without its newline, so `yidam vault put x | …` is usable.
fn put_stdout_text(outcome: &PutOutcome) -> String {
    outcome.hash.to_string()
}

/// Print the outcome: everything a person wants to read to stderr, the digest alone to stdout.
fn render_put(outcome: &PutOutcome) {
    eprintln!("{}", put_stderr_text(outcome));
    println!("{}", put_stdout_text(outcome));
}

/// Fetch one artifact by content address.
fn get(at: Option<&Path>, sha256: &str, out: Option<&Path>) -> Result<()> {
    let plan = plan_get(sha256, out)?;
    let cache = cache()?;
    fetch_get(
        &plan,
        || read_get_route(at, &plan.hash),
        &Stores,
        &cache,
        &mut render_get_step,
    )
}

// ── get: decide, then fetch, then say (#1643) ────────────────────────────────
//
// The same three steps as a pull, with the cache asked between the two halves of the plan. A
// **plan** says what is asked for and where a copy is written; it reads nothing. A **route**
// says which vaults are asked for what the cache lacks, in what order, or why none may be; it
// reads nothing but the configuration and what the corpus names, and it is read only when the
// cache lacks the artifact, because one the cache holds needs no repository. A **fetch** is the
// only code in this path that reads or writes the cache, opens a store, or writes `--out`, and
// it says what it did as a value for each step, handed on as the step is taken, and returns
// the error that stopped it, if one did. **Rendering** prints each step as it is handed on.

/// What a `vault get` asks for, settled from its arguments before anything is read.
struct GetPlan<'a> {
    hash: ContentHash,
    /// Where a copy is written as well, under a name a person can use. Without it, the cache's
    /// own copy is the one named.
    out: Option<&'a Path>,
}

/// Refuse a digest that does not parse, before the cache is resolved.
fn plan_get<'a>(sha256: &str, out: Option<&'a Path>) -> Result<GetPlan<'a>> {
    Ok(GetPlan {
        hash: ContentHash::parse(sha256)?,
        out,
    })
}

/// The vaults an artifact the cache lacks is asked for, in the order they are asked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GetRoute {
    asked: Vec<(String, vault::VaultConfig)>,
}

/// Which vaults are asked for `hash`, or why none may be.
///
/// **The record is the authority on where it lives.** If the corpus names this digest, its
/// route decides which vault is asked, and no other vault is contacted — asking `sources` for
/// a digest routed to `default` would resolve credentials for a store that was never meant to
/// have these bytes.
///
/// A digest the corpus does not name has no route, and then every declared vault is asked in
/// name order. That is the honest reading of a bare digest — *fetch this from wherever this
/// repository can reach* — and it is safe because asking is a `HEAD`: nothing is uploaded, and
/// a vault that cannot be opened is reported rather than fatal, so one unreachable store does
/// not hide an artifact sitting in another.
fn route_get(
    hash: &ContentHash,
    vaults: &Vaults,
    named: Option<&vault::Named>,
) -> Result<GetRoute> {
    if vaults.is_empty() {
        bail!(
            "{hash} is not in the local cache, and this repository declares no vault to \
             fetch it from.\n  \
             Declare one in `.yidam/config.toml` — `yidam vault list` shows the shape."
        );
    }
    let asked = match named {
        Some(a) => match vaults.route(&a.kind, a.vault.as_deref()) {
            Route::To(name, cfg) => vec![(name.to_string(), cfg.clone())],
            Route::Local => bail!(
                "{hash} is recorded as `vault: none` by {} — the local cache and nowhere \
                 else — and it is not cached here.\n  \
                 Nothing will fetch it. Whoever has these bytes has to hand them over.",
                a.rel
            ),
            Route::Unroutable(why) => bail!("{hash} has no route: {why}"),
        },
        None => vaults
            .iter()
            .map(|(name, cfg)| (name.to_string(), cfg.clone()))
            .collect(),
    };
    Ok(GetRoute { asked })
}

/// Read what routes an artifact the cache lacks: the repository, the vaults it declares, and
/// the record that names the digest, if one does.
fn read_get_route(at: Option<&Path>, hash: &ContentHash) -> Result<GetRoute> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    // With no vault declared the route is refused, and the catalog is not read to say so.
    let named = match vaults.is_empty() {
        true => None,
        false => vault::named_artifacts(&root)
            .into_iter()
            .find(|a| a.hash == *hash),
    };
    route_get(hash, &vaults, named.as_ref())
}

/// One thing a `vault get` fetch did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum GetStep {
    /// Already in this machine's cache, so no repository is read and no store is asked.
    Held,
    /// A vault that was asked and did not hand the artifact over, and why, in the words the
    /// refusal uses when no vault does.
    Passed(String),
    /// Not in the cache, so fetched from this vault, verified, and filed in it.
    Fetched { hash: ContentHash, vault: String },
    /// Where the artifact can be read: the cache's own copy, or the `--out` copy made from it.
    At(PathBuf),
}

/// Fetch what the plan asks for into the cache unless it is there already, then name where it
/// can be read, writing the `--out` copy first if the plan asks for one.
///
/// `route` is called only when the cache lacks the artifact. Each vault it names is opened and
/// asked in turn until one holds the artifact; one that cannot be opened or asked is passed
/// over, not fatal. Each step is emitted as it is taken, and a failure ends the fetch where it
/// happened: the steps before it have been emitted, and its error is what this returns.
fn fetch_get(
    plan: &GetPlan<'_>,
    route: impl FnOnce() -> Result<GetRoute>,
    transport: &dyn Transport,
    cache: &Cache,
    emit: &mut dyn FnMut(&GetStep),
) -> Result<()> {
    let mut log = Log::new(emit);
    let hash = &plan.hash;
    if cache.contains(hash) {
        log.push(GetStep::Held);
    } else {
        let route = route()?;
        let mut found = None;
        for (name, cfg) in &route.asked {
            let store = match transport.open(name, cfg) {
                Ok(s) => s,
                Err(e) => {
                    log.push(GetStep::Passed(format!(
                        "`{name}` could not be opened: {}",
                        first_line(&e)
                    )));
                    continue;
                }
            };
            match store.has(hash) {
                Ok(true) => {
                    found = Some((name, store));
                    break;
                }
                Ok(false) => log.push(GetStep::Passed(format!(
                    "`{name}` ({}) does not hold it",
                    store.describe()
                ))),
                Err(e) => log.push(GetStep::Passed(format!(
                    "`{name}` could not be asked: {}",
                    first_line(&e)
                ))),
            }
        }
        let Some((name, store)) = found else {
            let tried: Vec<&str> = log
                .steps
                .iter()
                .filter_map(|s| match s {
                    GetStep::Passed(why) => Some(why.as_str()),
                    _ => None,
                })
                .collect();
            bail!(
                "{hash} is in neither the local cache nor any vault that was asked.\n  {}",
                tried.join("\n  ")
            );
        };

        // Into the cache through the cache's own atomic write, then verified before it is
        // allowed to count as present. A store that hands back the wrong bytes under a name
        // is exactly what content addressing exists to catch, and catching it after the fact
        // would mean a corrupt artifact had already been readable.
        fetch_into(store.as_ref(), cache, hash, |got| {
            anyhow::anyhow!(
                "vault `{name}` returned bytes that are not {hash}.\n  \
                 asked for {hash}\n  \
                 received {got}\n  \
                 Nothing was cached. The store's copy is wrong, or something rewrote it."
            )
        })?;
        log.push(GetStep::Fetched {
            hash: hash.clone(),
            vault: name.clone(),
        });
    }

    let at = cache.path_of(hash);
    let readable = match plan.out {
        Some(dest) => {
            if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            std::fs::copy(&at, dest).with_context(|| format!("writing {}", dest.display()))?;
            dest.to_path_buf()
        }
        None => at,
    };
    log.push(GetStep::At(readable));
    Ok(())
}

/// The line a step says the moment it is taken, without its newline: the fetched line, the
/// path, and nothing for the others.
fn get_step_text(step: &GetStep) -> Option<String> {
    match step {
        GetStep::Fetched { hash, vault } => Some(format!("fetched {hash} from `{vault}`")),
        GetStep::At(path) => Some(path.display().to_string()),
        GetStep::Held | GetStep::Passed(_) => None,
    }
}

/// Print a step: the path on stdout, so `yidam vault get $h` can be read by a script, and the
/// fetched line on stderr.
fn render_get_step(step: &GetStep) {
    let Some(text) = get_step_text(step) else {
        return;
    };
    match step {
        GetStep::At(_) => println!("{text}"),
        GetStep::Fetched { .. } | GetStep::Held | GetStep::Passed(_) => eprintln!("{text}"),
    }
}

/// The first line of an error, for a message that has its own structure.
fn first_line(e: &anyhow::Error) -> String {
    e.to_string().lines().next().unwrap_or_default().to_string()
}

fn path_of(sha256: &str) -> Result<()> {
    let plan = plan_path(sha256)?;
    let cache = cache()?;
    let outcome = locate_path(&plan, &cache);
    render_path(&outcome);
    path_verdict(&outcome)
}

// ── path: decide, then ask, then say (#1643) ─────────────────────────────────
//
// The same three steps as a get that never fetches. A **plan** says which artifact is asked
// for; it reads nothing. A **locate** is the only code in this path that asks the cache, and
// it says whether the cache holds the artifact, and where, as a value. **Rendering** prints the
// path when it is held; when it is not, the verdict is the error.

/// What a `vault path` asks for, settled from its argument before the cache is resolved.
struct PathPlan {
    hash: ContentHash,
}

/// Refuse a digest that does not parse.
fn plan_path(sha256: &str) -> Result<PathPlan> {
    Ok(PathPlan {
        hash: ContentHash::parse(sha256)?,
    })
}

/// What the cache said.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PathOutcome {
    /// The cache holds it: the cache's own path for the artifact.
    Held { at: PathBuf },
    /// It does not: the digest and the cache that was asked.
    Absent { hash: ContentHash, root: PathBuf },
}

/// Ask the cache whether it holds the artifact.
fn locate_path(plan: &PathPlan, cache: &Cache) -> PathOutcome {
    if cache.contains(&plan.hash) {
        PathOutcome::Held {
            at: cache.path_of(&plan.hash),
        }
    } else {
        PathOutcome::Absent {
            hash: plan.hash.clone(),
            root: cache.root().to_path_buf(),
        }
    }
}

/// The line `path` prints on stdout, without its newline: the cached file's path, and nothing
/// when the cache lacks it.
fn path_stdout_text(outcome: &PathOutcome) -> Option<String> {
    match outcome {
        PathOutcome::Held { at } => Some(at.display().to_string()),
        PathOutcome::Absent { .. } => None,
    }
}

/// Print the path on stdout, so `yidam vault path $h` can be read by a script.
fn render_path(outcome: &PathOutcome) {
    if let Some(text) = path_stdout_text(outcome) {
        println!("{text}");
    }
}

/// The run's verdict: success when held, else an error rather than an empty line, so
/// `yidam vault path $h || fetch` works.
fn path_verdict(outcome: &PathOutcome) -> Result<()> {
    match outcome {
        PathOutcome::Held { .. } => Ok(()),
        PathOutcome::Absent { hash, root } => {
            bail!("{hash} is not in the local cache at {}", root.display())
        }
    }
}

fn verify() -> Result<()> {
    let cache = cache()?;
    let plan = plan_verify(&cache)?;
    if plan.entries.is_empty() && plan.misplaced.is_empty() {
        println!("{}", verify_nothing(&cache));
        return Ok(());
    }
    let outcome = check_verify(&plan, &mut render_verify_step);
    // A cache that cannot be read ends the command where it happened, with the warnings
    // already said and no count under them.
    if let Some(e) = outcome.stopped {
        return Err(e);
    }
    print!("{}", verify_summary(&plan, &outcome));
    outcome.verdict()
}

// ── verify: list, then re-hash, then say (#1643) ─────────────────────────────
//
// The same three steps as a gc. A **plan** lists the cache; it hashes nothing. A **check** is
// the only code in this path that reads an artifact's bytes, and it says what it found for
// each as a value, handed on as each is re-hashed, and returns the error that stopped it, if
// one did. **Rendering** prints a warning for each artifact that went missing as the check
// meets it, then the count, then each artifact that is not what its name claims.

/// What a `vault verify` re-hashes, settled before any artifact is read.
struct VerifyPlan<'a> {
    cache: &'a Cache,
    /// Every artifact the cache holds, in the cache's own order.
    entries: Vec<ContentHash>,
    /// Every file named for a digest but filed under another shard (#1898): not an artifact,
    /// so neither counted nor hashed, and named in a line of its own.
    misplaced: Vec<PathBuf>,
}

/// List the cache. Reads no artifact's bytes.
fn plan_verify(cache: &Cache) -> Result<VerifyPlan<'_>> {
    Ok(VerifyPlan {
        cache,
        entries: cache.entries()?,
        misplaced: cache.misplaced()?,
    })
}

/// What one cached artifact turned out to be, in the order the check met it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum VerifyStep {
    /// Its bytes hash to the name it is filed under.
    Intact(ContentHash),
    /// They do not: the name it is filed under, and what its bytes hash to.
    Corrupt {
        expected: ContentHash,
        found: ContentHash,
    },
    /// Listed a moment ago and gone now. Rare, and not a corpus problem — reported as what it
    /// is rather than folded into corruption, which means something much worse.
    Vanished(ContentHash),
}

/// What a `vault verify` found.
#[derive(Debug, Default)]
struct VerifyOutcome {
    steps: Vec<VerifyStep>,
    /// The error that ended the check early, if one did.
    stopped: Option<anyhow::Error>,
}

impl VerifyOutcome {
    /// Each artifact that is not what its name claims, with what its bytes hash to.
    fn corrupt(&self) -> Vec<(&ContentHash, &ContentHash)> {
        self.steps
            .iter()
            .filter_map(|s| match s {
                VerifyStep::Corrupt { expected, found } => Some((expected, found)),
                _ => None,
            })
            .collect()
    }

    /// An error naming how many cached artifacts do not match their name.
    fn verdict(&self) -> Result<()> {
        let corrupt = self.corrupt().len();
        if corrupt > 0 {
            bail!("{}", corrupt_verdict(corrupt));
        }
        Ok(())
    }
}

/// Re-hash every artifact the plan lists, in order. A failure to read one ends the check where
/// it happened: what was found before it comes back with the error, and nothing after it is
/// read.
fn check_verify(plan: &VerifyPlan<'_>, emit: &mut dyn FnMut(&VerifyStep)) -> VerifyOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for hash in &plan.entries {
            log.push(match plan.cache.verify(hash)? {
                Verdict::Intact => VerifyStep::Intact(hash.clone()),
                Verdict::Corrupt { found } => VerifyStep::Corrupt {
                    expected: hash.clone(),
                    found,
                },
                Verdict::Absent => VerifyStep::Vanished(hash.clone()),
            });
        }
        Ok(())
    })();
    VerifyOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// The line a step says on stderr the moment it is found, without its newline: the warning
/// for an artifact that went missing, and nothing for the others.
fn verify_step_text(step: &VerifyStep) -> Option<String> {
    match step {
        VerifyStep::Vanished(hash) => {
            Some(format!("warning: {hash} disappeared while being verified"))
        }
        VerifyStep::Intact(_) | VerifyStep::Corrupt { .. } => None,
    }
}

fn render_verify_step(step: &VerifyStep) {
    if let Some(text) = verify_step_text(step) {
        eprintln!("{text}");
    }
}

/// The line for a cache that holds nothing, without its newline.
fn verify_nothing(cache: &Cache) -> String {
    format!("Nothing cached at {}.", cache.root().display())
}

/// The lines after the check, every newline included: how many artifacts the cache holds, and
/// either that all are intact or each one that is not, with what its bytes hash to; then each
/// misplaced file, whether or not the artifacts are intact (#1898).
fn verify_summary(plan: &VerifyPlan<'_>, outcome: &VerifyOutcome) -> String {
    let mut out = String::new();
    let n = plan.entries.len();
    let _ = writeln!(
        out,
        "{n} artifact{} at {}",
        if n == 1 { "" } else { "s" },
        plan.cache.root().display()
    );
    let corrupt = outcome.corrupt();
    if corrupt.is_empty() {
        // Over no artifacts there is nothing to call intact.
        if n > 0 {
            let _ = writeln!(out, "All intact.");
        }
    } else {
        let _ = writeln!(out);
        for (expected, found) in corrupt {
            let _ = writeln!(out, "corrupt  {expected}");
            let _ = writeln!(out, "         hashes to {found}");
        }
    }
    if !plan.misplaced.is_empty() {
        let _ = writeln!(out);
        for path in &plan.misplaced {
            let _ = writeln!(out, "{}", misplaced_line(plan.cache, path));
        }
    }
    out
}

/// The line for a file named for a digest but filed under another shard, naming it relative to
/// the cache, without its newline.
fn misplaced_line(cache: &Cache, path: &Path) -> String {
    let rel = path.strip_prefix(cache.root()).unwrap_or(path);
    format!(
        "misplaced  {}: not filed under its own shard, so not counted as an artifact",
        rel.display()
    )
}

/// The sentence `verify` ends a failing run with, agreeing with how many artifacts are corrupt.
fn corrupt_verdict(corrupt: usize) -> String {
    if corrupt == 1 {
        "1 cached artifact does not match the name it is filed under. Delete it and fetch \
         again; the digest in the corpus is what is authoritative."
            .to_string()
    } else {
        format!(
            "{corrupt} cached artifacts do not match the name they are filed under. Delete them \
             and fetch again; the digest in the corpus is what is authoritative."
        )
    }
}

// ── the report ───────────────────────────────────────────────────────────────

/// The `<!-- REGEN: yidam vault-status -->` block: where this corpus keeps its bytes.
///
/// **A function of committed files and nothing else.** This block is itself committed and
/// `yidam regen --check` runs in CI, so anything machine-local in it would be drift on every
/// other machine — the cache path, how many artifacts happen to be cached here, whether a
/// store answered. Those are `yidam vault status`'s business, which is a command a person runs
/// and reads, not a file anybody commits.
///
/// So this reports the *arrangement*: which stores are declared, who each says can read it,
/// what each holds, how much of the catalog routes to it, and what `.yidam/index.lock`
/// records. All of that is the same in every clone, which is the only way a generated block
/// can be checked.
///
/// # `direct` — and the one character between this and a read-only command (#831)
///
/// `yidam vault-status` writes a tracked file; `yidam vault status` — no hyphen — reads.
/// A person reaching for "is my vault set up?" wants the second and types the first, and
/// what this printed first was a status report that looked like the whole point of the
/// command, with `updated README.md` underneath it *after* the write.
///
/// So a direct invocation says what it is about to do before doing it. `yidam regen` passes
/// `false`: there the write is the entire premise of the command the person ran, and a line
/// per generator saying so is noise in front of the thirteen it already announces.
pub fn vault_status(root: Option<&std::path::Path>, direct: bool) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    if direct {
        // stderr, not stdout: the block itself goes to stdout, and a notice mixed into it
        // would end up in anything piping this command's output.
        eprintln!(
            "`vault-status` writes the REGEN block in README.md. `yidam vault status` is \
             the read-only report; `yidam regen` refreshes every block at once."
        );
    }
    let content = render_vault_status(&root)?;
    crate::regen::emit(&content);
    crate::regen::update_file_regen(&root.join("README.md"), "yidam vault-status", &content)
}

fn render_vault_status(root: &Path) -> Result<String> {
    let config = load_yidam_config(root).unwrap_or_default();
    // Read leniently. A malformed vault section is reported by `doctor` and by `vault list`;
    // taking the README block down over it would replace a specific diagnosis with a missing
    // section.
    let vaults = vault::resolve(&config.vault).unwrap_or_default();
    let named = vault::named_artifacts(root);
    let lock = vault::load_lock(root)?;

    if vaults.is_empty() {
        return Ok(match named.len() {
            0 => "_No vault configured. Artifacts are kept in the local cache and go nowhere \
                  else._"
                .to_string(),
            n => format!(
                "_No vault configured, and {n} artifact{} recorded — the bytes live only in \
                 whichever caches happen to hold them. `yidam vault list` shows the shape._",
                if n == 1 { "" } else { "s" }
            ),
        });
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} vault{} · {} artifact{} named by the catalog",
        vaults.len(),
        if vaults.len() == 1 { "" } else { "s" },
        named.len(),
        if named.len() == 1 { "" } else { "s" }
    );

    for (name, cfg) in vaults.iter() {
        let routed = named
            .iter()
            .filter(|a| matches!(vaults.route(&a.kind, a.vault.as_deref()), Route::To(n, _) if n == name))
            .count();
        let _ = write!(out, "\n`{name}` — {}\n", cfg.audience());
        let _ = writeln!(
            out,
            "- holds {} · {routed} catalog artifact{} routed here",
            cfg.holds_display(),
            if routed == 1 { "" } else { "s" }
        );
        for d in vault::Derived::ALL {
            if let Some(e) = lock.get(d).filter(|e| e.vault == name) {
                let _ = writeln!(
                    out,
                    "- {} `{}` ({})",
                    d.kind(),
                    &e.sha256[..12.min(e.sha256.len())],
                    human_size(e.bytes)
                );
            }
        }
    }

    let local = named
        .iter()
        .filter(|a| matches!(vaults.route(&a.kind, a.vault.as_deref()), Route::Local))
        .count();
    if local > 0 {
        let _ = write!(
            out,
            "\n{local} artifact{} recorded `vault: none` — the local cache and nowhere else.\n",
            if local == 1 { "" } else { "s" }
        );
    }
    Ok(out.trim_end().to_string())
}

// ── reclaiming, and putting artifacts where a person can open them ───────────

/// Every digest a committed file names.
///
/// **This is the whole live set, and it is exactly computable** — which is the property the
/// design bought by keeping every pointer into a vault in git. Two sources: the catalog's
/// records, and `.yidam/index.lock`.
fn live_set(root: &Path) -> Result<std::collections::BTreeSet<ContentHash>> {
    let mut live: std::collections::BTreeSet<ContentHash> = vault::named_artifacts(root)
        .into_iter()
        .map(|a| a.hash)
        .collect();
    let lock = vault::load_lock(root)?;
    for d in vault::Derived::ALL {
        if let Some(e) = lock.get(d) {
            if let Ok(h) = ContentHash::parse(&e.sha256) {
                live.insert(h);
            }
        }
    }
    Ok(live)
}

/// **The cache is machine-wide, and this command cannot see the other repositories using it.**
///
/// `Cache` is deliberately not partitioned by repository or by vault — two corpora citing the
/// same paper store it once, which is most of why it exists. The consequence is that "no
/// committed file names this" is answerable only about *this* working tree, and a blob this
/// repository has never heard of may be the one another one is relying on.
///
/// Usually that costs a re-fetch and nothing more, because a vault holds a copy. The exception
/// is the artifact routed `vault: none` — the local cache and nowhere else, by decision — for
/// which the cache *is* the only copy. This command cannot distinguish one of those belonging
/// to another repository from an orphan, so it does not try: it reports, states the hazard, and
/// deletes only when told to.
///
/// **It also sweeps the temporaries an interrupted write left (#1658)** — a `.part` or a
/// `.packing` file whose process has exited. Each is named for the process writing it, so a
/// file whose process is still running is a write in progress, and is reported but never
/// removed. The question is asked again just before each removal.
///
/// **And the `.part` files an interrupted `put` left in a `file://` store (#1704).** A pid
/// says nothing there, because two machines can share the directory, so age decides: one
/// older than [`STORE_TEMPORARY_EXPIRES`] is an interrupted write, and a younger one may be a
/// put in progress and is left. A store of any other scheme is never opened.
fn gc(at: Option<&Path>, yes: bool) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let stores = store_dirs(&load_yidam_config(&root)?.vault);
    let cache = cache()?;
    let plan = plan_gc(&cache, &live_set(&root)?, &stores, &Disk)?;
    print!("{}", gc_listing(&plan, yes));
    let outcome = reclaim(&plan, yes, &Disk, &mut render_gc_step);
    if let Some(outcome) = &outcome {
        print!("{}", gc_summary(&plan, outcome));
    }
    gc_verdict(
        outcome.as_ref().map_or(0, GcOutcome::failed),
        plan.unreadable(),
    )
}

// ── gc: decide, then remove, then say (#1643) ────────────────────────────────
//
// The same three steps as a push. A **plan** lists the cache and names everything it would
// remove and everything it keeps, and why; it asks after processes and removes nothing. A
// **sweep** is the only code in this path that removes a file, and a run without `--yes`
// never reaches it. **Rendering** prints the plan, then each failure as the sweep meets it,
// then the counts.

/// What `gc` asks of the machine. The seam a test replaces with one that records what it was
/// asked.
trait Sweeper {
    /// Whether the process a temporary is named for is still running.
    fn still_writing(&self, l: &vault::Leftover) -> bool;
    /// Remove one file from the cache or a store.
    fn remove(&self, path: &Path) -> std::io::Result<()>;
    /// The time a store temporary's age is measured to.
    fn now(&self) -> std::time::SystemTime;
    /// When a file in a store was last written.
    fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime>;
}

/// This machine's processes and its disk.
struct Disk;

impl Sweeper for Disk {
    fn still_writing(&self, l: &vault::Leftover) -> bool {
        still_writing(l)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }

    fn now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }

    fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime> {
        std::fs::symlink_metadata(path)?.modified()
    }
}

/// How long a `.part` file sits in a store before `gc` takes it for an interrupted write
/// (#1704). A put copies one artifact; a day is longer than any copy, and a younger file may
/// be a put running now on another machine that shares the directory.
const STORE_TEMPORARY_EXPIRES: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Whether a store temporary last written at `modified` is older than
/// [`STORE_TEMPORARY_EXPIRES`] at `now`. Exactly that old, written in the future, or of a time
/// that cannot be read, it is not: each is left.
fn expired(now: std::time::SystemTime, modified: &std::io::Result<std::time::SystemTime>) -> bool {
    modified.as_ref().is_ok_and(|m| {
        now.duration_since(*m)
            .is_ok_and(|age| age > STORE_TEMPORARY_EXPIRES)
    })
}

/// A directory one or more `file://` vaults name.
#[derive(Debug, PartialEq, Eq)]
struct StoreDir {
    /// `file://<dir>`, or the url itself when it names no directory.
    label: String,
    /// The vaults that name it, in order.
    vaults: Vec<String>,
    /// The directory, or why the url names none.
    root: std::result::Result<PathBuf, String>,
}

/// The directories the repository's `file://` vaults name, each once. A url of any other
/// scheme is skipped by its text: no store is opened and no client is built.
fn store_dirs(declared: &BTreeMap<String, vault::VaultConfig>) -> Vec<StoreDir> {
    let mut out: Vec<StoreDir> = Vec::new();
    let mut seen: BTreeMap<PathBuf, usize> = BTreeMap::new();
    for (name, cfg) in declared {
        let Some(root) = vault::file_store_root(&cfg.url) else {
            continue;
        };
        let root = match root {
            Ok(root) => root,
            Err(e) => {
                out.push(StoreDir {
                    label: cfg.url.trim().to_string(),
                    vaults: vec![name.clone()],
                    root: Err(format!("{e:#}")),
                });
                continue;
            }
        };
        // Two spellings of one directory are one store, read once.
        let key = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        if let Some(&i) = seen.get(&key) {
            out[i].vaults.push(name.clone());
            continue;
        }
        seen.insert(key, out.len());
        out.push(StoreDir {
            label: format!("file://{}", root.display()),
            vaults: vec![name.clone()],
            root: Ok(root),
        });
    }
    out
}

/// What a `gc` found in one store.
struct StorePlan {
    label: String,
    vaults: Vec<String>,
    root: PathBuf,
    /// Removed: temporaries older than [`STORE_TEMPORARY_EXPIRES`] — unless one is no longer
    /// by the time the sweep reaches it.
    expired: Vec<vault::Leftover>,
    /// Kept: not older, or of an age that cannot be read. Possibly a put in progress.
    recent: Vec<vault::Leftover>,
    /// Why the store could not be read, when it could not.
    unreadable: Option<String>,
}

impl StorePlan {
    fn is_clean(&self) -> bool {
        self.expired.is_empty() && self.recent.is_empty() && self.unreadable.is_none()
    }
}

/// Sort the temporaries in each store by age. Lists the stores; removes nothing.
fn plan_stores(stores: &[StoreDir], sweeper: &dyn Sweeper) -> Vec<StorePlan> {
    let now = sweeper.now();
    stores
        .iter()
        .map(|s| {
            let mut plan = StorePlan {
                label: s.label.clone(),
                vaults: s.vaults.clone(),
                root: s.root.clone().unwrap_or_default(),
                expired: Vec::new(),
                recent: Vec::new(),
                unreadable: None,
            };
            let listed = match &s.root {
                Ok(root) => vault::FileStore::new(root)
                    .temporaries()
                    .map_err(|e| format!("{e:#}")),
                Err(e) => Err(e.clone()),
            };
            match listed {
                Ok(temporaries) => {
                    (plan.expired, plan.recent) = temporaries
                        .into_iter()
                        .partition(|l| expired(now, &sweeper.modified(&l.path)));
                }
                Err(e) => plan.unreadable = Some(e),
            }
            plan
        })
        .collect()
}

/// What a `gc` would remove and what it keeps, settled before anything is removed.
struct GcPlan<'a> {
    cache: &'a Cache,
    /// How many digests this repository names, cached or not: the listing's second line. What
    /// the cache holds of them is kept, and is in neither list below.
    named: usize,
    /// Removed: what the cache holds that nothing here names, with its size.
    unreferenced: Vec<(ContentHash, u64)>,
    /// Removed: temporaries whose process has exited — unless one has started under that pid
    /// by the time the sweep reaches it.
    stale: Vec<vault::Leftover>,
    /// Kept because its process is running: a write in progress.
    writing: Vec<vault::Leftover>,
    /// Each `file://` store the repository declares, once.
    stores: Vec<StorePlan>,
}

impl GcPlan<'_> {
    /// Whether there is nothing for `--yes` to remove.
    fn removes_nothing(&self) -> bool {
        self.unreferenced.is_empty()
            && self.stale.is_empty()
            && self.stores.iter().all(|s| s.expired.is_empty())
    }

    /// How many stores could not be read.
    fn unreadable(&self) -> usize {
        self.stores
            .iter()
            .filter(|s| s.unreadable.is_some())
            .count()
    }
}

/// Sort what the cache holds against the live set, and every temporary by whether its process
/// is still running. Lists the cache; removes nothing.
fn plan_gc<'a>(
    cache: &'a Cache,
    live: &std::collections::BTreeSet<ContentHash>,
    stores: &[StoreDir],
    sweeper: &dyn Sweeper,
) -> Result<GcPlan<'a>> {
    let mut unreferenced = Vec::new();
    for hash in cache.entries()? {
        if live.contains(&hash) {
            continue;
        }
        let bytes = std::fs::metadata(cache.path_of(&hash))
            .map(|m| m.len())
            .unwrap_or(0);
        unreferenced.push((hash, bytes));
    }
    let (stale, writing): (Vec<vault::Leftover>, Vec<vault::Leftover>) = cache
        .leftovers()?
        .into_iter()
        .partition(|l| !sweeper.still_writing(l));
    Ok(GcPlan {
        cache,
        named: live.len(),
        unreferenced,
        stale,
        writing,
        stores: plan_stores(stores, sweeper),
    })
}

/// What a plan says before anything is removed: the cache, what it holds, and — without
/// `--yes` — that nothing was deleted and why the list wants reading first.
fn gc_listing(plan: &GcPlan<'_>, yes: bool) -> String {
    let mut out = String::new();
    let (unreferenced, stale, writing) = (&plan.unreferenced, &plan.stale, &plan.writing);
    let _ = writeln!(out, "{}", plan.cache.root().display());
    let _ = writeln!(
        out,
        "  {} artifact{} named by this repository",
        plan.named,
        if plan.named == 1 { "" } else { "s" }
    );
    if unreferenced.is_empty() {
        let _ = writeln!(out, "  nothing unreferenced.");
        if !stale.is_empty() {
            let _ = writeln!(out);
        }
    } else {
        let total: u64 = unreferenced.iter().map(|(_, b)| b).sum();
        let _ = writeln!(
            out,
            "  {} unreferenced, {}",
            unreferenced.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for (hash, bytes) in unreferenced {
            let _ = writeln!(out, "  {hash}  {}", human_size(*bytes));
        }
        if !stale.is_empty() || !writing.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !stale.is_empty() {
        let total: u64 = stale.iter().map(|l| l.bytes).sum();
        let _ = writeln!(
            out,
            "  {} left by an interrupted write, {}",
            stale.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for l in stale {
            let _ = writeln!(
                out,
                "  {}  {}",
                leftover_name(plan.cache, l),
                human_size(l.bytes)
            );
        }
        if !writing.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !writing.is_empty() {
        let _ = writeln!(
            out,
            "  {} still being written by a running process, left alone",
            writing.len()
        );
    }
    for store in plan.stores.iter().filter(|s| !s.is_clean()) {
        store_listing(&mut out, store);
    }
    if plan.removes_nothing() {
        return out;
    }
    let _ = writeln!(out);

    if !yes {
        let _ = writeln!(
            out,
            "Nothing was deleted. `yidam vault gc --yes` deletes the above."
        );
        if !unreferenced.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "  Read the list first. This cache is shared by every yidam repository on this\n  \
                 machine, and an artifact another one names looks exactly like an orphan from\n  \
                 here. Most of the time that costs a re-fetch — but an artifact recorded\n  \
                 `vault: none` is in a cache and nowhere else by decision, and deleting one\n  \
                 deletes the only copy."
            );
        }
    }
    out
}

/// One store's part of the listing. Nothing for a clean store, so a repository whose stores
/// hold no temporary lists what it listed before #1704.
fn store_listing(out: &mut String, store: &StorePlan) {
    let names = store
        .vaults
        .iter()
        .map(|v| format!("`{v}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let noun = if store.vaults.len() == 1 {
        "vault"
    } else {
        "vaults"
    };
    let _ = writeln!(out);
    let _ = writeln!(out, "{}  ({noun} {names})", store.label);
    if let Some(e) = &store.unreadable {
        let _ = writeln!(out, "  could not be read: {e}");
        return;
    }
    if !store.expired.is_empty() {
        let total: u64 = store.expired.iter().map(|l| l.bytes).sum();
        let _ = writeln!(
            out,
            "  {} left by an interrupted write over 24 hours ago, {}",
            store.expired.len(),
            human_size(total)
        );
        let _ = writeln!(out);
        for l in &store.expired {
            let _ = writeln!(
                out,
                "  {}  {}",
                store_temporary_name(store, l),
                human_size(l.bytes)
            );
        }
        if !store.recent.is_empty() {
            let _ = writeln!(out);
        }
    }
    if !store.recent.is_empty() {
        let _ = writeln!(
            out,
            "  {} not over 24 hours old, possibly a write in progress, left alone",
            store.recent.len()
        );
    }
}

/// A store temporary's path under the store's directory, which the listing has printed.
fn store_temporary_name(store: &StorePlan, l: &vault::Leftover) -> String {
    l.path
        .strip_prefix(&store.root)
        .unwrap_or(&l.path)
        .display()
        .to_string()
}

/// One thing a sweep did, in the order it did it.
#[derive(Debug, PartialEq, Eq)]
enum GcStep {
    Removed(ContentHash, u64),
    Unremoved {
        hash: ContentHash,
        error: String,
    },
    /// Every unreferenced artifact has been tried, the line between the two halves of a sweep.
    /// Taken only when the plan named one.
    Reclaimed {
        removed: usize,
        freed: u64,
        failed: usize,
    },
    Swept(vault::Leftover),
    /// Its process had exited when the plan was made, and one is running under its pid now.
    Spared(vault::Leftover),
    Unswept {
        name: String,
        error: String,
    },
    /// Removed from a store: older than a day when the plan was made and when it was reached.
    Expired(vault::Leftover),
    /// Left in a store: not older than a day when it was reached, or of an age that could not
    /// be read then.
    Renewed(vault::Leftover),
    /// Gone from a store before it was removed: its put finished. Not a failure.
    Finished(vault::Leftover),
}

/// What a sweep did.
struct GcOutcome {
    steps: Vec<GcStep>,
}

impl GcOutcome {
    fn swept(&self) -> (usize, u64) {
        self.steps.iter().fold((0, 0), |(n, b), s| match s {
            GcStep::Swept(l) => (n + 1, b + l.bytes),
            _ => (n, b),
        })
    }

    fn unswept(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Unswept { .. }))
            .count()
    }

    fn spared(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Spared(_)))
            .count()
    }

    fn failed(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, GcStep::Unremoved { .. } | GcStep::Unswept { .. }))
            .count()
    }
}

/// A run's error: how many files the plan said to remove are still there, and how many stores
/// could not be read, with or without `--yes`.
fn gc_verdict(failed: usize, unreadable: usize) -> Result<()> {
    let mut said = Vec::new();
    if failed > 0 {
        said.push(format!("{failed} could not be removed"));
    }
    if unreadable > 0 {
        said.push(format!(
            "{unreadable} store{} could not be read",
            if unreadable == 1 { "" } else { "s" }
        ));
    }
    if !said.is_empty() {
        bail!("{}.", said.join("; "));
    }
    Ok(())
}

/// What `--yes` buys: the sweep, and nothing without it. `None` is a run that removed nothing
/// because it was not told to, or because the plan names nothing to remove.
fn reclaim(
    plan: &GcPlan<'_>,
    yes: bool,
    sweeper: &dyn Sweeper,
    emit: &mut dyn FnMut(&GcStep),
) -> Option<GcOutcome> {
    if !yes || plan.removes_nothing() {
        return None;
    }
    Some(sweep_gc(plan, sweeper, emit))
}

/// Remove what the plan names: the only code in `gc` that removes a file.
///
/// A file that cannot be removed is reported and the sweep goes on to the next; the count of
/// them is the run's error. Each stale temporary's process is asked about again just before
/// its removal: a process that started since the listing may hold the same pid.
fn sweep_gc(plan: &GcPlan<'_>, sweeper: &dyn Sweeper, emit: &mut dyn FnMut(&GcStep)) -> GcOutcome {
    let mut log = Log::new(emit);
    let (mut removed, mut freed, mut failed) = (0usize, 0u64, 0usize);
    for (hash, bytes) in &plan.unreferenced {
        match sweeper.remove(&plan.cache.path_of(hash)) {
            Ok(()) => {
                removed += 1;
                freed += bytes;
                log.push(GcStep::Removed(hash.clone(), *bytes));
            }
            Err(e) => {
                failed += 1;
                log.push(GcStep::Unremoved {
                    hash: hash.clone(),
                    error: e.to_string(),
                });
            }
        }
    }
    if !plan.unreferenced.is_empty() {
        log.push(GcStep::Reclaimed {
            removed,
            freed,
            failed,
        });
    }
    for l in &plan.stale {
        if sweeper.still_writing(l) {
            log.push(GcStep::Spared(l.clone()));
            continue;
        }
        match sweeper.remove(&l.path) {
            Ok(()) => log.push(GcStep::Swept(l.clone())),
            Err(e) => log.push(GcStep::Unswept {
                name: leftover_name(plan.cache, l),
                error: e.to_string(),
            }),
        }
    }
    // A store temporary's age is asked again just before its removal: a put that started
    // since the listing may have written one under the same name.
    for l in plan.stores.iter().flat_map(|s| &s.expired) {
        let modified = sweeper.modified(&l.path);
        if modified
            .as_ref()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            log.push(GcStep::Finished(l.clone()));
            continue;
        }
        if !expired(sweeper.now(), &modified) {
            log.push(GcStep::Renewed(l.clone()));
            continue;
        }
        match sweeper.remove(&l.path) {
            Ok(()) => log.push(GcStep::Expired(l.clone())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                log.push(GcStep::Finished(l.clone()));
            }
            Err(e) => log.push(GcStep::Unswept {
                name: l.path.display().to_string(),
                error: e.to_string(),
            }),
        }
    }
    GcOutcome { steps: log.steps }
}

/// What a sweep says on stdout the moment a step is done: the artifact line, and nothing for
/// the others. A removal that failed is counted on the line that counts the removals, so a
/// reader of stdout alone does not take a run in which none succeeded for one that did.
fn gc_step_text(step: &GcStep) -> Option<String> {
    match step {
        GcStep::Reclaimed {
            removed,
            freed,
            failed,
        } => Some(format!(
            "Removed {removed} artifact(s), {}{}.",
            human_size(*freed),
            could_not_be_removed(*failed)
        )),
        _ => None,
    }
}

/// `; 2 could not be removed` after a count of removals, and nothing when none failed.
fn could_not_be_removed(failed: usize) -> String {
    if failed == 0 {
        String::new()
    } else {
        format!("; {failed} could not be removed")
    }
}

fn render_gc_step(step: &GcStep) {
    if let Some(text) = gc_step_text(step) {
        println!("{text}");
    }
    match step {
        GcStep::Unremoved { hash, error } => eprintln!("could not remove {hash}: {error}"),
        GcStep::Unswept { name, error } => eprintln!("could not remove {name}: {error}"),
        GcStep::Reclaimed { .. }
        | GcStep::Removed(..)
        | GcStep::Swept(_)
        | GcStep::Spared(_)
        | GcStep::Expired(_)
        | GcStep::Renewed(_)
        | GcStep::Finished(_) => {}
    }
}

/// The lines after a sweep: what it did with the temporaries.
fn gc_summary(plan: &GcPlan<'_>, outcome: &GcOutcome) -> String {
    let mut out = String::new();
    if !plan.stale.is_empty() {
        let (swept, bytes) = outcome.swept();
        let _ = writeln!(
            out,
            "Removed {swept} interrupted write(s), {}{}.",
            human_size(bytes),
            could_not_be_removed(outcome.unswept())
        );
    }
    let spared = outcome.spared();
    if spared > 0 {
        let _ = writeln!(
            out,
            "Left {spared} alone: a running process now has its pid."
        );
    }
    for store in plan.stores.iter().filter(|s| !s.expired.is_empty()) {
        // A step is this store's when this store's plan listed its file. A prefix test would
        // also claim the files of a store nested inside this one.
        let mine = |l: &vault::Leftover| store.expired.iter().any(|e| e.path == l.path);
        let named = |name: &str| {
            store
                .expired
                .iter()
                .any(|e| e.path.display().to_string() == name)
        };
        let (mut removed, mut bytes, mut failed, mut left) = (0usize, 0u64, 0usize, 0usize);
        for step in &outcome.steps {
            match step {
                GcStep::Expired(l) if mine(l) => {
                    removed += 1;
                    bytes += l.bytes;
                }
                GcStep::Renewed(l) | GcStep::Finished(l) if mine(l) => left += 1,
                GcStep::Unswept { name, .. } if named(name) => failed += 1,
                _ => {}
            }
        }
        let _ = writeln!(
            out,
            "Removed {removed} interrupted write(s) from {}, {}{}.",
            store.label,
            human_size(bytes),
            could_not_be_removed(failed)
        );
        if left > 0 {
            let _ = writeln!(
                out,
                "Left {left} in {}: not over 24 hours old when reached, or already gone.",
                store.label
            );
        }
    }
    out
}

/// Whether the process a temporary is named for is still running — this one included, though
/// `gc` writes none.
fn still_writing(l: &vault::Leftover) -> bool {
    l.pid == std::process::id() || crate::staged::alive(l.pid, &l.path)
}

/// A temporary's path under the cache root, which the report has already printed.
fn leftover_name(cache: &Cache, l: &vault::Leftover) -> String {
    l.path
        .strip_prefix(cache.root())
        .unwrap_or(&l.path)
        .display()
        .to_string()
}

/// The extension a media type implies, for a filename a person can open.
///
/// Deliberately short. A type nobody listed becomes `.bin`, which is honest — the alternative
/// is a lookup table nobody maintains that eventually guesses wrong about something that
/// mattered.
fn extension_for(media_type: Option<&str>) -> &'static str {
    match media_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
    {
        "application/pdf" => "pdf",
        "text/csv" => "csv",
        "application/json" => "json",
        "text/plain" => "txt",
        "text/html" => "html",
        "application/zip" => "zip",
        "application/gzip" | "application/x-gzip" => "gz",
        "text/markdown" => "md",
        _ => "bin",
    }
}

/// Put cached artifacts in the working tree under names a person can use.
///
/// The cache is content-addressed, which is right for storage and useless for opening: nobody
/// wants to hand a colleague `9f2c8e…` with no extension. This hardlinks each cached artifact
/// to `.yidam/vault/<entry slug>/<slug>.<ext>`, so a person, a connector or a PDF reader has a
/// real file with a real name — and the bytes are not duplicated.
///
/// **Nothing is written until `.yidam/vault/` is known to be ignored.** A licensed PDF landing
/// in a tracked path is precisely the leak the push guard exists to prevent, arriving through
/// the back door of `git add -A` — which this repository's own bootstrap prescribes.
fn materialize(at: Option<&Path>, entry: Option<&str>) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let cache = cache()?;
    ensure_ignored(&root, &materialized_root(&root))?;

    let plan = plan_materialize(&root, &vault::named_artifacts(&root), &cache, entry);
    let outcome = place_materialize(&plan, &Disk, &mut render_materialize_step);
    // A write that fails ends the command where it happened, with the paths already placed
    // said and no count under them.
    if let Some(e) = outcome.stopped {
        return Err(e);
    }
    eprint!("{}", materialize_summary(&outcome));
    Ok(())
}

// ── materialize: decide, then place, then say (#1643) ───────────────────────
//
// The same three steps as a verify. A **plan** names, for each artifact the entry filter
// admits, either that the cache lacks it or the file it will become; it asks the cache what it
// holds and writes nothing. A **placement** is the only code in this path that writes to the
// working tree, through a [`Placer`], and it says what it did for each artifact as a value,
// handed on as each is placed, and returns the error that stopped it, if one did.
// **Rendering** prints each path as it is placed, then the count.
//
// The guard comes before all three: no plan is made until `.yidam/vault/` is known to be
// ignored.

/// What `materialize` asks of the working tree. The seam a test replaces with one that records
/// what it was asked and fails where it is told to.
trait Placer {
    /// Make a directory and every missing parent.
    fn create_dir_all(&self, dir: &Path) -> std::io::Result<()>;
    /// Whether something is already at `path`, read through a symlink.
    fn exists(&self, path: &Path) -> bool;
    /// Remove the file at `path`.
    fn remove(&self, path: &Path) -> std::io::Result<()>;
    /// Hardlink `dest` to `src`.
    fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()>;
    /// Copy `src`'s bytes to a new file at `dest`, refusing with `AlreadyExists` if anything is
    /// there. A file at `dest` may be a hardlink to another cached artifact, and writing into
    /// it would write into the cache.
    fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()>;
}

impl Placer for Disk {
    fn create_dir_all(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }

    fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
        std::fs::hard_link(src, dest)
    }

    fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
        // Not `fs::copy`, which opens what is at `dest` and writes through it. `create_new`
        // is `O_EXCL`: it refuses an existing file, and a symlink even when it dangles.
        let mut from = std::fs::File::open(src)?;
        let permissions = from.metadata()?.permissions();
        let mut to = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)?;
        std::io::copy(&mut from, &mut to)?;
        to.set_permissions(permissions)
    }
}

/// Where materialized artifacts go: `.yidam/vault/` under the repository root.
fn materialized_root(root: &Path) -> PathBuf {
    root.join(".yidam").join("vault")
}

/// What a `vault materialize` writes, settled before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MaterializePlan {
    /// One item per artifact the entry filter admits, in the order `named` lists them — for
    /// [`vault::named_artifacts`], by entry and then by digest.
    items: Vec<MaterializeItem>,
}

/// What the plan decided about one artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MaterializeItem {
    /// The cache does not hold it, so nothing is written for it.
    Uncached(ContentHash),
    /// The cache holds it, and this is where it goes.
    Place(Placement),
}

/// Where one cached artifact is written, and from where.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Placement {
    /// The entry's directory under `.yidam/vault/`, made if it is missing.
    dir: PathBuf,
    /// The file written: `<dir>/<stem>.<ext>`.
    dest: PathBuf,
    /// The cache's copy it is linked or copied from.
    src: PathBuf,
    /// `dest` relative to the repository root, as the run prints it.
    shown: PathBuf,
}

/// Decide, for every artifact `named` lists whose entry `entry` admits, whether the cache holds
/// it and what file it becomes. Asks the cache what it holds; writes nothing.
///
/// An entry is admitted by its file stem, the same slug its directory is named for; with no
/// `entry`, every one is.
fn plan_materialize(
    root: &Path,
    named: &[vault::Named],
    cache: &Cache,
    entry: Option<&str>,
) -> MaterializePlan {
    let dest_root = materialized_root(root);
    let mut items = Vec::new();
    for a in named {
        let slug = Path::new(&a.rel)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if entry.is_some_and(|e| e != slug) {
            continue;
        }
        if !cache.contains(&a.hash) {
            items.push(MaterializeItem::Uncached(a.hash.clone()));
            continue;
        }
        // One entry may name several artifacts, and two files called `pearl-2009.pdf` in one
        // directory cannot both exist. The digest disambiguates only where it has to, so the
        // common case keeps the clean name.
        // Counted per extension: a PDF and its text reading (#1172) are two files already.
        let ext = extension_for(a.media_type.as_deref());
        let siblings = named
            .iter()
            .filter(|o| o.rel == a.rel && extension_for(o.media_type.as_deref()) == ext)
            .count();
        let stem = match siblings {
            1 => slug.clone(),
            _ => format!("{slug}-{}", &a.hash.as_str()[..8]),
        };
        let dir = dest_root.join(&slug);
        let dest = dir.join(format!("{stem}.{ext}"));
        let shown = dest.strip_prefix(root).unwrap_or(&dest).to_path_buf();
        items.push(MaterializeItem::Place(Placement {
            dir,
            dest,
            src: cache.path_of(&a.hash),
            shown,
        }));
    }
    MaterializePlan { items }
}

/// How a placed artifact's bytes got to its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlacedBy {
    /// A hardlink to the cache's copy: no bytes duplicated.
    Linked,
    /// The hardlink was refused, so the bytes were copied.
    Copied,
}

/// What a placement did with one artifact, in the order it met them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MaterializeStep {
    /// Not cached, so nothing was written.
    Uncached(ContentHash),
    /// Written at `shown`, relative to the repository root.
    Placed {
        shown: PathBuf,
        by: PlacedBy,
        /// Something was at the destination and was removed first. One that could not be
        /// removed is not a step but the error that ended the placement.
        replaced: bool,
    },
}

/// What a `vault materialize` did.
#[derive(Debug, Default)]
struct MaterializeOutcome {
    steps: Vec<MaterializeStep>,
    /// The error that ended the placement early, if one did.
    stopped: Option<anyhow::Error>,
}

impl MaterializeOutcome {
    /// How many artifacts were written into the working tree.
    fn materialized(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, MaterializeStep::Placed { .. }))
            .count()
    }

    /// How many artifacts the cache did not hold.
    fn uncached(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| matches!(s, MaterializeStep::Uncached(_)))
            .count()
    }
}

/// Write what the plan names, in order: the only code in `materialize` that writes to the
/// working tree.
///
/// Each destination's directory is made, anything already at the destination is removed, and
/// the cache's copy is hardlinked there, or copied into a new file if the hardlink is refused.
/// **Nothing is ever written into a file that is already there** (#1916): what is at a
/// destination may be a hardlink to another cached artifact, so a removal that fails is an
/// error naming the path, and the copy refuses a destination that is not absent.
///
/// A directory that cannot be made, a destination that cannot be removed or a copy that fails
/// ends the placement where it happened: what was placed before it comes back with the error,
/// and nothing after it is written.
fn place_materialize(
    plan: &MaterializePlan,
    placer: &dyn Placer,
    emit: &mut dyn FnMut(&MaterializeStep),
) -> MaterializeOutcome {
    let mut log = Log::new(emit);
    let walked = (|| -> Result<()> {
        for item in &plan.items {
            let p = match item {
                MaterializeItem::Uncached(hash) => {
                    log.push(MaterializeStep::Uncached(hash.clone()));
                    continue;
                }
                MaterializeItem::Place(p) => p,
            };
            placer
                .create_dir_all(&p.dir)
                .with_context(|| format!("creating {}", p.dir.display()))?;
            let replaced = placer.exists(&p.dest);
            if replaced {
                placer
                    .remove(&p.dest)
                    .with_context(|| format!("removing {} to replace it", p.dest.display()))?;
            }
            // A hardlink costs nothing and shares the bytes. It fails across filesystems,
            // which is ordinary when the cache is on a different volume from the repository,
            // so a copy is the fallback rather than the failure. The copy makes a new file, so
            // a link refused because something is still at the destination — one `exists`
            // does not see, such as a dangling symlink — ends here too rather than being
            // written through.
            let by = match placer.hard_link(&p.src, &p.dest) {
                Ok(()) => PlacedBy::Linked,
                Err(_) => {
                    placer.copy(&p.src, &p.dest).with_context(|| {
                        format!("copying {} to {}", p.src.display(), p.dest.display())
                    })?;
                    PlacedBy::Copied
                }
            };
            log.push(MaterializeStep::Placed {
                shown: p.shown.clone(),
                by,
                replaced,
            });
        }
        Ok(())
    })();
    MaterializeOutcome {
        steps: log.steps,
        stopped: walked.err(),
    }
}

/// The line a step says on stdout the moment it is taken, without its newline: the path of an
/// artifact placed, and nothing for one the cache lacks.
fn materialize_step_text(step: &MaterializeStep) -> Option<String> {
    match step {
        MaterializeStep::Placed { shown, .. } => Some(shown.display().to_string()),
        MaterializeStep::Uncached(_) => None,
    }
}

/// Print a step's path on stdout, so a script can read what was placed.
fn render_materialize_step(step: &MaterializeStep) {
    if let Some(text) = materialize_step_text(step) {
        println!("{text}");
    }
}

/// The lines on stderr after a placement that finished, every newline included: a blank line,
/// then how many were placed and how many the cache lacks.
fn materialize_summary(outcome: &MaterializeOutcome) -> String {
    format!(
        "\n{} materialized; {} not cached (`yidam vault pull` fetches them)\n",
        outcome.materialized(),
        outcome.uncached()
    )
}

/// Refuse to write artifacts anywhere git would offer to commit them.
///
/// `git check-ignore` is the authority rather than a `.gitignore` grep, because ignoring can
/// come from `.git/info/exclude` or a global file and a grep would report a correctly
/// configured repository as broken.
///
/// **The probe is a file inside the directory, not the directory itself.** `.yidam/vault/` is a
/// directory-only pattern, and git cannot tell that a path it is asked about is a directory
/// when the directory does not exist yet — which is exactly the state the first `materialize`
/// runs in. Asking about a path *under* it is both robust and the question actually at issue:
/// would a file written here be committable?
///
/// **The probe is named from `root`, because git runs in `root` (#1915).** `Git::new(root)` is
/// `git -C <root>`, so a path handed to it is read from inside the repository. `dest` is `root`
/// joined with what the caller wrote, so under a relative `--root ../repo` it begins `../repo`,
/// which from inside `repo` is outside the repository (status 128) or, from above it, another
/// directory entirely. The same question asked of the path below `root` has one answer however
/// the root was spelled.
///
/// **Only status 1 is "not ignored".** Any other status is git failing to answer, and says so
/// with what git printed rather than sending the reader to edit a `.gitignore` that may already
/// hold the rule.
fn ensure_ignored(root: &Path, dest: &Path) -> Result<()> {
    let rel = dest.strip_prefix(root).unwrap_or(dest);
    let probe = rel.join("probe");
    let out = match crate::git::Git::new(root)
        .args(["check-ignore", "-q"])
        .paths([&probe])
        .output()
    {
        Ok(o) => o,
        Err(e) => bail!(
            "could not ask git whether {} is ignored ({e}).\n  \
             Refusing to write artifacts into a working tree without knowing that.",
            dest.display()
        ),
    };
    match out.status.code() {
        Some(0) => Ok(()),
        Some(1) => bail!(
            "{} is not ignored by git, and materialized artifacts must never be committable.\n  \
             Add `.yidam/vault/` to `.gitignore`. A licensed document in a tracked path is the \
             leak `vault push` refuses, arriving through `git add -A` instead.",
            rel.display()
        ),
        // Anything else means git could not answer, and an unanswered question about whether
        // these bytes would be committed is not a yes.
        other => {
            let status = other.map_or_else(
                || "ended by a signal".to_string(),
                |c| format!("exit status {c}"),
            );
            let said = String::from_utf8_lossy(&out.stderr);
            let said = said.trim();
            bail!(
                "git could not answer whether {} is ignored ({status}{}).\n  \
                 Refusing to write artifacts into a working tree without knowing that.",
                rel.display(),
                if said.is_empty() {
                    String::new()
                } else {
                    format!(": {said}")
                }
            )
        }
    }
}

// ── the artifacts this repository computes ───────────────────────────────────
//
// `push` and `pull` without a derived flag do the catalog and nothing else. With one, they
// do *only* what was named. An either/or rather than an addition, because an index is
// hundreds of megabytes and `--index` quietly also uploading a corpus of PDFs would be a
// surprise in the direction nobody wants.

/// The derived artifacts a pair of flags asked for, in a fixed order.
fn chosen(index: bool, embeddings: bool, bundle: bool) -> Vec<vault::Derived> {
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
const WHO: crate::cmd::operational::Who<'static> = ("yidam vault", "vault@yidam");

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

fn push_derived(
    at: Option<&Path>,
    picked: &[vault::Derived],
    dry_run: bool,
    commit: bool,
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
        let here = crate::paths::working_root()?;
        // Passed over, but not without a word: the same push without `--commit` reads
        // `YIDAM_ROOT`, so a loop that sets it per site would otherwise pack this checkout's
        // artifacts on every iteration and exit 0 each time.
        let named = std::env::var_os(crate::paths::ROOT_VAR).filter(|v| !v.is_empty());
        if named.is_some() {
            let there = resolve_root(None)?;
            let same = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if same(&there) != same(&here) {
                bail!(
                    "`--commit` writes a commit in the repository yidam is run from ({}), and \
                     `{}` names another ({}).\n  Run `yidam vault push --commit` from that \
                     repository, or unset `{}`.",
                    here.display(),
                    crate::paths::ROOT_VAR,
                    there.display(),
                    crate::paths::ROOT_VAR,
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
    let private = vault::read_private_paths(&root)?;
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
        Ok((!verdict.allow).then(|| verdict.deny.iter().map(|x| x.msg.clone()).collect()))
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
        None => Ok(()),
        Some(e) => Err(e),
    }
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
    Refused(Vec<String>),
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
                Some(why) => DerivedItem::Refused(why),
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
        DerivedItem::Refused(why) => Some(DerivedStep::Refused(why.clone())),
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
                        WHO,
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
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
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
            eprintln!("{}: routed to the local cache; nothing to send", d.kind());
        }
        DerivedStep::Unroutable(d, why) => eprintln!("{}: {why}", d.kind()),
        DerivedStep::Elsewhere(d, name) => eprintln!(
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
                fetch_into(store.as_ref(), cache, &hash, |found| {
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
            let path = dest
                .strip_prefix(root)
                .unwrap_or(&dest)
                .display()
                .to_string();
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
        DerivedPullStep::Unrecorded { d, lock } => eprintln!(
            "{lock} names no {} — `yidam vault push --{}` on a machine that has one records \
             it.",
            d.kind(),
            d.kind()
        ),
        DerivedPullStep::Elsewhere(d, name) => eprintln!(
            "{}: recorded in `{name}`, which `--vault` leaves out; nothing to fetch",
            d.kind()
        ),
        DerivedPullStep::Absent {
            d,
            hash,
            vault,
            store,
        } => eprintln!("{} {hash} is not in `{vault}` ({store})", d.kind()),
        DerivedPullStep::Unpacked { d, hash, path } => println!("{} {hash} → {path}", d.kind()),
    }
}

fn pull_derived(at: Option<&Path>, picked: &[vault::Derived], only: Option<&str>) -> Result<()> {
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

/// A byte count a person can read, from a number rather than a path.
fn human_size(n: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (1 << 30, "GiB"),
        (1 << 20, "MiB"),
        (1 << 10, "KiB"),
        (1, "bytes"),
    ];
    for (scale, unit) in UNITS {
        if n >= scale {
            return if scale == 1 {
                format!("{n} {unit}")
            } else {
                format!("{:.1} {unit}", n as f64 / scale as f64)
            };
        }
    }
    "0 bytes".to_string()
}

/// `yidam vault-status`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct VaultStatusArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl VaultStatusArgs {
    /// Run `yidam vault-status` as these arguments ask.
    pub fn run(self) -> Result<()> {
        // `true`: typed by hand, so it says it writes the README. `yidam regen` passes `false`.
        vault_status(self.root.as_deref(), true)
    }
}

/// `yidam vault`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct VaultArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: VaultCommand,
}

impl VaultArgs {
    /// Run `yidam vault` as these arguments ask.
    ///
    /// Not on the runtime's `block_on`: every vault operation this build has is synchronous,
    /// and the `Store` trait is synchronous so that the transport can block on the runtime
    /// without putting one in the signature of the ungated half. See `vault/store.rs`.
    pub fn run(self) -> Result<()> {
        run(self.sub, self.root.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_the_way_a_person_would_write_them() {
        assert_eq!(human_size(2048), "2.0 KiB");
        assert_eq!(human_size(3), "3 bytes");
        assert_eq!(human_size(0), "0 bytes");
    }

    // ── put and path (#1643) ─────────────────────────────────────────────────

    fn put_outcome(tmp: &Path, bytes: &[u8]) -> (Cache, PutOutcome) {
        let src = tmp.join("report.pdf");
        std::fs::write(&src, bytes).unwrap();
        let cache = Cache::at(tmp.join("cache"));
        let plan = plan_put(&src).unwrap();
        let outcome = store_put(&plan, &cache).unwrap();
        (cache, outcome)
    }

    #[test]
    fn a_put_plan_refuses_a_directory_and_a_missing_path_with_the_same_words() {
        let tmp = tempfile::TempDir::new().unwrap();
        let refused = |p: &Path| plan_put(p).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            refused(tmp.path()),
            format!("{} is not a file", tmp.path().display())
        );
        let missing = tmp.path().join("nope");
        assert_eq!(
            refused(&missing),
            format!("{} is not a file", missing.display())
        );
        let file = tmp.path().join("f");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(plan_put(&file).unwrap().path, file.as_path());
    }

    #[test]
    fn a_put_caches_the_bytes_under_their_digest_and_says_the_digest_and_size() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, outcome) = put_outcome(tmp.path(), &[7u8; 2048]);
        let want = ContentHash::of_file(&tmp.path().join("report.pdf")).unwrap();
        assert_eq!(outcome.hash, want);
        assert_eq!(outcome.size, Some(2048));
        assert!(cache.contains(&want));
        assert_eq!(
            std::fs::read(cache.path_of(&want)).unwrap(),
            vec![7u8; 2048]
        );
    }

    #[test]
    fn a_second_put_of_the_same_bytes_is_the_same_outcome() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, first) = put_outcome(tmp.path(), b"same bytes");
        let plan = plan_put(&first.path).unwrap();
        let second = store_put(&plan, &cache).unwrap();
        assert_eq!(first, second);
        assert_eq!(cache.entries().unwrap(), vec![first.hash.clone()]);
    }

    #[test]
    fn the_two_put_lines_are_the_cached_line_and_the_digest_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (_, outcome) = put_outcome(tmp.path(), &[0u8; 2048]);
        let path = tmp.path().join("report.pdf");
        assert_eq!(
            put_stderr_text(&outcome),
            format!("cached {} (2.0 KiB)", path.display())
        );
        assert_eq!(put_stdout_text(&outcome), outcome.hash.to_string());
        assert_eq!(put_stdout_text(&outcome).len(), 64);
        let gone = PutOutcome {
            size: None,
            ..outcome
        };
        assert_eq!(
            put_stderr_text(&gone),
            format!("cached {} (unknown size)", path.display())
        );
    }

    #[test]
    fn a_path_plan_refuses_a_digest_that_does_not_parse() {
        let refused = |s: &str| plan_path(s).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            refused("abc"),
            "not a sha256: expected 64 hex characters, got 3 in \"abc\""
        );
        assert_eq!(
            plan_path(&format!(" {}\n", "a".repeat(64)))
                .unwrap()
                .hash
                .as_str(),
            "a".repeat(64)
        );
    }

    #[test]
    fn a_path_says_held_with_the_caches_own_path_and_absent_with_an_error_naming_the_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, put) = put_outcome(tmp.path(), b"held bytes");

        let held = locate_path(&plan_path(put.hash.as_str()).unwrap(), &cache);
        let at = cache.path_of(&put.hash);
        assert_eq!(held, PathOutcome::Held { at: at.clone() });
        assert_eq!(path_stdout_text(&held), Some(at.display().to_string()));
        path_verdict(&held).unwrap();

        let other = "b".repeat(64);
        let absent = locate_path(&plan_path(&other).unwrap(), &cache);
        assert_eq!(path_stdout_text(&absent), None);
        assert_eq!(
            path_verdict(&absent).unwrap_err().to_string(),
            format!(
                "{other} is not in the local cache at {}",
                cache.root().display()
            )
        );
    }

    // ── the ignore guard (#1915) ─────────────────────────────────────────────

    #[test]
    fn an_ignored_directory_passes_and_an_unignored_one_names_the_ignore_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::git::fixture::init(tmp.path());
        let dest = tmp.path().join(".yidam").join("vault");
        let err = ensure_ignored(tmp.path(), &dest).unwrap_err().to_string();
        assert!(
            err.starts_with(".yidam/vault is not ignored by git"),
            "{err}"
        );
        assert!(err.contains("`.gitignore`"), "{err}");
        crate::git::fixture::write(tmp.path(), ".gitignore", ".yidam/vault/\n");
        ensure_ignored(tmp.path(), &dest).unwrap();
    }

    #[test]
    fn a_git_that_cannot_answer_is_not_reported_as_a_missing_rule() {
        // Not a repository, so `check-ignore` exits 128 with a message on stderr. Whatever
        // that is, it is not "add a rule".
        let tmp = tempfile::TempDir::new().unwrap();
        let dest = tmp.path().join(".yidam").join("vault");
        let err = ensure_ignored(tmp.path(), &dest).unwrap_err().to_string();
        assert!(err.contains("git could not answer"), "{err}");
        assert!(err.contains("exit status 128"), "{err}");
        assert!(err.contains("not a git repository"), "{err}");
        assert!(!err.contains("gitignore"), "{err}");
    }

    // ── push through a fake transport (#1643) ────────────────────────────────

    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    /// A transport that records every question it is asked, and the stores it opens.
    #[derive(Clone, Default)]
    struct Fake {
        calls: Rc<RefCell<Vec<String>>>,
        held: Rc<RefCell<BTreeSet<ContentHash>>>,
        /// A `put` or a `get` of this digest fails, as a store that is down would.
        refuse: Option<ContentHash>,
        /// What a `get` hands back for each digest, which need not be the bytes it names.
        bytes: Rc<RefCell<BTreeMap<ContentHash, Vec<u8>>>>,
    }

    impl Fake {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn log(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }

        /// Hold `body` under `hash`, whether or not it is what `hash` names.
        fn hold(&self, hash: &ContentHash, body: &[u8]) {
            self.held.borrow_mut().insert(hash.clone());
            self.bytes.borrow_mut().insert(hash.clone(), body.to_vec());
        }
    }

    struct FakeStore {
        name: String,
        fake: Fake,
    }

    impl Transport for Fake {
        fn open(&self, name: &str, _cfg: &vault::VaultConfig) -> Result<Box<dyn vault::Store>> {
            self.log(format!("open {name}"));
            Ok(Box::new(FakeStore {
                name: name.to_string(),
                fake: self.clone(),
            }))
        }
    }

    impl vault::Store for FakeStore {
        fn describe(&self) -> String {
            format!("fake://{}", self.name)
        }

        fn has(&self, hash: &ContentHash) -> Result<bool> {
            self.fake
                .log(format!("has {} {}", self.name, &hash.as_str()[..8]));
            Ok(self.fake.held.borrow().contains(hash))
        }

        fn get(&self, hash: &ContentHash, dest: &Path) -> Result<()> {
            self.fake
                .log(format!("get {} {}", self.name, &hash.as_str()[..8]));
            if self.fake.refuse.as_ref() == Some(hash) {
                bail!("the store is down");
            }
            let Some(body) = self.fake.bytes.borrow().get(hash).cloned() else {
                bail!("fake://{} does not hold {hash}", self.name);
            };
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::write(dest, body).unwrap();
            Ok(())
        }

        fn put(&self, hash: &ContentHash, src: &Path) -> Result<()> {
            self.fake
                .log(format!("put {} {}", self.name, &hash.as_str()[..8]));
            if self.fake.refuse.as_ref() == Some(hash) {
                bail!("the store is down");
            }
            assert!(src.is_file(), "a put is sent from a file that exists");
            self.fake.held.borrow_mut().insert(hash.clone());
            Ok(())
        }

        fn explain_put(&self, hash: &ContentHash) -> Option<String> {
            self.fake
                .log(format!("explain {} {}", self.name, &hash.as_str()[..8]));
            Some("PUT signed".to_string())
        }
    }

    fn cfg(audience: &str, holds: &[&str]) -> vault::VaultConfig {
        vault::VaultConfig {
            url: "file:///nowhere".to_string(),
            audience: Some(audience.to_string()),
            holds: (!holds.is_empty()).then(|| holds.iter().map(|s| s.to_string()).collect()),
            region: None,
            endpoint: None,
            path_style: None,
        }
    }

    fn vaults(decl: &[(&str, &str, &[&str])]) -> Vaults {
        let map = decl
            .iter()
            .map(|(n, a, h)| (n.to_string(), cfg(a, h)))
            .collect();
        vault::resolve(&map).unwrap()
    }

    /// A catalog artifact whose bytes are `body`, filed in `cache` when `cached`.
    fn named(cache: &Cache, tmp: &Path, body: &str, vault: Option<&str>, cached: bool) -> Routed {
        let hash = ContentHash::of_bytes(body.as_bytes());
        if cached {
            let src = tmp.join(format!("{}.src", &hash.as_str()[..8]));
            std::fs::write(&src, body).unwrap();
            cache.put_file(&src, &hash).unwrap();
        }
        let a = vault::Named {
            hash,
            kind: "catalog".to_string(),
            rel: format!(".yidam/catalog/{body}.md"),
            vault: vault.map(str::to_string),
            redistributable: Some(true),
            bytes: None,
            media_type: None,
        };
        let dest = match vault {
            Some("none") => Dest::Local,
            Some(v) => Dest::Vault(v.to_string()),
            None => Dest::Vault("default".to_string()),
        };
        Routed { a, dest }
    }

    /// A guard that refuses every artifact whose record path contains `word`.
    fn refusing(word: &'static str) -> impl FnMut(&vault::Named) -> Result<Option<String>> {
        move |a| Ok(a.rel.contains(word).then(|| format!("{word} is refused")))
    }

    fn quiet<S>(_: &S) {}

    #[test]
    fn a_push_plan_groups_by_vault_and_keeps_each_refusal_under_its_audience() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(&cache, tmp.path(), "public", None, true),
            named(&cache, tmp.path(), "secret", Some("sources"), true),
            named(&cache, tmp.path(), "kept", Some("none"), true),
            named(&cache, tmp.path(), "also-secret", None, true),
        ];
        let plan = plan_push(&v, planned, refusing("secret")).unwrap();

        assert_eq!(plan.total, 4);
        let names: Vec<_> = plan.vaults.iter().map(|s| s.name).collect();
        assert_eq!(names, ["default", "sources"]);
        assert_eq!(plan.vaults[0].heading, "default — anyone");
        assert_eq!(plan.vaults[0].allowed.len(), 1);
        assert_eq!(plan.vaults[0].refused.len(), 1);
        assert!(plan.vaults[1].allowed.is_empty());
        assert!(plan.vaults[1].refused[0].ends_with("— secret is refused"));
        assert_eq!(plan.aside.len(), 1);
        assert_eq!(plan.aside[0].0, KEPT_LOCAL);
    }

    #[test]
    fn a_dry_run_asks_a_store_nothing_and_never_opens_one_with_nothing_allowed() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(&cache, tmp.path(), "public", None, true),
            named(&cache, tmp.path(), "secret", Some("sources"), true),
        ];
        let plan = plan_push(&v, planned, refusing("secret")).unwrap();
        let fake = Fake::default();
        let outcome = rehearse_push(&plan, &fake, &cache, &mut quiet);

        let public = &plan.vaults[0].allowed[0].hash.as_str()[..8];
        assert_eq!(
            fake.calls(),
            [
                "open default".to_string(),
                format!("explain default {public}")
            ]
        );
        assert!(fake.held.borrow().is_empty());
        assert!(outcome.stopped.is_none());
        assert_eq!((outcome.sent(), outcome.present()), (1, 0));
        let summary = push_summary(&plan, &outcome, true, None);
        assert!(
            summary.starts_with("2 artifacts named by the corpus; 1 would be sent; 0 already stored; 0 not cached; 1 refused\n"),
            "{summary}"
        );
    }

    #[test]
    fn a_push_sends_only_what_the_store_lacks_and_skips_what_is_not_cached() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let planned = vec![
            named(&cache, tmp.path(), "held", None, true),
            named(&cache, tmp.path(), "new", None, true),
            named(&cache, tmp.path(), "never-fetched", None, false),
        ];
        let fake = Fake::default();
        fake.held.borrow_mut().insert(planned[0].a.hash.clone());
        let plan = plan_push(&v, planned, refusing("nothing")).unwrap();
        let mut seen = Vec::new();
        let outcome = send_push(&plan, &fake, &cache, &mut |s: &PushStep| {
            seen.push(s.clone())
        });

        assert_eq!(seen, outcome.steps, "every step is rendered as it is taken");
        assert!(matches!(outcome.steps[0], PushStep::Opened { .. }));
        assert!(matches!(outcome.steps[1], PushStep::Present(_)));
        assert!(matches!(outcome.steps[2], PushStep::Sent(_)));
        assert!(matches!(outcome.steps[3], PushStep::Uncached(_)));
        assert_eq!(outcome.steps[4], PushStep::Closed);
        assert_eq!(
            (outcome.sent(), outcome.present(), outcome.uncached()),
            (1, 1, 1)
        );
        let puts = fake.calls().iter().filter(|c| c.starts_with("put")).count();
        assert_eq!(puts, 1, "{:?}", fake.calls());
    }

    /// Two vaults, the first holding two artifacts of which the second fails to send, the
    /// second holding one the guard refuses.
    fn aborting_corpus(tmp: &Path, cache: &Cache) -> (Vaults, Vec<Routed>, Fake) {
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(cache, tmp, "a-lands", None, true),
            named(cache, tmp, "b-fails", None, true),
            named(cache, tmp, "secret", Some("sources"), true),
        ];
        let fake = Fake {
            refuse: Some(planned[1].a.hash.clone()),
            ..Fake::default()
        };
        (v, planned, fake)
    }

    #[test]
    fn an_aborted_push_keeps_what_it_sent_and_reports_the_refusals_the_dry_run_reports() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let (v, planned, fake) = aborting_corpus(tmp.path(), &cache);
        let plan = plan_push(&v, planned, refusing("secret")).unwrap();
        let outcome = send_push(&plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_some());
        assert_eq!(outcome.sent(), 1);
        assert_eq!(fake.held.borrow().len(), 1);
        // The refusal headed for `sources` is reported although the walk never got there: it
        // was settled in the plan, and the dry run over the same plan reports it too.
        let summary = push_summary(&plan, &outcome, false, None);
        assert!(
            summary.contains("; 1 sent; 0 already stored; 0 not cached; 1 refused\n"),
            "{summary}"
        );
        let rehearsed = rehearse_push(&plan, &Fake::default(), &cache, &mut quiet);
        let dry = push_summary(&plan, &rehearsed, true, None);
        assert!(dry.contains("; 1 refused\n"), "{dry}");
        let block = |s: &str| s[s.find("\nRefused:").unwrap()..].to_string();
        assert_eq!(block(&summary), block(&dry));
    }

    #[test]
    fn an_aborted_push_closes_the_section_it_stopped_in() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let (v, planned, fake) = aborting_corpus(tmp.path(), &cache);
        let plan = plan_push(&v, planned, refusing("secret")).unwrap();
        let outcome = send_push(&plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_some());
        assert!(matches!(outcome.steps[0], PushStep::Opened { .. }));
        assert!(matches!(outcome.steps[1], PushStep::Sent(_)));
        assert_eq!(outcome.steps[2], PushStep::Closed);
        assert_eq!(outcome.steps.len(), 3);
    }

    #[test]
    fn an_aborted_push_asks_the_store_nothing_after_the_artifact_that_failed() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(&cache, tmp.path(), "a-lands", None, true),
            named(&cache, tmp.path(), "b-fails", None, true),
            named(&cache, tmp.path(), "c-after", None, true),
            named(&cache, tmp.path(), "d-later-vault", Some("sources"), true),
        ];
        let after = [
            planned[2].a.hash.as_str()[..8].to_string(),
            planned[3].a.hash.as_str()[..8].to_string(),
        ];
        let fake = Fake {
            refuse: Some(planned[1].a.hash.clone()),
            ..Fake::default()
        };
        let plan = plan_push(&v, planned, refusing("nothing")).unwrap();
        let outcome = send_push(&plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_some());
        let calls = fake.calls();
        for hash in &after {
            assert!(
                calls.iter().all(|c| !c.ends_with(hash.as_str())),
                "nothing is asked about {hash} after the failure: {calls:?}"
            );
        }
        assert!(
            calls.iter().all(|c| c != "open sources"),
            "no later vault is opened: {calls:?}"
        );
        assert_eq!(outcome.steps.len(), 3, "{:?}", outcome.steps);
    }

    /// A repository with a bundle and nothing else, and one vault that takes everything.
    fn bundled(tmp: &Path, bytes: &str) -> (PathBuf, Cache, Vaults) {
        let root = tmp.join("repo");
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        std::fs::write(root.join(".yidam").join("bundle.yiz"), bytes).unwrap();
        let cache = Cache::at(tmp.join("cache"));
        std::fs::create_dir_all(cache.root()).unwrap();
        (root, cache, vaults(&[("default", "anyone", &[])]))
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            match p.is_dir() {
                true => out.extend(files_under(&p)),
                false => out.push(p),
            }
        }
        out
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
        assert!(matches!(&plan[0], DerivedItem::Refused(why) if why.len() == 2));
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
            DerivedItem::Refused(vec!["one".to_string(), "two".to_string()]),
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

    // ── pull through a fake transport (#1643) ────────────────────────────────

    fn h8(hash: &ContentHash) -> &str {
        &hash.as_str()[..8]
    }

    fn two_vaults() -> Vaults {
        vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ])
    }

    #[test]
    fn a_pull_plan_groups_by_vault_and_keeps_what_reaches_no_store_aside() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let mut planned = vec![
            named(&cache, tmp.path(), "b-sangha", Some("sources"), false),
            named(&cache, tmp.path(), "a-first", None, false),
            named(&cache, tmp.path(), "kept", Some("none"), false),
            named(&cache, tmp.path(), "a-second", None, true),
        ];
        let mut stranded = named(&cache, tmp.path(), "stranded", None, false);
        stranded.dest = Dest::Nowhere("no vault holds it".to_string());
        planned.push(stranded);
        let plan = plan_pull(&v, planned);

        assert_eq!(plan.total, 5);
        let names: Vec<_> = plan.vaults.iter().map(|s| s.name).collect();
        assert_eq!(names, ["default", "sources"]);
        let rels: Vec<_> = plan.vaults[0]
            .artifacts
            .iter()
            .map(|a| a.rel.as_str())
            .collect();
        assert_eq!(
            rels,
            [".yidam/catalog/a-first.md", ".yidam/catalog/a-second.md"],
            "catalog order, and the cache is not consulted"
        );
        assert_eq!(plan.vaults[1].artifacts.len(), 1);
        let headings: Vec<_> = plan.aside.iter().map(|(h, ..)| *h).collect();
        assert_eq!(headings, [KEPT_LOCAL, NO_ROUTE]);
        assert!(plan.aside[1].1.contains("— no vault holds it ("));
    }

    #[test]
    fn a_pull_opens_no_store_for_a_vault_whose_every_artifact_is_cached() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let planned = vec![
            named(&cache, tmp.path(), "held-a", None, true),
            named(&cache, tmp.path(), "held-b", Some("sources"), true),
        ];
        let plan = plan_pull(&v, planned);
        let fake = Fake::default();
        let outcome = fetch_pull(&plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_none());
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert_eq!(
            pull_summary(&plan, &outcome, None),
            "\n2 artifacts named by the corpus; 0 fetched; 2 already cached; 0 unavailable\n"
        );
    }

    #[test]
    fn a_pull_fetches_what_the_cache_lacks_and_counts_what_reaches_no_one() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let planned = vec![
            named(&cache, tmp.path(), "held", None, true),
            named(&cache, tmp.path(), "wanted", None, false),
            named(&cache, tmp.path(), "gone", None, false),
            named(&cache, tmp.path(), "kept", Some("none"), false),
        ];
        let (wanted, gone) = (planned[1].a.hash.clone(), planned[2].a.hash.clone());
        let fake = Fake::default();
        fake.hold(&wanted, b"wanted");
        let plan = plan_pull(&v, planned);
        let mut seen = Vec::new();
        let outcome = fetch_pull(&plan, &fake, &cache, &mut |s: &PullStep| {
            seen.push(s.clone())
        });

        assert!(outcome.stopped.is_none());
        assert_eq!(seen, outcome.steps, "every step is rendered as it is taken");
        assert!(
            matches!(
                &outcome.steps[..],
                [
                    PullStep::Aside(KEPT_LOCAL, _),
                    PullStep::Held(_),
                    PullStep::Fetched { vault: f, .. },
                    PullStep::Absent { vault: g, .. },
                ] if f == "default" && g == "default"
            ),
            "{:?}",
            outcome.steps
        );
        assert_eq!(
            fake.calls(),
            [
                "open default".to_string(),
                format!("has default {}", h8(&wanted)),
                format!("get default {}", h8(&wanted)),
                format!("has default {}", h8(&gone)),
            ]
        );
        assert!(cache.contains(&wanted) && !cache.contains(&gone));
        let staged = files_under(cache.root());
        assert!(
            staged
                .iter()
                .all(|p| p.extension() != Some("incoming".as_ref())),
            "{staged:?}"
        );
        assert_eq!(
            pull_summary(&plan, &outcome, None),
            "\n4 artifacts named by the corpus; 1 fetched; 1 already cached; 2 unavailable\n"
        );
        assert_eq!(
            pull_summary(&plan, &outcome, Some("default")),
            "\n4 artifacts routed to `default`; 1 fetched; 1 already cached; 2 unavailable\n"
        );
    }

    /// **A `vault: none` artifact the cache holds is held, and one it lacks is unavailable
    /// (#1782).** The cache is that artifact's whole route. An unroutable one stays unavailable
    /// whether or not the cache holds it, as it was; no store is asked about any of them.
    #[test]
    fn a_pull_counts_a_kept_local_artifact_by_whether_the_cache_holds_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let mut planned = vec![
            named(&cache, tmp.path(), "kept-held", Some("none"), true),
            named(&cache, tmp.path(), "kept-lacking", Some("none"), false),
        ];
        let mut stranded = named(&cache, tmp.path(), "stranded-held", None, true);
        stranded.dest = Dest::Nowhere("no vault holds it".to_string());
        planned.push(stranded);
        let plan = plan_pull(&v, planned);
        let fake = Fake::default();
        let outcome = fetch_pull(&plan, &fake, &cache, &mut quiet);

        assert!(outcome.stopped.is_none());
        assert!(
            matches!(
                &outcome.steps[..],
                [
                    PullStep::Kept(held),
                    PullStep::Aside(KEPT_LOCAL, lacking),
                    PullStep::Aside(NO_ROUTE, _),
                ] if held.ends_with("(.yidam/catalog/kept-held.md)")
                    && lacking.ends_with("(.yidam/catalog/kept-lacking.md)")
            ),
            "{:?}",
            outcome.steps
        );
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert_eq!(
            pull_summary(&plan, &outcome, None),
            "\n3 artifacts named by the corpus; 0 fetched; 1 already cached; 2 unavailable\n"
        );
    }

    #[test]
    fn a_pull_refuses_bytes_that_are_not_the_digest_and_caches_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let planned = vec![named(&cache, tmp.path(), "asked-for", None, false)];
        let hash = planned[0].a.hash.clone();
        let fake = Fake::default();
        fake.hold(&hash, b"other bytes");
        let v = two_vaults();
        let plan = plan_pull(&v, planned);
        let mut outcome = fetch_pull(&plan, &fake, &cache, &mut quiet);

        let e = outcome.stopped.take().expect("the walk stops");
        assert_eq!(
            e.to_string(),
            format!(
                "vault `default` returned bytes that are not {hash} for \
                 .yidam/catalog/asked-for.md.\n  received {}\n  Nothing was cached.",
                ContentHash::of_bytes(b"other bytes")
            )
        );
        // The mismatch names its record itself, so it is not wrapped in one that names it again.
        assert_eq!(e.chain().count(), 1, "{e:#}");
        assert!(outcome.steps.is_empty(), "{:?}", outcome.steps);
        assert!(!cache.contains(&hash));
        assert!(
            files_under(cache.root()).is_empty(),
            "nothing is left staged"
        );
        assert_eq!(
            pull_summary(&plan, &outcome, None),
            "\n1 artifact named by the corpus; 0 fetched; 0 already cached; 0 unavailable\n"
        );
    }

    /// **A store's error is told which record asked for the bytes (#1784).** The store names
    /// the paths it copied between; the fetched line names the record, and so does this.
    #[test]
    fn a_pull_store_error_names_the_record_it_was_fetching_for() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let planned = vec![named(&cache, tmp.path(), "asked-for", None, false)];
        let hash = planned[0].a.hash.clone();
        let fake = Fake {
            refuse: Some(hash.clone()),
            ..Fake::default()
        };
        fake.hold(&hash, b"asked-for");
        let v = two_vaults();
        let plan = plan_pull(&v, planned);
        let outcome = fetch_pull(&plan, &fake, &cache, &mut quiet);

        let e = outcome.stopped.expect("the walk stops");
        let chain: Vec<String> = e.chain().map(ToString::to_string).collect();
        assert_eq!(
            chain,
            [
                format!("fetching {hash} from `default` (.yidam/catalog/asked-for.md)"),
                "the store is down".to_string(),
            ]
        );
    }

    #[test]
    fn an_aborted_pull_keeps_what_it_fetched_and_says_what_the_plan_set_aside() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let planned = vec![
            named(&cache, tmp.path(), "a-lands", None, false),
            named(&cache, tmp.path(), "b-fails", None, false),
            named(&cache, tmp.path(), "c-after", None, false),
            named(&cache, tmp.path(), "d-later-vault", Some("sources"), false),
            named(&cache, tmp.path(), "kept", Some("none"), false),
        ];
        let hashes: Vec<_> = planned.iter().map(|r| r.a.hash.clone()).collect();
        let healthy = Fake::default();
        for (r, h) in planned.iter().zip(&hashes) {
            let body = r.a.rel.trim_start_matches(".yidam/catalog/");
            healthy.hold(h, body.trim_end_matches(".md").as_bytes());
        }
        let failing = Fake {
            refuse: Some(hashes[1].clone()),
            ..healthy.clone()
        };
        let plan = plan_pull(&v, planned);
        let outcome = fetch_pull(&plan, &failing, &cache, &mut quiet);

        assert!(outcome.stopped.is_some());
        assert!(
            matches!(
                &outcome.steps[..],
                [PullStep::Aside(KEPT_LOCAL, _), PullStep::Fetched { a, .. }] if a.hash == hashes[0]
            ),
            "{:?}",
            outcome.steps
        );
        assert!(cache.contains(&hashes[0]) && !cache.contains(&hashes[1]));
        let calls = failing.calls();
        for h in &hashes[2..4] {
            assert!(
                calls.iter().all(|c| !c.ends_with(h8(h))),
                "nothing is asked about {h} after the failure: {calls:?}"
            );
        }
        assert!(calls.iter().all(|c| c != "open sources"), "{calls:?}");

        // What the plan set aside is said whether or not the walk finished, as a walk that
        // finishes says it.
        let cache2 = Cache::at(tmp.path().join("cache2"));
        let finished = fetch_pull(&plan, &Fake::default(), &cache2, &mut quiet);
        let aside = |steps: &[PullStep]| -> Vec<PullStep> {
            steps
                .iter()
                .filter(|s| matches!(s, PullStep::Aside(..)))
                .cloned()
                .collect()
        };
        assert_eq!(aside(&outcome.steps), aside(&finished.steps));
        assert_eq!(aside(&outcome.steps).len(), 1);
    }

    /// A repository with a catalog entry naming each `(body, vault)`, and its cache.
    fn cataloged(tmp: &Path, entries: &[(&str, &str)]) -> PathBuf {
        let root = tmp.join("repo");
        let catalog = root.join(".yidam").join("catalog");
        std::fs::create_dir_all(&catalog).unwrap();
        for (body, vault) in entries {
            let hash = ContentHash::of_bytes(body.as_bytes());
            std::fs::write(
                catalog.join(format!("{body}.md")),
                format!(
                    "---\nname: {body}\ndescription: A source.\ntype: paper\nartifacts:\n  \
                     - sha256: {hash}\n    vault: {vault}\n---\n\nBody.\n"
                ),
            )
            .unwrap();
        }
        root
    }

    /// **`--vault` narrows by destination, and a flag that excludes everything plans nothing
    /// (#1731).** The plan is empty, so there is nothing to walk and no store to open; `pull`
    /// says `Nothing to pull.` for it.
    #[test]
    fn a_pull_vault_flag_that_excludes_every_artifact_plans_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = cataloged(tmp.path(), &[("only-in-sources", "sources")]);
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();

        let planned = plan(&root, &v, None, Some("default")).unwrap();
        assert!(planned.is_empty());
        let pulled = plan_pull(&v, planned);
        assert_eq!(
            (pulled.total, pulled.vaults.len(), pulled.aside.len()),
            (0, 0, 0)
        );
        let fake = Fake::default();
        let outcome = fetch_pull(&pulled, &fake, &cache, &mut quiet);
        assert!(outcome.steps.is_empty() && outcome.stopped.is_none());
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());

        let routed = plan(&root, &v, None, Some("sources")).unwrap();
        assert_eq!(plan_pull(&v, routed).total, 1);
        let err = plan(&root, &v, None, Some("archive")).err().unwrap();
        assert!(
            err.to_string().starts_with(
                "`--vault archive` names no declared vault (declared: `default`, `sources`)."
            ),
            "{err}"
        );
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
        assert_eq!(outcome.steps, [unpacked.clone()]);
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

    // ── gc against a real cache directory (#1643) ────────────────────────────

    /// A sweeper that removes for real, records every removal it is asked for, fails the one
    /// path it is told to, and reads a pid as running only when it is in `running`.
    #[derive(Default)]
    struct Recorder {
        removed: RefCell<Vec<PathBuf>>,
        running: RefCell<BTreeSet<u32>>,
        refuse: Option<PathBuf>,
        /// More paths the disk says no to.
        refuse_also: Vec<PathBuf>,
        /// When a store file was last written, by path: `None` is a time that cannot be read.
        /// A path not here answers with its real modification time.
        written: RefCell<BTreeMap<PathBuf, Option<std::time::SystemTime>>>,
    }

    /// The time every recorder reads as now, so no test depends on the wall clock.
    fn now() -> std::time::SystemTime {
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(2_000_000_000)
    }

    fn hours(n: u64) -> std::time::Duration {
        std::time::Duration::from_secs(n * 60 * 60)
    }

    impl Sweeper for Recorder {
        fn still_writing(&self, l: &vault::Leftover) -> bool {
            self.running.borrow().contains(&l.pid)
        }

        fn remove(&self, path: &Path) -> std::io::Result<()> {
            self.removed.borrow_mut().push(path.to_path_buf());
            if self.refuse.as_deref() == Some(path) || self.refuse_also.iter().any(|p| p == path) {
                return Err(std::io::Error::other("the disk said no"));
            }
            std::fs::remove_file(path)
        }

        fn now(&self) -> std::time::SystemTime {
            now()
        }

        fn modified(&self, path: &Path) -> std::io::Result<std::time::SystemTime> {
            let real = std::fs::symlink_metadata(path)?.modified();
            match self.written.borrow().get(path) {
                Some(Some(t)) => Ok(*t),
                Some(None) => Err(std::io::Error::other("no modification time")),
                None => real,
            }
        }
    }

    /// The pid of a temporary whose process has exited, and of one whose process runs.
    const EXITED: u32 = 4242;
    const RUNNING: u32 = 4343;

    fn recorder() -> Recorder {
        let r = Recorder::default();
        r.running.borrow_mut().insert(RUNNING);
        r
    }

    /// File `body` in the cache and return its digest.
    fn filed(cache: &Cache, tmp: &Path, body: &str) -> ContentHash {
        let hash = ContentHash::of_bytes(body.as_bytes());
        let src = tmp.join(format!("{}.src", &hash.as_str()[..8]));
        std::fs::write(&src, body).unwrap();
        cache.put_file(&src, &hash).unwrap();
        hash
    }

    /// Write `body` at `rel` under the cache root, as an interrupted write would leave it.
    fn left(cache: &Cache, rel: &str, body: &str) -> PathBuf {
        let p = cache.root().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    /// A temporary of a put or fetch, filed under the shard of `digest`.
    fn part(digest: &str, pid: u32) -> String {
        format!("sha256/{}/.{digest}.{pid}.part", &digest[..2])
    }

    fn on_disk(cache: &Cache) -> Vec<String> {
        let mut out: Vec<String> = files_under(cache.root())
            .iter()
            .map(|p| p.strip_prefix(cache.root()).unwrap().display().to_string())
            .collect();
        out.sort();
        out
    }

    fn live(hashes: &[&ContentHash]) -> BTreeSet<ContentHash> {
        hashes.iter().map(|h| (*h).clone()).collect()
    }

    const HAZARD: &str =
        "  Read the list first. This cache is shared by every yidam repository on this
  machine, and an artifact another one names looks exactly like an orphan from
  here. Most of the time that costs a re-fetch — but an artifact recorded
  `vault: none` is in a cache and nowhere else by decision, and deleting one
  deletes the only copy.
";

    const NOTHING_DELETED: &str =
        "Nothing was deleted. `yidam vault gc --yes` deletes the above.\n";

    /// The listing of an empty cache — no directory at all — is the same with and without
    /// `--yes`, and there is nothing for `--yes` to do. A digest the repository names that the
    /// cache does not hold still counts as named.
    #[test]
    fn gc_lists_an_empty_cache_and_has_nothing_to_remove() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let named = ContentHash::of_bytes(b"not cached");
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&named]), &[], &r).unwrap();

        let want = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n",
            cache.root().display()
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());

        let empty = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        assert_eq!(
            gc_listing(&empty, true),
            format!(
                "{}\n  0 artifacts named by this repository\n  nothing unreferenced.\n",
                cache.root().display()
            )
        );
    }

    /// A cache holding only what the repository names keeps all of it, `--yes` or not.
    #[test]
    fn gc_keeps_a_cache_of_only_live_objects_whole() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let a = filed(&cache, tmp.path(), "a paper");
        let b = filed(&cache, tmp.path(), "another paper");
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&a, &b]), &[], &r).unwrap();

        assert!(plan.removes_nothing());
        assert!(plan.writing.is_empty());
        let want = format!(
            "{}\n  2 artifacts named by this repository\n  nothing unreferenced.\n",
            cache.root().display()
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(on_disk(&cache), before);
    }

    /// Unreferenced objects are listed with their sizes, and only a run without `--yes` says
    /// nothing was deleted and why the list wants reading first.
    #[test]
    fn gc_lists_unreferenced_objects_as_a_run_prints_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let mut orphans = [
            filed(&cache, tmp.path(), "nothing names this"),
            filed(&cache, tmp.path(), "nor this, which is longer"),
        ];
        orphans.sort();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &recorder()).unwrap();

        let size = |h: &ContentHash| std::fs::metadata(cache.path_of(h)).unwrap().len();
        let listed = format!(
            "{}\n  1 artifact named by this repository\n  2 unreferenced, 43 bytes\n\n  \
             {}  {} bytes\n  {}  {} bytes\n\n",
            cache.root().display(),
            orphans[0],
            size(&orphans[0]),
            orphans[1],
            size(&orphans[1]),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}\n{HAZARD}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// Temporaries an interrupted write left are listed by their path under the cache root;
    /// with nothing unreferenced there is no hazard to state.
    #[test]
    fn gc_lists_stale_temporaries_as_a_run_prints_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = part(paper.as_str(), EXITED);
        left(&cache, &stale, "partial");
        left(&cache, &format!(".index.{EXITED}.packing"), "packed");
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &recorder()).unwrap();

        let listed = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n\n  \
             2 left by an interrupted write, 13 bytes\n\n  .index.{EXITED}.packing  6 bytes\n  \
             {stale}  7 bytes\n\n",
            cache.root().display(),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// A temporary still being written is counted, never listed by name, and on its own leaves
    /// `--yes` nothing to do.
    #[test]
    fn gc_counts_a_write_in_progress_and_leaves_it_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let writing = part(paper.as_str(), RUNNING);
        left(&cache, &writing, "still writing");
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();

        assert!(plan.stale.is_empty());
        assert_eq!(plan.writing.len(), 1);
        let want = format!(
            "{}\n  1 artifact named by this repository\n  nothing unreferenced.\n  \
             1 still being written by a running process, left alone\n",
            cache.root().display(),
        );
        assert_eq!(gc_listing(&plan, false), want);
        assert_eq!(gc_listing(&plan, true), want);
        assert!(reclaim(&plan, true, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(on_disk(&cache), before);
    }

    /// Everything at once: live, unreferenced, stale, still being written, and two files that
    /// are not temporaries at all.
    fn crowded(tmp: &Path) -> (Cache, BTreeSet<ContentHash>, ContentHash) {
        let cache = Cache::at(tmp.join("cache"));
        let paper = filed(&cache, tmp, "a paper");
        let orphan = filed(&cache, tmp, "nothing names this");
        left(&cache, &part(paper.as_str(), EXITED), "partial");
        left(
            &cache,
            &format!(".bundle.{EXITED}.packing"),
            "packed bundle",
        );
        left(&cache, &part(paper.as_str(), RUNNING), "still writing");
        left(&cache, "sha256/de/.deadbeef.9.part", "not ours");
        left(&cache, "notes.txt", "not ours");
        (cache, live(&[&paper]), orphan)
    }

    #[test]
    fn gc_lists_a_crowded_cache_as_a_run_prints_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, orphan) = crowded(tmp.path());
        let paper = live.iter().next().unwrap().clone();
        let plan = plan_gc(&cache, &live, &[], &recorder()).unwrap();

        let listed = format!(
            "{}\n  1 artifact named by this repository\n  1 unreferenced, 18 bytes\n\n  \
             {orphan}  18 bytes\n\n  2 left by an interrupted write, 20 bytes\n\n  \
             .bundle.{EXITED}.packing  13 bytes\n  {}  7 bytes\n\n  \
             1 still being written by a running process, left alone\n\n",
            cache.root().display(),
            part(paper.as_str(), EXITED),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}\n{HAZARD}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// **Without `--yes` nothing is removed**: the sweep is never asked to remove a file, and
    /// every file is still there.
    #[test]
    fn a_gc_without_yes_asks_the_sweep_to_remove_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, _) = crowded(tmp.path());
        let before = on_disk(&cache);
        let r = recorder();
        let plan = plan_gc(&cache, &live, &[], &r).unwrap();
        assert!(!plan.removes_nothing(), "the plan has something to remove");

        let mut emitted = 0;
        assert!(reclaim(&plan, false, &r, &mut |_| emitted += 1).is_none());
        assert_eq!(emitted, 0);
        assert!(r.removed.borrow().is_empty(), "{:?}", r.removed.borrow());
        assert_eq!(on_disk(&cache), before);
    }

    /// **With `--yes` exactly what the plan named is removed**: every removal asked for is a
    /// path the plan listed, every path it listed is asked for, and what it keeps — the live
    /// object, the write in progress, the files that are not temporaries — is all still there.
    #[test]
    fn a_gc_with_yes_removes_exactly_what_the_plan_names_and_nothing_live() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (cache, live, orphan) = crowded(tmp.path());
        let paper = live.iter().next().unwrap().clone();
        let r = recorder();
        let plan = plan_gc(&cache, &live, &[], &r).unwrap();

        let mut named: Vec<PathBuf> = plan
            .unreferenced
            .iter()
            .map(|(h, _)| cache.path_of(h))
            .chain(plan.stale.iter().map(|l| l.path.clone()))
            .collect();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        let mut asked = r.removed.borrow().clone();
        asked.sort();
        named.sort();
        assert_eq!(asked, named);
        assert_eq!(
            on_disk(&cache),
            [
                "notes.txt".to_string(),
                part(paper.as_str(), RUNNING),
                "sha256/de/.deadbeef.9.part".to_string(),
                format!("sha256/{}/{paper}", paper.shard()),
            ]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        assert_eq!(
            outcome.steps[..2],
            [
                GcStep::Removed(orphan, 18),
                GcStep::Reclaimed {
                    removed: 1,
                    freed: 18,
                    failed: 0
                }
            ]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 2 interrupted write(s), 20 bytes.\n"
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// A file that cannot be removed is reported, the sweep goes on to the rest, the counts
    /// leave it out, and the run fails naming how many are still there.
    #[test]
    fn a_gc_removal_that_fails_is_reported_and_the_sweep_goes_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let mut orphans = [
            filed(&cache, tmp.path(), "orphan one"),
            filed(&cache, tmp.path(), "orphan two"),
        ];
        orphans.sort();
        let stale = part(orphans[0].as_str(), EXITED);
        left(&cache, &stale, "partial");
        let r = Recorder {
            refuse: Some(cache.path_of(&orphans[0])),
            ..recorder()
        };
        let plan = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert_eq!(
            outcome.steps[..3],
            [
                GcStep::Unremoved {
                    hash: orphans[0].clone(),
                    error: "the disk said no".to_string()
                },
                GcStep::Removed(orphans[1].clone(), 10),
                GcStep::Reclaimed {
                    removed: 1,
                    freed: 10,
                    failed: 1
                },
            ]
        );
        assert_eq!(
            on_disk(&cache),
            vec![format!("sha256/{}/{}", orphans[0].shard(), orphans[0])]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 1 interrupted write(s), 7 bytes.\n"
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "1 could not be removed."
        );
    }

    /// **A run in which every removal failed does not read as one that removed something
    /// (#1864).** The artifact line and the temporaries' line each say how many could not be
    /// removed, and say nothing of it when none failed.
    #[test]
    fn a_gc_run_in_which_every_removal_failed_says_so_where_it_counts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let orphan = filed(&cache, tmp.path(), "orphan");
        let other = filed(&cache, tmp.path(), "another orphan");
        let stale = left(&cache, &part(orphan.as_str(), EXITED), "partial");
        let r = Recorder {
            refuse: Some(cache.path_of(&orphan)),
            refuse_also: vec![cache.path_of(&other), stale],
            ..recorder()
        };
        let plan = plan_gc(&cache, &live(&[]), &[], &r).unwrap();
        let mut said = Vec::new();
        let outcome = reclaim(&plan, true, &r, &mut |s| said.extend(gc_step_text(s))).unwrap();

        assert_eq!(
            said,
            ["Removed 0 artifact(s), 0 bytes; 2 could not be removed."]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 0 interrupted write(s), 0 bytes; 1 could not be removed.\n"
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "3 could not be removed."
        );
        assert_eq!(
            gc_step_text(&GcStep::Reclaimed {
                removed: 3,
                freed: 30,
                failed: 0
            })
            .as_deref(),
            Some("Removed 3 artifact(s), 30 bytes.")
        );
    }

    /// A stale temporary is asked about again just before it is removed: one whose pid a
    /// process took since the plan is left alone, and the summary says so.
    #[test]
    fn a_gc_spares_a_temporary_whose_pid_is_running_by_the_time_it_is_reached() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let plan = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();
        assert_eq!(plan.stale.len(), 1);

        r.running.borrow_mut().insert(EXITED);
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert!(r.removed.borrow().is_empty());
        assert!(stale.is_file());
        assert!(matches!(outcome.steps[..], [GcStep::Spared(_)]));
        assert_eq!(
            gc_summary(&plan, &outcome),
            "Removed 0 interrupted write(s), 0 bytes.\n\
             Left 1 alone: a running process now has its pid.\n"
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// The machine's own answer: a temporary named for this process is a write in progress.
    #[test]
    fn the_disk_reads_a_temporary_of_this_process_as_still_being_written() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let digest = ContentHash::of_bytes(b"x");
        left(&cache, &part(digest.as_str(), std::process::id()), "mine");
        let plan = plan_gc(&cache, &live(&[]), &[], &Disk).unwrap();
        assert!(plan.stale.is_empty());
        assert_eq!(plan.writing.len(), 1);
        assert!(plan.removes_nothing());
    }

    // ── gc in a file:// store (#1704) ────────────────────────────────────────

    fn declared(urls: &[(&str, &str)]) -> BTreeMap<String, vault::VaultConfig> {
        urls.iter()
            .map(|(name, url)| {
                let mut c = cfg("anyone", &[]);
                c.url = url.to_string();
                (name.to_string(), c)
            })
            .collect()
    }

    /// A store directory under `tmp`, declared as `[vault.default]`.
    fn store_in(tmp: &Path) -> (PathBuf, Vec<StoreDir>) {
        let root = tmp.join("store");
        std::fs::create_dir_all(&root).unwrap();
        let url = format!("file://{}", root.display());
        (root, store_dirs(&declared(&[("default", &url)])))
    }

    /// Write a store temporary for `digest`, as an interrupted put leaves it, and record when
    /// the recorder says it was written.
    fn left_in_store(
        r: &Recorder,
        root: &Path,
        digest: &str,
        pid: u32,
        written: Option<std::time::SystemTime>,
    ) -> PathBuf {
        let p = root.join(part(digest, pid));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "partial").unwrap();
        r.written.borrow_mut().insert(p.clone(), written);
        p
    }

    /// Every edge of the age rule at once: over a day is an interrupted write; exactly a day,
    /// under a day, in the future, and a time that cannot be read are all left.
    fn aged_store(tmp: &Path, r: &Recorder) -> (PathBuf, Vec<StoreDir>, PathBuf) {
        let (root, stores) = store_in(tmp);
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let old = left_in_store(r, &root, &digest, 1, Some(now() - hours(25)));
        left_in_store(r, &root, &digest, 2, Some(now() - hours(24)));
        left_in_store(r, &root, &digest, 3, Some(now() - hours(1)));
        left_in_store(r, &root, &digest, 4, Some(now() + hours(1)));
        left_in_store(r, &root, &digest, 5, None);
        // Old, and not a name `put` writes.
        let other = root.join(format!("sha256/{}/notes.txt", &digest[..2]));
        std::fs::write(&other, "not ours").unwrap();
        r.written
            .borrow_mut()
            .insert(other, Some(now() - hours(100)));
        (root, stores, old)
    }

    #[test]
    fn a_store_temporary_is_expired_only_when_strictly_older_than_a_day() {
        let at = now();
        let read = |t: std::time::SystemTime| expired(at, &Ok(t));
        assert!(read(at - hours(24) - std::time::Duration::from_secs(1)));
        assert!(!read(at - hours(24)), "exactly a day is left");
        assert!(!read(at - hours(23)));
        assert!(!read(at + hours(1)), "written in the future is left");
        assert!(!expired(at, &Err(std::io::Error::other("unreadable"))));
    }

    /// A store's temporaries are listed under the store's url and the vault that names it, by
    /// their path in the store; a file of another name is neither listed nor counted.
    #[test]
    fn gc_lists_a_store_temporary_by_its_age() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, old) = aged_store(tmp.path(), &r);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();

        assert_eq!(plan.stores.len(), 1);
        assert_eq!(
            plan.stores[0]
                .expired
                .iter()
                .map(|l| &l.path)
                .collect::<Vec<_>>(),
            [&old]
        );
        assert_eq!(plan.stores[0].recent.len(), 4);
        let listed = format!(
            "{}\n  0 artifacts named by this repository\n  nothing unreferenced.\n\n\
             file://{}  (vault `default`)\n  \
             1 left by an interrupted write over 24 hours ago, 7 bytes\n\n  {}  7 bytes\n\n  \
             4 not over 24 hours old, possibly a write in progress, left alone\n\n",
            cache.root().display(),
            root.display(),
            old.strip_prefix(&root).unwrap().display(),
        );
        assert_eq!(
            gc_listing(&plan, false),
            format!("{listed}{NOTHING_DELETED}")
        );
        assert_eq!(gc_listing(&plan, true), listed);
    }

    /// **Without `--yes` nothing in a store is removed.**
    #[test]
    fn a_gc_without_yes_removes_nothing_from_a_store() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, _) = aged_store(tmp.path(), &r);
        let before = files_under(&root);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert!(!plan.removes_nothing());

        assert!(reclaim(&plan, false, &r, &mut quiet).is_none());
        assert!(r.removed.borrow().is_empty());
        assert_eq!(files_under(&root), before);
    }

    /// **With `--yes` only the temporary over a day old goes**: the four the age rule leaves
    /// and the file of another name are all still there.
    #[test]
    fn a_gc_with_yes_removes_only_the_store_temporary_over_a_day_old() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores, old) = aged_store(tmp.path(), &r);
        let before = files_under(&root);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();

        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert_eq!(*r.removed.borrow(), [old.clone()]);
        let mut want = before;
        want.retain(|p| p != &old);
        assert_eq!(files_under(&root), want);
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 1 interrupted write(s) from file://{}, 7 bytes.\n",
                root.display()
            )
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// **The age is asked again just before each removal.** One temporary was rewritten since
    /// the plan, one cannot be read now, and one is gone because its put finished: none is
    /// removed, and none is a failure.
    #[test]
    fn a_gc_asks_a_store_temporary_its_age_again_before_removing_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let r = recorder();
        let (root, stores) = store_in(tmp.path());
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let day_old = Some(now() - hours(30));
        let rewritten = left_in_store(&r, &root, &digest, 1, day_old);
        let unread = left_in_store(&r, &root, &digest, 2, day_old);
        let finished = left_in_store(&r, &root, &digest, 3, day_old);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert_eq!(plan.stores[0].expired.len(), 3);

        r.written
            .borrow_mut()
            .insert(rewritten.clone(), Some(now() - hours(1)));
        r.written.borrow_mut().insert(unread.clone(), None);
        std::fs::remove_file(&finished).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert!(r.removed.borrow().is_empty(), "{:?}", r.removed.borrow());
        assert!(rewritten.is_file() && unread.is_file());
        assert!(
            matches!(
                outcome.steps[..],
                [GcStep::Renewed(_), GcStep::Renewed(_), GcStep::Finished(_)]
            ),
            "{:?}",
            outcome.steps
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 0 interrupted write(s) from file://{0}, 0 bytes.\n\
                 Left 3 in file://{0}: not over 24 hours old when reached, or already gone.\n",
                root.display()
            )
        );
        assert!(gc_verdict(outcome.failed(), 0).is_ok());
    }

    /// A store temporary that cannot be removed is named by its full path, and fails the run.
    #[test]
    fn a_store_temporary_that_cannot_be_removed_fails_the_run() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let (root, stores) = store_in(tmp.path());
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let mut r = recorder();
        let stuck = left_in_store(&r, &root, &digest, 1, Some(now() - hours(30)));
        r.refuse = Some(stuck.clone());
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();

        assert_eq!(
            outcome.steps,
            [GcStep::Unswept {
                name: stuck.display().to_string(),
                error: "the disk said no".to_string()
            }]
        );
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 0 interrupted write(s) from file://{}, 0 bytes; 1 could not be removed.\n",
                root.display()
            )
        );
        assert_eq!(
            gc_verdict(outcome.failed(), 0).unwrap_err().to_string(),
            "1 could not be removed."
        );
    }

    /// **A store inside another store counts only its own files.** Each step belongs to the
    /// store whose plan listed it, not to every store whose directory its path starts with:
    /// the outer store's line counts neither the inner store's removal nor its failure.
    #[test]
    fn a_store_inside_another_counts_only_its_own_temporaries() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let outer = tmp.path().join("vault");
        let inner = outer.join("sources");
        std::fs::create_dir_all(&inner).unwrap();
        let stores = store_dirs(&declared(&[
            ("default", &format!("file://{}", outer.display())),
            ("sources", &format!("file://{}", inner.display())),
        ]));
        assert_eq!(stores.len(), 2, "{stores:?}");
        let digest = ContentHash::of_bytes(b"a paper").as_str().to_string();
        let day_old = Some(now() - hours(30));
        let mut r = recorder();
        left_in_store(&r, &outer, &digest, 1, day_old);
        let theirs = left_in_store(&r, &inner, &digest, 2, day_old);
        std::fs::write(&theirs, "unfinished").unwrap();
        let stuck = left_in_store(&r, &inner, &digest, 3, day_old);
        r.refuse = Some(stuck);
        let plan = plan_gc(&cache, &live(&[]), &stores, &r).unwrap();
        assert_eq!(plan.stores[0].expired.len(), 1);
        assert_eq!(plan.stores[1].expired.len(), 2);

        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert_eq!(
            gc_summary(&plan, &outcome),
            format!(
                "Removed 1 interrupted write(s) from file://{}, 7 bytes.\n\
                 Removed 1 interrupted write(s) from file://{}, 10 bytes; 1 could not be removed.\n",
                outer.display(),
                inner.display()
            )
        );
    }

    /// **A clean store changes nothing in the listing**, and neither does a store whose
    /// directory does not exist: the cache's listing is what it was before #1704.
    #[test]
    fn a_clean_or_absent_store_adds_nothing_to_the_listing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let (root, mut stores) = store_in(tmp.path());
        let held = root.join(format!("sha256/{}/{paper}", paper.shard()));
        std::fs::create_dir_all(held.parent().unwrap()).unwrap();
        std::fs::write(&held, "a paper").unwrap();
        let absent = format!("file://{}", tmp.path().join("nowhere").display());
        stores.extend(store_dirs(&declared(&[("sources", &absent)])));
        assert_eq!(stores.len(), 2);

        let without = plan_gc(&cache, &live(&[&paper]), &[], &r).unwrap();
        let with = plan_gc(&cache, &live(&[&paper]), &stores, &r).unwrap();
        for yes in [false, true] {
            assert_eq!(gc_listing(&with, yes), gc_listing(&without, yes));
        }
        let outcome = reclaim(&with, true, &r, &mut quiet).unwrap();
        assert_eq!(
            gc_summary(&with, &outcome),
            "Removed 1 interrupted write(s), 7 bytes.\n"
        );
        assert!(gc_verdict(outcome.failed(), with.unreadable()).is_ok());
    }

    /// **Only a `file://` url is read, and each directory once.** A vault of an unknown scheme
    /// is skipped by its text; two vaults naming one directory, one of them by another
    /// spelling, are one store; a `file://` url that names no directory is kept, to be
    /// reported as a store that cannot be read.
    #[test]
    fn gc_reads_each_file_store_directory_once_and_no_other_scheme() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("store");
        std::fs::create_dir_all(&root).unwrap();
        let spelled = format!("file://{}", root.display());
        let respelled = format!("file://{}/../store", root.display());
        let dirs = store_dirs(&declared(&[
            ("a", &spelled),
            ("b", "ftp://example.invalid/vault"),
            ("c", &respelled),
            ("d", "file://relative/dir"),
        ]));

        assert_eq!(dirs.len(), 2, "{dirs:?}");
        assert_eq!(dirs[0].vaults, ["a", "c"]);
        assert_eq!(dirs[0].label, spelled);
        assert_eq!(dirs[0].root.as_ref().unwrap(), &root);
        assert_eq!(dirs[1].vaults, ["d"]);
        assert!(
            dirs[1].root.as_ref().unwrap_err().contains("absolute"),
            "{dirs:?}"
        );
    }

    /// **A store that cannot be read is listed with the reason and fails the run**, with or
    /// without `--yes`; the cache is still swept.
    #[cfg(unix)]
    #[test]
    fn a_store_that_cannot_be_read_is_listed_and_fails_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let paper = filed(&cache, tmp.path(), "a paper");
        let stale = left(&cache, &part(paper.as_str(), EXITED), "partial");
        let r = recorder();
        let (root, stores) = store_in(tmp.path());
        let sealed = root.join("sha256");
        std::fs::create_dir_all(&sealed).unwrap();
        std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o000)).unwrap();
        // As root a sealed directory stops nothing, and there is nothing to assert.
        let readable = std::fs::read_dir(&sealed).is_ok();
        let plan = plan_gc(&cache, &live(&[&paper]), &stores, &r);
        std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(0o755)).unwrap();
        if readable {
            return;
        }
        let plan = plan.unwrap();

        assert_eq!(plan.unreadable(), 1);
        let said = gc_listing(&plan, false);
        let head = format!(
            "\nfile://{}  (vault `default`)\n  could not be read: reading ",
            root.display()
        );
        assert!(said.contains(&head), "{said}");
        assert_eq!(
            gc_verdict(0, plan.unreadable()).unwrap_err().to_string(),
            "1 store could not be read."
        );
        let outcome = reclaim(&plan, true, &r, &mut quiet).unwrap();
        assert!(!stale.exists(), "the cache is still swept");
        assert_eq!(
            gc_verdict(outcome.failed(), plan.unreadable())
                .unwrap_err()
                .to_string(),
            "1 store could not be read."
        );
        assert_eq!(
            gc_verdict(2, 2).unwrap_err().to_string(),
            "2 could not be removed; 2 stores could not be read."
        );
    }

    // ── status through a fake transport (#1643) ──────────────────────────────

    /// What a status walk printed before its total, line for line.
    fn status_said(outcome: &StatusOutcome) -> String {
        outcome
            .steps
            .iter()
            .map(|s| format!("{}\n", status_step_text(s)))
            .collect()
    }

    /// Rot the bytes the cache files under `r`'s digest.
    fn rot(cache: &Cache, r: &Routed) {
        std::fs::write(cache.path_of(&r.a.hash), b"\0 not what the record names \0").unwrap();
    }

    #[test]
    fn a_status_without_remote_asks_the_cache_and_opens_no_store() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let planned = vec![
            named(&cache, tmp.path(), "here", None, true),
            named(&cache, tmp.path(), "gone", None, false),
        ];
        let (here, gone) = (planned[0].a.hash.clone(), planned[1].a.hash.clone());
        let plan = plan_status(&v, planned);
        let fake = Fake::default();
        let outcome = ask_status(&plan, false, &fake, &cache, &mut quiet);

        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert!(outcome.stopped.is_none());
        // Without `--remote` the store's column is still ten blank characters wide.
        assert_eq!(
            status_said(&outcome),
            format!(
                "default — anyone\n  \
                 cached{}{here}  .yidam/catalog/here.md\n  \
                 -{}{gone}  .yidam/catalog/gone.md\n\n",
                " ".repeat(14),
                " ".repeat(19),
            )
        );
        assert!(outcome.verdict().is_ok());
    }

    #[test]
    fn a_remote_status_says_what_each_store_holds_through_the_transport() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(&cache, tmp.path(), "stored", None, true),
            named(&cache, tmp.path(), "absent", Some("sources"), false),
        ];
        let (stored, absent) = (planned[0].a.hash.clone(), planned[1].a.hash.clone());
        let fake = Fake::default();
        fake.held.borrow_mut().insert(stored.clone());
        let plan = plan_status(&v, planned);
        let mut seen = Vec::new();
        let outcome = ask_status(&plan, true, &fake, &cache, &mut |s: &StatusStep| {
            seen.push(s.clone())
        });

        assert_eq!(
            seen, outcome.steps,
            "every answer is rendered as it is given"
        );
        assert_eq!(
            fake.calls(),
            [
                "open default".to_string(),
                format!("has default {}", &stored.as_str()[..8]),
                "open sources".to_string(),
                format!("has sources {}", &absent.as_str()[..8]),
            ]
        );
        assert_eq!(
            status_said(&outcome),
            format!(
                "default — anyone\n  \
                 cached    stored    {stored}  .yidam/catalog/stored.md\n\
                 \n\
                 sources — the sangha\n  \
                 -         absent    {absent}  .yidam/catalog/absent.md\n\
                 \n"
            )
        );
    }

    /// A transport whose store for one vault cannot be opened, as one with no credentials.
    struct DownFor(&'static str, Fake);

    impl Transport for DownFor {
        fn open(&self, name: &str, cfg: &vault::VaultConfig) -> Result<Box<dyn vault::Store>> {
            if name == self.0 {
                bail!("no credentials for `{name}`");
            }
            self.1.open(name, cfg)
        }
    }

    #[test]
    fn a_store_that_cannot_be_opened_stops_the_status_under_its_own_heading() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ]);
        let planned = vec![
            named(&cache, tmp.path(), "first", None, true),
            named(&cache, tmp.path(), "second", Some("sources"), true),
            named(&cache, tmp.path(), "kept", Some("none"), true),
        ];
        let first = planned[0].a.hash.clone();
        let plan = plan_status(&v, planned);
        let fake = Fake::default();
        let outcome = ask_status(
            &plan,
            true,
            &DownFor("sources", fake.clone()),
            &cache,
            &mut quiet,
        );

        let e = outcome.stopped.as_ref().expect("the walk stopped");
        assert_eq!(e.to_string(), "no credentials for `sources`");
        assert_eq!(
            status_said(&outcome),
            format!(
                "default — anyone\n  \
                 cached    absent    {first}  .yidam/catalog/first.md\n\
                 \n\
                 sources — the sangha\n"
            )
        );
        assert_eq!(fake.calls().len(), 2, "{:?}", fake.calls());
    }

    #[test]
    fn a_status_names_a_corrupt_cached_artifact_and_counts_it_in_its_error() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let planned = vec![
            named(&cache, tmp.path(), "rotted", None, true),
            named(&cache, tmp.path(), "whole", None, true),
        ];
        rot(&cache, &planned[0]);
        let rotted = planned[0].a.hash.clone();
        let plan = plan_status(&v, planned);
        let outcome = ask_status(&plan, false, &Fake::default(), &cache, &mut quiet);

        assert!(outcome.stopped.is_none());
        assert!(
            status_said(&outcome).contains(&format!(
                "\n  CORRUPT{}{rotted}  .yidam/catalog/rotted.md\n",
                " ".repeat(13)
            )),
            "{}",
            status_said(&outcome)
        );
        assert_eq!(outcome.corrupt(), 1);
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "1 cached artifact does not match the digest the corpus records."
        );
    }

    #[test]
    fn a_status_counts_a_corrupt_kept_local_artifact_with_a_corrupt_routed_one() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let planned = vec![
            named(&cache, tmp.path(), "routed", None, true),
            named(&cache, tmp.path(), "kept", Some("none"), true),
            named(&cache, tmp.path(), "fine", None, true),
        ];
        rot(&cache, &planned[0]);
        rot(&cache, &planned[1]);
        let kept = planned[1].a.hash.clone();
        let plan = plan_status(&v, planned);
        let outcome = ask_status(&plan, false, &Fake::default(), &cache, &mut quiet);

        assert!(
            status_said(&outcome).contains(&format!(
                "\n  CORRUPT   {kept} — the local cache and nowhere else (.yidam/catalog/kept.md)\n"
            )),
            "{}",
            status_said(&outcome)
        );
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "2 cached artifacts do not match the digest the corpus records."
        );
    }

    #[test]
    fn a_verify_says_one_corrupt_artifact_does_not_match_and_two_do_not() {
        assert_eq!(
            corrupt_verdict(1),
            "1 cached artifact does not match the name it is filed under. Delete it and fetch \
             again; the digest in the corpus is what is authoritative."
        );
        assert_eq!(
            corrupt_verdict(2),
            "2 cached artifacts do not match the name they are filed under. Delete them and \
             fetch again; the digest in the corpus is what is authoritative."
        );
    }

    #[test]
    fn a_status_asks_the_cache_about_a_kept_local_artifact_and_nothing_about_an_unrouted_one() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let mut unrouted = named(&cache, tmp.path(), "lost", None, true);
        unrouted.dest = Dest::Nowhere("no vault holds `catalog`".to_string());
        let lost = unrouted.a.hash.clone();
        let planned = vec![
            unrouted,
            named(&cache, tmp.path(), "kept-held", Some("none"), true),
            named(&cache, tmp.path(), "kept-lacking", Some("none"), false),
        ];
        let (held, lacking) = (planned[1].a.hash.clone(), planned[2].a.hash.clone());
        let plan = plan_status(&v, planned);
        assert!(plan.vaults.is_empty());
        let outcome = ask_status(&plan, true, &Fake::default(), &cache, &mut quiet);

        assert_eq!(
            status_said(&outcome),
            format!(
                "kept local (`vault: none`)\n  \
                 cached    {held} — the local cache and nowhere else (.yidam/catalog/kept-held.md)\n  \
                 -         {lacking} — the local cache and nowhere else (.yidam/catalog/kept-lacking.md)\n\
                 \n\
                 no route\n  \
                 {lost} — no vault holds `catalog` (.yidam/catalog/lost.md)\n\
                 \n"
            )
        );
        assert_eq!(outcome.corrupt(), 0);
    }

    #[test]
    fn an_empty_status_says_whether_the_corpus_or_the_narrowing_named_nothing() {
        assert_eq!(status_nothing(None), "The corpus names no artifacts.");
        assert_eq!(
            status_nothing(Some("sources")),
            "No artifact the corpus names is routed to `sources`."
        );
    }

    #[test]
    fn a_status_total_counts_every_artifact_in_the_plan_with_its_plural() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let one = plan_status(&v, vec![named(&cache, tmp.path(), "only", None, false)]);
        assert_eq!(
            status_summary(&one, None),
            "1 artifact named by the corpus\n"
        );
        let three = plan_status(
            &v,
            vec![
                named(&cache, tmp.path(), "a", None, false),
                named(&cache, tmp.path(), "b", Some("none"), false),
                named(&cache, tmp.path(), "c", None, false),
            ],
        );
        assert_eq!(
            status_summary(&three, Some("default")),
            "3 artifacts routed to `default`\n"
        );
    }

    // ── get through a fake transport (#1643) ─────────────────────────────────

    /// What a get fetch did: every step it handed on, and the error that stopped it.
    struct GetOutcome {
        steps: Vec<GetStep>,
        stopped: Option<anyhow::Error>,
    }

    fn run_get(
        plan: &GetPlan<'_>,
        route: impl FnOnce() -> Result<GetRoute>,
        transport: &dyn Transport,
        cache: &Cache,
    ) -> GetOutcome {
        let mut steps = Vec::new();
        let stopped = fetch_get(plan, route, transport, cache, &mut |s: &GetStep| {
            steps.push(s.clone())
        })
        .err();
        GetOutcome { steps, stopped }
    }

    /// What a get said, a line per step that says one, in the order it said them.
    fn get_said(outcome: &GetOutcome) -> Vec<String> {
        outcome.steps.iter().filter_map(get_step_text).collect()
    }

    /// The route a get takes for a digest no record names: every declared vault, in name order.
    fn every_vault(v: &Vaults) -> GetRoute {
        route_get(&ContentHash::of_bytes(b"unnamed"), v, None).unwrap()
    }

    /// A route that must not be read: the repository it would come from is not there.
    fn no_repository() -> Result<GetRoute> {
        bail!("not a yidam repository")
    }

    /// A transport under which `a` cannot be opened and `b` cannot be asked, each with an
    /// error of two lines, and every other vault is the fake's.
    struct Faulty(Fake);

    struct Deaf;

    impl Transport for Faulty {
        fn open(&self, name: &str, cfg: &vault::VaultConfig) -> Result<Box<dyn vault::Store>> {
            match name {
                "a" => bail!("no credentials for `a`\n  set YIDAM_VAULT_A_ACCESS_KEY_ID"),
                "b" => Ok(Box::new(Deaf)),
                _ => self.0.open(name, cfg),
            }
        }
    }

    impl vault::Store for Deaf {
        fn describe(&self) -> String {
            "deaf://b".to_string()
        }

        fn has(&self, _hash: &ContentHash) -> Result<bool> {
            bail!("connection reset\n  try again later")
        }

        fn get(&self, _hash: &ContentHash, _dest: &Path) -> Result<()> {
            unreachable!("a store that cannot be asked is never fetched from")
        }

        fn put(&self, _hash: &ContentHash, _src: &Path) -> Result<()> {
            unreachable!("a get puts nothing")
        }
    }

    fn abc() -> Vaults {
        vaults(&[
            ("a", "anyone", &["catalog"]),
            ("b", "anyone", &["index"]),
            ("c", "anyone", &["bundle"]),
        ])
    }

    #[test]
    fn a_get_plan_refuses_a_digest_that_does_not_parse_and_keeps_where_it_writes() {
        let refused = |s: &str| plan_get(s, None).map(|_| ()).unwrap_err().to_string();
        assert_eq!(
            refused("abc"),
            "not a sha256: expected 64 hex characters, got 3 in \"abc\""
        );
        let upper = "A".repeat(64);
        assert_eq!(
            refused(&upper),
            format!(
                "not a sha256: \"{upper}\" is uppercase; vault keys are lowercase hex — use {}",
                "a".repeat(64)
            )
        );

        let dest = Path::new("out/copy.pdf");
        let plan = plan_get(&format!("  {}\n", "a".repeat(64)), Some(dest)).unwrap();
        assert_eq!(plan.hash.as_str(), "a".repeat(64));
        assert_eq!(plan.out, Some(dest));
        assert_eq!(plan_get(&"b".repeat(64), None).unwrap().out, None);
    }

    #[test]
    fn a_get_route_asks_every_declared_vault_in_name_order_for_a_digest_no_record_names() {
        let v = vaults(&[
            ("sources", "the sangha", &["index"]),
            ("default", "anyone", &["catalog"]),
        ]);
        let route = route_get(&ContentHash::of_bytes(b"x"), &v, None).unwrap();
        let names: Vec<_> = route.asked.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["default", "sources"]);
        assert_eq!(route.asked[1].1, cfg("the sangha", &["index"]));
    }

    #[test]
    fn a_get_route_asks_only_the_vault_the_record_routes_to() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let by_kind = named(&cache, tmp.path(), "by-kind", None, false).a;
        let by_record = named(&cache, tmp.path(), "by-record", Some("sources"), false).a;
        assert_eq!(
            route_get(&by_kind.hash, &v, Some(&by_kind)).unwrap(),
            GetRoute {
                asked: vec![("default".to_string(), cfg("anyone", &["catalog"]))]
            }
        );
        assert_eq!(
            route_get(&by_record.hash, &v, Some(&by_record)).unwrap(),
            GetRoute {
                asked: vec![("sources".to_string(), cfg("the sangha", &["index"]))]
            }
        );
    }

    #[test]
    fn a_get_route_says_why_nothing_is_asked() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let refused = |v: &Vaults, a: Option<&vault::Named>, hash: &ContentHash| {
            route_get(hash, v, a).unwrap_err().to_string()
        };

        let bare = ContentHash::of_bytes(b"bare");
        assert_eq!(
            refused(&Vaults::default(), None, &bare),
            format!(
                "{bare} is not in the local cache, and this repository declares no vault to \
                 fetch it from.\n  \
                 Declare one in `.yidam/config.toml` — `yidam vault list` shows the shape."
            )
        );

        let kept = named(&cache, tmp.path(), "kept", Some("none"), false).a;
        assert_eq!(
            refused(&two_vaults(), Some(&kept), &kept.hash),
            format!(
                "{} is recorded as `vault: none` by .yidam/catalog/kept.md — the local cache \
                 and nowhere else — and it is not cached here.\n  \
                 Nothing will fetch it. Whoever has these bytes has to hand them over.",
                kept.hash
            )
        );

        let lost = named(&cache, tmp.path(), "lost", Some("elsewhere"), false).a;
        assert_eq!(
            refused(&two_vaults(), Some(&lost), &lost.hash),
            format!(
                "{} has no route: its record routes it to `elsewhere`, which \
                 `.yidam/config.toml` does not declare (declared: `default`, `sources`)",
                lost.hash
            )
        );
    }

    #[test]
    fn a_cached_get_reads_no_repository_and_asks_no_store() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let hash = named(&cache, tmp.path(), "held", None, true).a.hash;
        let plan = plan_get(hash.as_str(), None).unwrap();
        let fake = Fake::default();
        let outcome = run_get(&plan, no_repository, &fake, &cache);

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert_eq!(
            outcome.steps,
            [GetStep::Held, GetStep::At(cache.path_of(&hash))]
        );
        assert_eq!(
            get_said(&outcome),
            [cache.path_of(&hash).display().to_string()]
        );
    }

    #[test]
    fn a_cached_get_with_out_writes_a_copy_under_directories_it_makes_and_names_the_copy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let hash = named(&cache, tmp.path(), "pearl", None, true).a.hash;
        let dest = tmp.path().join("sub/dir/pearl-2009.pdf");
        let plan = plan_get(hash.as_str(), Some(&dest)).unwrap();
        let outcome = run_get(&plan, no_repository, &Fake::default(), &cache);

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(outcome.steps, [GetStep::Held, GetStep::At(dest.clone())]);
        assert_eq!(get_said(&outcome), [dest.display().to_string()]);
        assert_eq!(std::fs::read(&dest).unwrap(), b"pearl");
        assert!(cache.contains(&hash), "the cache keeps its own copy");
    }

    #[test]
    fn a_get_fetches_what_the_cache_lacks_from_the_first_vault_that_holds_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = two_vaults();
        let hash = ContentHash::of_bytes(b"only sources has it");
        // `sources` holds the bytes and `default` holds nothing, and both log to one list.
        let fake = Fake::default();
        fake.hold(&hash, b"only sources has it");
        let empty = Fake {
            calls: fake.calls.clone(),
            ..Fake::default()
        };
        struct Split(Fake, Fake);
        impl Transport for Split {
            fn open(&self, name: &str, c: &vault::VaultConfig) -> Result<Box<dyn vault::Store>> {
                match name {
                    "sources" => self.0.open(name, c),
                    _ => self.1.open(name, c),
                }
            }
        }
        let plan = plan_get(hash.as_str(), None).unwrap();
        let outcome = run_get(
            &plan,
            || Ok(every_vault(&v)),
            &Split(fake.clone(), empty),
            &cache,
        );

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            fake.calls(),
            [
                "open default".to_string(),
                format!("has default {}", h8(&hash)),
                "open sources".to_string(),
                format!("has sources {}", h8(&hash)),
                format!("get sources {}", h8(&hash)),
            ]
        );
        assert_eq!(
            outcome.steps,
            [
                GetStep::Passed("`default` (fake://default) does not hold it".to_string()),
                GetStep::Fetched {
                    hash: hash.clone(),
                    vault: "sources".to_string()
                },
                GetStep::At(cache.path_of(&hash)),
            ]
        );
        assert_eq!(
            get_said(&outcome),
            [
                format!("fetched {hash} from `sources`"),
                cache.path_of(&hash).display().to_string(),
            ]
        );
        assert_eq!(
            std::fs::read(cache.path_of(&hash)).unwrap(),
            b"only sources has it"
        );
        assert_eq!(files_under(cache.root()), [cache.path_of(&hash)]);
    }

    #[test]
    fn a_get_asks_no_vault_after_the_first_that_holds_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = abc();
        let hash = ContentHash::of_bytes(b"in every vault");
        // One fake serves `a`, `b` and `c`, so each of them holds the bytes.
        let fake = Fake::default();
        fake.hold(&hash, b"in every vault");
        let plan = plan_get(hash.as_str(), None).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &fake, &cache);

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            fake.calls(),
            [
                "open a".to_string(),
                format!("has a {}", h8(&hash)),
                format!("get a {}", h8(&hash)),
            ]
        );
        assert_eq!(
            get_said(&outcome),
            [
                format!("fetched {hash} from `a`"),
                cache.path_of(&hash).display().to_string(),
            ]
        );
    }

    #[test]
    fn a_get_passes_over_a_store_that_fails_and_fetches_from_the_next() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = abc();
        let hash = ContentHash::of_bytes(b"in c");
        let fake = Fake::default();
        fake.hold(&hash, b"in c");
        let plan = plan_get(hash.as_str(), None).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &Faulty(fake.clone()), &cache);

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            outcome.steps,
            [
                GetStep::Passed("`a` could not be opened: no credentials for `a`".to_string()),
                GetStep::Passed("`b` could not be asked: connection reset".to_string()),
                GetStep::Fetched {
                    hash: hash.clone(),
                    vault: "c".to_string()
                },
                GetStep::At(cache.path_of(&hash)),
            ]
        );
        assert_eq!(
            fake.calls(),
            [
                "open c".to_string(),
                format!("has c {}", h8(&hash)),
                format!("get c {}", h8(&hash)),
            ]
        );
        assert!(cache.contains(&hash));
    }

    #[test]
    fn a_get_in_no_vault_names_each_vault_it_asked_and_why_each_did_not_serve() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = abc();
        let hash = ContentHash::of_bytes(b"nowhere");
        let fake = Fake::default();
        let plan = plan_get(hash.as_str(), None).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &Faulty(fake.clone()), &cache);

        let e = outcome.stopped.as_ref().expect("the get stops");
        assert_eq!(
            e.to_string(),
            format!(
                "{hash} is in neither the local cache nor any vault that was asked.\n  \
                 `a` could not be opened: no credentials for `a`\n  \
                 `b` could not be asked: connection reset\n  \
                 `c` (fake://c) does not hold it"
            )
        );
        assert_eq!(e.chain().count(), 1, "{e:#}");
        assert_eq!(outcome.steps.len(), 3, "{:?}", outcome.steps);
        assert!(get_said(&outcome).is_empty());
        assert!(!cache.contains(&hash));
        assert!(files_under(cache.root()).is_empty());
    }

    #[test]
    fn a_get_whose_route_is_refused_opens_no_store_and_says_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let hash = ContentHash::of_bytes(b"unroutable");
        let plan = plan_get(hash.as_str(), Some(Path::new("never/written"))).unwrap();
        let fake = Fake::default();
        let outcome = run_get(
            &plan,
            || route_get(&hash, &Vaults::default(), None),
            &fake,
            &cache,
        );

        let e = outcome.stopped.expect("the get stops");
        assert!(
            e.to_string().contains("declares no vault to fetch it from"),
            "{e}"
        );
        assert!(outcome.steps.is_empty(), "{:?}", outcome.steps);
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
        assert!(!tmp.path().join("never").exists());
    }

    #[test]
    fn a_get_refuses_bytes_that_are_not_the_digest_and_caches_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let hash = ContentHash::of_bytes(b"the right bytes");
        let fake = Fake::default();
        fake.hold(&hash, b"the WRONG bytes");
        let dest = tmp.path().join("copy");
        let plan = plan_get(hash.as_str(), Some(&dest)).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &fake, &cache);

        let e = outcome.stopped.as_ref().expect("the get stops");
        assert_eq!(
            e.to_string(),
            format!(
                "vault `default` returned bytes that are not {hash}.\n  \
                 asked for {hash}\n  \
                 received {}\n  \
                 Nothing was cached. The store's copy is wrong, or something rewrote it.",
                ContentHash::of_bytes(b"the WRONG bytes")
            )
        );
        assert_eq!(e.chain().count(), 1, "{e:#}");
        assert!(outcome.steps.is_empty(), "{:?}", outcome.steps);
        assert!(!cache.contains(&hash));
        assert!(
            files_under(cache.root()).is_empty(),
            "nothing is left staged"
        );
        assert!(!dest.exists());
    }

    #[test]
    fn a_store_error_while_fetching_stops_the_get_in_the_store_s_own_words() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let hash = ContentHash::of_bytes(b"down");
        let fake = Fake {
            refuse: Some(hash.clone()),
            ..Fake::default()
        };
        fake.hold(&hash, b"down");
        let plan = plan_get(hash.as_str(), None).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &fake, &cache);

        let e = outcome.stopped.expect("the get stops");
        let chain: Vec<String> = e.chain().map(ToString::to_string).collect();
        assert_eq!(chain, ["the store is down"]);
        assert!(outcome.steps.is_empty(), "{:?}", outcome.steps);
        assert!(!cache.contains(&hash));
    }

    #[test]
    fn a_fetched_get_whose_copy_cannot_be_written_has_said_it_fetched_and_keeps_the_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let hash = ContentHash::of_bytes(b"fetched");
        let fake = Fake::default();
        fake.hold(&hash, b"fetched");
        // A file where the copy's directory would be.
        let blocker = tmp.path().join("blocker");
        std::fs::write(&blocker, b"").unwrap();
        let dest = blocker.join("copy");
        let plan = plan_get(hash.as_str(), Some(&dest)).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &fake, &cache);

        let e = outcome.stopped.as_ref().expect("the get stops");
        assert_eq!(e.to_string(), format!("creating {}", blocker.display()));
        assert_eq!(
            get_said(&outcome),
            [format!("fetched {hash} from `default`")]
        );
        assert!(cache.contains(&hash));
    }

    #[test]
    fn a_fetched_get_with_out_names_the_copy_after_the_fetched_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[("default", "anyone", &[])]);
        let hash = ContentHash::of_bytes(b"to copy");
        let fake = Fake::default();
        fake.hold(&hash, b"to copy");
        let dest = tmp.path().join("copy.txt");
        let plan = plan_get(hash.as_str(), Some(&dest)).unwrap();
        let outcome = run_get(&plan, || Ok(every_vault(&v)), &fake, &cache);

        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            get_said(&outcome),
            [
                format!("fetched {hash} from `default`"),
                dest.display().to_string()
            ]
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"to copy");
        assert!(cache.contains(&hash));
    }

    // ── list through a fake transport (#1643) ────────────────────────────────

    /// What a list open did: every step it handed on, in order, and what it returned.
    fn run_list(plan: &ListPlan<'_>, transport: &dyn Transport) -> Vec<ListStep> {
        let mut emitted = Vec::new();
        let returned = open_list(plan, transport, &mut |s: &ListStep| emitted.push(s.clone()));
        assert_eq!(emitted, returned, "each step is handed on as it is taken");
        returned
    }

    fn list_step(
        name: &str,
        audience: &str,
        holds: &str,
        routed: usize,
        store: Opened,
    ) -> ListStep {
        ListStep {
            name: name.to_string(),
            url: "file:///nowhere".to_string(),
            audience: audience.to_string(),
            holds: holds.to_string(),
            routed,
            store,
        }
    }

    #[test]
    fn a_list_plan_counts_what_routes_to_each_vault_in_name_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("sources", "the sangha", &["index"]),
            ("default", "anyone", &["catalog"]),
            ("unused", "nobody", &["bundle"]),
        ]);
        let mut routed = vec![
            named(&cache, tmp.path(), "one", None, false),
            named(&cache, tmp.path(), "two", Some("sources"), false),
            named(&cache, tmp.path(), "three", None, false),
            named(&cache, tmp.path(), "four", Some("sources"), false),
            named(&cache, tmp.path(), "five", None, false),
            named(&cache, tmp.path(), "kept", Some("none"), false),
        ];
        let mut lost = named(&cache, tmp.path(), "lost", None, false);
        lost.dest = Dest::Nowhere("no vault holds it".to_string());
        routed.push(lost);

        let plan = plan_list(&v, &routed);
        let said: Vec<_> = plan
            .vaults
            .iter()
            .map(|l| (l.name, l.routed, l.cfg.clone()))
            .collect();
        assert_eq!(
            said,
            [
                ("default", 3, cfg("anyone", &["catalog"])),
                ("sources", 2, cfg("the sangha", &["index"])),
                ("unused", 0, cfg("nobody", &["bundle"])),
            ]
        );
    }

    #[test]
    fn a_list_opens_every_vault_in_name_order_and_one_that_does_not_open_stops_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = abc();
        let routed = vec![
            named(&cache, tmp.path(), "to-c", Some("c"), false),
            named(&cache, tmp.path(), "to-a", Some("a"), false),
            named(&cache, tmp.path(), "to-c-too", Some("c"), false),
        ];
        let plan = plan_list(&v, &routed);
        let fake = Fake::default();
        let steps = run_list(&plan, &Faulty(fake.clone()));

        assert_eq!(
            steps,
            [
                list_step(
                    "a",
                    "anyone",
                    "catalog",
                    1,
                    Opened::Unusable(
                        "no credentials for `a`\n  set YIDAM_VAULT_A_ACCESS_KEY_ID".to_string()
                    )
                ),
                list_step("b", "anyone", "index", 0, Opened::Ready),
                list_step("c", "anyone", "bundle", 2, Opened::Ready),
            ]
        );
        // `b` opens a store that is never asked anything; only `c` reaches the fake.
        assert_eq!(fake.calls(), ["open c"]);
    }

    #[test]
    fn a_list_step_prints_its_vault_as_a_block_with_a_blank_line_under_it() {
        assert_eq!(
            list_step_text(&list_step("default", "anyone", "catalog", 1, Opened::Ready)),
            "default\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     catalog\n\
             \x20 routed    1 artifact the corpus names\n\
             \x20 store     ready\n\
             \n"
        );
        assert_eq!(
            list_step_text(&list_step(
                "sources",
                "the sangha",
                "everything",
                0,
                Opened::Ready
            )),
            "sources\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  the sangha\n\
             \x20 holds     everything\n\
             \x20 routed    0 artifacts the corpus names\n\
             \x20 store     ready\n\
             \n"
        );
    }

    #[test]
    fn a_list_step_whose_store_did_not_open_says_why_under_the_store_line() {
        let step = list_step(
            "a",
            "anyone",
            "index, bundle",
            2,
            Opened::Unusable("no credentials for `a`\n  set this  \n\tor that".to_string()),
        );
        assert_eq!(
            list_step_text(&step),
            "a\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     index, bundle\n\
             \x20 routed    2 artifacts the corpus names\n\
             \x20 store     unusable — no credentials for `a`\n\
             \x20           set this\n\
             \x20           or that\n\
             \n"
        );
        let one_line = list_step("a", "anyone", "index", 2, Opened::Unusable("down".into()));
        assert_eq!(
            list_step_text(&one_line),
            "a\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     index\n\
             \x20 routed    2 artifacts the corpus names\n\
             \x20 store     unusable — down\n\
             \n"
        );
    }

    #[test]
    fn a_list_with_no_vault_says_where_artifacts_are_kept_and_shows_the_shape() {
        assert_eq!(
            list_unconfigured(Path::new("/var/cache/yidam")),
            "No vault configured.\n\
             \n\
             \x20 Artifacts are kept in the local cache at /var/cache/yidam and go nowhere else.\n\
             \x20 Declare a store in `.yidam/config.toml` to keep them somewhere durable:\n\
             \n\
             \x20   [vault.default]\n\
             \x20   url      = \"file:///mnt/archive/yidam\"\n\
             \x20   audience = \"Who can read this store, and why that is acceptable.\"\n\
             \n\
             \x20 A second vault declares `holds` — one of catalog, index, embeddings, bundle — \
             and so does the first.\n"
        );
        assert_eq!(
            list_cache_line(Path::new("/var/cache/yidam")),
            "  cache     /var/cache/yidam"
        );
    }

    // ── verify against a real cache directory (#1643) ────────────────────────

    /// What a verify check did: every step it handed on, and the error that stopped it.
    fn run_verify(plan: &VerifyPlan<'_>) -> VerifyOutcome {
        let mut emitted = Vec::new();
        let outcome = check_verify(plan, &mut |s: &VerifyStep| emitted.push(s.clone()));
        assert_eq!(
            emitted, outcome.steps,
            "each step is handed on as it is taken"
        );
        outcome
    }

    /// File `body` in `cache` under its own digest.
    fn cache_bytes(cache: &Cache, tmp: &Path, body: &[u8]) -> ContentHash {
        let hash = ContentHash::of_bytes(body);
        let src = tmp.join(format!("{}.src", &hash.as_str()[..8]));
        std::fs::write(&src, body).unwrap();
        cache.put_file(&src, &hash).unwrap();
        hash
    }

    /// Three digests in the cache's order, each filed under its own bytes.
    fn three_cached(cache: &Cache, tmp: &Path) -> [ContentHash; 3] {
        let mut hashes =
            [b"first".as_slice(), b"second", b"third"].map(|body| cache_bytes(cache, tmp, body));
        hashes.sort();
        hashes
    }

    #[test]
    fn a_verify_plan_lists_every_cached_artifact_in_the_cache_s_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        assert_eq!(plan_verify(&cache).unwrap().entries, Vec::new());

        let [x, y, z] = three_cached(&cache, tmp.path());
        // A rotted artifact is still listed: the plan reads no bytes.
        std::fs::write(cache.path_of(&y), b"rotted").unwrap();
        assert_eq!(plan_verify(&cache).unwrap().entries, [x, y, z]);
    }

    #[test]
    fn a_verify_check_says_what_each_artifact_is_in_the_order_it_meets_them() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, z] = three_cached(&cache, tmp.path());
        let plan = plan_verify(&cache).unwrap();
        // After the listing: `x` goes missing and `z` rots.
        std::fs::remove_file(cache.path_of(&x)).unwrap();
        std::fs::write(cache.path_of(&z), b"rotted").unwrap();

        let outcome = run_verify(&plan);
        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(
            outcome.steps,
            [
                VerifyStep::Vanished(x.clone()),
                VerifyStep::Intact(y),
                VerifyStep::Corrupt {
                    expected: z.clone(),
                    found: ContentHash::of_bytes(b"rotted"),
                },
            ]
        );
        let said: Vec<_> = outcome.steps.iter().filter_map(verify_step_text).collect();
        assert_eq!(
            said,
            [format!("warning: {x} disappeared while being verified")]
        );
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "1 cached artifact does not match the name it is filed under. Delete it and fetch \
             again; the digest in the corpus is what is authoritative."
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_verify_that_cannot_read_an_artifact_stops_there_with_what_it_found_before() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, z] = three_cached(&cache, tmp.path());
        std::fs::write(cache.path_of(&z), b"rotted").unwrap();
        let locked = cache.path_of(&y);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&locked).is_ok() {
            // Running as a user no permission stops; there is nothing to hold here.
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }

        let outcome = run_verify(&plan_verify(&cache).unwrap());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(outcome.steps, [VerifyStep::Intact(x)]);
        assert_eq!(
            outcome.stopped.map(|e| e.to_string()),
            Some(format!("opening {} to hash", locked.display()))
        );
    }

    #[test]
    fn a_verify_summary_counts_every_listed_artifact_and_says_all_are_intact() {
        let cache = Cache::at("/var/cache/yidam");
        let [x, y, z] = [b"x".as_slice(), b"y", b"z"].map(ContentHash::of_bytes);
        let one = VerifyPlan {
            cache: &cache,
            entries: vec![x.clone()],
            misplaced: vec![],
        };
        let intact = VerifyOutcome {
            steps: vec![VerifyStep::Intact(x.clone())],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&one, &intact),
            "1 artifact at /var/cache/yidam\nAll intact.\n"
        );
        assert!(intact.verdict().is_ok());

        // One that went missing is still counted, and is not corruption.
        let three = VerifyPlan {
            cache: &cache,
            entries: vec![x.clone(), y.clone(), z.clone()],
            misplaced: vec![],
        };
        let vanished = VerifyOutcome {
            steps: vec![
                VerifyStep::Intact(x),
                VerifyStep::Vanished(y),
                VerifyStep::Intact(z),
            ],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&three, &vanished),
            "3 artifacts at /var/cache/yidam\nAll intact.\n"
        );
        assert!(vanished.verdict().is_ok());
    }

    #[test]
    fn a_verify_summary_names_each_corrupt_artifact_and_what_it_hashes_to() {
        let cache = Cache::at("/var/cache/yidam");
        let [w, x, y, z] = [b"w".as_slice(), b"x", b"y", b"z"].map(ContentHash::of_bytes);
        let plan = VerifyPlan {
            cache: &cache,
            entries: vec![w.clone(), x.clone(), y.clone()],
            misplaced: vec![],
        };
        let outcome = VerifyOutcome {
            steps: vec![
                VerifyStep::Corrupt {
                    expected: w.clone(),
                    found: z.clone(),
                },
                VerifyStep::Intact(x.clone()),
                VerifyStep::Corrupt {
                    expected: y.clone(),
                    found: x.clone(),
                },
            ],
            stopped: None,
        };
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!(
                "3 artifacts at /var/cache/yidam\n\
                 \n\
                 corrupt  {w}\n\
                 \x20        hashes to {z}\n\
                 corrupt  {y}\n\
                 \x20        hashes to {x}\n"
            )
        );
        assert_eq!(
            outcome.verdict().unwrap_err().to_string(),
            "2 cached artifacts do not match the name they are filed under. Delete them and \
             fetch again; the digest in the corpus is what is authoritative."
        );
    }

    #[test]
    fn verify_says_a_missing_artifact_on_stderr_and_an_empty_cache_on_stdout() {
        let x = ContentHash::of_bytes(b"x");
        assert_eq!(
            verify_step_text(&VerifyStep::Vanished(x.clone())),
            Some(format!("warning: {x} disappeared while being verified"))
        );
        assert_eq!(verify_step_text(&VerifyStep::Intact(x.clone())), None);
        assert_eq!(
            verify_step_text(&VerifyStep::Corrupt {
                expected: x.clone(),
                found: x,
            }),
            None
        );
        assert_eq!(
            verify_nothing(&Cache::at("/var/cache/yidam")),
            "Nothing cached at /var/cache/yidam."
        );
    }

    /// Write `bytes` at `sha256/<a shard not its own>/<hash>`, and return that path relative to
    /// the cache.
    fn misfile(cache: &Cache, hash: &ContentHash, bytes: &[u8]) -> String {
        let shard = if hash.shard() == "00" { "01" } else { "00" };
        let rel = format!("sha256/{shard}/{hash}");
        let at = cache.root().join(&rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, bytes).unwrap();
        rel
    }

    /// **A misfiled digest is not an artifact (#1898).** It is neither counted nor hashed nor
    /// said to have disappeared; it is named in a line of its own, under the verdict on the
    /// artifacts, whether that verdict is intact or not, and it does not decide the exit.
    #[test]
    fn a_verify_names_a_misfiled_digest_on_its_own_line_and_counts_only_artifacts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let x = cache_bytes(&cache, tmp.path(), b"filed once, correctly");
        // The same digest again under another shard, and a second digest only there, rotted.
        let again = misfile(&cache, &x, b"filed once, correctly");
        let lone = ContentHash::of_bytes(b"only ever misfiled");
        let rotted = misfile(&cache, &lone, b"not what its name says");

        let plan = plan_verify(&cache).unwrap();
        assert_eq!(plan.entries, [x.clone()]);
        let outcome = run_verify(&plan);
        assert!(outcome.stopped.is_none(), "{:?}", outcome.stopped);
        assert_eq!(outcome.steps, [VerifyStep::Intact(x.clone())]);
        assert_eq!(
            outcome.steps.iter().filter_map(verify_step_text).count(),
            0,
            "nothing disappeared"
        );
        let mut lines = [again.clone(), rotted.clone()];
        lines.sort();
        let [first, second] = lines.map(|rel| {
            format!(
                "misplaced  {rel}: not filed under its own shard, so not counted as an artifact\n"
            )
        });
        let root = cache.root().display().to_string();
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!("1 artifact at {root}\nAll intact.\n\n{first}{second}")
        );
        assert!(outcome.verdict().is_ok());

        // Rot the artifact itself: the misplaced lines are still said, under the corruption.
        std::fs::write(cache.path_of(&x), b"rotted").unwrap();
        let plan = plan_verify(&cache).unwrap();
        let outcome = run_verify(&plan);
        let found = ContentHash::of_bytes(b"rotted");
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!(
                "1 artifact at {root}\n\ncorrupt  {x}\n         hashes to {found}\n\n\
                 {first}{second}"
            )
        );
        assert!(outcome.verdict().is_err());

        // And with no artifact at all, nothing is called intact.
        std::fs::remove_file(cache.path_of(&x)).unwrap();
        let plan = plan_verify(&cache).unwrap();
        let outcome = run_verify(&plan);
        assert_eq!(
            verify_summary(&plan, &outcome),
            format!("0 artifacts at {root}\n\n{first}{second}")
        );
        assert!(outcome.verdict().is_ok());
    }

    /// `disappeared while being verified` is for a file the listing found and the check did
    /// not (#1898): said for that one, and not for a misfiled digest beside it.
    #[test]
    fn a_verify_says_disappeared_only_for_an_artifact_gone_since_the_listing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let [x, y, _] = three_cached(&cache, tmp.path());
        let stray = ContentHash::of_bytes(b"misfiled");
        misfile(&cache, &stray, b"misfiled");

        let plan = plan_verify(&cache).unwrap();
        std::fs::remove_file(cache.path_of(&y)).unwrap();
        let outcome = run_verify(&plan);
        let said: Vec<_> = outcome.steps.iter().filter_map(verify_step_text).collect();
        assert_eq!(
            said,
            [format!("warning: {y} disappeared while being verified")]
        );
        assert_eq!(outcome.steps[0], VerifyStep::Intact(x));
        assert_eq!(outcome.steps.len(), 3);
    }

    // ── materialize through a fake working tree (#1643) ──────────────────────

    /// One artifact the catalog entry at `.yidam/catalog/<entry>.md` names, whose bytes are
    /// `body`, with the media type it records.
    fn artifact(entry: &str, body: &str, media_type: Option<&str>) -> vault::Named {
        vault::Named {
            hash: ContentHash::of_bytes(body.as_bytes()),
            kind: "catalog".to_string(),
            rel: format!(".yidam/catalog/{entry}.md"),
            vault: None,
            redistributable: None,
            bytes: None,
            media_type: media_type.map(str::to_string),
        }
    }

    /// Every file name the plan places, in the plan's order, and `-` for an uncached artifact.
    fn names_placed(plan: &MaterializePlan) -> Vec<String> {
        plan.items
            .iter()
            .map(|i| match i {
                MaterializeItem::Uncached(_) => "-".to_string(),
                MaterializeItem::Place(p) => p.shown.display().to_string(),
            })
            .collect()
    }

    #[test]
    fn a_materialize_plan_admits_only_the_entry_named_and_writes_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let paper = artifact("paper", "a paper", Some("application/pdf"));
        let other = artifact("other", "another", Some("text/csv"));
        filed(&cache, tmp.path(), "a paper");
        filed(&cache, tmp.path(), "another");
        let named = [paper.clone(), other];

        let plan = plan_materialize(&root, &named, &cache, Some("paper"));
        assert_eq!(
            plan.items,
            vec![MaterializeItem::Place(Placement {
                dir: root.join(".yidam/vault/paper"),
                dest: root.join(".yidam/vault/paper/paper.pdf"),
                src: cache.path_of(&paper.hash),
                shown: PathBuf::from(".yidam/vault/paper/paper.pdf"),
            })]
        );
        assert_eq!(
            names_placed(&plan_materialize(&root, &named, &cache, None)),
            [
                ".yidam/vault/paper/paper.pdf",
                ".yidam/vault/other/other.csv"
            ]
        );
        // An entry no artifact belongs to admits nothing, and that is a plan, not an error.
        assert_eq!(
            plan_materialize(&root, &named, &cache, Some("absent")).items,
            []
        );
        assert!(!root.exists(), "a plan writes nothing");
    }

    #[test]
    fn a_materialize_plan_names_each_artifact_the_cache_lacks_in_the_corpus_s_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let lacking = artifact("first", "not fetched", None);
        let held = artifact("second", "fetched", None);
        filed(&cache, tmp.path(), "fetched");
        let also_lacking = artifact("second", "a reading not fetched", Some("text/plain"));

        let plan = plan_materialize(
            &root,
            &[lacking.clone(), held, also_lacking.clone()],
            &cache,
            None,
        );
        assert_eq!(plan.items[0], MaterializeItem::Uncached(lacking.hash));
        assert_eq!(names_placed(&plan)[1], ".yidam/vault/second/second.bin");
        assert_eq!(plan.items[2], MaterializeItem::Uncached(also_lacking.hash));
    }

    /// **The digest is added only where two files of one entry would share a name.** Two PDFs
    /// of one entry each get the first eight characters of their digest, its plain-text reading
    /// keeps the clean name because it is the only `.txt`, and a PDF of another entry keeps its
    /// clean name too. An artifact the cache lacks still counts as a sibling, so a name does not
    /// change when the other one is fetched.
    #[test]
    fn a_materialize_plan_adds_the_digest_only_where_one_entry_has_two_of_an_extension() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let root = tmp.path().join("repo");
        let one = artifact("pearl-2009", "first pdf", Some("application/pdf"));
        let two = artifact("pearl-2009", "second pdf", Some("application/pdf"));
        let reading = artifact("pearl-2009", "the text", Some("text/plain; charset=utf-8"));
        let alone = artifact("rubin-1976", "a lone pdf", Some("application/pdf"));
        let unfetched = artifact("rubin-1976", "an unfetched pdf", Some("application/pdf"));
        for body in ["first pdf", "second pdf", "the text", "a lone pdf"] {
            filed(&cache, tmp.path(), body);
        }
        let named = [
            one.clone(),
            two.clone(),
            reading,
            alone.clone(),
            unfetched.clone(),
        ];

        let plan = plan_materialize(&root, &named, &cache, None);
        assert_eq!(
            names_placed(&plan),
            [
                format!(
                    ".yidam/vault/pearl-2009/pearl-2009-{}.pdf",
                    &one.hash.as_str()[..8]
                ),
                format!(
                    ".yidam/vault/pearl-2009/pearl-2009-{}.pdf",
                    &two.hash.as_str()[..8]
                ),
                ".yidam/vault/pearl-2009/pearl-2009.txt".to_string(),
                format!(
                    ".yidam/vault/rubin-1976/rubin-1976-{}.pdf",
                    &alone.hash.as_str()[..8]
                ),
                "-".to_string(),
            ]
        );

        // Without the uncached sibling the lone PDF keeps the clean name.
        let plan = plan_materialize(&root, &named[..4], &cache, None);
        assert_eq!(
            names_placed(&plan)[3],
            ".yidam/vault/rubin-1976/rubin-1976.pdf"
        );
    }

    #[test]
    fn extension_for_reads_the_type_before_its_parameters_and_calls_the_rest_bin() {
        for (media_type, ext) in [
            (Some("application/pdf"), "pdf"),
            (Some("text/csv"), "csv"),
            (Some("application/json"), "json"),
            (Some("text/plain"), "txt"),
            (Some("text/plain; charset=utf-8"), "txt"),
            (Some(" text/html ; charset=utf-8"), "html"),
            (Some("application/zip"), "zip"),
            (Some("application/gzip"), "gz"),
            (Some("application/x-gzip"), "gz"),
            (Some("text/markdown"), "md"),
            (Some("Application/PDF"), "bin"),
            (Some("application/x-nobody-listed-this"), "bin"),
            (Some(""), "bin"),
            (None, "bin"),
        ] {
            assert_eq!(extension_for(media_type), ext, "for {media_type:?}");
        }
    }

    /// A working tree that holds nothing but what it is told, records every write it is asked
    /// for, and refuses where it is told to. Like the disk, a hardlink or a copy onto a path that
    /// is already there is refused.
    #[derive(Default)]
    struct Tree {
        calls: RefCell<Vec<String>>,
        present: RefCell<BTreeSet<PathBuf>>,
        /// A path that is present but that `exists` does not see, as a dangling symlink is not.
        unseen: Option<PathBuf>,
        /// The directory that cannot be made.
        no_dir: Option<PathBuf>,
        /// The path that cannot be removed.
        stuck: Option<PathBuf>,
        /// Every hardlink is refused, as one across filesystems is.
        no_link: bool,
        /// The destination a copy cannot be written to.
        no_copy: Option<PathBuf>,
    }

    impl Tree {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn log(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }
    }

    impl Placer for Tree {
        fn create_dir_all(&self, dir: &Path) -> std::io::Result<()> {
            self.log(format!("mkdir {}", dir.display()));
            if self.no_dir.as_deref() == Some(dir) {
                return Err(std::io::Error::other("the disk said no"));
            }
            Ok(())
        }

        fn exists(&self, path: &Path) -> bool {
            self.unseen.as_deref() != Some(path) && self.present.borrow().contains(path)
        }

        fn remove(&self, path: &Path) -> std::io::Result<()> {
            self.log(format!("rm {}", path.display()));
            if self.stuck.as_deref() == Some(path) {
                return Err(std::io::Error::other("the disk said no"));
            }
            self.present.borrow_mut().remove(path);
            Ok(())
        }

        fn hard_link(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
            self.log(format!("ln {} {}", src.display(), dest.display()));
            if self.no_link {
                return Err(std::io::Error::other("cross-device link"));
            }
            if !self.present.borrow_mut().insert(dest.to_path_buf()) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            Ok(())
        }

        fn copy(&self, src: &Path, dest: &Path) -> std::io::Result<()> {
            self.log(format!("cp {} {}", src.display(), dest.display()));
            if self.no_copy.as_deref() == Some(dest) {
                return Err(std::io::Error::other("the disk said no"));
            }
            if !self.present.borrow_mut().insert(dest.to_path_buf()) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            Ok(())
        }
    }

    /// A placement of the cached artifact `/cache/<name>` at `.yidam/vault/<slug>/<name>`
    /// under `/repo`.
    fn placing(slug: &str, name: &str) -> MaterializeItem {
        let shown = PathBuf::from(format!(".yidam/vault/{slug}/{name}"));
        MaterializeItem::Place(Placement {
            dir: PathBuf::from(format!("/repo/.yidam/vault/{slug}")),
            dest: Path::new("/repo").join(&shown),
            src: PathBuf::from(format!("/cache/{name}")),
            shown,
        })
    }

    fn placed(shown: &str, by: PlacedBy, replaced: bool) -> MaterializeStep {
        MaterializeStep::Placed {
            shown: PathBuf::from(shown),
            by,
            replaced,
        }
    }

    /// Run a placement against `tree`, collecting what it hands on as it goes.
    fn run_placement(
        plan: &MaterializePlan,
        tree: &Tree,
    ) -> (MaterializeOutcome, Vec<MaterializeStep>) {
        let mut emitted = Vec::new();
        let outcome = place_materialize(plan, tree, &mut |s| emitted.push(s.clone()));
        (outcome, emitted)
    }

    #[test]
    fn a_placement_links_each_cached_artifact_and_writes_nothing_for_an_uncached_one() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                MaterializeItem::Uncached(lacking.clone()),
                placing("b", "b.csv"),
            ],
        };
        let tree = Tree::default();
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false),
                MaterializeStep::Uncached(lacking),
                placed(".yidam/vault/b/b.csv", PlacedBy::Linked, false),
            ]
        );
        assert_eq!(
            emitted, outcome.steps,
            "each step is handed on as it is taken"
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "ln /cache/b.csv /repo/.yidam/vault/b/b.csv",
            ]
        );
        assert_eq!((outcome.materialized(), outcome.uncached()), (2, 1));
    }

    #[test]
    fn a_placement_copies_where_the_hardlink_is_refused() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf")],
        };
        let tree = Tree {
            no_link: true,
            ..Tree::default()
        };
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, false)]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **What is already at a destination is removed before the link**, and the step says so.
    #[test]
    fn a_placement_replaces_what_is_already_at_the_destination() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree::default();
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, true),
                placed(".yidam/vault/b/b.pdf", PlacedBy::Linked, false),
            ]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "rm /repo/.yidam/vault/a/a.pdf",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "ln /cache/b.pdf /repo/.yidam/vault/b/b.pdf",
            ]
        );
    }

    /// **A destination that cannot be removed ends the placement there, naming it (#1916).**
    /// What is there may be a hardlink to another cached artifact, so neither a link nor a copy
    /// is attempted over it, and nothing after it is asked for.
    #[test]
    fn a_placement_whose_destination_cannot_be_removed_stops_there_and_writes_nothing_over_it() {
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                placing("b", "b.pdf"),
                placing("c", "c.pdf"),
            ],
        };
        let tree = Tree {
            stuck: Some(PathBuf::from("/repo/.yidam/vault/b/b.pdf")),
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/b/b.pdf"));
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false)]
        );
        assert_eq!(emitted, outcome.steps);
        let e = outcome.stopped.expect("the failed removal is the error");
        assert_eq!(
            e.to_string(),
            "removing /repo/.yidam/vault/b/b.pdf to replace it"
        );
        assert_eq!(
            format!("{e:#}").rsplit(": ").next(),
            Some("the disk said no")
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "mkdir /repo/.yidam/vault/b",
                "rm /repo/.yidam/vault/b/b.pdf",
            ]
        );
    }

    /// **A hardlink refused because something `exists` cannot see is at the destination is not
    /// copied over it.** A dangling symlink is the case on disk: the copy makes a new file, so it
    /// is refused too, and the refusal is the error.
    #[test]
    fn a_placement_whose_link_is_refused_by_something_unseen_does_not_copy_over_it() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree {
            unseen: Some(PathBuf::from("/repo/.yidam/vault/a/a.pdf")),
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert_eq!(outcome.steps, []);
        let e = outcome.stopped.expect("the refused copy is the error");
        assert_eq!(
            e.to_string(),
            "copying /cache/a.pdf to /repo/.yidam/vault/a/a.pdf"
        );
        assert_eq!(
            e.root_cause()
                .downcast_ref::<std::io::Error>()
                .map(std::io::Error::kind),
            Some(std::io::ErrorKind::AlreadyExists)
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **A hardlink refused across filesystems, onto what was there before, is a copy into the
    /// name the removal freed.**
    #[test]
    fn a_placement_copies_where_the_hardlink_is_refused_after_a_removal() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf")],
        };
        let tree = Tree {
            no_link: true,
            ..Tree::default()
        };
        tree.present
            .borrow_mut()
            .insert(PathBuf::from("/repo/.yidam/vault/a/a.pdf"));
        let (outcome, _) = run_placement(&plan, &tree);

        assert!(outcome.stopped.is_none());
        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, true)]
        );
        assert_eq!(
            tree.calls(),
            [
                "mkdir /repo/.yidam/vault/a",
                "rm /repo/.yidam/vault/a/a.pdf",
                "ln /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
                "cp /cache/a.pdf /repo/.yidam/vault/a/a.pdf",
            ]
        );
    }

    /// **The disk's copy makes a new file and never opens one that is there (#1916).** A file
    /// at the destination keeps its bytes, and so does every other name for it; one that is
    /// absent gets the source's bytes and its permissions.
    #[test]
    fn the_disk_copy_refuses_a_destination_that_is_there_and_leaves_its_bytes_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let other = tmp.path().join("other");
        let dest = tmp.path().join("dest");
        std::fs::write(&src, b"the new bytes").unwrap();
        std::fs::write(&other, b"another artifact").unwrap();
        std::fs::hard_link(&other, &dest).unwrap();

        let e = Disk.copy(&src, &dest).expect_err("dest is there");
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&other).unwrap(), b"another artifact");

        std::fs::remove_file(&dest).unwrap();
        Disk.copy(&src, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"the new bytes");
        assert_eq!(std::fs::read(&other).unwrap(), b"another artifact");
        assert_eq!(
            std::fs::metadata(&dest).unwrap().permissions(),
            std::fs::metadata(&src).unwrap().permissions()
        );
    }

    /// A dangling symlink at the destination is refused rather than followed: `fs::copy` would
    /// have created the file it points to.
    #[cfg(unix)]
    #[test]
    fn the_disk_copy_refuses_a_dangling_symlink_and_creates_nothing_where_it_points() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let target = tmp.path().join("nowhere");
        let dest = tmp.path().join("dest");
        std::fs::write(&src, b"the new bytes").unwrap();
        std::os::unix::fs::symlink(&target, &dest).unwrap();

        let e = Disk.copy(&src, &dest).expect_err("dest is there");
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!target.exists());
    }

    /// **A write that fails stops the placement there.** What was placed before it comes back
    /// with the error, and nothing after it is asked for.
    #[test]
    fn a_placement_whose_copy_fails_stops_there_with_what_it_placed_before() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        let plan = MaterializePlan {
            items: vec![
                placing("a", "a.pdf"),
                placing("b", "b.pdf"),
                MaterializeItem::Uncached(lacking),
                placing("c", "c.pdf"),
            ],
        };
        let tree = Tree {
            no_link: true,
            no_copy: Some(PathBuf::from("/repo/.yidam/vault/b/b.pdf")),
            ..Tree::default()
        };
        let (outcome, emitted) = run_placement(&plan, &tree);

        assert_eq!(
            outcome.steps,
            [placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, false)]
        );
        assert_eq!(emitted, outcome.steps);
        let e = outcome.stopped.expect("the failed copy is the error");
        assert_eq!(
            e.to_string(),
            "copying /cache/b.pdf to /repo/.yidam/vault/b/b.pdf"
        );
        assert_eq!(
            format!("{e:#}").rsplit(": ").next(),
            Some("the disk said no")
        );
        assert_eq!(
            tree.calls().last().map(String::as_str),
            Some("cp /cache/b.pdf /repo/.yidam/vault/b/b.pdf")
        );
    }

    #[test]
    fn a_placement_whose_directory_cannot_be_made_stops_before_linking_it() {
        let plan = MaterializePlan {
            items: vec![placing("a", "a.pdf"), placing("b", "b.pdf")],
        };
        let tree = Tree {
            no_dir: Some(PathBuf::from("/repo/.yidam/vault/a")),
            ..Tree::default()
        };
        let (outcome, _) = run_placement(&plan, &tree);

        assert_eq!(outcome.steps, []);
        assert_eq!(
            outcome.stopped.map(|e| e.to_string()),
            Some("creating /repo/.yidam/vault/a".to_string())
        );
        assert_eq!(tree.calls(), ["mkdir /repo/.yidam/vault/a"]);
    }

    #[test]
    fn materialize_says_each_path_placed_and_the_counts_after() {
        let lacking = ContentHash::of_bytes(b"not fetched");
        assert_eq!(
            materialize_step_text(&placed(".yidam/vault/a/a.pdf", PlacedBy::Copied, true)),
            Some(".yidam/vault/a/a.pdf".to_string())
        );
        assert_eq!(
            materialize_step_text(&MaterializeStep::Uncached(lacking.clone())),
            None
        );
        let outcome = MaterializeOutcome {
            steps: vec![
                placed(".yidam/vault/a/a.pdf", PlacedBy::Linked, false),
                MaterializeStep::Uncached(lacking.clone()),
                placed(".yidam/vault/b/b.pdf", PlacedBy::Copied, false),
                MaterializeStep::Uncached(lacking),
                MaterializeStep::Uncached(ContentHash::of_bytes(b"x")),
            ],
            stopped: None,
        };
        assert_eq!(
            materialize_summary(&outcome),
            "\n2 materialized; 3 not cached (`yidam vault pull` fetches them)\n"
        );
        assert_eq!(
            materialize_summary(&MaterializeOutcome::default()),
            "\n0 materialized; 0 not cached (`yidam vault pull` fetches them)\n"
        );
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{VaultArgs, VaultCommand, VaultStatusArgs};

    #[derive(Parser)]
    struct VaultStatusArgsHarness {
        #[command(flatten)]
        args: VaultStatusArgs,
    }

    fn vault_status_args(argv: &[&str]) -> Result<VaultStatusArgs, clap::Error> {
        VaultStatusArgsHarness::try_parse_from(
            std::iter::once("vault-status").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn vault_status_bare_reads_here() {
        let a = vault_status_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
    }

    #[test]
    fn vault_status_root_lands_in_its_field() {
        let a = vault_status_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn vault_status_refuses_a_format_it_does_not_take() {
        let e = vault_status_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[derive(Parser)]
    struct VaultArgsHarness {
        #[command(flatten)]
        args: VaultArgs,
    }

    fn vault_args(argv: &[&str]) -> Result<VaultArgs, clap::Error> {
        VaultArgsHarness::try_parse_from(std::iter::once("vault").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn vault_declares_root_and_ten_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<VaultArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<VaultArgsHarness>();
        assert!(required);
        assert_eq!(
            names,
            [
                "list",
                "put",
                "get",
                "path",
                "verify",
                "push",
                "pull",
                "gc",
                "materialize",
                "status"
            ]
        );
    }

    #[test]
    fn vault_root_and_each_subcommand_land_in_their_own_fields() {
        let a = vault_args(&["--root", "there", "list"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, VaultCommand::List));
        let a = vault_args(&["status", "--remote", "--vault", "papers"]).unwrap();
        assert!(a.root.as_deref().is_none());
        match a.sub {
            VaultCommand::Status { remote, vault } => {
                assert!(remote);
                assert_eq!(vault.as_deref(), Some("papers"));
            }
            other => panic!("status parsed as {other:?}"),
        }
        match vault_args(&["get", "abc", "--out", "copy.pdf"])
            .unwrap()
            .sub
        {
            VaultCommand::Get { sha256, out } => {
                assert_eq!(sha256, "abc");
                assert_eq!(out.as_deref(), Some(Path::new("copy.pdf")));
            }
            other => panic!("get parsed as {other:?}"),
        }
        assert!(matches!(
            vault_args(&["gc"]).unwrap().sub,
            VaultCommand::Gc { yes: false }
        ));
    }

    #[test]
    fn vault_refuses_no_subcommand_an_unknown_one_root_after_it_and_a_conflict() {
        let e = vault_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = vault_args(&["sync"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = vault_args(&["list", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = vault_args(&["push", "--dry-run", "--commit"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ArgumentConflict);
    }
}
