//! `yidam serve --mcp` — expose the domain computer as an MCP server.
//!
//! The protocol layer is hand-rolled stdio JSON-RPC rather than an MCP SDK
//! dependency: the surface we need (initialize, resources, prompts, tools) is small,
//! and the available crates require a newer toolchain than the repo pins.
//!
//! All reads come from the already-built corpus and index on disk via
//! [`crate::model::load_domain_model`] — no live git operations. If HEAD has advanced past
//! the indexed commit the startup banner warns but the server keeps serving.
//!
//! # What the `index` feature does and does not gate
//!
//! It gates one tool's *quality*, not the server. Everything here compiles in the light
//! default build; only [`crate::retrieval::vector`] — the embedder and the index decode —
//! needs the ML stack. Without it `retrieve` answers from keyword search and reports
//! `degraded: true` with a [`Retrieval::degraded_reason`], and every other tool is
//! byte-identical. The command that makes a corpus reachable by an agent should not be the
//! one command a collaborator cannot install.

mod absence;
#[cfg(feature = "serve-http")]
mod accept;
mod act;
#[cfg(feature = "serve-http")]
mod announce;
pub(crate) mod bound;
#[cfg(feature = "serve-http")]
mod bundle;
mod claims;
pub(crate) mod covers;
mod doubt;
mod drafts;
pub(crate) mod graph;
#[cfg(feature = "serve-http")]
pub(crate) mod http;
#[cfg(feature = "serve-http")]
pub(crate) mod oauth;
mod plugin_skills;
pub(crate) mod profile;
mod prompts;
mod reason;
pub(crate) mod record;
mod refusal;
mod resolve;
mod resources;
mod retrieve;
mod sources;
pub(crate) mod tools;
#[cfg(feature = "serve-http")]
mod transport;

use anyhow::Result;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

use crate::model::file_stem as stem;
use crate::paths::resolve_root;
use crate::stderr::log_line;

/// One corpus instance, parsed for serving. The id (`<class>/<name>`) is
/// what `get_node` and `neighbors` accept.
pub(crate) use crate::model::NodeView as Node;

/// How `retrieve` will answer, and — when it will answer badly — why.
///
/// Lifted to [`crate::retrieval`] by #263 and re-exported here, so `serve` and `query` can
/// never come to disagree about why retrieval is degraded. RFC-0018 asked for exactly this
/// refactor and nothing else.
pub(crate) use crate::retrieval::Retrieval;

pub(crate) struct ServerState {
    /// The corpus this server was told to serve.
    ///
    /// **Carried, where `load(root)` used to take a root and store it nowhere.** Every write
    /// path needs it and `propose` resolved its own from the working directory via
    /// `repo_root()`, so the two disagreed on any server started outside its corpus — which
    /// `--root` exists precisely to allow (#421). Under RFC-0029's reload it is load-bearing
    /// twice over: the reload has to know what to reload.
    pub root: std::path::PathBuf,
    /// Whether this server declares the `act` capability — RFC-0029.
    ///
    /// **Configuration, never inference.** Read from `[serve] act` in the corpus's own
    /// `.yidam/config.toml`; a server that could write and was not told to declares false.
    /// See [`act_declared`] for the four clauses of RFC-0029 that must hold before a `true` here is
    /// honoured, and for what a server does when one does not.
    pub act: bool,
    /// Why `act` is false on a server whose corpus asked for it conditionally, or `None` —
    /// [`ActDecision::withheld`]. Said in the banner and in every act tool's refusal, so the
    /// tier's absence is never mistaken for a corpus that did not ask.
    pub act_withheld: Option<String>,
    /// What a server started with `--drafts` drafts with, or `None` where `propose` writes its
    /// own branch: [`drafts`]. Kept over a reload, like `act`.
    pub(crate) drafting: Option<std::sync::Arc<drafts::Drafting>>,
    /// The profile this server speaks instead of the canonical tools (RFC-0027), or `None`.
    ///
    /// Decided once, at startup, from `--profile` and the public base, like `act`; a reload
    /// re-reads the corpus and keeps it.
    pub profile: Option<profile::Profile>,
    /// The canonical tools this server was started to serve, in the contract's order, or `None`
    /// for every tool its tiers back (#2442): `--tools`, or `[serve] tools`.
    ///
    /// Decided once, at startup, like `profile`; a reload keeps it.
    pub tools: Option<Vec<String>>,
    /// The operational record of what this server was asked, or `None` where the corpus
    /// declared none — [`record`].
    ///
    /// **The one field on this struct that is not a projection of the corpus**, and the one the
    /// write side of this repository had no counterpart for: every other field answers *what was
    /// asserted*, and this is where *what was read* goes. Read from `[serve] record` in the
    /// corpus's own `.yidam/config.toml`, on the same precedent as `act` above — a server that
    /// could record and was not told to records nothing.
    pub record: Option<record::Record>,
    pub domain: String,
    pub commit: String,
    pub nodes: Vec<Node>,
    /// Where each node is, by id: [`ServerState::ids`]. Filled on first use from `nodes` and
    /// `dep_nodes`, so a `reload` that builds a new state builds a new index.
    pub(crate) ids: std::sync::OnceLock<NodeIds>,
    /// Nodes from installed dependencies (`.yidam/tonpa/<pkg>/`).
    ///
    /// A separate field rather than more entries in `nodes`, because the distinction is
    /// load-bearing: these are searchable and readable, and are never edge targets. Folding
    /// them in would make every existing traversal cross a boundary it was never argued
    /// across, silently.
    pub dep_nodes: Vec<Node>,
    /// The base each dependency's nodes are cited under, by name: [`crate::deps::public_bases`].
    ///
    /// Read when `dep_nodes` is, so a citation and the text it cites are one moment's. A
    /// dependency with none is absent, and only a profile reads it.
    pub dep_bases: std::collections::BTreeMap<String, String>,
    /// (name without extension, content)
    pub skills: Vec<(String, String)>,
    /// (name without extension, content)
    pub decisions: Vec<(String, String)>,
    pub retrieval: Retrieval,
    /// Commit the index was built at, from `index/meta.json`.
    ///
    /// Read from the raw metadata, so the staleness warning still fires in a build that
    /// cannot decode the index itself. An index too old to trust is worth saying either way.
    pub indexed_commit: Option<String>,
    /// Whose index `retrieval` reads: `local`, `shared` (the main worktree's, RFC-0069) or
    /// `remote`. `None` exactly when no index was found, local or remote.
    pub index_source: Option<&'static str>,
    /// The directory a local or shared index was read from, for the banner. Never on the
    /// wire: over HTTP it is a path on another machine.
    pub index_dir: Option<std::path::PathBuf>,
    /// Which properties of each class carry an evidence tag.
    ///
    /// Loaded here so the MCP server's open-question answer is the reports' answer. It was a
    /// second copy of the predicate, and a corpus with structured tags was under-reported by
    /// both in the same way — which is the kind of agreement that looks like correctness.
    pub claim_fields: crate::claims::ClaimFields,
    /// The class contract, keyed by the `<class>.ont.yml` **stem**.
    ///
    /// Keyed by the filename and not by the file's `class:` field, because the filename is
    /// what the gate keys on: `load_classes` uses the stem always, and `unknown-class`
    /// compares an instance's `class:` against the set of stems. Where the two disagree,
    /// answering from the field would license edges for a class no instance belongs to.
    ///
    /// The contract is [`crate::corpus::Class::contract`], so a file `lint` reports as
    /// `malformed-yaml` is the error it is here too, with its reason, and not a class that
    /// declares nothing (#1636).
    pub classes: Vec<(String, Result<yidam_core::ontology::OntologyClass, String>)>,
    /// The same class files as [`Self::classes`], kept whole for what the contract drops: the
    /// other names a class and its instances go by (RFC-0076). A class argument resolves
    /// through these aliases, and `get_node` reads a node's aliases through its class's
    /// `alias_properties:`. Parsed once with `classes`, from the same files, so the two can
    /// never disagree about which classes exist.
    pub ontology: Vec<crate::corpus::Class>,
    /// Each class's declarations' review state (RFC-0078), read on first use from
    /// [`Self::ontology`]: see [`ServerState::reviews`]. A `reload` builds a new state, and so
    /// an empty cell.
    pub(crate) reviews: std::sync::OnceLock<crate::cmd::review::Reviews>,
    /// The corpus as `yidam query` reads it, loaded once.
    ///
    /// A second parse of the same directory, and deliberately not a projection of `nodes`.
    /// The query surface resolves edges with the *gate's* own resolver
    /// ([`crate::cmd::lint::checks::instance_links`]), which is narrower than what
    /// `neighbors` reports — it drops the link to the class file and citations into the
    /// catalog. Deriving one from the other would mean re-implementing that rule here, and
    /// `cmd/graph.rs` already states what happens then: the two would disagree about which
    /// edges exist, silently, in the direction of "looks fine here".
    ///
    /// Loaded at startup rather than per call: the server answers many queries against one
    /// corpus, and re-walking `.yidam/corpus` on each would make the cheapest query the most
    /// expensive thing the server does.
    ///
    /// **`query --select body` answers from here too**, and since #324 that is a startup
    /// snapshot rather than a read of the file at request time. It is the same snapshot every
    /// other tool answers from — `nodes`, `retrieval`, `classes` and `citations` are all built
    /// once above — so the change made `body` consistent with the server rather than stale
    /// against it. A `body` that reached for the working tree would be one field, on one tool,
    /// answering about a different corpus than every field beside it, including the `at` key
    /// that would still read null. The contract states it (`parity/mcp/tools.json`, 0.9.1) and
    /// the connect-time staleness banner reports the same fact. Freshness is a restart.
    pub graph: crate::cmd::query::Graph,
    /// The same corpus plus every installed dependency's, or `None` when none are installed.
    ///
    /// **A second `Graph` rather than a flag on the first, deliberately.** Spanning is decided
    /// by `Graph::across` being non-empty, so a single graph carrying the foreign set would
    /// make *every* consumer of `state.graph` span — `pack` and `estimate` included, which
    /// [`crate::cmd::pack::run`] argues at length they must not. The boundary would then rest
    /// on every call site remembering to opt out, and one that forgot would cross it silently.
    /// Two graphs make the local one incapable of spanning, which is the same reason
    /// [`crate::cmd::query::Foreign`] gives for running one execution per corpus rather than
    /// merging: a boundary that cannot be crossed by forgetting beats one that is merely
    /// documented. The price is the local corpus parsed twice on a composed repository.
    ///
    /// **Loaded at startup, not lazily on the first spanning call.** Contract 0.9.1 states
    /// that every read comes from the corpus built on disk when the server started, and that
    /// freshness is a restart. A lazily-built spanning graph would introduce a *second*
    /// snapshot moment — one corpus as of startup, another as of whenever a caller first
    /// passed `across` — so a `tonpa install` mid-session would be invisible to one and
    /// visible to the other. One snapshot is the promise; this keeps it.
    ///
    /// **`None` when nothing is installed**, so a repository with no dependencies pays
    /// nothing. The detection reads `tonpa.lock` and `tonpa.toml`, not a corpus walk (#1995),
    /// and either file failing to load stops the server at startup (#2003). Note that a server
    /// with dependencies already walks them at startup for `retrieve` (`dep_nodes` above),
    /// so this is a marginal cost on a path that was never free.
    pub graph_across: Option<crate::cmd::query::Graph>,
    /// Every installed dependency, as `check_citation` needs to see it (#357).
    ///
    /// Its names come from `.yidam/tonpa/tonpa.lock` and `.yidam/tonpa.toml` (#1995), its pins and
    /// kinds from the copies under `.yidam/tonpa/` and from `tonpa.toml`; its node text is
    /// [`dep_nodes`](Self::dep_nodes) — the corpus this server already walked at startup, so
    /// there is no second read and no second snapshot moment. A citation checked here is
    /// checked against the same bytes `get_node` would return for the node it names.
    ///
    /// **Empty is a capability, not a hole.** A server that resolved no dependency declares
    /// `dependencies: false` and refuses the tool by name. It could answer
    /// `external-citation-unresolved` for every citation put to it and be literally correct,
    /// and that is exactly the shape #358 caught: a server asserting a fact about a corpus it
    /// does not have. A projected mirror carries no `.yidam/tonpa/` and would be answering for
    /// a repository whose dependencies it cannot see.
    pub dependencies: std::collections::BTreeMap<String, crate::cmd::lint::citations::Installed>,
    /// The corpora this repository can name, from `[index.remote.corpora]`.
    ///
    /// **Read in every build, including the one that cannot query a vector bucket at all.**
    /// A caller naming a corpus this repository has never heard of is a misspelling wherever
    /// it is typed, and a diagnosis that depended on whether the binary carries an ONNX
    /// runtime would be one surface answering differently by how it was compiled — the shape
    /// `Searched` and `Filter` are ungated to avoid. What a light build cannot do is *act* on
    /// a name it resolved: its answer says `scope: "local"` and means it.
    pub corpus_aliases: crate::s3vectors::Aliases,
    /// Catalog entries each node cites, keyed by node id.
    ///
    /// Resolved once at startup with the gate's own resolver rather than from
    /// [`Node::links`], which cannot answer it: a prose citation —
    /// `[Pearl 2009](../../catalog/pearl-2009.md)`, the form the conventions prescribe —
    /// never enters that list, and a catalog target is carried verbatim rather than
    /// resolved. Not by slug, either: that read failed an error-severity gate on a node
    /// containing no citation, because connector crates are named after what they fetch.
    pub citations: std::collections::HashMap<String, Vec<String>>,
    /// Decision records each node rests on, keyed by node id, as record ids (#2387).
    ///
    /// Resolved once at startup by `verified-unsourced`'s own function, so the `decisions` a
    /// `claims` answer serves and the nodes that check passes on a record alone cannot come to
    /// disagree. Beside [`Self::citations`] and not in it: RFC-0091 §4 keeps that to catalog
    /// entries, and a record is what the corpus ruled where an entry is what it retrieved.
    pub decisions_rested_on: std::collections::HashMap<String, Vec<String>>,
    /// The source packs this corpus resolves identifiers through (RFC-0048), for
    /// `search_sources` and `resolve_source` (#1319).
    ///
    /// Read at startup with the rest of the snapshot, so a pack vendored mid-session is a
    /// restart away, as a node is. **Empty is a capability**: a corpus that enables no pack
    /// declares `sources: false`, on `dependencies`' reasoning above.
    pub packs: Vec<crate::sources::Pack>,
    /// `[serve] offline_sources`: answer the source tools from the packs' fixtures.
    pub offline_sources: bool,
}

