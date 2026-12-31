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
//! cache harder to inspect exactly when something has gone wrong with it. A `verify` narrowed
//! by a catalog entry or a filter reads the catalog, so that form needs one (#2399); one
//! narrowed by digests alone still does not.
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

use anyhow::{bail, Result};
use clap::Subcommand;

use crate::config::Config;
use crate::ignored::Ignored;
use crate::vault::{self, Cache, ContentHash, Route, Vaults};

mod derived;
mod gc;
mod get;
mod list;
mod materialize;
mod path;
mod pull;
mod push;
mod put;
mod select;
mod status;
mod verify;

use derived::{chosen, pull_derived, push_derived};
use gc::gc;
use get::get;
use list::list;
use materialize::materialize;
use path::path_of;
use pull::pull;
use push::push;
use put::put;
use select::{SelectArgs, Selection};
use status::status;
use verify::verify;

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
    Verify {
        #[command(flatten)]
        select: SelectArgs,
    },
    /// Upload what the corpus names and the vault lacks
    Push {
        /// Show what would be sent — including the exact string that would be signed — and
        /// send nothing
        #[arg(long)]
        dry_run: bool,
        /// One more target, as a positional one is read. It must still be named by a catalog
        /// entry: `--artifact` narrows what is pushed, it never bypasses the guard.
        #[arg(long)]
        artifact: Option<String>,
        #[command(flatten)]
        select: SelectArgs,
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
        /// Send the bundle though its manifest says `uncommitted: true`, which is refused
        /// otherwise: the commit it names does not hold its contents
        #[arg(long, requires = "bundle")]
        allow_uncommitted: bool,
        /// Commit `.yidam/index.lock` once it records what was sent: an `index:` commit for the
        /// index or its embeddings, a `bundle:` commit for the bundle, one per artifact.
        /// Only with `--index`, `--embeddings` or `--bundle`.
        #[arg(long, conflicts_with = "dry_run")]
        commit: bool,
    },
    /// Fetch what the corpus names and the cache lacks
    Pull {
        #[command(flatten)]
        select: SelectArgs,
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
        /// Re-hash each cached artifact first, and fetch a fresh copy of any that is damaged
        #[arg(long)]
        verify: bool,
    },
    /// Drop cached artifacts no committed file names
    Gc {
        /// Actually delete. Without it this reports and removes nothing.
        #[arg(long)]
        yes: bool,
        /// Re-hash every cached artifact, and act only on those whose bytes do not match their
        /// digest
        #[arg(long)]
        damaged: bool,
    },
    /// Put cached artifacts in the working tree under names a person can use
    Materialize {
        /// One more target, as a positional one is read
        #[arg(long)]
        entry: Option<String>,
        #[command(flatten)]
        select: SelectArgs,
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
        #[command(flatten)]
        select: SelectArgs,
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
        VaultCommand::Verify { select } => verify(at, &select),
        VaultCommand::Push {
            dry_run,
            artifact,
            select,
            vault,
            index,
            embeddings,
            bundle,
            allow_uncommitted,
            commit,
        } => match chosen(index, embeddings, bundle) {
            picked if picked.is_empty() && commit => bail!(
                "`--commit` records what `.yidam/index.lock` gained, and a catalog push writes \
                 nothing there — the catalog entry already names the artifact.\n  \
                 Use it with `--index`, `--embeddings` or `--bundle`."
            ),
            picked if picked.is_empty() => {
                push(at, dry_run, &select, artifact.as_deref(), vault.as_deref())
            }
            _ if select.is_given() || artifact.is_some() => bail!("{SELECTS_THE_CATALOG}"),
            picked => push_derived(
                at,
                &picked,
                dry_run,
                commit,
                allow_uncommitted,
                vault.as_deref(),
            ),
        },
        VaultCommand::Pull {
            select,
            vault,
            index,
            embeddings,
            bundle,
            verify,
        } => match chosen(index, embeddings, bundle) {
            picked if picked.is_empty() => pull(at, &select, vault.as_deref(), verify),
            _ if select.is_given() => bail!("{SELECTS_THE_CATALOG}"),
            _ if verify => bail!(
                "`--verify` re-hashes the catalog artifacts a pull would skip. A derived pull \
                 already re-hashes its cached copy before unpacking it, so use `--verify` \
                 without `--index`, `--embeddings` or `--bundle`."
            ),
            picked => pull_derived(at, &picked, vault.as_deref()),
        },
        VaultCommand::Gc { yes, damaged } => gc(at, yes, damaged),
        VaultCommand::Materialize { entry, select } => materialize(at, &select, entry.as_deref()),
        VaultCommand::Status {
            remote,
            vault,
            select,
        } => status(at, remote, &select, vault.as_deref()),
    }
}