/// The position of each node, by id, so a tool that resolves many ids does not read the
/// corpus once for each (#2685).
pub(crate) struct NodeIds {
    local: std::collections::HashMap<String, usize>,
    /// By package, then by the id in it.
    installed: std::collections::HashMap<String, std::collections::HashMap<String, usize>>,
}

impl NodeIds {
    fn of(nodes: &[Node], dep_nodes: &[Node]) -> Self {
        let mut local = std::collections::HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            local.entry(n.id.clone()).or_insert(i);
        }
        let mut installed: std::collections::HashMap<
            String,
            std::collections::HashMap<String, usize>,
        > = Default::default();
        for (i, n) in dep_nodes.iter().enumerate() {
            if let Some(package) = &n.origin {
                let ids = installed.entry(package.clone()).or_default();
                ids.entry(n.id.clone()).or_insert(i);
            }
        }
        Self { local, installed }
    }
}

impl ServerState {
    fn ids(&self) -> &NodeIds {
        self.ids
            .get_or_init(|| NodeIds::of(&self.nodes, &self.dep_nodes))
    }

    /// This repository's node of exactly this id.
    pub(crate) fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.get(*self.ids().local.get(id)?)
    }

    /// The first of this repository's nodes, in corpus order, whose id `path` ends with.
    pub(crate) fn node_ending(&self, path: &str) -> Option<&Node> {
        let local = &self.ids().local;
        path.char_indices()
            .filter_map(|(at, _)| local.get(&path[at..]))
            .min()
            .and_then(|i| self.nodes.get(*i))
    }

    /// An installed dependency's node of exactly this id.
    pub(crate) fn installed_node(&self, package: &str, id: &str) -> Option<&Node> {
        self.dep_nodes
            .get(*self.ids().installed.get(package)?.get(id)?)
    }

    /// Every skill the server offers as a prompt and a resource: the corpus's own, then the
    /// plugin's that the corpus has not shadowed by name (#2229).
    ///
    /// `skills` stays the corpus's, so the counts the handshake and the summary report are
    /// still counts of the corpus.
    pub(crate) fn served_skills(&self) -> Vec<(&str, &str)> {
        let own = self.skills.iter().map(|(n, t)| (n.as_str(), t.as_str()));
        let plugin = plugin_skills::SKILLS
            .iter()
            .copied()
            .filter(|(n, _)| !self.skills.iter().any(|(own, _)| own == n));
        own.chain(plugin).collect()
    }

    /// The dependency set this server read at startup, as a query's `elsewhere` offer needs it.
    ///
    /// From [`Self::dependencies`], so a tool call never reads `tonpa.lock` (#1995): a lock
    /// broken after startup changes nothing until the restart that reads it.
    pub(crate) fn installed(&self) -> Vec<crate::deps::ResolvedDependency> {
        self.dependencies
            .iter()
            .map(|(name, dep)| crate::deps::ResolvedDependency {
                name: name.clone(),
                corpus_dir: dep.corpus_dir.clone(),
                kind: dep.kind,
            })
            .collect()
    }

    /// Whether the index is behind the working tree — `None` where this server cannot tell.
    ///
    /// Three states and not two, because a projected mirror carries no working git repository
    /// and so cannot answer at all. `null` is the honest word for that, and it is the same
    /// convention `degraded_reason` and `origin` already follow here: a client testing the key
    /// must never have to distinguish "not stale" from "a server that could not say".
    ///
    /// `Some(false)` covers both *the index is current* and *there is no index* — neither is
    /// behind anything, and `indexed_commit` is what tells those apart.
    ///
    /// One definition, read by both the banner and the handshake. They were two computations of
    /// the same sentence, one of which re-ran `git rev-parse` for a value already in state.
    pub(crate) fn stale_index(&self) -> Option<bool> {
        if self.commit == crate::git::UNKNOWN_COMMIT {
            return None;
        }
        Some(matches!(&self.indexed_commit, Some(i) if *i != self.commit))
    }

    /// Each class's declarations' review state, read from the class files' git history
    /// (RFC-0078 §5).
    ///
    /// Derived on the first call and kept until a reload, from the class text `classes` is
    /// built from, so a review speaks for the bytes the server answers with. Not at load:
    /// the derivation walks every class file's history, and `yidam retrieve` loads a state
    /// per call and never asks. Empty outside a repository or where history is partial.
    pub(crate) fn reviews(&self) -> &crate::cmd::review::Reviews {
        self.reviews
            .get_or_init(|| crate::cmd::review::reviews(&self.root, &self.ontology).warned())
    }

    /// Rebuild this snapshot from disk — RFC-0029, and a change to a published promise.
    ///
    /// # What this stops being true, and why it had to
    ///
    /// Contract 0.9.1 said *every read comes from the corpus built on disk when the server
    /// started, and that freshness is a restart*. Nine fields above cite it. It was a sound
    /// promise for a read-only server and it cannot survive a write tier: after an `act` call
    /// writes a `propose/*` branch, every read tool on that connection would keep answering
    /// from the pre-write corpus — so #474's own definition of done, *read `due`, run what
    /// discharges a clock, read the receipt*, has an agent re-reading state the server cannot
    /// see it changed.
    ///
    /// Three shapes were on the table and the repository owner chose this one on 2026-09-18:
    /// a write **invalidates and reloads**, so one corpus answers throughout a connection and
    /// the read-act-read loop closes within one session. The alternatives were two corpora on
    /// one connection — which is exactly what [`Self::graph_across`] exists to prevent
    /// elsewhere — and documenting that a re-read needs a restart, which leaves the loop
    /// open. RFC-0029 decided the tier and left this unstated; the dated amendment in §2.6
    /// is where it is now on the record.
    ///
    /// # It is still one snapshot
    ///
    /// The promise that survives is the one that mattered: at any moment every tool answers
    /// from the same corpus. What changes is *when* that moment is — startup, and after each
    /// write this server itself performed. A `tonpa install` or an edit made outside the
    /// server is still invisible until a restart, because nothing told the server about it.
    /// So the contract sentence becomes "startup, or the server's own last write" rather than
    /// "startup", and the banner says the same.
    ///
    /// # Called only after a write, and never on the read path
    ///
    /// A reload on every call would be a different server — re-walking the corpus per request
    /// is what `graph`'s doc says the startup load exists to avoid, and it would make the
    /// cheapest query the most expensive thing here.
    ///
    /// # A new snapshot, and this one left as it is
    ///
    /// The corpus is read into a second state and this one is not touched (#2715). Over HTTP
    /// other calls are answering from this one while the write that asked for the reload
    /// finishes, and each of them answers from one corpus whole: the one before the write. The
    /// caller puts the new state in place, and every call after that answers from it. A reload
    /// that fails leaves the old state serving, with its tier and its profile.
    pub(crate) fn reloaded(&self) -> Result<Self> {
        // The tier is decided once, at startup, by the transport that knows its bind: a reload
        // re-reads the corpus, not the permission. A reload that re-derived it would grant
        // `act` back to a server that `serve_mcp_http` withheld it from.
        let tier = ActDecision {
            act: self.act,
            withheld: self.act_withheld.clone(),
        };
        let mut next = Self::load_as(&self.root, tier)?;
        next.profile = self.profile.clone();
        next.tools = self.tools.clone();
        next.drafting = self.drafting.clone();
        Ok(next)
    }

    /// [`Self::reloaded`], in place: for a caller that holds the only state there is.
    #[cfg(test)]
    pub(crate) fn reload(&mut self) -> Result<()> {
        *self = self.reloaded()?;
        Ok(())
    }

    /// Load the corpus at `root`, or refuse if `root` is not one.
    ///
    /// The check is here rather than in each transport's entry point because it is a fact
    /// about *this state*, not about framing — the same reason [`banner`] is shared. Two
    /// transports forgot it once; a third would have been free to.
    ///
    /// **Why a server owes this and a report does not.** [`crate::paths::repo_root`] falls
    /// back to the working directory when `git rev-parse` fails, which is what lets every
    /// report run somewhere no repository exists, and `require_yidam_repo`'s own doc draws the
    /// line at *report tolerates, gate requires*. A server is neither, and it is the worse
    /// case of the two: a report prints its emptiness to a person who can see it, and a server
    /// hands emptiness to an agent **as an answer**.
    ///
    /// It was measured before it was fixed (#549). In an ordinary git repository with no
    /// `.yidam/`, `serve` exited 0 and answered `initialize` with a handshake identical in
    /// shape to a corpus bootstrapped an hour ago — `nodes: 0, skills: 0, decisions: 0` in
    /// both — differing only in `domain`, which [`crate::model::load_domain_model`] had **fabricated from
    /// the directory basename**. So the server did not merely fail to notice it was outside a
    /// corpus; it presented a plausible one, named after whatever folder the client started
    /// in, and the warning saying so went to stderr where an HTTP client cannot read it.
    ///
    /// That is RFC-0005's `absence` argument one level up. *Not a corpus* and *an empty
    /// corpus* are two different facts; the handshake collapsed them; and all thirteen tools
    /// then answered from the collapsed one. `require_yidam_repo` admits the empty corpus on
    /// purpose — its test is `.yidam/`, not corpus content — so nothing here refuses a
    /// repository that has simply not been written into yet.
    ///
    /// Reads `.yidam/config.toml` afresh, through one [`crate::config::Config`] for the whole
    /// load. [`Self::reload`] comes back through here, so a reload sees the file as it is now.
    pub(crate) fn load(root: &Path) -> Result<Self> {
        crate::paths::require_yidam_repo(root)?;
        // Before the corpus, because a server told to write into a repository it cannot
        // author in must fail at the command rather than at the first call — §5's shape for
        // the HTTP arm, applied to every transport. Loading ten thousand nodes first and
        // then refusing would be the same refusal, later and more expensively.
        let tier = act_declared(root, &crate::config::Config::at(root), None)?;
        Self::load_as(root, tier)
    }

    /// [`Self::load`], where the transport has decided the tier already.
    ///
    /// Not asked again here: a server that drafts commits as its callers, so the committer
    /// clause 1 looks for in the checkout is one it does not need (#429).
    fn load_as(root: &Path, tier: ActDecision) -> Result<Self> {
        crate::paths::require_yidam_repo(root)?;
        let config = crate::config::Config::at(root);
        let ActDecision {
            act,
            withheld: act_withheld,
        } = tier;
        // Beside `act` and before the corpus, for `act_declared`'s own reason: a server told to
        // record into a path it cannot write must fail at the command rather than at the first
        // call.
        let record = record::Record::open(root, &config)?;

        let (model, read) = crate::model::load_with_corpus(root)?;
        let nodes: Vec<_> = model
            .instances
            .iter()
            .zip(read.nodes())
            .map(|(file, node)| crate::model::loaded_view(file, node))
            .collect();
        let dep_nodes = crate::model::all_dependency_nodes(root)?;
        let dep_bases = crate::deps::public_bases(root)?;

        let skills = model
            .skills
            .iter()
            .map(|s| {
                (
                    stem(&s.filename),
                    String::from_utf8_lossy(&s.content).into_owned(),
                )
            })
            .collect();
        let decisions = model
            .decisions
            .iter()
            .map(|d| {
                (
                    stem(&d.filename),
                    String::from_utf8_lossy(&d.content).into_owned(),
                )
            })
            .collect();

        let (retrieval, indexed_commit) =
            crate::retrieval::load(root, &config, &model, &crate::env::Env::process())?;
        let index_source = retrieval.index_source(&model);
        let index_dir = model.index.as_ref().map(|i| i.dir.clone());

        let pin = crate::newer::PinAt::Disk(root.to_path_buf());
        let ontology: Vec<crate::corpus::Class> = model
            .classes
            .iter()
            .map(|c| {
                crate::corpus::Class::parse(
                    c.filename.clone(),
                    String::from_utf8_lossy(&c.content).into_owned(),
                )
                .explained(&pin)
            })
            .collect();
        let claim_fields = crate::claims::ClaimFields::from_classes(&ontology);
        let classes = ontology
            .iter()
            .map(|class| (class.name.clone(), class.contract()))
            .collect();
        let citations = load_citations(root, &nodes);
        let decisions_rested_on = load_decisions_rested_on(root, &nodes);
        // A declared table that does not parse is a startup failure and not a quiet empty
        // map: a corpus that wrote a name down meant to be able to use it, and a name that
        // silently resolves to nothing answers a question about one corpus fewer without
        // saying so.
        let corpus_aliases = crate::s3vectors::Aliases::resolve(
            &config
                .strict()?
                .index
                .remote
                .as_ref()
                .map(|r| r.corpora.clone())
                .unwrap_or_default(),
        )?;
        let graph = crate::cmd::query::Graph::from_corpus(read);
        // The dependency set `tonpa.toml` and `tonpa.lock` name decides whether the second corpus
        // load happens at all, so a repository with no dependencies pays for none of this. Either
        // file failing to load is a startup failure, on `corpus_aliases`' reasoning (#1995, #2003).
        let foreign = crate::cmd::query::Graph::foreign(root)?;
        let graph_across = match foreign.is_empty() {
            true => None,
            false => Some(crate::cmd::query::Graph {
                across: foreign,
                ..crate::cmd::query::Graph::load(root)
            }),
        };
        let dependencies = dependencies(root, &dep_nodes)?;
        let packs = crate::sources::load(root)?;
        let offline_sources = config.strict()?.serve.offline_sources;
        Ok(Self {
            root: root.to_path_buf(),
            act,
            act_withheld,
            drafting: None,
            profile: None,
            tools: None,
            record,
            domain: model.provenance.domain,
            commit: model.provenance.commit,
            nodes,
            ids: Default::default(),
            dep_nodes,
            dep_bases,
            dependencies,
            skills,
            decisions,
            retrieval,
            indexed_commit,
            index_source,
            index_dir,
            claim_fields,
            classes,
            ontology,
            reviews: Default::default(),
            citations,
            decisions_rested_on,
            corpus_aliases,
            graph,
            graph_across,
            packs,
            offline_sources,
        })
    }
}

/// Whether this server may declare `act`, and why not where it may not — RFC-0029 §2.2.
///
/// Two of the four clauses live here; the third and fourth live where they can be answered.
///
/// 1. **A git committer identity resolves** for the serving process, in the corpus it serves
///    — the one value an act tool's commit takes from the checkout, since each sets its own
///    author (#2202). This is the criterion stated literally rather than by the transport
///    proxy §2.2's 2026-09-05 amendment retired. A checkout with no committer cannot declare
///    `act` on *any* transport, stdio included.
/// 2. **The declaration is configuration, never inference** — [`crate::config::ServeConfig`].
///    A server that satisfies clause 1 and was not told to write declares false, and that is
///    the arm taken by every repository that has not written the key.
/// 3. **Every listening socket is loopback.** Checked in [`serve_mcp_http`], because it is
///    the only entry point that binds one. Over stdio it is vacuous — the transport has one
///    peer and it is the process that started the server.
/// 4. **That the peer is the person clauses 1–3 describe is the operator's declaration, not
///    something the server detects.** Nothing here checks it, and nothing can. §2.2 says so
///    in as many words, and it is why `act` is configuration at all.
///
/// # A refusal, never a silent downgrade — unless the corpus asked for one
///
/// A repository that declared `act = true` and cannot satisfy clause 1 or 3 gets an error and
/// no server. The alternative — serve the read tools and declare `act: false` — is a
/// deployment that asked to be written into, was not, and has no way to find out: the
/// operator reads a running server as the answer to the question they asked. §5 specifies the
/// refusal for the HTTP arm and the reasoning does not stop at a transport.
///
/// `act = "when-identity"` asks the other question, and is what a new scaffold writes (#1444,
/// RFC-0029's 2026-11-05 amendment). The corpus says *write where you may*, so a clause that
/// fails withholds the tier instead, and the reason is said where the operator and the caller
/// each look: the banner, and every act tool's `capability-not-supported`. The objection
/// above was to a downgrade nobody can see, and this one is stated twice. Clause 2 is
/// untouched by it: the word is still configuration, written by the corpus, and a corpus that
/// writes nothing still declares false.
///
/// `socket` is clause 3's question, from the one caller that binds one: `None` over stdio,
/// where it is vacuous.
///
/// # Where the server drafts
///
/// Under `--drafts` clauses 1 and 3 are asked of the caller and not of the process (§2.2's
/// 2026-12-23 amendment, #429). The committer is whoever `[serve.oauth.authors]` maps the
/// call's verified subject to, so the checkout needs none, and the socket may be reachable
/// because every caller on it is named. Clause 2 stands: `--drafts` over a corpus that declares
/// no `act` is refused rather than read as the declaration.
pub(crate) fn act_declared(
    root: &Path,
    config: &crate::config::Config,
    socket: Option<Socket<'_>>,
) -> Result<ActDecision> {
    use crate::config::Act;
    let config = config.strict()?;
    let asked = config.serve.act;
    let mapped = config.serve.oauth.authors.len();
    let config = root.join(".yidam/config.toml");
    let drafts = socket.is_some_and(|s| s.drafts);
    if asked == Act::Off {
        if drafts {
            anyhow::bail!(
                "`--drafts` serves `propose`, and {} does not declare `[serve] act`. The corpus \
                 says whether a tool may write to it; a flag does not.",
                config.display()
            );
        }
        return Ok(ActDecision::default());
    }
    let failed = if drafts {
        if mapped == 0 {
            Some(
                "`--drafts` commits as the person each caller's subject is mapped to, and \
                 `[serve.oauth.authors]` maps nobody. Map at least one subject"
                    .to_string(),
            )
        } else if crate::cmd::propose::write::head(root).is_err() {
            Some(format!(
                "{} has no commit to draft on. Serve a git checkout, or a bundle \
                 `yidam cluster pin` made",
                root.display()
            ))
        } else {
            None
        }
    } else if git_committer(root).is_none() {
        Some(format!(
            "this checkout has no git committer identity to commit as, and an `act` tool writes \
             a proposal branch into the history that is the knowledge graph. Set `user.name` and \
             `user.email` in {}, or `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` in the \
             server's environment",
            root.display()
        ))
    } else {
        socket.filter(|s| !is_loopback(s.bind)).map(|socket| {
            let bind = socket.bind;
            let missing = match (socket.oauth, mapped) {
                (false, _) => format!(
                    "a shared token, or none, says who may connect and never who is writing. \
                     `--oauth` verifies a subject per caller (#427), and \
                     `[serve.oauth.authors]` in {} maps it to a committer",
                    config.display()
                ),
                (true, 0) => format!(
                    "`--oauth` verifies each caller's subject, and `[serve.oauth.authors]` in \
                     {} maps none of them to a committer",
                    config.display()
                ),
                (true, n) => format!(
                    "`--oauth` verifies each caller's subject, and `[serve.oauth.authors]` maps \
                     {n} of them to committers. A server that remote authors write through \
                     leaves each proposal in a vault for `yidam cluster land --drafts`, which is \
                     `--drafts --vault-url <url>` (#429)"
                ),
            };
            format!(
                "`--bind {bind}` is reachable from another machine, and a server that may write \
                 is declarable only where this machine is the whole of its peer set: {missing}. \
                 Or bind 127.0.0.1"
            )
        })
    };
    match (asked, failed) {
        (_, None) => Ok(ActDecision {
            act: true,
            withheld: None,
        }),
        (Act::WhenIdentity, Some(why)) => Ok(ActDecision {
            act: false,
            withheld: Some(format!(
                "`[serve] act = \"when-identity\"` in {} and the tier is withheld: {why}.",
                config.display()
            )),
        }),
        (_, Some(why)) => anyhow::bail!(
            "`[serve] act = true` in {} and {why}, or remove the key (RFC-0029 §2.2).",
            config.display()
        ),
    }
}

/// The socket [`act_declared`] asks clause 3 about.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Socket<'a> {
    pub bind: &'a str,
    /// Whether it verifies who each caller is (`--oauth`, #427).
    pub oauth: bool,
    /// Whether `propose` drafts for the caller and writes no branch (`--drafts`, #429).
    pub drafts: bool,
}

/// What [`act_declared`] decided: the tier, or why it is withheld where the corpus asked for
/// it conditionally. `withheld` is `Some` only with `act` false.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ActDecision {
    pub act: bool,
    pub withheld: Option<String>,
}

/// The committer a commit written here would carry, or `None` where git names none.
///
/// The committer and not the author (#2202). Every commit an act tool writes sets its own
/// author — `propose::write::commit_tree` and its siblings name the tool — and leaves the
/// committer to git, so the committer is the one identity a write needs from the checkout. A
/// probe of the author passed a checkout whose `commit-tree` then failed, and refused one
/// that wrote.
///
/// Read with `git var GIT_COMMITTER_IDENT` rather than two `config --get` calls, because that
/// is the value git itself would stamp: it applies the same precedence —
/// `GIT_COMMITTER_NAME`/`EMAIL` from the environment, then repository config, then global —
/// and it fails where git would fail rather than where a hand-rolled precedence happens to. A
/// server that checked `user.email` alone would pass a checkout that git refuses to commit in.
pub(crate) fn git_committer(root: &Path) -> Option<String> {
    // No `.rev()`: `git var` takes no revision and is the one subcommand measured to
    // *reject* `--end-of-options`.
    crate::git::Git::new(root)
        .args(["var", "GIT_COMMITTER_IDENT"])
        .try_run()
        .filter(|ident| !ident.is_empty())
}

/// Whether an address is on this machine and nowhere else — RFC-0029 §2.2 clause 3.
///
/// `127.0.0.0/8` and `::1`, and nothing else. Not a security boundary and §2.2 says so: every
/// socket transport has an unbounded peer set, anything on the host reaches loopback, and an
/// operator who wants `--http` reachable puts it behind a tunnel or a proxy — which
/// republishes a loopback port off-machine by design. What this separates is *this machine*
/// from *another machine* without inventing an authenticator, which is the most a server can
/// see from inside.
///
/// `0.0.0.0` and `::` are the two that matter and are not loopback: they are the default
/// spelling of "every interface", and a server that read the first octet would call
/// `0.0.0.0` foreign and `127.0.0.1` local by accident rather than on purpose.
#[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
pub(crate) fn is_loopback(bind: &str) -> bool {
    match bind.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_loopback(),
        Ok(std::net::IpAddr::V6(v6)) => v6.is_loopback(),
        // A name rather than an address, `localhost` included: what it resolves to is a
        // resolver's answer, not something this can see. Unproven is not loopback, which is
        // the direction §2.2 asks for — and `http::bind_address` refuses a name before this
        // is asked, so the address judged here is the address bound (#1259).
        Err(_) => false,
    }
}

/// What an operator is told when the HTTP transport binds somewhere another machine can reach
/// with no token required (#939), or `None` when it binds loopback or requires one.
///
/// A warning and not a refusal. Serving a public corpus to the network on purpose is a
/// deployment this repository plans for (#428), and a container behind its own proxy has to
/// bind `0.0.0.0` to be reached at all. What was wrong was the silence: the transport
/// authenticates nobody, and a bind that publishes every read tool said nothing at the moment
/// the operator could still change it.
///
/// `tools` is the served list rather than a hand-typed one, so the warning names a tool the
/// day the contract adds it. It is never `act`'s tools: [`serve_mcp_http`] refuses `act` off
/// loopback before this is asked.
///
/// A token silences it, and the banner says `auth: bearer token required` instead. A token is
/// one secret shared by every caller, so it narrows who can reach the tools to whoever holds
/// it; it does not say who they are, which is why it changes nothing about `act`. `--oauth`
/// silences it too: every caller then holds a verified token, and the banner names its issuer.
#[cfg(feature = "serve-http")]
pub(crate) fn exposure_warning(
    bind: &str,
    port: u16,
    tools: &[&str],
    authenticated: bool,
) -> Option<String> {
    if is_loopback(bind) || authenticated {
        return None;
    }
    Some(format!(
        "warning: `--bind {bind}` is not loopback, and this transport authenticates nobody. \
         Anyone who can reach port {port} can call every tool it serves ({}) and read every \
         `yidam://` resource: the corpus, its provenance, and `retrieve` over all of it. \
         Bind 127.0.0.1, set {} or `--token-file` to require a bearer token, or pass `--oauth`.",
        tools.join(", "),
        http::TOKEN_VAR
    ))
}

/// What an operator is told when the static bearer token is required on a bind another machine
/// can reach (#2697), or `None`.
///
/// The transport speaks plain HTTP, so only a proxy in front of it keeps the token off the wire
/// in the clear. `--oauth` is not asked about here.
#[cfg(feature = "serve-http")]
pub(crate) fn cleartext_warning(bind: &str, port: u16, static_token: bool) -> Option<String> {
    if is_loopback(bind) || !static_token {
        return None;
    }
    Some(format!(
        "warning: `--bind {bind}` is not loopback, and the bearer token is sent in cleartext \
         unless a proxy terminates TLS in front of port {port}."
    ))
}