/// Why a selection and a derived artifact are not asked for together. A target names what the
/// catalog records; the index, its embeddings and the bundle are what this repository computed,
/// and no catalog entry names them.
const SELECTS_THE_CATALOG: &str = "a selection narrows the artifacts the catalog names, and \
     `--index`, `--embeddings` and `--bundle` are what this repository computed — no catalog \
     entry names them.\n  \
     Run the two separately.";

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
/// **A selection narrows and never widens** (#2399). A target the catalog does not name is
/// refused rather than pushed from the cache: an artifact with no record has no
/// `redistributable`, no path to check against `.yidam/private-paths`, and therefore nothing
/// for the guard to read. Allowing it would be a hole in the guard that looked like a
/// convenience flag. [`Selection`] says which targets a command takes.
///
/// **`--vault` narrows too, and by *destination* rather than by name.** The filter is applied
/// after routing, so a flag can only ever remove artifacts from the plan. There is no code
/// path by which typing a vault's name puts something into it.
fn plan(
    root: &Path,
    vaults: &Vaults,
    select: &Selection,
    only: Option<&str>,
) -> Result<Vec<Routed>> {
    require_declared(vaults, only)?;

    let all = select.apply(vault::named_artifacts(root))?;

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
        vault::open(name, cfg, &crate::env::Env::process())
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
///
/// `replace` writes over a cached copy already filed under the digest, for one `pull --verify`
/// found damaged (#2192). Otherwise a copy already there is kept, as `put_file` keeps one.
fn fetch_into(
    store: &dyn vault::Store,
    cache: &Cache,
    hash: &ContentHash,
    replace: bool,
    wrong: impl FnOnce(&ContentHash) -> anyhow::Error,
) -> Result<()> {
    let staged = cache.path_of(hash).with_extension("incoming");
    let filed = (|| -> Result<()> {
        store.get(hash, &staged)?;
        let found = ContentHash::of_file(&staged)?;
        if found != *hash {
            return Err(wrong(&found));
        }
        match replace {
            true => cache.replace_file(&staged, hash)?,
            false => cache.put_file(&staged, hash)?,
        };
        Ok(())
    })();
    let _ = std::fs::remove_file(&staged);
    filed
}

/// The cache this machine uses.
fn cache() -> Result<Cache> {
    Cache::resolve(&crate::env::Env::process())
}

/// The vaults this repository declares, checked for coherence.
///
/// Empty is the common case and is not an error: it is every corpus until somebody configures
/// a store.
fn configured(root: &Path) -> Result<Vaults> {
    vault::resolve(&Config::at(root).strict()?.vault, root)
}

/// Whether a vault's store could be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Opened {
    Ready,
    /// It could not, and the error, whole, in its own words.
    Unusable(String),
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
/// # The one character between this and `yidam vault status` (#831, #2445)
///
/// `yidam vault-status` prints this block; `yidam vault status` — no hyphen — probes the
/// stores. Until #2445 the hyphenated one also wrote the README, so it opened with a stderr
/// line saying so. It reads now, like every other generator run directly, and `yidam regen`
/// is what writes the block.
///
/// With `left_out` it is the generator of the block: see [`super::regen::say`].
pub(super) fn vault_status(root: Option<&Path>, left_out: Option<&Ignored>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let content = super::regen::say(&root, left_out, |out| render_vault_status(&root, out))?;
    crate::regen::update_file_regen(&root.join("README.md"), "yidam vault-status", &content)
}

fn render_vault_status(root: &Path, left_out: &Ignored) -> Result<String> {
    // Read strictly (#2318). This writes the README, and the defaults declare no vault, so a
    // typo anywhere in the file would write "no vault configured" over one that is.
    let config = Config::at(root);
    let config = match left_out.names(crate::config::FILE) {
        true => &Default::default(),
        false => config.strict()?,
    };
    // The vault section's own resolution is read leniently. A malformed vault is reported by
    // `doctor` and by `vault list`; taking the README block down over it would replace a
    // specific diagnosis with a missing section.
    let vaults = vault::resolve(&config.vault, root).unwrap_or_default();
    let mut named = vault::named_artifacts(root);
    named.retain(|a| !left_out.names(&a.rel));
    let lock = match left_out.holds(&vault::lock_path(root)) {
        true => Default::default(),
        false => vault::load_lock(root)?,
    };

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

/// This machine's processes and its disk.
struct Disk;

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
        crate::regen::reading(|| vault_status(self.root.as_deref(), None))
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

    // ── push through a fake transport (#1643) ────────────────────────────────

    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    /// A transport that records every question it is asked, and the stores it opens.
    #[derive(Clone, Default)]
    pub(super) struct Fake {
        pub(super) calls: Rc<RefCell<Vec<String>>>,
        pub(super) held: Rc<RefCell<BTreeSet<ContentHash>>>,
        /// A `put` or a `get` of this digest fails, as a store that is down would.
        pub(super) refuse: Option<ContentHash>,
        /// What a `get` hands back for each digest, which need not be the bytes it names.
        pub(super) bytes: Rc<RefCell<BTreeMap<ContentHash, Vec<u8>>>>,
    }

    impl Fake {
        pub(super) fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }

        fn log(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }

        /// Hold `body` under `hash`, whether or not it is what `hash` names.
        pub(super) fn hold(&self, hash: &ContentHash, body: &[u8]) {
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

        fn drafts(&self) -> &dyn vault::Drafts {
            unreachable!("no `vault` command reads a draft")
        }
    }

    pub(super) fn cfg(audience: &str, holds: &[&str]) -> vault::VaultConfig {
        vault::VaultConfig {
            url: "file:///nowhere".to_string(),
            audience: Some(audience.to_string()),
            holds: (!holds.is_empty()).then(|| holds.iter().map(|s| s.to_string()).collect()),
            region: None,
            endpoint: None,
            path_style: None,
        }
    }

    pub(super) fn vaults(decl: &[(&str, &str, &[&str])]) -> Vaults {
        let map = decl
            .iter()
            .map(|(n, a, h)| (n.to_string(), cfg(a, h)))
            .collect();
        vault::resolve(&map, Path::new("/repo")).unwrap()
    }

    /// A catalog artifact whose bytes are `body`, filed in `cache` when `cached`.
    pub(super) fn named(
        cache: &Cache,
        tmp: &Path,
        body: &str,
        vault: Option<&str>,
        cached: bool,
    ) -> Routed {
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
            role: vault::Role::Artifact,
        };
        let dest = match vault {
            Some("none") => Dest::Local,
            Some(v) => Dest::Vault(v.to_string()),
            None => Dest::Vault("default".to_string()),
        };
        Routed { a, dest }
    }

    pub(super) fn quiet<S>(_: &S) {}

    pub(super) fn files_under(dir: &Path) -> Vec<PathBuf> {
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

    // ── pull through a fake transport (#1643) ────────────────────────────────

    pub(super) fn h8(hash: &ContentHash) -> &str {
        &hash.as_str()[..8]
    }

    pub(super) fn two_vaults() -> Vaults {
        vaults(&[
            ("default", "anyone", &["catalog"]),
            ("sources", "the sangha", &["index"]),
        ])
    }

    /// File `body` in the cache and return its digest.
    pub(super) fn filed(cache: &Cache, tmp: &Path, body: &str) -> ContentHash {
        let hash = ContentHash::of_bytes(body.as_bytes());
        let src = tmp.join(format!("{}.src", &hash.as_str()[..8]));
        std::fs::write(&src, body).unwrap();
        cache.put_file(&src, &hash).unwrap();
        hash
    }

    /// A transport under which `a` cannot be opened and `b` cannot be asked, each with an
    /// error of two lines, and every other vault is the fake's.
    pub(super) struct Faulty(pub(super) Fake);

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

        fn drafts(&self) -> &dyn vault::Drafts {
            unreachable!("a get reads no draft")
        }
    }

    pub(super) fn abc() -> Vaults {
        vaults(&[
            ("a", "anyone", &["catalog"]),
            ("b", "anyone", &["index"]),
            ("c", "anyone", &["bundle"]),
        ])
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
            VaultCommand::Status {
                remote,
                vault,
                select,
            } => {
                assert!(remote);
                assert_eq!(vault.as_deref(), Some("papers"));
                assert!(!select.is_given());
            }
            other => panic!("status parsed as {other:?}"),
        }
        // A selection is positional targets and three flags, the same on every form that
        // takes one (#2399).
        match vault_args(&[
            "pull",
            "papers",
            "pearl-2009",
            "--media-type",
            "application/pdf",
            "--no-readings",
        ])
        .unwrap()
        .sub
        {
            VaultCommand::Pull { select, .. } => {
                assert_eq!(select.targets, ["papers", "pearl-2009"]);
                assert_eq!(select.media_type.as_deref(), Some("application/pdf"));
                assert!(select.no_readings && !select.readings);
            }
            other => panic!("pull parsed as {other:?}"),
        }
        assert!(vault_args(&["status", "--readings", "--no-readings"]).is_err());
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
            VaultCommand::Gc {
                yes: false,
                damaged: false
            }
        ));
        assert!(matches!(
            vault_args(&["gc", "--damaged", "--yes"]).unwrap().sub,
            VaultCommand::Gc {
                yes: true,
                damaged: true
            }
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