/// The installed dependency set, with its node text taken from the startup walk (#357).
///
/// [`crate::cmd::lint::citations::installed`] answers where each dependency's corpus is and
/// what pin it carries, and leaves its nodes read-through-to-disk, which is what `lint`
/// wants. This swaps in the snapshot: `dep_nodes` was already walked for `retrieve`, and its
/// `content` is the same file text the gate would have read.
///
/// A lock that does not load is an error here, at startup (#1995): every tool call answers
/// from this snapshot and never reads `tonpa.lock` itself.
///
/// The two agree on names by construction — both resolve through [`crate::deps::resolved`] —
/// so a dependency present in one and absent from the other is not a case that can arise. A
/// dependency that resolved but whose corpus walked to nothing gets an empty snapshot rather
/// than a read-through: its nodes are absent, which is `external-citation-unresolved`'s
/// finding, and falling back to disk would let one dependency answer from a different moment
/// than the rest.
fn dependencies(
    root: &Path,
    dep_nodes: &[Node],
) -> Result<std::collections::BTreeMap<String, crate::cmd::lint::citations::Installed>> {
    let mut by_package = snapshots(dep_nodes);
    let mut installed = crate::cmd::lint::citations::installed(root)?;
    for (name, dep) in installed.iter_mut() {
        dep.nodes = crate::cmd::lint::citations::Nodes::Snapshot(
            by_package.remove(name).unwrap_or_default(),
        );
    }
    Ok(installed)
}

/// The startup walk, regrouped as each dependency's `<class>/<name>` → file text.
///
/// Split out so the test fixture builds its dependency set from the very `dep_nodes` it
/// serves, rather than restating their content beside them. A fixture whose snapshot and
/// whose nodes were written separately can drift into agreeing about a node that neither
/// surface actually holds.
fn snapshots(
    dep_nodes: &[Node],
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>> {
    let mut by_package: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, String>,
    > = Default::default();
    for node in dep_nodes {
        if let Some(package) = node.origin.as_deref() {
            by_package
                .entry(package.to_string())
                .or_default()
                .insert(node.id.clone(), node.content.clone());
        }
    }
    by_package
}

/// Which catalog entries each node cites.
///
/// `linked_paths` is the resolver `catalog-uncited` gates on — `links:` targets, prose
/// markdown links, edge `source:` values and declared quotations' `of:` values, resolved
/// against the node's own directory and the catalog's. Reusing it is what keeps the agent
/// surface and the gate from disagreeing about what a citation is. Which properties are
/// quotations is read from the class files on disk, as [`crate::claims::ClaimFields::load`]
/// reads which are claims.
///
/// `walk_md_files` for the catalog, not a recursive walk: it is `max_depth(1)` and skips
/// `README.md`, which is a REGEN target rather than a source. A deeper walk would invent
/// catalog entries no check knows about.
fn load_citations(root: &Path, nodes: &[Node]) -> std::collections::HashMap<String, Vec<String>> {
    let catalog_dir = crate::paths::yidam_catalog_dir(root);
    let corpus_dir = crate::paths::yidam_corpus_dir(root);
    let sources: std::collections::HashMap<std::path::PathBuf, String> =
        crate::walk::walk_md_files(&catalog_dir)
            .into_iter()
            .map(|p| {
                let rel = crate::paths::slash(p.strip_prefix(root).unwrap_or(&p));
                (crate::corpus::normalize(&p), rel)
            })
            .collect();
    if sources.is_empty() {
        return Default::default();
    }
    let classes = crate::corpus::read_classes(&corpus_dir);
    let universal = crate::universal::Universal::load(root);
    let quotations = crate::cmd::lint::quotations::Declared::new(&classes, &universal);

    nodes
        .iter()
        .filter(|n| n.is_local())
        .map(|n| {
            let path = corpus_dir.join(format!("{}.yml", n.id));
            let rel = crate::paths::slash(path.strip_prefix(root).unwrap_or(&path));
            let linked = crate::cmd::lint::checks::linked_paths(
                &path,
                &rel,
                &n.content,
                &catalog_dir,
                &quotations,
            );
            // By path, which is the order the walk sorts the catalog in.
            let mut cited: Vec<_> = linked
                .iter()
                .filter_map(|p| sources.get_key_value(p))
                .collect();
            cited.sort();
            let cited = cited.into_iter().map(|(_, rel)| rel.clone()).collect();
            (n.id.clone(), cited)
        })
        .collect()
}

/// Which decision records each node rests on, by record id.
///
/// [`crate::cmd::lint::checks::rests_on_a_decision`] is the function `verified-unsourced`
/// passes a node on, so a node that check passes on a record alone is the node served here with
/// that record named (#2387). A node resting on none has an empty list, not an absent key.
fn load_decisions_rested_on(
    root: &Path,
    nodes: &[Node],
) -> std::collections::HashMap<String, Vec<String>> {
    let corpus_dir = crate::paths::yidam_corpus_dir(root);
    let records = crate::corpus::load_decisions(root, &crate::paths::yidam_decisions_dir(root));
    let held = crate::corpus::DecisionIndex::build(&records);
    let classes = crate::corpus::read_classes(&corpus_dir);
    let universal = crate::universal::Universal::load(root);
    let quotations = crate::cmd::lint::quotations::Declared::new(&classes, &universal);
    nodes
        .iter()
        .filter(|n| n.is_local())
        .map(|n| {
            let path = corpus_dir.join(format!("{}.yml", n.id));
            let rel = crate::paths::slash(path.strip_prefix(root).unwrap_or(&path));
            let node = crate::corpus::Node::parse(path, rel, n.content.clone());
            let rests = crate::cmd::lint::checks::rests_on_a_decision(&node, &quotations, &held);
            (n.id.clone(), rests)
        })
        .collect()
}

/// What this server is about to serve, on stderr.
///
/// Shared by both transports rather than written once per transport: everything it reports is a
/// fact about the *corpus and the build* — how many nodes, whether an index is readable,
/// whether HEAD has moved past it — and none of it is about framing. A second copy would be a
/// second place for the staleness warning to go stale.
///
/// It is stderr on stdio because stdout carries JSON-RPC frames. It is stderr over HTTP for a
/// weaker reason: a person at a terminal reads it, and **a remote client cannot see it at all**.
/// That is #424, and this function is where its fix will land.
fn banner(state: &ServerState) {
    log_line!(
        "yidam MCP server — domain {:?}, {} node(s), {} skill(s), {} decision(s)",
        state.domain,
        state.nodes.len(),
        state.skills.len(),
        state.decisions.len(),
    );
    // Which binary answers, since a client's PATH need not be the one that was meant (#2560).
    let build = crate::report::YidamBlock::current();
    log_line!(
        "binary: yidam {} ({}) at {}",
        build.version,
        build.commit,
        std::env::current_exe().map_or_else(|_| "unknown".into(), |p| p.display().to_string())
    );
    match &state.retrieval {
        #[cfg(feature = "vector-read")]
        Retrieval::Vector(idx) => log_line!(
            "vector index: {} row(s), model {} — `retrieve` fuses vector and keyword rankings",
            idx.rows.len(),
            idx.model_id
        ),
        #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
        Retrieval::Remote(r) => log_line!(
            "vector index: {} — `retrieve` fuses vector and keyword rankings over corpus {}, model {}",
            r.index.describe(),
            r.corpus,
            r.model_id
        ),
        Retrieval::NoIndex => log_line!(
            "vector index: absent (no_index) — `retrieve` degrades to keyword search; \
             run `yidam embed && yidam index build` to build one"
        ),
        #[cfg(not(feature = "vector-read"))]
        Retrieval::NoVectorSupport => log_line!(
            "vector index: present but unreadable by this build (no_vector_support) — \
             `retrieve` degrades to keyword search; reinstall with `--features vector-read` for \
             fused vector and keyword rankings"
        ),
    }
    // What this server may do to the repository, said at connect time to the person who can
    // still stop it. A reader who sees nothing here is reading a server that only answers,
    // which is every server this repository shipped before RFC-0029.
    if let Some(profile) = &state.profile {
        log_line!(
            "profile: {} — `tools/list` serves only the profile's tools, each `url` under {}; \
             every canonical tool refuses with `not-in-profile`",
            profile.name.as_str(),
            profile.base
        );
    }
    if let Some(tools) = &state.tools {
        log_line!(
            "tools: {} only — `tools/list` serves no other, and every other canonical tool \
             refuses with `not-in-profile`",
            profile::names_sentence(tools)
        );
    }
    if let Some(why) = &state.act_withheld {
        log_line!("act: WITHHELD — {why} Only the read tools are served.");
    }
    if state.drafting.is_some() {
        log_line!(
            "act: DECLARED — `propose` and `cycle` are served, and `doubt` is not. `propose` \
             drafts from this corpus's own findings as the person the caller is mapped to. It \
             writes no branch here and nothing merges itself."
        );
    } else if state.act {
        log_line!(
            "act: DECLARED — `propose`, `doubt` and `cycle` are served. `propose` writes a \
             `propose/*` branch from this corpus's own findings, and `doubt` appends a \
             reader's words to a `propose/doubt/*` branch. Nothing merges itself, and no \
             epistemic commit is written anywhere else. A write reloads this server's corpus \
             snapshot, so reads after it answer from what was written; an edit made outside \
             this server still needs a restart."
        );
    }
    // Beside `act`, and for the same reason: what this server does to the working tree, said at
    // connect time to the person who can still stop it. Unlike `act` it is also said over
    // `--http`, where the operator is the reader and the callers are not.
    if state.record.is_some() {
        log_line!(
            "record: DECLARED — one line per tool call is appended to {}, naming the tool, a \
             digest of its arguments, the row count, whether retrieval was degraded, and the \
             corpus commit it answered from. Never the query text. The file is gitignored; \
             nothing here writes a commit.",
            record::PATH
        );
    }
    // Said, because a worktree answering from an index it did not build is answering from
    // another checkout's work, and the person who started the server should know whose.
    if let (Some("shared"), Some(dir)) = (state.index_source, &state.index_dir) {
        log_line!(
            "index: shared — this worktree has no .yidam/index of its own, so `retrieve` reads \
             the main worktree's at {} (RFC-0069)",
            dir.display()
        );
    }
    if let Some(indexed) = &state.indexed_commit {
        let head = &state.commit;
        if state.stale_index() == Some(true) {
            // "serving the stale index" is only true of a build that is serving it. A
            // build that cannot read the index still owes the warning — the staleness is
            // real and worth knowing before installing one that can — but must not claim
            // to be answering from it.
            let consequence = match state.retrieval.degraded_reason() {
                None => "serving the stale index; run `yidam index build` to refresh",
                Some(_) => "`retrieve` is not reading it; run `yidam index build` to refresh",
            };
            log_line!(
                "warning: HEAD ({head}) has advanced past the indexed commit ({indexed}) — \
                 {consequence}"
            );
        }
    }
}

/// [`resolve_root`], with what a server's refusal owes the client that started it (#2230).
///
/// A client registers a server once and starts it in every project, so a directory with no
/// corpus is the ordinary refusal here, not the odd one, and the person reading it is looking at
/// a client's log rather than a terminal. The refusal says which directory the process was in,
/// and that the way out may be to stop starting the server there. The Claude Code plugin's
/// launcher used to say this in its own terms; every client gets it from here now.
///
/// **The refusal is asked for here, not left to `ServerState::load`.** `resolve_root` refuses a
/// *named* root with no `.yidam/`, but with nothing named it answers the git toplevel or the
/// working directory and says nothing. The ordinary case, a project that is not a corpus, was
/// refused later and without the hint. Both transports resolve through here, so both carry it.
fn resolve_served_root(root: Option<&Path>) -> Result<std::path::PathBuf> {
    resolve_root(root)
        .and_then(|resolved| {
            crate::paths::require_yidam_repo(&resolved)?;
            Ok(resolved)
        })
        .map_err(|e| {
            anyhow::anyhow!(
                "{e}\n  If this project is not a corpus, stop starting the yidam server for it: \
             disable it, or remove it from this client's configuration for the project."
            )
        })
}

/// Serve the domain computer over MCP stdio. Blocks until stdin closes.
///
/// `root` is the corpus directory, or `None` to resolve it from wherever the client started
/// this process — see [`crate::paths::resolve_root`].
pub fn serve_mcp(root: Option<&Path>, profile: ProfileRequest<'_>) -> Result<()> {
    let root = resolve_served_root(root)?;
    // Before the corpus, for `act_declared`'s reason: a refusal belongs at the command.
    let config = crate::config::Config::at(&root);
    let tools = profile::served_tools(&root, &config, profile.name, profile.tools)?;
    let profile = profile::declared(&root, &config, profile.name, profile.public_base)?;
    let mut state = ServerState::load(&root)?;
    adopt_profile(&mut state, profile);
    state.tools = tools;
    banner(&state);
    log_line!("serving MCP over stdio — corpus {}", root.display());

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    run_loop(&mut state, stdin.lock(), stdout.lock())
}

/// Serve the same contract over HTTP. Blocks until the process is stopped.
///
/// What can be refused without the corpus is refused before the socket is bound: an address
/// that is not one, a token that cannot be read, a bundle that will not fetch, a root that is
/// not a corpus, and `act` off loopback. The corpus itself is loaded after the bind, so the
/// probes answer while it loads ([`http::serve`]); a load that fails still ends the process,
/// before any request has been served from it.
///
/// `bundle` serves an exported `.yiz`, or the branch `yidam cluster pin` bundled, in place of a
/// checkout — [`bundle`]. Read-only, unless `drafts` says `propose` leaves drafts in `vault`.
#[cfg(feature = "serve-http")]
#[allow(clippy::too_many_arguments)]
pub fn serve_mcp_http(
    root: Option<&Path>,
    bind: &str,
    port: u16,
    allow_origin: Vec<String>,
    token_file: Option<&Path>,
    oauth: Option<&Path>,
    bundle: Option<&str>,
    vault: Option<&crate::cmd::cluster::VaultArgs>,
    drafts: bool,
    profile: ProfileRequest<'_>,
    announce_flag: Option<bool>,
) -> Result<()> {
    // Before the corpus loads: a bind that is not an address and a token that cannot be read
    // are mistakes in the command, and the operator should hear about them before a walk.
    let ip = http::bind_address(bind)?;
    let token = http::token_source(&crate::env::Env::process(), token_file)?;
    // A bundle carries no pin (#2749).
    let pin = match bundle {
        Some(_) => crate::newer::PinAt::Nowhere,
        None => crate::paths::resolve_root_in(root, &crate::env::Env::process())
            .map_or(crate::newer::PinAt::Nowhere, crate::newer::PinAt::Disk),
    };
    let auth = authentication(token, oauth, &pin)?;
    let unpacked = match (bundle, root) {
        (Some(_), Some(root)) => anyhow::bail!(
            "`--bundle` and `--root {}` both name the corpus to serve. Pass one.",
            root.display()
        ),
        (Some(arg), None) => Some(bundle::unpack(arg, vault, drafts)?),
        (None, _) if vault.is_some() && !drafts => anyhow::bail!(
            "`--vault-url` is where `--bundle` is fetched from and `--drafts` are left, and \
             neither was passed."
        ),
        (None, _) => None,
    };
    let root = match &unpacked {
        Some(u) => u.root.clone(),
        None => resolve_served_root(root)?,
    };
    crate::paths::require_yidam_repo(&root)?;
    // Another machine reads what this serves, or `--oauth` says that one will (#2541). A token
    // does not change the answer, since whoever holds it is still elsewhere.
    if !is_loopback(bind) {
        crate::publish::clear_server(&root, &format!("`--bind {bind}`"))?;
    } else if auth.oauth().is_some() {
        crate::publish::clear_server(&root, "`--oauth`")?;
    }
    // RFC-0029 §2.2 clause 3, checked here because this is the only entry point that binds a
    // socket. A refusal and not a downgrade to `act: false`: an operator who wrote the key
    // and got a running server would read that as the answer to the question they asked.
    //
    // Before the bind, so a server that will not be allowed to write never holds the port —
    // and so from the configuration rather than the loaded state, which does not exist yet.
    //
    // A token does not lift it (#939). One shared secret says that a caller holds it, not who
    // the caller is, so it cannot supply the author §2.2 requires for a write.
    // The profile before `act`: a corpus declaring `act = true` under a read-only profile is
    // refused for the profile's reason, which is the one that names both settings.
    let config = crate::config::Config::at(&root);
    let tools = profile::served_tools(&root, &config, profile.name, profile.tools)?;
    let profile = profile::declared(&root, &config, profile.name, profile.public_base)?;
    let act = match &unpacked {
        Some(_) if !drafts => bundle::act(&config)?,
        _ => act_declared(
            &root,
            &config,
            Some(Socket {
                bind,
                oauth: auth.oauth().is_some(),
                drafts,
            }),
        )?,
    };
    let drafting = match vault {
        // Withheld with the tier: a server that drafts for nobody is one that reads.
        Some(vault) if drafts && act.act => {
            // Opened here so a url that names no store fails at the command.
            vault.open()?;
            let authors = config.strict()?.serve.oauth.authors.clone();
            Some(std::sync::Arc::new(drafts::Drafting::new(
                vault.clone(),
                authors,
            )))
        }
        _ => None,
    };
    // RFC-0104 §4: the flag, the variable, the corpus's own key, and then the bind. Decided
    // here, where each of the four is in hand, and before the socket is bound.
    let announcing = {
        let env = crate::env::Env::process();
        let asked = announce::decided(
            announce_flag,
            env.flag(&crate::env::SERVE_ANNOUNCE)?,
            config.strict()?.serve.announce,
            is_loopback(bind),
        );
        let word = match &auth {
            http::Auth::None => "none",
            http::Auth::Static(_) => "token",
            http::Auth::Provider(_) => "oauth",
        };
        // Under `--bundle` the root is scratch, which names nothing a reader could use.
        let checkout = unpacked.is_none().then_some(root.as_path());
        match asked.then(|| announce::Pending::new(&env, bind, word, checkout, bundle)) {
            Some(Ok(pending)) => Some(pending),
            // A machine with nowhere to announce still serves.
            Some(Err(e)) => {
                log_line!("yidam: not announced: {e:#}");
                None
            }
            None => None,
        }
    };
    let identity = unpacked
        .as_ref()
        .map(|u| (u.commit.clone(), u.domain.clone()));
    let load = move || {
        let mut state = ServerState::load_as(&root, act)?;
        state.drafting = drafting;
        adopt_profile(&mut state, profile.clone());
        state.tools = tools.clone();
        // What the bundle says it is, over what scratch says — see [`bundle`].
        if let Some((commit, domain)) = identity {
            state.commit = commit.unwrap_or(state.commit);
            state.domain = domain.unwrap_or(state.domain);
        }
        Ok(state)
    };
    let authenticated = !matches!(auth, http::Auth::None);
    let auth_line = match &auth {
        http::Auth::None => None,
        // Never the token. It is not held past this point anyway: only its digest is.
        http::Auth::Static(_) => Some("auth: bearer token required".to_string()),
        http::Auth::Provider(gate) => {
            let v = &gate.verifier;
            Some(format!(
                "auth: OAuth access token for {} from {} ({} signing keys)",
                v.settings().resource,
                v.settings().issuer,
                v.key_count()
            ))
        }
    };
    let cleartext = cleartext_warning(bind, port, matches!(auth, http::Auth::Static(_)));
    let announce = |state: &ServerState| {
        banner(state);
        let served = tools::list(state);
        let names: Vec<&str> = served["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str())
            .collect();
        if let Some(warning) = exposure_warning(bind, port, &names, authenticated) {
            log_line!("{warning}");
        }
        if let Some(warning) = &cleartext {
            log_line!("{warning}");
        }
        if let Some(line) = &auth_line {
            log_line!("{line}");
        }
        if let Some(drafting) = &state.drafting {
            log_line!("{}", drafting.banner());
        }
    };
    let policy = http::Policy {
        origins: allow_origin,
        auth,
    };
    // `unpacked` is held to here: the bundle's scratch directory lives as long as the server.
    let served = http::serve(ip, port, policy, load, announce, announcing);
    drop(unpacked);
    served
}

/// What `--profile`, `--public-base` and `--tools` asked for, before [`profile::declared`] and
/// [`profile::served_tools`] have read the configuration and decided.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ProfileRequest<'a> {
    pub name: Option<profile::ProfileName>,
    pub public_base: Option<&'a str>,
    pub tools: Option<&'a [String]>,
}

/// Put a decided profile on a loaded state. A corpus that asked for `act` conditionally has it
/// withheld here, with the profile as the reason: both profile tools are read-only, and a tier
/// granted under a profile that serves none of its tools would be a capability block that
/// says something false (RFC-0027 §2).
fn adopt_profile(state: &mut ServerState, profile: Option<profile::Profile>) {
    if let Some(profile) = &profile {
        if state.act || state.act_withheld.is_some() {
            state.act = false;
            state.act_withheld = Some(profile::withheld_act(profile));
        }
    }
    state.profile = profile;
}

/// How `--http` authenticates: nothing, the static token, or `--oauth` — and never two.
///
/// The OAuth file is read and its key set fetched here, before the bind, so a deployment whose
/// issuer is unreachable or misconfigured never holds the port: a server that started with no
/// keys would answer every caller 401 and look exactly like a server whose callers are wrong.
#[cfg(feature = "serve-http")]
fn authentication(
    token: Option<http::TokenDigest>,
    oauth: Option<&Path>,
    pin: &crate::newer::PinAt,
) -> Result<http::Auth> {
    Ok(match (token, oauth) {
        (Some(_), Some(path)) => anyhow::bail!(
            "`--oauth {}` and a static bearer token ({} or `--token-file`) were both given. \
             Use one: a resource server accepts only tokens issued for it, so `--oauth` takes \
             no shared secret beside them.",
            path.display(),
            http::TOKEN_VAR
        ),
        (Some(digest), None) => http::Auth::Static(digest),
        (None, Some(path)) => {
            let verifier = oauth::Verifier::start(oauth::Settings::load(path, pin)?)
                .map_err(|e| e.context(format!("`--oauth {}`", path.display())))?;
            http::Auth::Provider(Box::new(http::OAuthGate::new(verifier)?))
        }
        (None, None) => http::Auth::None,
    })
}

/// Read newline-delimited JSON-RPC messages from `input`, write responses to
/// `output`. Notifications (no `id`) are consumed without a response.
fn run_loop(state: &mut ServerState, input: impl BufRead, mut output: impl Write) -> Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}
                });
                writeln!(output, "{resp}")?;
                output.flush()?;
                continue;
            }
        };
        let Some(id) = msg.get("id").filter(|v| !v.is_null()).cloned() else {
            continue; // notification — nothing to send back
        };
        let method = msg["method"].as_str().unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

        let resp = match handle(state, method, &params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": e.code, "message": e.message}
            }),
        };
        writeln!(output, "{resp}")?;
        output.flush()?;
    }
    Ok(())
}

#[derive(Debug)]
pub(crate) struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub(crate) fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }
}

/// Dispatch one JSON-RPC method against this server's state.
///
/// **`&mut` since RFC-0029's write tier**, and the mutability reaches exactly one place:
/// `tools/call` on an `act` tool that wrote, whose reloaded snapshot
/// ([`ServerState::reloaded`]) replaces this one before the call is answered. Every other arm
/// reads. The alternative — interior mutability on the nine snapshot fields — would put the
/// write point out of the type system's sight, in a server whose whole contract is about when
/// its snapshot was taken.
fn handle(state: &mut ServerState, method: &str, params: &Value) -> Result<Value, RpcError> {
    handle_as(state, &Caller::Local, method, params)
}

/// Who sent a request, as the transport established it (#427).
///
/// Carried with the request and stored nowhere: [`ServerState`] outlives every request and
/// is shared by every connection, so a caller kept on it would be the last caller rather than
/// this one.
///
/// Only a [`Caller::Subject`] answers RFC-0029 §2.2's question — *what identity reaches
/// `propose`* — and [`drafts`] is what reads it. A server that does not draft writes as the
/// checkout's committer, whoever called.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "serve-http"),
    allow(dead_code, reason = "only the HTTP transport authenticates a caller")
)]
pub(crate) enum Caller {
    /// stdio: whoever ran the binary, the git committer [`git_committer`] resolves.
    Local,
    /// HTTP with no authentication configured.
    Anonymous,
    /// HTTP with the static bearer token: someone who holds the shared secret, and no one in
    /// particular.
    Token,
    /// HTTP with a verified OAuth access token: its `sub`, issued by the configured issuer
    /// for this resource.
    Subject(String),
}

/// [`handle`], for a caller the transport identified.
fn handle_as(
    state: &mut ServerState,
    caller: &Caller,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    let (answer, reloaded) = answered_as(state, caller, method, params);
    if let Some(reloaded) = reloaded {
        *state = reloaded;
    }
    answer
}

/// Whether a JSON-RPC message is a call that may write: [`tools::writes`], of a `tools/call`.
///
/// A transport that answers many calls at once answers these one at a time (#2715).
#[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
fn writes(msg: &Value) -> bool {
    msg["method"] == "tools/call" && msg["params"]["name"].as_str().is_some_and(tools::writes)
}

/// [`handle_as`], from a snapshot other calls may be answering from at the same moment, and
/// the snapshot a write left for the calls after this one: [`tools::answered`].
fn answered_as(
    state: &ServerState,
    caller: &Caller,
    method: &str,
    params: &Value,
) -> (Result<Value, RpcError>, Option<ServerState>) {
    let mut reloaded = None;
    let answer = (|| match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or("2024-11-05");
            Ok(json!({
                "protocolVersion": requested,
                "capabilities": {
                    "prompts": {},
                    "resources": {},
                    "tools": {},
                    // What this server backs, declared rather than discovered. See
                    // `yidam/sdks/parity/mcp/tools.json`.
                    "yidam": tools::capabilities(state),
                },
                "serverInfo": {"name": "yidam", "version": env!("CARGO_PKG_VERSION")},
                // How the tools sequence (contract 0.42.0, #1904). Read from the frozen
                // contract rather than written here, so the one test that holds the contract's
                // tool names holds the names this string uses.
                "instructions": match &state.profile {
                    Some(profile) => profile::instructions(profile).to_string(),
                    None => tools::instructions_served(state),
                },
            }))
        }
        "ping" => Ok(json!({})),
        "resources/list" => Ok(resources::list(state)),
        "resources/read" => {
            let uri = params["uri"]
                .as_str()
                .ok_or_else(|| RpcError::invalid_params("missing uri"))?;
            resources::read(state, uri)
        }
        "resources/templates/list" => Ok(resources::templates()),
        "prompts/list" => Ok(prompts::list(state)),
        "prompts/get" => prompts::get(state, params),
        "tools/list" => Ok(tools::list(state)),
        "tools/call" => {
            let name = params["name"]
                .as_str()
                .ok_or_else(|| RpcError::invalid_params("missing tool name"))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (answer, wrote) = tools::answered(state, caller, name, &args);
            reloaded = wrote;
            Ok(answer)
        }
        other => Err(RpcError {
            code: -32601,
            message: format!("method not found: {other}"),
        }),
    })();
    (answer, reloaded)
}

/// `yidam serve`'s arguments (#1629).
///
/// Which transport to serve is a decision over three flags, and clap holds only part of it
/// (`--http` requires `--mcp`); the rest is [`ServeArgs::transport`], beside the flags it reads.
#[derive(clap::Args, Debug)]
pub struct ServeArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Serve MCP over stdio — the agent surface. In the light default; `retrieve`
    /// fuses vector and keyword rankings, or degrades to keyword search without an index.
    #[arg(long)]
    mcp: bool,
    /// Serve LSP over stdio — the editor surface. In the light default.
    #[arg(long)]
    lsp: bool,
    /// Serve a profile's tools instead of the canonical ones (RFC-0027). `openai` serves
    /// `search` and `fetch`, for ChatGPT deep research and company knowledge.
    ///
    /// A rendering of `retrieve` and `get_node`, not a second implementation; every canonical
    /// tool refuses with `not-in-profile`. Read-only, so a corpus declaring `[serve] act = true`
    /// is refused. Needs a public base.
    #[arg(long, value_enum, value_name = "NAME", requires = "mcp")]
    profile: Option<profile::ProfileName>,
    /// The absolute URL every `url` a profile renders sits under, for this run.
    ///
    /// Overrides a top-level `public_base` in `.yidam/config.toml`. A loopback base such as
    /// `http://localhost:8787` is accepted, so a tunnel or a local test needs no deployment.
    #[arg(long, value_name = "URL", requires = "profile")]
    public_base: Option<String>,
    /// Serve only these canonical tools, comma-separated, for this run (#2442).
    ///
    /// Every other canonical tool refuses with `not-in-profile`, and the handshake lists the
    /// ones served. Overrides `[serve] tools` in `.yidam/config.toml`. A consulting repository
    /// needs only `retrieve,get_node,open_questions`.
    #[arg(
        long,
        value_name = "NAMES",
        value_delimiter = ',',
        requires = "mcp",
        conflicts_with = "profile"
    )]
    tools: Option<Vec<String>>,
    /// Serve MCP over HTTP instead of stdio — the remote agent surface (#423).
    ///
    /// Every platform that reaches a corpus by URL needs this; none of them can spawn a
    /// subprocess on someone else's machine. It serves the tiers the server declares; `act`
    /// needs RFC-0029's conditions, loopback bind among them. One corpus. With no token it
    /// authenticates nobody; set YIDAM_SERVE_TOKEN or `--token-file` to require one.
    #[cfg(feature = "serve-http")]
    #[arg(long, requires = "mcp")]
    http: bool,
    /// IP address to bind `--http` to; a name such as `localhost` is refused. Defaults to
    /// loopback, which the MCP spec asks for:
    /// a server on 0.0.0.0 is reachable by anything on the network, and this one
    /// authenticates nobody. Any other address prints a warning naming the tools it exposes.
    #[cfg(feature = "serve-http")]
    #[arg(long, default_value = "127.0.0.1", requires = "http")]
    bind: String,
    /// Port for `--http`.
    #[cfg(feature = "serve-http")]
    #[arg(long, default_value_t = 8787, requires = "http")]
    port: u16,
    /// A browser origin that may reach `--http`. Repeatable.
    ///
    /// The spec requires Origin validation against DNS rebinding, where a page on another
    /// site drives a server bound to localhost. A request carrying no Origin — curl, and
    /// every server-to-server client — is not a cross-origin request and passes without
    /// this flag.
    #[cfg(feature = "serve-http")]
    #[arg(long, value_name = "URL", requires = "http")]
    allow_origin: Vec<String>,
    /// A file holding the bearer token `--http` requires on every request.
    ///
    /// Or set YIDAM_SERVE_TOKEN; not both. There is no flag taking the token itself,
    /// because argv is visible in `ps` and in shell history. A token does not lift the
    /// loopback rule for `[serve] act`.
    #[cfg(feature = "serve-http")]
    #[arg(long, value_name = "PATH", requires = "http")]
    token_file: Option<std::path::PathBuf>,
    /// A TOML file naming the OAuth issuer whose access tokens `--http` accepts.
    ///
    /// yidam is the resource server and never issues a token. The file names this server's
    /// `resource`, the `issuer` and its `jwks_uri`. Not with a static token.
    #[cfg(feature = "serve-http")]
    #[arg(long, value_name = "PATH", requires = "http")]
    oauth: Option<std::path::PathBuf>,
    /// Leave what `propose` drafts in `--vault-url`, for `yidam cluster land --drafts` to land.
    ///
    /// For a server other machines reach. Each call drafts as the person `[serve.oauth.authors]`
    /// maps its verified subject to. The server writes no branch and holds no git key, and it
    /// does not serve `doubt`. The corpus must declare `[serve] act`.
    #[cfg(feature = "serve-http")]
    #[arg(long, requires_all = ["http", "oauth", "vault_url"], conflicts_with = "profile")]
    drafts: bool,
    /// Serve a bundle instead of a checkout: a file, or its sha256 to fetch from `--vault-url`.
    ///
    /// Either a `.yiz` or the branch bundle `yidam cluster pin` makes. It is unpacked into
    /// scratch and served read-only, unless `--drafts` is given with a branch bundle. A digest
    /// is verified before anything is unpacked.
    #[cfg(feature = "serve-http")]
    #[arg(long, value_name = "DIGEST|PATH", requires = "http")]
    bundle: Option<String>,
    /// The vault a `--bundle` digest is fetched from and `--drafts` are left in —
    /// `file:///path` or `s3://bucket/prefix`
    #[cfg(feature = "serve-http")]
    #[arg(long = "vault-url", value_name = "URL", requires = "http")]
    vault_url: Option<String>,
    /// The vault's name, which decides which credential variables are read
    #[cfg(feature = "serve-http")]
    #[arg(
        long,
        value_name = "NAME",
        default_value = "default",
        requires = "vault_url"
    )]
    vault: String,
    /// Announce this server to other programs you run, whatever its bind (RFC-0104).
    ///
    /// A server on loopback announces without this. It writes one file in a directory only
    /// you can read, naming its endpoint, corpus, pid, version and whether it needs a token,
    /// and never the token. `serve --list` reads those files.
    #[cfg(feature = "serve-http")]
    #[arg(long, requires = "http", conflicts_with = "no_announce")]
    announce: bool,
    /// Do not announce this server. Overrides `[serve] announce` and YIDAM_SERVE_ANNOUNCE.
    #[cfg(feature = "serve-http")]
    #[arg(long, requires = "http")]
    no_announce: bool,
    /// List the `serve --http` servers you are running on this machine, and serve nothing.
    ///
    /// Each announced server is asked whether it is still there. One that is gone is
    /// reported as stale and its file removed. `--format json` is for a program.
    #[cfg(feature = "serve-http")]
    #[arg(long, conflicts_with_all = ["mcp", "lsp"])]
    list: bool,
    #[cfg(feature = "serve-http")]
    #[command(flatten)]
    format: crate::cmd::FormatArg,
    /// The S3 region, where `--vault-url` is an S3 one
    #[cfg(feature = "serve-http")]
    #[arg(long = "vault-region", value_name = "REGION", requires = "vault_url")]
    vault_region: Option<String>,
    /// An S3-compatible endpoint, for a store that is not AWS
    #[cfg(feature = "serve-http")]
    #[arg(long = "vault-endpoint", value_name = "URL", requires = "vault_url")]
    vault_endpoint: Option<String>,
    /// Address the bucket in the path rather than the host, for endpoints that need it
    #[cfg(feature = "serve-http")]
    #[arg(long = "vault-path-style", requires = "vault_url")]
    vault_path_style: bool,
}

/// The transport `yidam serve`'s flags select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transport {
    /// `--lsp`: the editor surface, over stdio.
    Lsp,
    /// `--mcp`: the agent surface, over stdio.
    Mcp,
    /// `--mcp --http`: the agent surface, over HTTP.
    #[cfg(feature = "serve-http")]
    McpHttp,
}

impl ServeArgs {
    /// The transport these flags select, or why there is none: both stdio transports at
    /// once, or neither.
    pub(crate) fn transport(&self) -> Result<Transport> {
        if self.lsp && self.mcp {
            anyhow::bail!("pick one transport — `--lsp` or `--mcp`")
        }
        if self.lsp {
            return Ok(Transport::Lsp);
        }
        #[cfg(feature = "serve-http")]
        if self.mcp && self.http {
            return Ok(Transport::McpHttp);
        }
        if self.mcp {
            return Ok(Transport::Mcp);
        }
        anyhow::bail!("name a transport — `yidam serve --lsp` or `yidam serve --mcp`")
    }

    /// Under `--http`, put the queue in front of stderr, so nothing from here on waits for
    /// whoever reads it (#2797). `main` calls this before it writes a warning, which would
    /// otherwise wait on a pipe that is already full (#2859), and holds what it returns until the
    /// server is done. Any other transport has no queue, and gets a guard that waits for nothing.
    #[cfg(feature = "serve-http")]
    pub fn never_wait_for_stderr(&self) -> Result<crate::stderr::HeardOnPanic> {
        if !matches!(self.transport(), Ok(Transport::McpHttp)) {
            return Ok(crate::stderr::HeardOnPanic);
        }
        crate::stderr::never_wait()
            .map_err(|e| anyhow::anyhow!("could not start the thread that writes stderr: {e}"))
    }

    /// The tools this run was asked to serve: `--tools`, else `YIDAM_SERVE_TOOLS` (#2230).
    ///
    /// The variable is the session's choice and the flag wins. It was the Claude Code plugin's
    /// launcher that read it, so a client configured by hand had no way to narrow the server
    /// without editing its own arguments. It is read for the two MCP transports only, and
    /// `--profile` already says what is served, so naming both is refused rather than one
    /// silently outranking the other.
    fn tools_requested(&self, env: &crate::env::Env) -> Result<Option<Vec<String>>> {
        if self.tools.is_some() || self.lsp {
            return Ok(self.tools.clone());
        }
        let Some(list) = env.string(&crate::env::SERVE_TOOLS)? else {
            return Ok(None);
        };
        if self.profile.is_some() {
            anyhow::bail!(
                "{} and `--profile` both say what is served. Unset the variable or drop the \
                 profile.",
                crate::env::SERVE_TOOLS.name
            );
        }
        let names: Vec<String> = list
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect();
        Ok((!names.is_empty()).then_some(names))
    }

    /// Serve as these arguments ask. Blocks until the transport closes.
    //
    // Neither transport is gated any more, and that is the point: an agent surface only the
    // ML build carried was one almost nobody could reach. MCP's *semantic* retrieval still
    // needs `index`; every tool it serves does not, and the server reports the difference on
    // the handshake and on every `retrieve`.
    pub fn run(self) -> Result<()> {
        #[cfg(feature = "serve-http")]
        if self.list {
            let listing = announce::list(&crate::env::Env::process())?;
            // The envelope's `root` is where a report was computed. This one is about a
            // machine, so it names where the command stood: a repository, or a directory.
            let stood = crate::paths::working_root().or_else(|_| std::env::current_dir())?;
            return crate::report::finish(&stood, self.format.value, listing, |listing| {
                print!("{}", announce::render(listing));
            });
        }
        #[cfg(feature = "serve-http")]
        if self.format.value.is_json() {
            anyhow::bail!("`--format` is for `yidam serve --list`. A server prints no report.")
        }
        let transport = self.transport()?;
        let root = self.root.as_deref();
        let tools = self.tools_requested(&crate::env::Env::process())?;
        let profile = ProfileRequest {
            name: self.profile,
            public_base: self.public_base.as_deref(),
            tools: tools.as_deref(),
        };
        match transport {
            Transport::Lsp => crate::cmd::serve_lsp(root),
            Transport::Mcp => serve_mcp(root, profile),
            #[cfg(feature = "serve-http")]
            Transport::McpHttp => {
                let vault = self
                    .vault_url
                    .map(|vault_url| crate::cmd::cluster::VaultArgs {
                        vault: self.vault,
                        vault_url,
                        vault_region: self.vault_region,
                        vault_endpoint: self.vault_endpoint,
                        vault_path_style: self.vault_path_style,
                    });
                serve_mcp_http(
                    root,
                    &self.bind,
                    self.port,
                    self.allow_origin,
                    self.token_file.as_deref(),
                    self.oauth.as_deref(),
                    self.bundle.as_deref(),
                    vault.as_ref(),
                    self.drafts,
                    profile,
                    match (self.announce, self.no_announce) {
                        (true, _) => Some(true),
                        (_, true) => Some(false),
                        _ => None,
                    },
                )
            }
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{ServeArgs, Transport};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: ServeArgs,
    }

    fn parse(argv: &[&str]) -> ServeArgs {
        Harness::try_parse_from(std::iter::once("serve").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn lsp_alone_is_the_editor_surface() {
        assert_eq!(parse(&["--lsp"]).transport().unwrap(), Transport::Lsp);
    }

    #[test]
    fn mcp_alone_is_stdio() {
        assert_eq!(parse(&["--mcp"]).transport().unwrap(), Transport::Mcp);
    }

    #[test]
    fn both_stdio_transports_are_refused_by_name() {
        let err = parse(&["--lsp", "--mcp"]).transport().unwrap_err();
        assert_eq!(err.to_string(), "pick one transport — `--lsp` or `--mcp`");
    }

    #[test]
    fn no_transport_is_refused_by_name() {
        let err = parse(&[]).transport().unwrap_err();
        assert_eq!(
            err.to_string(),
            "name a transport — `yidam serve --lsp` or `yidam serve --mcp`"
        );
    }

    fn tools_with(argv: &[&str], tools: Option<&str>) -> anyhow::Result<Option<Vec<String>>> {
        let env = match tools {
            Some(t) => crate::env::Env::of(&[("YIDAM_SERVE_TOOLS", t)]),
            None => crate::env::Env::default(),
        };
        parse(argv).tools_requested(&env)
    }

    #[test]
    fn serve_tools_variable_is_read_as_tools() {
        let want = Some(vec!["retrieve".to_string(), "get_node".to_string()]);
        assert_eq!(
            tools_with(&["--mcp"], Some(" retrieve, get_node ,")).unwrap(),
            want
        );
        assert_eq!(tools_with(&["--mcp"], None).unwrap(), None);
        assert_eq!(tools_with(&["--mcp"], Some("  ")).unwrap(), None);
        assert_eq!(tools_with(&["--mcp"], Some(",")).unwrap(), None);
    }

    #[test]
    fn tools_flag_wins_over_the_variable() {
        let got = tools_with(&["--mcp", "--tools", "covers"], Some("retrieve")).unwrap();
        assert_eq!(got, Some(vec!["covers".to_string()]));
    }

    #[test]
    fn serve_tools_variable_beside_a_profile_is_refused() {
        let err = tools_with(&["--mcp", "--profile", "openai"], Some("retrieve")).unwrap_err();
        assert!(err.to_string().contains("YIDAM_SERVE_TOOLS"), "{err}");
        assert!(tools_with(&["--mcp", "--profile", "openai"], None)
            .unwrap()
            .is_none());
    }

    #[cfg(feature = "serve-http")]
    #[test]
    fn mcp_over_http() {
        let args = parse(&["--mcp", "--http"]);
        assert_eq!(args.transport().unwrap(), Transport::McpHttp);
    }

    #[cfg(feature = "serve-http")]
    #[test]
    fn http_does_not_lift_the_one_transport_rule() {
        let err = parse(&["--lsp", "--mcp", "--http"])
            .transport()
            .unwrap_err();
        assert_eq!(err.to_string(), "pick one transport — `--lsp` or `--mcp`");
    }

    #[cfg(feature = "serve-http")]
    #[test]
    fn http_is_not_a_transport_without_mcp() {
        // Clap requires `--mcp` beside `--http`; set directly, `--http` alone names nothing
        // and `--lsp --http` is the editor surface.
        let mut args = parse(&[]);
        args.http = true;
        let err = args.transport().unwrap_err();
        assert_eq!(
            err.to_string(),
            "name a transport — `yidam serve --lsp` or `yidam serve --mcp`"
        );
        args.lsp = true;
        assert_eq!(args.transport().unwrap(), Transport::Lsp);
    }
}

/// Whether the plugin, and so the server, has a skill called `name`.
pub(crate) fn is_plugin_skill(name: &str) -> bool {
    plugin_skills::SKILLS.iter().any(|(n, _)| *n == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node's citations come in the catalog's order, not the order the node writes them, and a
    /// source cited twice is listed once.
    #[test]
    fn a_node_s_citations_come_in_the_catalog_s_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let catalog = crate::paths::yidam_catalog_dir(root);
        std::fs::create_dir_all(&catalog).unwrap();
        for name in ["a.md", "b.md", "c.md", "uncited.md"] {
            std::fs::write(catalog.join(name), "---\nname: s\n---\n").unwrap();
        }
        let node = Node {
            id: "concept/x".into(),
            class: "concept".into(),
            label: String::new(),
            description: String::new(),
            content:
                "class: concept\nlinks:\n  - {target: ../../catalog/c.md, relationship: r}\n  \
                      - {target: ../../catalog/a.md, relationship: r}\n  \
                      - {target: ../../catalog/b.md, relationship: r}\n  \
                      - {target: ../../catalog/a.md, relationship: q}\n"
                    .into(),
            links: vec![],
            origin: None,
        };
        let cited = load_citations(root, &[node]);
        assert_eq!(
            cited["concept/x"],
            [
                ".yidam/catalog/a.md",
                ".yidam/catalog/b.md",
                ".yidam/catalog/c.md"
            ]
        );
    }

    /// The upstream corpus this fixture serves. Its `content` is real YAML rather than a
    /// stub, because `check_citation` compares a `span:` against exactly these bytes — a
    /// fixture whose foreign nodes said `class: concept` and nothing else could express a
    /// citation that resolves and none that quotes.
    pub(crate) fn dep_nodes() -> Vec<Node> {
        vec![
            Node {
                id: "concept/knowledge-graph".into(),
                class: "concept".into(),
                label: "Knowledge graph (upstream)".into(),
                description: "The dependency's account of a knowledge graph.".into(),
                content: "class: concept\nlabel: Knowledge graph (upstream)\ndescription: \
                          The dependency's account of a knowledge graph.\n"
                    .into(),
                links: vec![("concept/traversal".into(), "enables".into())],
                origin: Some("upstream".into()),
            },
            // An id no local node shares. The colliding node above is rescued by ordering
            // if the boundary is removed; this one is not, so it is the node that actually
            // pins the rule.
            Node {
                id: "concept/only-upstream".into(),
                class: "concept".into(),
                label: "Only upstream".into(),
                description: "Exists in the dependency and nowhere else.".into(),
                content: "class: concept\nlabel: Only upstream\ndescription: \
                          Exists in the dependency and nowhere else.\n"
                    .into(),
                links: vec![],
                origin: Some("upstream".into()),
            },
        ]
    }

    pub(crate) fn test_state() -> ServerState {
        let dep_nodes = dep_nodes();
        // A class that declares edges and one that declares none. The second is what makes
        // `licensed_edges`' "has said nothing" arm reachable, and that arm is the one a client
        // is most likely to read backwards. The third is a class file that does not parse: an
        // error naming its reason, not a class that has said nothing (#1636).
        let ontology = vec![
            crate::corpus::Class::parse(
                "concept.ont.yml",
                "class: concept\nedges:\n  - relationship: enables\n    target: concept\n    direction: out\n",
            ),
            crate::corpus::Class::parse("silent.ont.yml", "class: silent\n"),
            crate::corpus::Class::parse("broken.ont.yml", "label: \"unclosed\n"),
        ];
        ServerState {
            // A path that does not exist, like `corpus_dir` below and for the same reason:
            // this state is a snapshot and nothing in it may fall through to a disk read.
            // A `reload` against it fails loudly, which is what a test of the reload wants.
            root: std::path::PathBuf::from("/nonexistent/corpus-root"),
            // Read-only, which is every server that has not written the key. The act tools
            // are exercised against a real repository in `tests/suite/mcp_serve.rs`, where the
            // commits they write can be read back.
            act: false,
            act_withheld: None,
            drafting: None,
            profile: None,
            tools: None,
            // Recording nothing, which is every server that has not written the key. What a
            // record holds is exercised against a real repository in `tests/suite/mcp_serve.rs`, where
            // the lines it appends can be read back — a hand-built snapshot has no root to
            // append into, and `root` above names a path that deliberately does not exist.
            record: None,
            // Built from the nodes above rather than beside them, so the set this server
            // checks citations against is the set it serves. `corpus_dir` names a path that
            // does not exist, deliberately: the snapshot is what must answer, and a read that
            // fell through to disk would fail loudly here instead of quietly passing.
            dependencies: snapshots(&dep_nodes)
                .into_iter()
                .map(|(name, nodes)| {
                    (
                        name,
                        crate::cmd::lint::citations::Installed {
                            corpus_dir: std::path::PathBuf::from("/nonexistent/upstream/corpus"),
                            kind: crate::deps::DependencyKind::Fetched,
                            pin: Some("abc1234".into()),
                            nodes: crate::cmd::lint::citations::Nodes::Snapshot(nodes),
                        },
                    )
                })
                .collect(),
            ids: Default::default(),
            dep_nodes,
            dep_bases: Default::default(),
            domain: "test".into(),
            commit: "abc1234".into(),
            nodes: vec![
                Node {
                    id: "concept/knowledge-graph".into(),
                    class: "concept".into(),
                    label: "Knowledge graph".into(),
                    description: "A graph of knowledge nodes and typed edges.".into(),
                    content: "class: concept\nlabel: Knowledge graph\n".into(),
                    links: vec![("concept/traversal".into(), "enables".into())],
                    origin: None,
                },
                Node {
                    id: "concept/traversal".into(),
                    class: "concept".into(),
                    label: "? Traversal strategy".into(),
                    description: "How agents walk the graph.".into(),
                    content: "class: concept\nlabel: \"? Traversal strategy\"\n".into(),
                    links: vec![],
                    origin: None,
                },
            ],
            skills: vec![("my-skill".into(), "---\nname: my-skill\n---\n".into())],
            decisions: vec![("adr-1".into(), "id: adr-1\nsummary: choice\n".into())],
            retrieval: Retrieval::NoIndex,
            indexed_commit: None,
            index_source: None,
            index_dir: None,
            // No class declares a claim field here, so the predicate reads prose only —
            // which is what these fixtures are written in.
            claim_fields: Default::default(),
            // The three classes above, as the contract reads them.
            classes: ontology
                .iter()
                .map(|c| (c.name.clone(), c.contract()))
                .collect(),
            ontology,
            reviews: Default::default(),
            citations: Default::default(),
            decisions_rested_on: Default::default(),
            // Nothing declared, which is every corpus that has not written an
            // `[index.remote.corpora]` table — and the state `unknown_corpus` reports
            // against.
            corpus_aliases: Default::default(),
            // Empty, and the reason is worth stating: every query assertion worth making is
            // an assertion about a *corpus*, and this fixture is a hand-built `ServerState`
            // with no directory behind it. The query tool's cases live in the contract's
            // `cases/query/`, against the shared fixture corpus, where another language's
            // server runs the same ones.
            graph: crate::cmd::query::Graph::load(std::path::Path::new(
                "/nonexistent/query-fixture",
            )),
            // No dependencies, which is the state a `across: true` call must be told about
            // rather than left to read as "nothing matched".
            graph_across: None,
            // No packs, so `sources` is unbacked here. The source tools run against a pack on
            // disk in `tests/suite/mcp_serve.rs`, where its fixtures can be read.
            packs: Vec::new(),
            offline_sources: false,
        }
    }

    /// Off loopback the operator is told, and the warning names what is reachable (#939).
    ///
    /// `0.0.0.0` and `::` are the spellings of "every interface" an operator actually types, and
    /// a hostname is a name `is_loopback` will not guess about — `localhost` included (#1259)
    /// — so it warns too.
    #[test]
    #[cfg(feature = "serve-http")]
    fn a_bind_off_loopback_warns_and_names_what_it_exposes() {
        let tools = ["retrieve", "get_node"];
        for bind in [
            "0.0.0.0",
            "::",
            "192.168.1.20",
            "yidam.example",
            "localhost",
        ] {
            let warning = exposure_warning(bind, 8080, &tools, false)
                .unwrap_or_else(|| panic!("`--bind {bind}` said nothing"));
            assert!(warning.contains(bind), "{warning}");
            assert!(warning.contains("8080"), "{warning}");
            assert!(warning.contains("retrieve, get_node"), "{warning}");
            assert!(warning.contains("127.0.0.1"), "no repair named: {warning}");
            assert!(
                warning.contains(http::TOKEN_VAR),
                "no token repair: {warning}"
            );
            assert_eq!(
                exposure_warning(bind, 8080, &tools, true),
                None,
                "a token is the repair, so `--bind {bind}` with one says nothing"
            );
        }
    }

    /// Loopback is the default and the quiet case: a warning on every start would teach the
    /// operator to skip the one that matters.
    #[test]
    #[cfg(feature = "serve-http")]
    fn a_loopback_bind_says_nothing() {
        for bind in ["127.0.0.1", "127.8.9.10", "::1"] {
            assert_eq!(
                exposure_warning(bind, 8080, &["retrieve"], false),
                None,
                "{bind}"
            );
        }
    }

    /// A token off loopback is said to travel in cleartext (#2697). No token is the other
    /// warning's case.
    #[test]
    #[cfg(feature = "serve-http")]
    fn a_token_off_loopback_warns_that_it_travels_in_cleartext() {
        let warning = cleartext_warning("0.0.0.0", 8080, true).expect("said nothing");
        assert!(warning.contains("cleartext"), "{warning}");
        assert!(warning.contains("0.0.0.0"), "{warning}");
        assert!(
            warning.contains("terminates TLS in front of port 8080"),
            "{warning}"
        );
        assert_eq!(cleartext_warning("127.0.0.1", 8080, true), None);
        assert_eq!(cleartext_warning("0.0.0.0", 8080, false), None);
    }

    /// The handshake says which corpus, not only what the server can do (#424).
    ///
    /// This is the fact that had no home in the protocol: it was a banner on stderr, which a
    /// client that spawned the server can read and one that reached it by URL cannot.
    #[test]
    fn the_handshake_names_the_corpus_it_is_serving() {
        let state = test_state();
        let corpus = tools::capabilities(&state)["corpus"].clone();
        assert_eq!(corpus["domain"], state.domain);
        assert_eq!(corpus["commit"], state.commit);
        assert_eq!(corpus["nodes"], state.nodes.len());
        assert_eq!(corpus["skills"], state.skills.len());
        assert_eq!(corpus["decisions"], state.decisions.len());
        // Every key the contract requires is present, including the ones whose value is null.
        // A client that has to test for each separately cannot tell a thin server from an old
        // one, which is the ambiguity this block exists to close.
        for key in [
            "domain",
            "commit",
            "nodes",
            "skills",
            "decisions",
            "indexed_commit",
            "index_source",
            "stale",
        ] {
            assert!(
                corpus.get(key).is_some(),
                "`corpus` is missing `{key}`: {corpus:#?}"
            );
        }
    }

    /// `stale` has three states, and the third is the one a bool could not carry.
    #[test]
    fn staleness_is_unknown_when_there_is_no_commit_to_compare_against() {
        let mut state = test_state();

        // No index: nothing is behind anything.
        state.indexed_commit = None;
        assert_eq!(state.stale_index(), Some(false));

        // An index at this commit.
        state.indexed_commit = Some(state.commit.clone());
        assert_eq!(state.stale_index(), Some(false));

        // An index at another commit.
        state.indexed_commit = Some("0000000".into());
        assert_eq!(state.stale_index(), Some(true));

        // No repository to read a HEAD from — a projected mirror's honest answer, and the
        // reason the field is null-able rather than a bool.
        state.commit = crate::git::UNKNOWN_COMMIT.to_string();
        assert_eq!(
            state.stale_index(),
            None,
            "a server that cannot tell must say so rather than guess `false`"
        );
    }

    /// The resource and the handshake are two renderings of one fact, not two facts.
    #[test]
    fn graph_summary_and_the_handshake_agree_about_staleness() {
        let mut state = test_state();
        state.indexed_commit = Some("0000000".into());

        let capabilities = tools::capabilities(&state);
        assert_eq!(capabilities["corpus"]["stale"], true);

        let summary = resources::read(&state, "yidam://graph/summary").unwrap();
        let text = summary["contents"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("STALE"),
            "the handshake says stale and the resource does not: {text}"
        );

        state.commit = crate::git::UNKNOWN_COMMIT.to_string();
        let summary = resources::read(&state, "yidam://graph/summary").unwrap();
        let text = summary["contents"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("unknown"),
            "a server that cannot tell must not render a verdict: {text}"
        );
    }

    #[test]
    #[cfg(not(feature = "vector-read"))]
    fn a_light_build_says_why_it_cannot_use_an_index_that_exists() {
        // The whole point of the third state. Before this, a binary that could not read an
        // index and a corpus that had none both answered `degraded: true` and nothing else,
        // and the advice for one ("run index build") is wasted on the other.
        let mut state = test_state();
        state.retrieval = Retrieval::NoVectorSupport;
        let capabilities = tools::capabilities(&state);
        assert_eq!(capabilities["retrieve"]["vector"], false);
        assert_eq!(capabilities["retrieve"]["reason"], "no_vector_support");
    }

    #[test]
    fn the_capability_block_and_the_call_report_the_same_reason() {
        // They are one fact stated at two moments, and a client is entitled to assume they
        // agree — the contract says the handshake *promises* what every call will say.
        #[cfg(not(feature = "vector-read"))]
        let states = [Retrieval::NoIndex, Retrieval::NoVectorSupport];
        #[cfg(feature = "vector-read")]
        let states = [Retrieval::NoIndex];
        for retrieval in states {
            let mut state = test_state();
            state.retrieval = retrieval;
            let declared = tools::capabilities(&state)["retrieve"]["reason"].clone();
            let answered = handle(
                &mut state,
                "tools/call",
                &json!({"name": "retrieve", "arguments": {"query": "graph"}}),
            )
            .unwrap();
            let body: Value =
                serde_json::from_str(answered["content"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(body["degraded"], true);
            assert_eq!(body["degraded_reason"], declared);
        }
    }

    #[test]
    fn initialize_echoes_protocol_version() {
        let mut state = test_state();
        let result = handle(
            &mut state,
            "initialize",
            &json!({"protocolVersion": "2025-03-26"}),
        )
        .unwrap();
        assert_eq!(result["protocolVersion"], "2025-03-26");
        assert_eq!(result["serverInfo"]["name"], "yidam");
    }

    #[test]
    fn unknown_method_is_not_found() {
        let mut state = test_state();
        let err = handle(&mut state, "bogus/method", &json!({})).unwrap_err();
        assert_eq!(err.code, -32601);
    }

    #[test]
    fn run_loop_answers_requests_and_skips_notifications() {
        let mut state = test_state();
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            "\n",
        );
        let mut out = Vec::new();
        run_loop(&mut state, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<&str> = std::str::from_utf8(&out).unwrap().lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "one response per request, none for the notification"
        );
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["id"], 1);
        assert!(first["result"]["serverInfo"].is_object());
    }

    /// The decision table, for every row a checkout with an author can reach. The rows with no
    /// author need git's whole environment stripped, which is process-wide, so they are in
    /// `tests/suite/mcp_act_tier.rs` where each server is its own process.
    #[test]
    fn act_is_granted_withheld_or_refused_by_what_the_corpus_asked() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@t.co"],
            &["config", "user.name", "T"],
        ] {
            crate::git::fixture::git(root, args);
        }
        let asking = |act: &str| {
            std::fs::write(
                root.join(".yidam/config.toml"),
                format!("[serve]\nact = {act}\n"),
            )
            .unwrap()
        };
        let decided = |socket| act_declared(root, &crate::config::Config::at(root), socket);
        let at = |bind, oauth| {
            decided(Some(Socket {
                bind,
                oauth,
                drafts: false,
            }))
        };
        let granted = ActDecision {
            act: true,
            withheld: None,
        };

        asking("false");
        assert_eq!(at("0.0.0.0", false).unwrap(), ActDecision::default());

        asking("true");
        assert_eq!(decided(None).unwrap(), granted);
        assert_eq!(at("127.0.0.1", false).unwrap(), granted);
        let refused = at("0.0.0.0", false).unwrap_err().to_string();
        assert!(refused.contains("`--bind 0.0.0.0`"), "{refused}");

        asking("\"when-identity\"");
        assert_eq!(decided(None).unwrap(), granted);
        assert_eq!(at("::1", false).unwrap(), granted);
        let withheld = at("0.0.0.0", false).unwrap();
        assert!(!withheld.act);
        let why = withheld.withheld.unwrap();
        assert!(
            why.contains("withheld") && why.contains("`--bind 0.0.0.0`"),
            "{why}"
        );

        // #427: `--oauth` lifts nothing off loopback, and each refusal names what is missing
        // rather than what the operator already did.
        let refusal = |oauth: bool| at("0.0.0.0", oauth).unwrap_err().to_string();
        asking("true");
        let no_oauth = refusal(false);
        assert!(
            no_oauth.contains("`--oauth`") && no_oauth.contains("#427"),
            "{no_oauth}"
        );
        let unmapped = refusal(true);
        assert!(unmapped.contains("maps none of them"), "{unmapped}");
        std::fs::write(
            root.join(".yidam/config.toml"),
            "[serve]\nact = true\n\n[serve.oauth.authors]\n\"00u1\" = \"Ada <ada@example.org>\"\n",
        )
        .unwrap();
        let mapped = refusal(true);
        assert!(
            mapped.contains("maps 1 of them") && mapped.contains("`--drafts --vault-url"),
            "{mapped}"
        );
        // Loopback is loopback, with or without a verified subject.
        assert_eq!(at("127.0.0.1", true).unwrap(), granted);
    }

    /// Under `--drafts` the committer is the caller's, so the checkout needs none, and the bind
    /// may be reachable. The corpus still has to declare the tier and map somebody (#429).
    #[test]
    fn a_server_that_drafts_is_asked_for_a_mapping_and_not_for_a_committer_or_loopback() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let config = |text: &str| {
            std::fs::create_dir_all(root.join(".yidam")).unwrap();
            std::fs::write(root.join(".yidam/config.toml"), text).unwrap();
        };
        let decided = || {
            act_declared(
                root,
                &crate::config::Config::at(root),
                Some(Socket {
                    bind: "0.0.0.0",
                    oauth: true,
                    drafts: true,
                }),
            )
        };
        const ADA: &str = "\n[serve.oauth.authors]\n\"00u1\" = \"Ada <ada@example.org>\"\n";

        config(ADA);
        let undeclared = decided().unwrap_err().to_string();
        assert!(undeclared.contains("does not declare"), "{undeclared}");

        config("[serve]\nact = true\n");
        let unmapped = decided().unwrap_err().to_string();
        assert!(unmapped.contains("maps nobody"), "{unmapped}");
        config("[serve]\nact = \"when-identity\"\n");
        let withheld = decided().unwrap();
        assert!(!withheld.act && withheld.withheld.unwrap().contains("maps nobody"));

        config(&format!("[serve]\nact = true\n{ADA}"));
        let no_history = decided().unwrap_err().to_string();
        assert!(no_history.contains("no commit to draft on"), "{no_history}");

        crate::git::fixture::init(root);
        crate::git::fixture::commit(root, "genesis: x");
        assert!(decided().unwrap().act);
    }

    /// A reload re-reads the corpus and keeps the startup decision: over HTTP off loopback the
    /// tier was withheld after `load`, and a reload that re-derived it from `load` alone would
    /// grant it back.
    #[test]
    fn a_reload_keeps_the_tier_it_started_with() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@t.co"],
            &["config", "user.name", "T"],
        ] {
            crate::git::fixture::git(root, args);
        }
        std::fs::write(
            root.join(".yidam/config.toml"),
            "[serve]\nact = \"when-identity\"\n",
        )
        .unwrap();
        let mut state = ServerState::load(root).unwrap();
        assert!(state.act, "stdio with an author grants it");
        state.act = false;
        state.act_withheld = Some("withheld for the test".into());
        state.reload().unwrap();
        assert!(!state.act);
        assert_eq!(state.act_withheld.as_deref(), Some("withheld for the test"));
    }

    /// The loader `yidam serve` starts from reads each class file through
    /// `corpus::Class::contract` (#1636): the stem names the class, and a file that does not
    /// parse is an `Err` carrying its reason rather than an empty class. `test_state` builds
    /// its classes by hand, so only this test reaches the loader itself.
    #[test]
    fn the_loader_names_classes_by_stem_and_keeps_a_parse_failure() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let corpus = root.join(".yidam/corpus");
        std::fs::create_dir_all(&corpus).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@t.co"],
            &["config", "user.name", "T"],
        ] {
            crate::git::fixture::git(root, args);
        }
        std::fs::write(
            corpus.join("gage.ont.yml"),
            "class: station\nlabel: Gage\nedges:\n  - relationship: feeds\n    target: reach\n",
        )
        .unwrap();
        std::fs::write(corpus.join("reach.ont.yml"), "label: \"unclosed\n").unwrap();

        let state = ServerState::load(root).unwrap();
        let entry = |name: &str| {
            state
                .classes
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, c)| c.clone())
                .unwrap_or_else(|| panic!("no class `{name}` in {:?}", state.classes))
        };
        let gage = entry("gage").expect("gage.ont.yml parses");
        assert_eq!(gage.name, "gage", "the stem names it, not `class: station`");
        assert_eq!(gage.edges.len(), 1);
        assert!(state.classes.iter().all(|(n, _)| n != "station"));
        let reason = entry("reach").expect_err("reach.ont.yml does not parse");
        assert!(!reason.is_empty(), "the refusal carries a reason");
    }

    /// #1637: what `list_nodes` lists from a corpus on disk names each `x` node by its whole
    /// path. The class it shows is its first directory under the corpus (#1958).
    #[test]
    fn list_nodes_names_a_nested_node_by_its_whole_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::model::nested_fixture::stage(tmp.path());
        let mut state = ServerState::load(tmp.path()).unwrap();
        let result = super::tools::call(&mut state, "list_nodes", &serde_json::json!({}));
        let listed = &result["structuredContent"]["nodes"];
        let ids: Vec<&str> = listed
            .as_array()
            .unwrap_or_else(|| panic!("{result}"))
            .iter()
            .filter_map(|n| n["id"].as_str())
            .collect();
        assert_eq!(ids, crate::model::nested_fixture::IDS, "{result}");
        let classes: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["class"].as_str())
            .collect();
        assert_eq!(classes, ["a", "a", "a", "c"], "{result}");
    }

    /// A `tonpa.lock` that does not load stops the server at startup (#1995), on one line
    /// naming it, rather than serving a corpus with no dependencies.
    #[test]
    fn startup_is_refused_beside_a_lock_that_does_not_load() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::model::nested_fixture::stage(tmp.path());
        let lock = crate::paths::tonpa_lock_path(tmp.path());
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        std::fs::write(&lock, "[[package]\nname = \n").unwrap();
        let e = match ServerState::load(tmp.path()) {
            Ok(_) => panic!("a server started beside a lock that does not load"),
            Err(e) => format!("{e:#}"),
        };
        assert_eq!(e.lines().count(), 1, "{e}");
        assert!(e.contains("tonpa.lock"), "{e}");
    }

    /// So does a `tonpa.toml` that does not load (#2003), on one line naming it.
    #[test]
    fn startup_is_refused_beside_a_tonpa_toml_that_does_not_load() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::model::nested_fixture::stage(tmp.path());
        let config = crate::paths::tonpa_config_path(tmp.path());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, "[dependencies.sib]\npath = \"../sib\"\n[broken\n").unwrap();
        let e = match ServerState::load(tmp.path()) {
            Ok(_) => panic!("a server started beside a tonpa.toml that does not load"),
            Err(e) => format!("{e:#}"),
        };
        assert_eq!(e.lines().count(), 1, "{e}");
        assert!(e.contains("tonpa.toml"), "{e}");
    }
}
