use anyhow::Result;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file, relative to the repository root.
pub(crate) const FILE: &str = ".yidam/config.toml";

/// `.yidam/config.toml`.
///
/// **Every table refuses a key it does not know** (#2246). A misspelled key used to read as
/// absent, so `[due] questons_after` left the feature off without a word. `doctor --only
/// config` warned for one release before this, and now names the line that fails.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct YidamConfig {
    /// Read only by `index build`, which the light default binary does not carry. The
    /// field is still parsed there so a config naming a model is not rejected by a binary
    /// that simply cannot act on it.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    #[serde(default)]
    pub index: IndexConfig,
    #[serde(default)]
    pub lint: LintConfig,
    #[serde(default)]
    pub propose: ProposeConfig,
    #[serde(default)]
    pub catalog: CatalogConfig,
    #[serde(default)]
    pub due: DueConfig,
    #[serde(default)]
    pub doctor: DoctorConfig,
    #[serde(default)]
    pub schema: SchemaConfig,
    #[serde(default)]
    pub object: ObjectConfig,
    #[serde(default)]
    pub derive: DeriveConfig,
    #[serde(default)]
    pub serve: ServeConfig,
    /// The absolute URL this corpus is published under, if it is (RFC-0027 §5, RFC-0032 §4.2).
    ///
    /// A node's locator is `<public_base>/node/<class>/<name>`. Top-level rather than under
    /// `[serve]` because it is a fact about the corpus and not about one server: the profile
    /// `serve --mcp --profile openai` renders every `url` from it and refuses to start
    /// without one, `export --format rdf` renders the corpus's own nodes as locators under it
    /// (#2290), and a bundle carries it to whoever installs this corpus (#2568). `serve --public-base` overrides it for one run, which
    /// is what a tunnel or a loopback test wants.
    #[serde(default)]
    pub public_base: Option<String>,
    /// The stores this corpus keeps artifacts in, by name.
    ///
    /// Plural before it needs to be, and the reasoning is
    /// [`crate::vault::resolve`]'s: `[vault]` and `[vault.default]` are different config
    /// shapes, this file is committed, and a corpus that wrote the singular form is one a
    /// later release breaks. Exactly one entry is honoured today and a second is refused
    /// rather than resolved to the first.
    ///
    /// Never a credential. Those come from the environment, because this file is committed
    /// and a repository has already been found carrying an untracked `.env` that its own
    /// prescribed `git add -A` would have staged.
    #[serde(default)]
    pub vault: BTreeMap<String, crate::vault::VaultConfig>,
    /// Where this corpus's runs execute when they do not execute here (RFC-0026 §7).
    ///
    /// Everything in it is about **whether and where** a run happens — the remote, the
    /// image, the branch, the cap on open proposals. Nothing in it is about what a run may
    /// author, and `deny_unknown_fields` is what makes an attempt to add such a key a parse
    /// error rather than a line somebody reads as effective. §3's distinction, kept where it
    /// can be checked: *policy decides whether a run happens; it does not decide what a run
    /// may say.*
    #[serde(default)]
    pub cluster: ClusterConfig,
    /// Whether this corpus is authored or projected by a program (RFC-0064 §1). Absent is
    /// authored, which is every corpus before the table existed.
    #[serde(default)]
    pub corpus: crate::projection::CorpusMode,
}

/// The `[cluster]` section: the execution plane a run is generated for.
///
/// No default for `remote` or `image`, because a value compiled into the binary would be one
/// corpus's answer imposed on every other — `config.rs:52`'s argument, which is the same one
/// that leaves `max_open_proposals` unset until a corpus sets it. `branch` and `vault` have
/// defaults because they name conventions this repository already holds elsewhere: `main` is
/// what `clone` leaves a derived repository on, and `default` is the vault name whose
/// credentials the ambient `AWS_*` variables are honoured for.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterConfig {
    /// The git remote the lander writes and the pin reads. An SSH or HTTPS URL; what
    /// credential each pod holds for it is the manifest's concern, never this file's.
    #[serde(default)]
    pub remote: Option<String>,
    /// The branch a run advances. Operational commits land here; epistemic ones land on
    /// `propose/<input>` and this branch does not move.
    #[serde(default = "default_branch")]
    pub branch: String,
    /// The container image every pod runs — a build of this CLI with `git` and `sh` beside it.
    #[serde(default)]
    pub image: Option<String>,
    /// Which `[vault.<name>]` carries bundles between pods.
    #[serde(default = "default_vault")]
    pub vault: String,
    /// The Kubernetes namespace the generated manifest names. Unset leaves it to `kubectl`.
    #[serde(default)]
    pub namespace: Option<String>,
    /// How many `propose/*` branches may stand open before admission refuses to submit a
    /// workflow (#460 decision 8). Unset means the cap is undeclared, and `admit` says so.
    #[serde(default)]
    pub max_open_proposals: Option<usize>,
    /// The Kubernetes objects the manifest names. Each defaults to one derived from this
    /// corpus, so two corpora in one namespace share no credential (#1228).
    #[serde(default)]
    pub names: ClusterNamesConfig,
    /// What every pod requests, may use and may run for, unless its capability says otherwise
    /// in `.yidam/capabilities.toml` (#1231). Unset keys take the compiled-in sizes in
    /// `cmd/cluster/workflow.rs`, so a namespace with a `ResourceQuota` admits every pod.
    #[serde(default)]
    pub pod: ClusterPodConfig,
    /// How long a finished run's pods and workflow stay on the cluster (#1231).
    #[serde(default)]
    pub cleanup: ClusterCleanupConfig,
    /// What a pod may reach, as `yidam cluster network-policy` writes it (#1232). A
    /// NetworkPolicy matches addresses, not hostnames, so each is a list of CIDRs.
    #[serde(default)]
    pub egress: ClusterEgressConfig,
    /// How `land` authenticates its push (#1233). `deploy-key`, the default, is an SSH key in
    /// the `git_write` secret. `github-app` is a GitHub App's private key there instead, from
    /// which the lander mints an installation token that expires in an hour.
    #[serde(default)]
    pub git_auth: GitAuth,
    /// The App `git_auth = "github-app"` mints from. Refused under any other `git_auth`.
    #[serde(default)]
    pub github_app: Option<ClusterGithubAppConfig>,
}

/// The lander's push credential (#1233).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum GitAuth {
    /// An SSH deploy key, which has no expiry.
    #[default]
    DeployKey,
    /// A GitHub App installation token, minted in the lander pod, which expires in an hour.
    GithubApp,
}

/// `[cluster.github_app]`: the GitHub App whose private key is in the `git_write` secret.
///
/// No installation id: the lander asks GitHub for the installation on the remote's
/// repository, so this table holds nothing that changes when the App is reinstalled.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterGithubAppConfig {
    /// The App's id, from its settings page. Not a secret: it is in every JWT the App signs.
    pub app_id: u64,
    /// GitHub's REST API. Unset is github.com's; GitHub Enterprise Server's is
    /// `https://<host>/api/v3`.
    #[serde(default)]
    pub api_url: Option<String>,
}

/// `[cluster.names]`: an override for each object a generated workflow refers to by name.
///
/// Unset is the per-corpus default, `yidam-<corpus>-<role>`. There is no shared default to
/// fall back to: a constant name here is one write key for every corpus in the namespace,
/// which is the one-credential invariant (#460 decision 7) undone by a `kubectl` habit.
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterNamesConfig {
    /// The service account the pods and the executor run as.
    #[serde(default)]
    pub service_account: Option<String>,
    /// The secret `pin` and `admit` mount to read the remote.
    #[serde(default)]
    pub git_read: Option<String>,
    /// The secret `land` mounts to move a ref: the only credential that can.
    #[serde(default)]
    pub git_write: Option<String>,
    /// The secret every pod reads vault credentials from, for an `s3://` vault.
    #[serde(default)]
    pub vault_secret: Option<String>,
    /// The `PersistentVolumeClaim` a `file://` vault is mounted from.
    #[serde(default)]
    pub vault_claim: Option<String>,
    /// The service account the `--on-push` Sensor creates workflows as.
    #[serde(default)]
    pub events_account: Option<String>,
    /// The secret an `--on-push` EventSource checks each push against: GitHub's webhook
    /// secret, or a generic webhook's bearer token.
    #[serde(default)]
    pub webhook_secret: Option<String>,
}

/// `[cluster.pod]`, and the same keys under `[capability.<name>.cluster]`: one pod's bounds.
///
/// Each key is optional at both levels. A capability's key wins over `[cluster.pod]`'s, which
/// wins over the compiled-in size, key by key — so a calculator that needs more memory says so
/// and keeps the corpus's CPU request. A quantity is Kubernetes's own spelling (`"250m"`,
/// `"2Gi"`), checked when the manifest is generated rather than when the cluster refuses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterPodConfig {
    /// The CPU the scheduler reserves for the pod.
    #[serde(default)]
    pub cpu_request: Option<String>,
    /// The memory the scheduler reserves for the pod.
    #[serde(default)]
    pub memory_request: Option<String>,
    /// The CPU the pod is throttled at.
    #[serde(default)]
    pub cpu_limit: Option<String>,
    /// The memory the pod is killed at.
    #[serde(default)]
    pub memory_limit: Option<String>,
    /// How long the pod may run before Argo fails it. A hung calculator is stopped here,
    /// rather than holding the corpus's only run slot until someone deletes it.
    #[serde(default)]
    pub deadline_seconds: Option<u64>,
}

impl ClusterPodConfig {
    /// Every key set is one Kubernetes would accept, or an error naming `table` and the key.
    pub fn check(&self, table: &str) -> Result<()> {
        for (key, value) in [
            ("cpu_request", &self.cpu_request),
            ("memory_request", &self.memory_request),
            ("cpu_limit", &self.cpu_limit),
            ("memory_limit", &self.memory_limit),
        ] {
            if let Some(v) = value {
                if !is_quantity(v) {
                    anyhow::bail!(
                        "{table} {key} = {v:?} is not a Kubernetes quantity: a number, then \
                         optionally one of m, k, M, G, T, P, E, Ki, Mi, Gi, Ti, Pi, Ei"
                    );
                }
            }
        }
        if self.deadline_seconds == Some(0) {
            anyhow::bail!("{table} deadline_seconds = 0 would fail every pod before it starts");
        }
        Ok(())
    }
}

/// A Kubernetes resource quantity in the forms a person writes: `"500m"`, `"2"`, `"1.5Gi"`.
///
/// Narrower than the API's grammar, which also takes a sign and an exponent (`"1e3"`). Neither
/// is a size anyone sets for a pod, and a value refused here is one the corpus can respell; a
/// value passed here that the cluster refuses is a run that never starts.
fn is_quantity(s: &str) -> bool {
    const SUFFIXES: &[&str] = &[
        "Ki", "Mi", "Gi", "Ti", "Pi", "Ei", "m", "k", "M", "G", "T", "P", "E", "",
    ];
    let digits = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &s[digits.len()..];
    let mut parts = digits.splitn(2, '.');
    let whole = parts.next().unwrap_or("");
    let frac = parts.next();
    SUFFIXES.contains(&suffix)
        && !whole.is_empty()
        && whole.chars().all(|c| c.is_ascii_digit())
        && frac.is_none_or(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
}

/// `[cluster.cleanup]`: when Argo deletes a finished run's pods and the workflow itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterCleanupConfig {
    /// Argo's `podGC.strategy`: `OnPodSuccess`, `OnPodCompletion`, `OnWorkflowSuccess` or
    /// `OnWorkflowCompletion`.
    #[serde(default)]
    pub pod_gc: Option<String>,
    /// How long a workflow that succeeded is kept, in seconds.
    #[serde(default)]
    pub seconds_after_success: Option<u64>,
    /// How long a workflow that failed is kept, in seconds — longer, for whoever reads its logs.
    #[serde(default)]
    pub seconds_after_failure: Option<u64>,
}

impl ClusterCleanupConfig {
    /// The strategies Argo's `podGC` takes. A misspelt one is refused by the cluster when the
    /// workflow is submitted, which for a `CronWorkflow` is the next morning.
    pub const POD_GC: &[&str] = &[
        "OnPodSuccess",
        "OnPodCompletion",
        "OnWorkflowSuccess",
        "OnWorkflowCompletion",
    ];

    pub fn check(&self) -> Result<()> {
        if let Some(gc) = &self.pod_gc {
            if !Self::POD_GC.contains(&gc.as_str()) {
                anyhow::bail!(
                    "[cluster.cleanup] pod_gc = {gc:?} is not an Argo podGC strategy: one of {}",
                    Self::POD_GC.join(", ")
                );
            }
        }
        Ok(())
    }
}

/// `[cluster.egress]`: the addresses a generated NetworkPolicy lets a pod reach (#1232).
///
/// The hostnames a pod needs, given as CIDRs, because a NetworkPolicy cannot name a host.
/// What each pod may reach is the generator's (`cmd/cluster/egress.rs`); this says only where
/// those things are on this cluster's network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClusterEgressConfig {
    /// Where Argo's executor sidecar reaches the Kubernetes API from inside every pod: the
    /// API server's endpoint addresses, after DNAT, not the `kubernetes` service's cluster IP.
    /// Required, since without it no pod can report its output.
    #[serde(default)]
    pub executor: Vec<String>,
    /// Where the git remote is. Optional: unset, the pods that hold a git credential reach
    /// everywhere, and the pods that need the internet can reach the remote too.
    #[serde(default)]
    pub remote: Vec<String>,
    /// Where an `s3://` vault's endpoint is. Required for one, refused for a `file://` vault,
    /// which is a volume and reaches no network.
    #[serde(default)]
    pub vault: Vec<String>,
    /// Where STS is, for an `s3://` vault whose pods assume a role by web identity (#1234):
    /// the regional STS interface endpoint's addresses. Optional, since keys need no STS, and
    /// refused for a `file://` vault, like `vault`.
    #[serde(default)]
    pub sts: Vec<String>,
}

impl ClusterEgressConfig {
    /// Every address is a CIDR Kubernetes would accept, or an error naming the key.
    pub fn check(&self) -> Result<()> {
        for (key, list) in [
            ("executor", &self.executor),
            ("remote", &self.remote),
            ("vault", &self.vault),
            ("sts", &self.sts),
        ] {
            for cidr in list {
                if let Err(why) = parse_cidr(cidr) {
                    anyhow::bail!("[cluster.egress] {key} holds {cidr:?}, which {why}");
                }
            }
        }
        Ok(())
    }
}

/// A CIDR's address and prefix length, or why it is not one Kubernetes accepts as an `ipBlock`.
///
/// Host bits must be zero. Kubernetes warns on `10.0.0.1/8` and reads it as `10.0.0.0/8`, so
/// a corpus that wrote the first meant something narrower than it gets.
pub fn parse_cidr(cidr: &str) -> std::result::Result<(std::net::IpAddr, u8), String> {
    let (addr, len) = cidr
        .split_once('/')
        .ok_or("has no `/<prefix length>`".to_string())?;
    let addr: std::net::IpAddr = addr
        .parse()
        .map_err(|_| "does not begin with an IP address".to_string())?;
    let max = if addr.is_ipv4() { 32 } else { 128 };
    let len: u8 = len
        .parse()
        .ok()
        .filter(|l| *l <= max)
        .ok_or(format!("has a prefix length that is not 0 to {max}"))?;
    let bits: u128 = match addr {
        std::net::IpAddr::V4(a) => u32::from(a).into(),
        std::net::IpAddr::V6(a) => a.into(),
    };
    let host = u32::from(max - len);
    let mask = 1u128.checked_shl(host).map_or(u128::MAX, |b| b - 1);
    if bits & mask != 0 {
        return Err("sets bits past its prefix length; write the network address".to_string());
    }
    Ok((addr, len))
}

impl Default for ClusterConfig {
    fn default() -> Self {
        Self {
            remote: None,
            branch: default_branch(),
            image: None,
            vault: default_vault(),
            namespace: None,
            max_open_proposals: None,
            names: ClusterNamesConfig::default(),
            pod: ClusterPodConfig::default(),
            cleanup: ClusterCleanupConfig::default(),
            egress: ClusterEgressConfig::default(),
            git_auth: GitAuth::default(),
            github_app: None,
        }
    }
}

fn default_branch() -> String {
    "main".to_string()
}

fn default_vault() -> String {
    "default".to_string()
}

/// The `[index]` section.
///
/// Strict like every table here, so no field may sit behind `#[cfg(feature = ...)]`: the
/// light binary would then refuse a key it merely cannot act on. The fields it does not read
/// carry `allow(dead_code)` instead.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct IndexConfig {
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    pub model: Option<String>,
    /// Records `index build` hands the model per call, and so how often it reports progress.
    ///
    /// Absent is one: each record embedded alone, as a query is (#1428). Anything larger
    /// **moves the vectors**: the default model quantizes its activations with one scale per
    /// batch, so a record's vector depends on what it was batched with and drifts from the
    /// space queries are embedded in. It was also slower and larger when measured. See
    /// `embedding::DEFAULT_BATCH_SIZE`. `threads` and `session_options` move none.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    pub batch_size: Option<usize>,
    /// ONNX Runtime intra-op threads for `index build` (#1427).
    ///
    /// Absent is fastembed's choice: one per logical core. `0` hands the choice to ONNX
    /// Runtime itself, which is what Python `onnxruntime` does by default.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    pub threads: Option<usize>,
    /// ONNX Runtime session configuration entries for `index build`, passed through unread.
    ///
    /// For the settings with no key of their own here. #1427's was
    /// `mlas.disable_kleidiai = "1"`, for a build that stalled in KleidiAI's SME kernels.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    #[serde(default)]
    pub session_options: BTreeMap<String, String>,
    /// Where the embedding model is cached, relative to the corpus root (#1516).
    ///
    /// Absent is `$FASTEMBED_CACHE_DIR` when set, and otherwise `.fastembed_cache` under the
    /// root — not under the working directory, which is where fastembed alone would put it. Read
    /// by `index build`, by every search, and by `yidam model fetch`, which seeds it from a
    /// directory for a machine that cannot download. See `embedding::cache_dir`.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    pub cache_dir: Option<std::path::PathBuf>,
    /// The vector index this corpus publishes to and can be queried out of (RFC-0033).
    ///
    /// **Not feature-gated, and for the reason the `[lint]` note above gives about its own
    /// field**: the section is a corpus's declaration about itself, it lives in a committed
    /// file, and a build that cannot act on it should still be able to read it and say so.
    /// `doctor` reports a configured remote index in every build; only querying one needs
    /// `vector-read`.
    #[serde(default)]
    pub remote: Option<crate::s3vectors::RemoteIndexConfig>,
}

/// What this corpus has decided about its own gate.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LintConfig {
    /// Corpus-touching commits a dated finding may hold before it escalates to an error.
    ///
    /// Absent means no finding ever escalates, and that is the right default rather than a
    /// timid one. The number is a judgement about how fast *this* corpus is meant to
    /// consume what it collects — a breadth sweep landing twelve nodes it will link over
    /// the next eighty commits is healthy in one repository and over-collection in another
    /// — so a value compiled into the binary would be one corpus's answer imposed on every
    /// other, arriving as a build failure in a repository that never agreed to it.
    ///
    /// Declared here so the argument for the number lives in the repository that has to
    /// live with it:
    ///
    /// ```toml
    /// [lint]
    /// escalate_after = 100
    /// ```
    pub escalate_after: Option<usize>,
}

/// What this corpus has licensed `yidam propose` to draft.
///
/// Empty by default, and the default is the design rather than caution. `propose` drafts a
/// question from any finding, because recording a question asserts nothing the finding did
/// not already assert. Drafting a *deletion* asserts that the node should go, and no finding
/// says that — so it is licensed only by a corpus that says so here, about itself.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProposeConfig {
    /// Corpus-touching commits an uncited node may hold before `propose` drafts its
    /// withdrawal.
    ///
    /// Absent means no withdrawal is ever drafted, which is every corpus until someone turns
    /// it on. The reasoning is [`LintConfig::escalate_after`]'s and is not repeated: a number
    /// compiled into the binary would be one repository's judgement arriving as a proposed
    /// deletion in another that never agreed to it.
    ///
    /// ```toml
    /// [propose]
    /// withdraw_uncited_after = 400
    /// ```
    ///
    /// **Not `escalate_after` under another name.** That declares when a finding becomes a
    /// build failure, which is a statement about the gate. This declares when an uncited node
    /// stops being a sweep in progress and becomes over-collection, which is a statement
    /// about the corpus. A repository may reasonably hold the first and not the second, and
    /// most will: failing the build asks a person to look, and deleting the node decides what
    /// they would have concluded.
    pub withdraw_uncited_after: Option<usize>,

    /// Instances that must show a class lacks something before `propose` drafts the
    /// declaration (RFC-0096).
    ///
    /// Counted in nodes and not in links: one node that needed a word is a coinage, and a
    /// word many nodes each reached for is a kind the class has not named. It holds all three
    /// drafts to one number: a relationship to declare, a set to close, a policy to state.
    ///
    /// Absent means no class change is ever drafted, for
    /// [`Self::withdraw_uncited_after`]'s reason. How many instances make a kind depends on
    /// how many the corpus holds, which no default can know.
    ///
    /// ```toml
    /// [propose]
    /// revise_class_after = 5
    /// ```
    ///
    /// It drafts and never gates: `edge_policy: characteristic` licenses the coinage before
    /// the draft, beside it and after a person declines it.
    pub revise_class_after: Option<usize>,

    /// Recorded calls that must hit one gap before `propose` drafts an `open:` question for it.
    ///
    /// A gap is a class that holds no instance, or a relationship no instance authors. The
    /// count is read from `.yidam/consumption.json`, which `yidam record --fold` commits. It
    /// counts calls and not distinct questions, because one question asked of two machines has
    /// two ids there.
    ///
    /// Absent means none is ever drafted, for [`Self::withdraw_uncited_after`]'s reason. How
    /// many calls make a gap worth a person's time depends on how much a corpus is asked.
    ///
    /// ```toml
    /// [propose]
    /// open_gap_after = 20
    /// ```
    pub open_gap_after: Option<usize>,
}

/// What this corpus has decided about how its sources age.
///
/// Not `.yidam.toml`. That file is the *template provenance pin* — `origin`, `commit`,
/// `committed`, `release`, `cli` — and records which yidam governs a corpus. This one records what
/// the corpus decided about itself, which is where `escalate_after` and
/// `withdraw_uncited_after` already live.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CatalogConfig {
    /// Days a catalog entry may stand before it is worth looking at again, when the entry
    /// does not declare its own.
    ///
    /// A default rather than the mechanism: the per-entry `ttl_days:` is the primary form,
    /// because a gauge record and a statute do not age at the same rate. This exists for the
    /// common case of a corpus whose sources mostly do age alike, so that adopting a TTL is
    /// one line rather than one line per entry.
    ///
    /// Absent means **no entry expires unless it says so itself**, which is every corpus
    /// until someone turns it on. The reasoning is [`LintConfig::escalate_after`]'s and is
    /// not repeated.
    ///
    /// ```toml
    /// [catalog]
    /// ttl_days = 180
    /// ```
    pub ttl_days: Option<u32>,
}

/// When this corpus considers each of its clocks due.
///
/// Read by `yidam due`, and by nothing else. The keys here are the intervals the clocks it
/// reads had none of; the fourth interval it reads is [`CatalogConfig::ttl_days`] and is
/// deliberately **not** repeated here. A source's TTL is a statement about the source and
/// belongs where a source is configured — restating it under `[due]` would create two places
/// to change it and one of them would be wrong.
///
/// The `[doctor]` section (RFC-0066 §2).
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DoctorConfig {
    /// Offers this repository decided against, each mapped to the decision record that says
    /// why. Keyed by **offer id**, not check id: one check can carry offers from two
    /// releases, and a decline of the check would silence the later one unexamined.
    ///
    /// The rule is `[due.declined]`'s. A record that does not resolve is not honoured, and the
    /// offer warns again. A key naming no offer is reported, and `--strict` fails on it.
    ///
    /// ```toml
    /// [doctor.declined]
    /// scaffold-hooks = "no-claude-hooks"
    /// ```
    #[serde(default)]
    pub declined: BTreeMap<String, String>,
}

/// Who writes `.yidam/schemas/` (RFC-0066 §4).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SchemaOwner {
    /// `yidam schema` writes the generic schemas. The default.
    #[default]
    Yidam,
    /// The repository writes its own, and `yidam schema` leaves the directory alone.
    Repository,
}

/// The `[schema]` section.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SchemaConfig {
    /// ```toml
    /// [schema]
    /// owner = "repository"
    /// ```
    #[serde(default)]
    pub owner: SchemaOwner,
}

/// Every key absent is the default, and it means `yidam due` reports what it measured and
/// calls nothing due. That is not a degraded mode: a clock with no interval is a number
/// nobody has yet decided the meaning of, and inventing one in the binary would be the
/// failure [`LintConfig::escalate_after`] describes at greater length.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DueConfig {
    /// Corpus-touching commits an open question may stand before it is due a look.
    ///
    /// Commits, not days, and the reasoning is `history::Age`'s: how long a question has gone
    /// unanswered is a fact about the repository, and the repository's clock is `HEAD`. A
    /// corpus that has not committed has not ignored anything.
    ///
    /// ```toml
    /// [due]
    /// questions_after = 100
    /// ```
    pub questions_after: Option<usize>,
    /// Days a bounded inquiry ref may be in flight before it is due a look.
    ///
    /// **Days, and this is the second clock that counts them.** A phase is work somebody is
    /// doing in the world, and it does not stop having been open for four months because
    /// nobody committed to the corpus. That is the same argument
    /// [`crate::cmd::lint::ttl`] makes for a source's TTL, applied to the other quantity
    /// here that is not a fact about the repository.
    ///
    /// ```toml
    /// [due]
    /// phases_after = 60
    /// ```
    pub phases_after: Option<u32>,
    /// Corpus files that may change after the index was built before a rebuild is due.
    ///
    /// `1` means any change at all makes it due, which is what a repository that keeps
    /// semantic search sharp will want. A larger number is a corpus saying it is content for
    /// retrieval to lag its own edits by that much.
    ///
    /// ```toml
    /// [due]
    /// index_after = 25
    /// ```
    ///
    /// **Declarable in every build, and acted on by one.** `index build` is behind the `index`
    /// feature and the released binary does not carry it, so a corpus that declares this and
    /// installs the default build cannot discharge the clock. `due` says so on the row rather
    /// than reporting it as owed — see [`crate::cmd::due::State::Unbuildable`] — because the
    /// alternative is what #1061 found: a permanently red clock, and two repositories that
    /// silenced it rather than repaired anything. The key is still read in every build, for
    /// [`IndexConfig::remote`]'s reason: this is a corpus's declaration about itself, it lives
    /// in a committed file, and a build that cannot act on one should read it and say so.
    pub index_after: Option<usize>,
    /// Days a node may go on citing a source from before its latest version before it is due
    /// a re-read (#1200).
    ///
    /// **Days, counted from the commit that recorded the version**, for the TTL's reason: a
    /// source changed in the world, and a node resting on the old bytes does not rest on them
    /// any less for nobody having committed. `0` makes every such node due the day the version
    /// arrives, which is what a corpus that means to re-read on every change will want.
    ///
    /// ```toml
    /// [due]
    /// superseded_after = 14
    /// ```
    pub superseded_after: Option<u32>,
    /// The relationships by which a node rests on what it links to, for the `superseded` clock
    /// (#2874).
    ///
    /// **The corpus names them, because nothing else says.** A class declares a relationship's
    /// name and its two ends, and not whether the one supports the other. Each name is one the
    /// classes already license, read in the direction a link is written: the node that writes
    /// `depends-on` rests on its target.
    ///
    /// Named, the clock also lists each node resting on one that cites a changed source, until it is
    /// read again at or after the citing node was. A commit changing a node is a reading of it unless
    /// its verb is operational; `extract` counts, and so does the commit that adds the node (#3269).
    /// Absent, the clock looks one link out from the source, as it always has.
    ///
    /// ```toml
    /// [due]
    /// superseded_after = 14
    /// rests_on = ["depends-on"]
    /// ```
    #[serde(default)]
    pub rests_on: Vec<String>,
    /// Days an open ask may stand against a pin its corpus has since moved from before it is
    /// due a re-read (#1467).
    ///
    /// **Days, counted from the commit that moved the pin** in `.yidam/tonpa/tonpa.lock`. That
    /// commit is when this repository started reading the far side's new text, so it is when
    /// an answer could first have been seen. `0` makes every such ask due on the re-pin.
    ///
    /// ```toml
    /// [due]
    /// asks_after = 7
    /// ```
    pub asks_after: Option<u32>,
    /// Releases the template's origin may cut past this repository's pin before a re-vendor
    /// is due (#1511).
    ///
    /// **Releases, not days or commits.** A release is the unit a derived repository adopts:
    /// a fortnight with none costs nothing, and a single one can change the closed commit
    /// vocabulary. Counted by version against `.yidam.toml`'s `release`, from one
    /// `git ls-remote` of its `origin` — the one clock that reads the network. `0` makes any
    /// release past the pin due.
    ///
    /// ```toml
    /// [due]
    /// template_after = 2
    /// ```
    pub template_after: Option<u32>,
    /// Corpus-touching commits the ontology may go without a review before one is due
    /// (RFC-0094, #2132).
    ///
    /// **Commits, not days**, as [`Self::questions_after`] counts them: an ontology is strained
    /// by the instances written against it, and a year with no commits strains nothing. Counted
    /// from the commit that added the latest decision record marked `reviews: ontology`, or
    /// from the first class file where there is none. Editing a class does not discharge it.
    /// `0` reads as `1`, since a review just made leaves nothing to read.
    ///
    /// ```toml
    /// [due]
    /// ontology_after = 200
    /// ```
    pub ontology_after: Option<usize>,
    /// The external, listable sets this corpus means to cover, each read against the class
    /// whose instances should cover it (#1491).
    ///
    /// **The declaration is the interval.** Every other clock is an age against a number; this
    /// one is a gap against a list, and a corpus that names a universe has said it wants every
    /// member of it. A member with no instance is owed from the day it appears. No universe
    /// declared leaves the clock undeclared, as an absent `*_after` does.
    ///
    /// ```toml
    /// [[due.coverage]]
    /// source = "lis-136-legislation-list"
    /// select = "$.items[*].number"
    /// class = "bill"
    /// property = "number"
    /// ```
    #[serde(default)]
    pub coverage: Vec<CoverageConfig>,
    /// The dates this corpus watches, each a class, a `date` property on it and how many days
    /// ahead to look (RFC-0090, #2297).
    ///
    /// **The declaration is the interval, as [`Self::coverage`]'s is.** A renewal or a filing
    /// date is a property like any other until something compares it with today, and this is
    /// the one place that does. A node whose date is on or before today plus `within` is owed
    /// from the day the window reaches it. No table leaves the clock undeclared.
    ///
    /// ```toml
    /// [[due.dates]]
    /// class = "obligation"
    /// property = "renews"
    /// within = 90
    /// ```
    #[serde(default)]
    pub dates: Vec<DatesConfig>,
    /// Clocks this corpus decided it does not want, each naming the record that argues it.
    ///
    /// **Unset and declined are different states, and only one of them was a choice.** A
    /// corpus with no `index_after` and a corpus that examined a vector index and did not
    /// choose it report identically without this key, and the only remedy `due` offers the
    /// second is to declare an interval for work nobody intends — a clock that is
    /// permanently due, which is a clock a reader learns to skip.
    ///
    /// The key is the clock's `id` — `index`, `catalog`, `questions`, `phases`, `superseded`,
    /// `asks`, `coverage`, `template`, `dates`, `ontology` — and the value is a decision record in `.yidam/decisions/`, by its `id:` or its file stem.
    /// **The record is required**, and that is the whole of what makes this a declaration
    /// rather than a mute button: a decline naming a record this repository does not hold
    /// is not honoured, and `due` says so. It is `.yidam/lint-baseline.yml`'s property —
    /// an accepted finding and an unnoticed one are different objects, and a decline that
    /// no longer has anything behind it goes red rather than quiet.
    ///
    /// ```toml
    /// [due.declined]
    /// index = "due-clocks"
    /// ```
    #[serde(default)]
    pub declined: BTreeMap<String, String>,
}

/// One `[[due.coverage]]` table: a list somebody else keeps, and the class meant to cover it
/// (#1491).
///
/// A bill with no node, no catalog entry and no question was invisible to every other clock:
/// each measures something already in the repository. This names the thing that is not.
///
/// **Exactly one of [`Self::select`] and [`Self::column`]**, and which one says how the
/// artifact is read — JSON or TOML, or CSV. Both, or neither, is reported by `due` as a universe it
/// cannot measure rather than refused at load, so one bad table does not take the other clocks
/// down with the config.
#[derive(Debug, Default, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CoverageConfig {
    /// The catalog entry whose newest artifact enumerates the universe, by file stem or
    /// `name:`.
    pub source: String,
    /// Which of the entry's resources, when its records name more than one — compared with an
    /// artifact record's `resource:` after trimming. Absent reads the newest record whatever
    /// it names.
    #[serde(default)]
    pub resource: Option<String>,
    /// For a JSON or TOML artifact: where the identifiers are, as a path — `$`, `.key`,
    /// `['key']`, `[n]` and `[*]`. A string or a number there is a member. The bytes are TOML
    /// when the name they were read under ends in `.toml` (RFC-0051 §6).
    #[serde(default)]
    pub select: Option<String>,
    /// For a CSV artifact: the header of the column holding the identifiers.
    #[serde(default)]
    pub column: Option<String>,
    /// The class whose instances should cover the universe — the directory under
    /// `.yidam/corpus/`.
    pub class: String,
    /// The property on those instances that carries the identifier.
    ///
    /// Compared with the listed identifier ignoring case and everything that is not a letter
    /// or a digit, so `SB 214`, `S.B. 214` and `sb214` are one member.
    pub property: String,
    /// A regular expression a selected identifier must match to be a member (#1495).
    ///
    /// For a published list that mixes what this corpus covers with what it does not: an
    /// assembly's legislation list holds bills and joint resolutions beside concurrent and
    /// simple resolutions. Without it the corpus points the clock at a list its own fetcher
    /// filtered, and the clock then measures the fetcher, not the list.
    ///
    /// Matched against the identifier as the artifact gives it, trimmed, before the comparison
    /// key is taken, so `^(HB|SB)\b` reads `HB 1` as written. Members it excludes are counted
    /// in the report, so a pattern that excludes too much is visible rather than a quietly
    /// smaller universe.
    #[serde(default)]
    pub matches: Option<String>,
    /// An edge the covering instance must carry, for a class whose identifiers repeat across
    /// periods (#1495).
    ///
    /// Bill numbers restart every assembly, so a class-wide match counts the 136th's `HB 1` as
    /// covering the 137th's. With a scope, only an instance holding this relationship to this
    /// target covers a member, and one table per period works without a synthetic globally
    /// unique property.
    #[serde(default)]
    pub scope: Option<CoverageScopeConfig>,
    /// Also report the reverse direction: an instance of the class whose property names no
    /// member (RFC-0051 §6, #1526). A registry that drops a key leaves the node that carried
    /// it, and nothing else notices. It respects [`Self::scope`] and [`Self::matches`].
    #[serde(default)]
    pub orphans: bool,
    /// Instances [`Self::orphans`] leaves out, because they are kept on purpose after their
    /// key was removed. One table, or a list of them; an instance matching any is no orphan.
    ///
    /// yidam has no retired standing: the corpus says what "retired" means for it here, in
    /// the declaration that needs to know. Each instance left out is counted in the report.
    #[serde(default)]
    pub except: Option<CoverageExcept>,
}

/// One `[[due.dates]]` table: a date a class's instances carry, and how far ahead of it this
/// corpus wants to be told (RFC-0090, #2297).
///
/// All three keys are required, so a table missing one is refused when the config loads. What
/// only the corpus can settle is left to the clock, which reports the table as one it cannot
/// measure: a class this corpus does not define, or a property not declared `type: date`.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DatesConfig {
    /// The class whose instances carry the date — the directory under `.yidam/corpus/`.
    pub class: String,
    /// The property holding it. Declared `type: date` by the class or by `universal.yml`.
    pub property: String,
    /// Days ahead of today the window reaches. `0` is owed on the day itself.
    ///
    /// A date already past is inside every window: it lapsed, and it stays owed until a commit
    /// moves it.
    pub within: u32,
}

/// One [`CoverageConfig::except`] table, or a list of them.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum CoverageExcept {
    One(CoverageExceptConfig),
    Many(Vec<CoverageExceptConfig>),
}

impl CoverageExcept {
    /// The tables, however many were written.
    pub fn tables(&self) -> &[CoverageExceptConfig] {
        match self {
            Self::One(t) => std::slice::from_ref(t),
            Self::Many(ts) => ts,
        }
    }
}

/// An instance [`CoverageConfig::orphans`] leaves out: one whose `field` matches `matches`.
#[derive(Debug, Default, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CoverageExceptConfig {
    /// A property name, or `label`.
    pub field: String,
    /// A regular expression, matched against each value of `field`.
    pub matches: String,
}

/// The edge a [`CoverageConfig::scope`] requires.
#[derive(Debug, Default, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CoverageScopeConfig {
    /// The `relationship:` of the `links:` entry, compared after trimming.
    pub relationship: String,
    /// The node the edge must reach, as a path under `.yidam/corpus/`:
    /// `general-assembly/136th-general-assembly.yml`. Compared with each link's target as
    /// that link resolves from its own node, so a node may write it relatively.
    pub target: String,
}

/// Where the artifact this corpus is about lives, in this repository.
///
/// **The paths are here and not in the kuten, and that is settled** — RFC-0028 §4, Erratum 5.
/// A kuten is an upstream-authored profile vendored unchanged, `inquiry` is one profile
/// serving six repositories with six object shapes, and the only thing a corpus writes about
/// it is `{kuten, revision}`. There is no channel by which a corpus supplies paths to a
/// profile, and paths are a fact about a repository rather than about a practice. The kuten
/// declares the *direction* of the arrow; this declares where the arrow points. It is the
/// `clocks` precedent: the kuten proposes values and never holds live ones.
///
/// Absent means the repository has **one** register and the corpus vocabulary governs every
/// commit, which is what every repository did before this key existed.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ObjectConfig {
    /// Globs naming the artifact register, relative to the repository root.
    ///
    /// `**` spans any number of path segments and `*` any run within one. A glob also claims
    /// everything beneath what it names, so `"web"` and `"web/**"` say the same thing.
    ///
    /// Read by `lint --commits`, which declines to report a commit touching **only** these
    /// paths against the corpus vocabulary. `feat:` on the artifact is not a corpus-vocabulary
    /// violation; measured across the population, 40 off-vocabulary commits in one derived
    /// repository and 75 in another touch no corpus file at all.
    ///
    /// A commit touching both registers is governed by the corpus register, and a commit
    /// listing no paths — the authored merge — is too.
    ///
    /// A glob written `!pattern` gives what it covers back to the corpus, in any order and
    /// with nothing beneath it claimable again (#2078): see [`crate::kuten::Registers`].
    ///
    /// ```toml
    /// [object]
    /// paths = ["web/**", "!web/src/feeds", "crates/**", "package.json"]
    /// ```
    #[serde(default)]
    pub paths: Vec<String>,
}

/// Where this repository keeps the arguments it derives from its corpus (RFC-0045).
///
/// A derived repository writes its memos, dossiers and findings where its own practice puts them
/// — `dossier/`, `briefs/`, `analysis/` in the three that built a gate for this — and no
/// directory is compiled in for the same reason `[object]` has none: where an argument lives is a
/// fact about a repository and not about the practice.
///
/// Absent means `derive check` has nothing to read, reports nothing, and passes. That is every
/// repository before this key existed.
///
/// Unknown keys are refused (RFC-0063 §3.5): a CLI that read a later key as nothing would check
/// nothing under it and pass.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeriveConfig {
    /// Globs naming the artifacts `derive check` reads, relative to the repository root.
    ///
    /// The `[object] paths` grammar without its `!` exception: `**` spans any number of
    /// segments, `*` any run within one, and a glob claims everything beneath what it names. Under them, a `.yml` or `.yaml` file
    /// is an artifact, and so is a `.md` file that opens with YAML frontmatter; a `.md` without
    /// frontmatter is prose beside the artifacts and is skipped.
    ///
    /// ```toml
    /// [derive]
    /// paths = ["dossier/**"]
    /// ```
    #[serde(default)]
    pub paths: Vec<String>,
    /// JSON span records read through declared pointers (RFC-0063 §3), each one a citation.
    #[serde(default)]
    pub records: Vec<DeriveRecords>,
}

/// One `[[derive.records]]` mapping: where the JSON files are, which values in them are span
/// records, and where in each record its node, span, governing quote and tier sit.
///
/// ```toml
/// [[derive.records]]
/// export = "traffic-design"
/// records = ["/models/*/formulation"]
/// node = "0/node"
/// span = "0/span"
/// ```
#[derive(Debug, Default, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeriveRecords {
    /// A pinned path dependency whose export holds the records; they cite its corpus at the pin.
    pub export: Option<String>,
    /// Globs over this repository's own JSON files, in the `paths` grammar; they cite this
    /// repository's corpus. Exactly one of `export` and `paths` is given.
    pub paths: Option<Vec<String>>,
    /// RFC 6901 pointers to the records, with `*` matching every member of an array or object.
    pub records: Vec<String>,
    /// Relative pointers from a record to its parts. `node` and `span` default to `0/node` and
    /// `0/span`; `governing` to `span`; `tier` is read only when given.
    pub node: Option<String>,
    pub span: Option<String>,
    pub governing: Option<String>,
    pub tier: Option<String>,
    /// A relative pointer from a record to the package it rests on, or to a list of them
    /// (RFC-0079, the landed record). A mapping that gives it holds each record to the files
    /// and pins the package names, takes `paths`, and takes none of the four pointers above.
    ///
    /// ```toml
    /// [[derive.records]]
    /// paths = [".yidam/runs/intersect/**"]
    /// records = ["/rows/*"]
    /// package = "0/rests_on"
    /// ```
    pub package: Option<String>,
}

/// What this repository permits a server it starts to do — RFC-0029.
///
/// # Why a repository's own file and not a flag
///
/// RFC-0029 §2.1 decides that an `act` declaration is **configuration, never inference**: a
/// server that satisfies every condition for writing and was not told to write declares
/// false. A flag would put the declaration in the argv of whatever launcher happened to spawn
/// the process — an agent's client config, a desktop app's manifest, a shell alias — so the
/// answer to *may this corpus be written to by a tool* would be a property of who started the
/// server rather than of the corpus. This file is committed, and the repository is the thing
/// that has to live with what a tool wrote into it.
///
/// RFC-0029's open question offered `.yidam/capabilities.toml` as a third option. **It does
/// not exist** — the name appears in RFC-0026 and RFC-0028 prose and nothing reads it — so the
/// choice was this key or a flag.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ServeConfig {
    /// Whether a server started against this corpus may declare the `act` capability.
    ///
    /// **`false` is the default and a server that satisfies every other condition still
    /// declares false without this key.** That is §2.1's rule and it is the whole difference
    /// between the write tier and every read tier: a read tier's absence says the server
    /// *cannot*, and is therefore discovered; this says the deployment *will not*, and a
    /// policy that a server can discover about itself is not a policy.
    ///
    /// Declaring it true is not sufficient either. RFC-0029 §2.2's clause 1 requires that a
    /// git committer identity resolve in the corpus being served — the one value an act
    /// tool's commit takes from the checkout — and clause 3 requires every listening
    /// socket to be loopback. Both are checked at startup, and both fail the server rather
    /// than quietly downgrading it: a server that was told to write and serves reads instead
    /// is a deployment that believes something false about itself.
    ///
    /// **`"when-identity"` is the conditional form, and what a new scaffold writes** (#1444,
    /// RFC-0029's 2026-11-05 amendment). It declares `act` where clause 1 and clause 3 hold,
    /// and where either does not it **withholds** the tier — serving the read tools, saying
    /// which clause failed at connect time and in every act tool's refusal — rather than
    /// refusing the server. `true` keeps the refusal: it is the form for an operator who wants
    /// a server that cannot write to be no server at all.
    ///
    /// ```toml
    /// [serve]
    /// act = true            # or "when-identity"; false and absent are the same
    /// ```
    #[serde(default)]
    pub act: Act,
    /// Whether a server started against this corpus appends a line per `tools/call` to
    /// `.yidam/record/calls.jsonl` — [`crate::cmd::serve::record`].
    ///
    /// **`false` is the default, on the precedent `[due]` and `ttl_days` set**: the corpus
    /// declares, nothing is compiled in. A number or a policy compiled into the binary would be
    /// one repository's judgement arriving in another that never agreed to it, and that argument
    /// is sharper here than for `escalate_after`, because over `--http` the thing being recorded
    /// is traffic from callers this server cannot authenticate.
    ///
    /// **Not `act` under another name.** `act` declares what the server may write *into the
    /// graph*, and carries an identity gate because the history it writes is the knowledge
    /// graph. This declares that the server keeps an operational record of what it was asked —
    /// RFC-0026's permitted side, closest to `index:` in the commit vocabulary's own table — and
    /// needs no author, because nothing it writes is testimony.
    ///
    /// ```toml
    /// [serve]
    /// record = true
    /// ```
    #[serde(default)]
    pub record: bool,
    /// Whether a line of that record also keeps the words the corpus had no name for (#2135):
    /// what `covers` could not place, and a class or relationship a query named that the
    /// corpus does not have.
    ///
    /// **A second key and not a wider `record`.** A corpus that set `record` was told no query
    /// text would be kept. These words are query text, so keeping them takes a declaration of
    /// its own. They stay in the gitignored file: `yidam record --fold` never copies them.
    ///
    /// ```toml
    /// [serve]
    /// record = true
    /// record_words = true
    /// ```
    #[serde(default)]
    pub record_words: bool,
    /// Whether a server started against this corpus answers `search_sources` and
    /// `resolve_source` from its source packs' recorded fixtures, and asks no publisher (#1319).
    ///
    /// **For a server whose environment has no network**, which RFC-0048 §8 says returns the
    /// fixtures rather than an error. Declared and not inferred, on `act`'s precedent: a server
    /// that guessed it was offline from one failed request would answer the next caller from a
    /// file while the publisher was up. Every answer says which it gave, in `answered`.
    ///
    /// Scoped to the source tools by its name. It does not stop a remote index from being read.
    ///
    /// ```toml
    /// [serve]
    /// offline_sources = true
    /// ```
    #[serde(default)]
    pub offline_sources: bool,
    /// The canonical tools a server started against this corpus serves, or every tool its
    /// tiers back when absent (#2442).
    ///
    /// **For a repository that only consults a corpus.** A client is sent every tool
    /// definition with every request, so a tool it never calls is paid for on each one. Every
    /// other canonical tool refuses with `not-in-profile`, and `capabilities.yidam.tools` lists
    /// these. It narrows and never widens: a named tool whose tier is not backed is still
    /// refused. `serve --mcp --tools` overrides it for one run, and a profile ignores it.
    ///
    /// ```toml
    /// [serve]
    /// tools = ["retrieve", "get_node", "open_questions"]
    /// ```
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    /// Whether an HTTP server started against this corpus announces itself to the other
    /// programs its user runs (RFC-0104), or the bind decides when absent.
    ///
    /// **Absent is not `false`.** With no key a server on loopback announces and one on any
    /// other bind does not, because the first is started by hand and the second is a
    /// deployment. `false` is for a corpus whose servers should never be listed, and `true`
    /// for one whose deployment has a reader on the same machine. `--announce` and
    /// `--no-announce` override it for one run, and `YIDAM_SERVE_ANNOUNCE` for one person.
    ///
    /// The announcement is one file outside the checkout, readable by the user who started
    /// the server, and it never holds a token.
    ///
    /// ```toml
    /// [serve]
    /// announce = false
    /// ```
    // Read by the HTTP transport, which a light build does not have.
    #[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
    #[serde(default)]
    pub announce: Option<bool>,
    /// `[serve.oauth]`: what this corpus says about the people an OAuth subject names (#427).
    ///
    /// Only the corpus half. The identity provider a deployment trusts — its issuer, its keys,
    /// the canonical URI tokens must be issued for — is the deployer's, and arrives through
    /// `serve --http --oauth <file>`, because a pinned bundle carries this file and not the
    /// deployment it is served from.
    #[serde(default)]
    pub oauth: ServeOAuth,
}

/// `[serve.oauth]` — [`ServeConfig::oauth`].
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ServeOAuth {
    /// Each verified subject (`sub`) this corpus will let commit, and the committer it commits
    /// as. **Configured, never derived**: an `email` claim is whatever the identity provider
    /// was told, and a committer read off a token would be a history written by whoever
    /// controls the provider's profile page (RFC-0029 §2.2).
    ///
    /// ```toml
    /// [serve.oauth.authors]
    /// "00u1a2b3c4" = "Ada Lovelace <ada@example.org>"
    /// ```
    #[serde(default)]
    pub authors: std::collections::BTreeMap<String, Committer>,
}

/// A committer, written the way git prints one: `Name <email>`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Committer {
    pub name: String,
    pub email: String,
}

impl TryFrom<String> for Committer {
    type Error = String;

    /// Strict, because git is not: `git commit-tree` takes almost anything as a name, and a
    /// mapping typo would otherwise surface as a malformed history rather than at startup.
    fn try_from(raw: String) -> std::result::Result<Self, String> {
        let bad = || {
            format!(
                "`[serve.oauth.authors]` value \"{raw}\": expected `Name <email>`, as git \
                 prints an author"
            )
        };
        let (name, rest) = raw.trim().split_once('<').ok_or_else(bad)?;
        let email = rest.strip_suffix('>').ok_or_else(bad)?;
        let name = name.trim();
        let well_formed = |s: &str| !s.is_empty() && !s.contains(['<', '>', '\n', '\0']);
        if !well_formed(name) || !well_formed(email) || !email.contains('@') {
            return Err(bad());
        }
        Ok(Self {
            name: name.to_string(),
            email: email.to_string(),
        })
    }
}

/// By hand, because the derive would offer any string: this is the shape `try_from` accepts,
/// a non-empty name, then an email with an `@` in angle brackets.
#[cfg(test)]
impl schemars::JsonSchema for Committer {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Committer".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "description": "An author as git prints one: `Name <email>`.",
            "pattern": "^\\s*[^<>\\n]*[^<>\\s][^<>\\n]*<[^<>\\n]*@[^<>\\n]*>\\s*$"
        })
    }
}

/// `[serve] act`: whether a server may declare the write tier, and what it does where it may
/// not — [`ServeConfig::act`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(try_from = "RawAct")]
pub enum Act {
    /// `false`, or absent: the read tools only, and no clause is asked.
    #[default]
    Off,
    /// `true`: the tier, or no server. A clause that fails refuses at startup.
    On,
    /// `"when-identity"`: the tier where every detectable clause holds, the read tools and a
    /// stated reason where one does not.
    WhenIdentity,
}

/// What `act` may be spelled as in TOML: the boolean it always was, or the one word.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(untagged)]
enum RawAct {
    Flag(bool),
    // The one word, and not any string: the schema says what `try_from` accepts, so an editor
    // marks `act = "yes"` where the binary would refuse it.
    #[cfg_attr(test, schemars(schema_with = "when_identity_schema"))]
    Word(String),
}

#[cfg(test)]
fn when_identity_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "const": "when-identity" })
}

impl TryFrom<RawAct> for Act {
    type Error = String;

    fn try_from(raw: RawAct) -> std::result::Result<Self, String> {
        match raw {
            RawAct::Flag(false) => Ok(Self::Off),
            RawAct::Flag(true) => Ok(Self::On),
            RawAct::Word(w) if w == "when-identity" => Ok(Self::WhenIdentity),
            RawAct::Word(w) => Err(format!(
                "`[serve] act = \"{w}\"`: expected true, false, or \"when-identity\""
            )),
        }
    }
}

/// A corpus's configuration, resolved once per invocation (#2251).
///
/// Every reader of `.yidam/config.toml` goes through here, so this is the one place a value's
/// precedence is decided. Today that is the file, then the type's default. A layer added
/// later (an environment override of a key, a user-global file, `--config`) is added in
/// [`Self::resolve`] and nowhere else, so the rule #2236 states (flag > env > file > default)
/// stays something one function can be read for.
///
/// **Lazy.** [`Self::at`] reads nothing. The file is read and parsed the first time a value is
/// asked for, and kept. A command that reads config on only some of its paths therefore still
/// runs on the others when the file does not parse, as it did when each path read the file
/// itself.
///
/// **Strict or lenient, per reader, from one parse.** [`Self::strict`] fails on a file that
/// does not parse, naming it, with the error each reader used to build for itself, cause
/// chain and all. [`Self::lenient`] reads such a file as the defaults: `doctor`'s checks, whose
/// own `config` check is where the parse error is reported, and the few readers whose comments
/// say why another reader reports it.
///
/// Commands build one at their entry and pass it to their own helpers. A helper shared across
/// commands that only has a root builds its own, and `tests/gates/config_reads.rs` names each
/// such place, so a new re-read is a decision on that list rather than a line nobody sees.
pub struct Config {
    root: std::path::PathBuf,
    file: std::sync::OnceLock<std::result::Result<YidamConfig, LoadError>>,
    default: std::sync::OnceLock<YidamConfig>,
}

/// Why the file did not load, kept so that every strict read fails with the same error.
#[derive(Clone)]
enum LoadError {
    Read {
        path: std::path::PathBuf,
        kind: std::io::ErrorKind,
        message: String,
    },
    Parse {
        path: std::path::PathBuf,
        error: toml::de::Error,
        newer: Option<Box<crate::newer::NewerCorpus>>,
    },
}

impl LoadError {
    /// The error as the per-call reader built it: the cause, under `reading <path>` or
    /// `parsing <path>`. `main` prints `{:?}`, cause chain included, so the chain is rebuilt
    /// rather than flattened into one message.
    fn to_anyhow(&self) -> anyhow::Error {
        match self {
            Self::Read {
                path,
                kind,
                message,
            } => anyhow::Error::new(std::io::Error::new(*kind, message.clone()))
                .context(format!("reading {}", path.display())),
            Self::Parse { path, error, newer } => crate::newer::explained(
                anyhow::Error::new(error.clone()).context(format!("parsing {}", path.display())),
                newer.as_deref().cloned(),
            ),
        }
    }
}

impl Config {
    /// The configuration of the corpus at `root`. Reads nothing until a value is asked for.
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            file: std::sync::OnceLock::new(),
            default: std::sync::OnceLock::new(),
        }
    }

    /// The resolved configuration, or the reason the file did not load.
    pub fn strict(&self) -> Result<&YidamConfig> {
        self.file
            .get_or_init(|| Self::resolve(&self.root))
            .as_ref()
            .map_err(LoadError::to_anyhow)
    }

    /// The resolved configuration, or the defaults when the file did not load.
    pub fn lenient(&self) -> &YidamConfig {
        match self.strict() {
            Ok(config) => config,
            Err(_) => self.default.get_or_init(YidamConfig::default),
        }
    }

    /// The one place precedence is decided: today, the file over the defaults.
    fn resolve(root: &Path) -> std::result::Result<YidamConfig, LoadError> {
        // Part by part, so an error names it with the separator of the system (#3403).
        let path: PathBuf = root.iter().chain(Path::new(FILE)).collect();
        if !path.exists() {
            return Ok(YidamConfig::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| LoadError::Read {
            path: path.clone(),
            kind: e.kind(),
            message: e.to_string(),
        })?;
        let config = toml::from_str(&text).map_err(|error| LoadError::Parse {
            path,
            newer: crate::newer::cause(&error, &crate::newer::PinAt::Disk(root.to_path_buf()))
                .map(Box::new),
            error,
        })?;
        crate::tiers::warn_keys(crate::tiers::Kind::Config, &text);
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `act` is the boolean it always was, or the one word; any other word is refused by name
    /// rather than read as either.
    #[test]
    fn act_is_a_flag_or_when_identity() {
        let parse = |t: &str| toml::from_str::<YidamConfig>(t).map(|c| c.serve.act);
        assert_eq!(parse("").unwrap(), Act::Off);
        assert_eq!(parse("[serve]\nact = false").unwrap(), Act::Off);
        assert_eq!(parse("[serve]\nact = true").unwrap(), Act::On);
        assert_eq!(
            parse("[serve]\nact = \"when-identity\"").unwrap(),
            Act::WhenIdentity
        );
        for bad in ["\"true\"", "\"yes\"", "\"when_identity\"", "1"] {
            let err = parse(&format!("[serve]\nact = {bad}"))
                .unwrap_err()
                .to_string();
            assert!(err.contains("act"), "{bad}: {err}");
        }
    }

    /// `[serve.oauth.authors]` maps a subject to `Name <email>`, and anything git would accept
    /// but a person did not mean — no brackets, an empty half, no `@` — is refused at load.
    #[test]
    fn an_author_is_a_name_and_an_email() {
        let parse = |t: &str| toml::from_str::<YidamConfig>(t).map(|c| c.serve.oauth.authors);
        assert!(parse("").unwrap().is_empty());
        let authors =
            parse("[serve.oauth.authors]\n\"00u1\" = \" Ada Lovelace <ada@example.org> \"")
                .unwrap();
        assert_eq!(
            authors["00u1"],
            Committer {
                name: "Ada Lovelace".into(),
                email: "ada@example.org".into()
            }
        );
        for bad in [
            "ada@example.org",
            "Ada <>",
            "<ada@example.org>",
            "Ada <ada>",
            "Ada <ada@example.org",
            "Ada <a<b@c>",
        ] {
            let err = parse(&format!("[serve.oauth.authors]\n\"s\" = \"{bad}\""))
                .unwrap_err()
                .to_string();
            assert!(err.contains("Name <email>"), "{bad}: {err}");
        }
        assert!(parse("[serve.oauth]\nissuer = \"https://idp\"").is_err());
    }

    /// A CIDR is the network address and a length its family allows. `10.0.0.1/8` is refused
    /// rather than read as `10.0.0.0/8`, which is wider than whoever wrote it meant.
    #[test]
    fn a_cidr_is_a_network_address_and_a_length() {
        for ok in [
            "10.0.0.0/8",
            "192.0.2.1/32",
            "0.0.0.0/0",
            "::/0",
            "2a0a:a440::/29",
            "::1/128",
        ] {
            assert!(parse_cidr(ok).is_ok(), "{ok}");
        }
        for (bad, why) in [
            ("10.0.0.0", "prefix length"),
            ("host/24", "IP address"),
            ("10.0.0.0/33", "0 to 32"),
            ("::/129", "0 to 128"),
            ("10.0.0.1/8", "network address"),
            ("2a0a:a440::1/29", "network address"),
        ] {
            let err = parse_cidr(bad).unwrap_err();
            assert!(err.contains(why), "{bad}: {err}");
        }
        let e = ClusterEgressConfig {
            remote: vec!["10.0.0.1/8".into()],
            ..Default::default()
        };
        let err = e.check().unwrap_err().to_string();
        assert!(
            err.contains("[cluster.egress] remote") && err.contains("10.0.0.1/8"),
            "{err}"
        );
    }

    /// `sadhana/config.toml`, the scaffold a derived repository gets, deserializes into
    /// [`YidamConfig`] once every offered line is uncommented.
    ///
    /// `sadhana/config.toml` as a corpus that took every offer would write it: each commented
    /// section header and each commented `key = value` line uncommented, the prose dropped.
    fn taken_up(text: &str) -> String {
        text.lines()
            .filter_map(|line| {
                let bare = line
                    .strip_prefix('#')
                    .map(str::trim_start)
                    .unwrap_or(line)
                    .trim();
                let header = bare.starts_with('[') && bare.ends_with(']') && !bare.contains(' ');
                let assignment = bare.split_once('=').is_some_and(|(k, _)| {
                    let k = k.trim();
                    !k.is_empty()
                        && k.chars().all(|c| {
                            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
                        })
                });
                (header || assignment).then(|| bare.to_string())
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The scaffolded template, read from the repository.
    fn scaffolded() -> (std::path::PathBuf, String) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("sadhana/config.toml");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
        (path, text)
    }

    /// The file ships with every key commented out, because an interval compiled into a
    /// scaffold is one corpus's judgement arriving in another that never agreed to it. That
    /// is the right delivered state and it is also why nothing checks the file: a comment
    /// has no parser, so a key in the wrong section, a misspelling, or a string where a
    /// number belongs sits there until the day a corpus takes the offer up.
    ///
    /// This is the typed half of that check — right section, right spelling, right type,
    /// through the binary's own deserializer, which is why it lives here and not in
    /// `tests/gates/scaffolded_config.rs`: `mod config` is private. `VaultConfig` and
    /// `RemoteIndexConfig` are `deny_unknown_fields`, so a leaf typo fails here rather than
    /// parsing into nothing.
    #[test]
    fn the_scaffolded_config_deserializes() {
        let (path, text) = scaffolded();

        // As delivered: one live key, `[serve] act = "when-identity"`, and nothing else, so a
        // derived repository's config parses to what an absent file gives it but for that.
        //
        // The one is the owner's decision on #1438, and of a different kind from the rest: a
        // number shipped here is a judgement this corpus never made, and this is whether a
        // server started in a checkout its owner can commit in may draft proposals there —
        // which `when-identity` answers by asking the checkout, not by assuming.
        let delivered: YidamConfig = toml::from_str(&text)
            .unwrap_or_else(|e| panic!("{} does not parse as delivered: {e}", path.display()));
        let assignments: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#') && l.contains('='))
            .collect();
        assert_eq!(
            assignments,
            [r#"act = "when-identity""#],
            "the scaffolded config sets a key besides `act`. Every other one is meant to be \
             commented out: a number shipped here is a judgement this corpus never made."
        );
        assert!(
            delivered.vault.is_empty()
                && delivered.due.questions_after.is_none()
                && delivered.lint.escalate_after.is_none()
                && delivered.serve.act == Act::WhenIdentity,
            "the delivered config does not parse to what its lines say"
        );

        // And as taken up.
        let live = taken_up(&text);

        let config: YidamConfig = toml::from_str(&live).unwrap_or_else(|e| {
            panic!(
                "{} does not deserialize once uncommented: {e}\n\n--- uncommented ---\n{live}",
                path.display()
            )
        });

        // Spot-check the ends of the shape, so a parse that silently read nothing is not
        // mistaken for one that read everything.
        assert_eq!(config.due.questions_after, Some(100));
        assert_eq!(
            config.derive.paths,
            ["dossier/**"],
            "the [derive] offer did not survive"
        );
        assert_eq!(config.vault.len(), 1, "the example vault did not survive");
        let vault = config.vault.values().next().unwrap();
        assert!(
            vault.audience.is_some(),
            "the example vault states no audience"
        );
        let remote = config
            .index
            .remote
            .as_ref()
            .expect("the example remote index did not survive");
        assert!(
            !remote.corpora.is_empty(),
            "the example `[index.remote.corpora]` nickname did not survive — a key with a \
             hyphen in it is how that reads, and a parse that drops it would pass every \
             other assertion here"
        );
    }

    /// The committed JSON Schema of this file, which `#:schema` on the template's first line
    /// points an editor at (#2251).
    fn committed_schema_path() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("sadhana/config.schema.json")
    }

    /// The schema as the types derive it. Draft-07 rather than schemars' default 2020-12,
    /// because that is the draft TOML language servers validate against.
    fn derived_schema() -> serde_json::Value {
        let generator = schemars::generate::SchemaSettings::draft07().into_generator();
        let mut schema = generator.into_root_schema_for::<YidamConfig>();
        schema.insert("title".into(), serde_json::json!(".yidam/config.toml"));
        schema.insert(
            "description".into(),
            serde_json::json!(
                "What a yidam corpus has decided about itself. Generated from the yidam \
                 binary's own config types; do not edit by hand."
            ),
        );
        schema.to_value()
    }

    /// `sadhana/config.schema.json` is what the config types derive, so an editor completes
    /// and checks exactly the keys the binary reads. A new field, a renamed one, or a changed
    /// type fails here until the file is regenerated with `UPDATE_GOLDENS=1`.
    #[test]
    fn the_committed_config_schema_is_current() {
        let actual = serde_json::to_string_pretty(&derived_schema()).unwrap() + "\n";
        crate::golden::assert(&committed_schema_path(), &actual);
    }

    /// The schema and the deserializer agree on the template, delivered and taken up, and on
    /// a typo: the schema refuses an unknown key, as `deny_unknown_fields` does. Without this
    /// the two could drift apart while each still matched its own golden.
    #[test]
    fn the_scaffolded_config_validates_against_its_schema() {
        let schema = derived_schema();
        let validator = jsonschema::validator_for(&schema).expect("the derived schema compiles");
        let as_json = |toml_text: &str| -> serde_json::Value {
            let value: toml::Value = toml::from_str(toml_text).expect("parses as TOML");
            serde_json::to_value(value).expect("TOML converts to JSON")
        };
        let (path, text) = scaffolded();
        assert!(
            text.lines().next() == Some("#:schema ./config.schema.json"),
            "{} does not open with the `#:schema` directive that points an editor at its \
             schema",
            path.display()
        );
        for (what, toml_text) in [
            ("as delivered", text.clone()),
            ("taken up", taken_up(&text)),
        ] {
            let errors: Vec<String> = validator
                .iter_errors(&as_json(&toml_text))
                .map(|e| format!("{}: {e}", e.instance_path()))
                .collect();
            assert!(
                errors.is_empty(),
                "{} {what} fails its own schema:\n{}",
                path.display(),
                errors.join("\n")
            );
        }
        for typo in [
            "[due]\nquestions_afer = 3",
            "[serve]\nact = \"yes\"",
            "[serve.oauth.authors]\nsub = \"no brackets\"",
            "[serve.oauth.authors]\nsub = \"Name <no-at-sign>\"",
            "[corpus]\nmode = \"generated\"",
            "colour = 1",
        ] {
            assert!(
                toml::from_str::<YidamConfig>(typo).is_err(),
                "the deserializer accepts {typo:?}"
            );
            assert!(
                !validator.is_valid(&as_json(typo)),
                "the schema accepts {typo:?}, which the deserializer refuses"
            );
        }
    }

    /// A root with `.yidam/config.toml` holding `body`.
    fn corpus_with_config(body: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        std::fs::write(tmp.path().join(".yidam/config.toml"), body).unwrap();
        tmp
    }

    /// `Config::at` reads nothing: a file that does not parse fails no command that never
    /// asks for a value, which is what a path that never read config could count on before
    /// every reader shared one (#2251).
    #[test]
    fn a_config_that_is_never_asked_reads_nothing() {
        let tmp = corpus_with_config("[due\nquestions_after = 3");
        let config = Config::at(tmp.path());
        drop(config);
        let config = Config::at(tmp.path());
        assert!(config.file.get().is_none(), "Config::at parsed the file");
        assert!(config.strict().is_err());
        assert!(config.file.get().is_some());
    }

    /// One parse per `Config`: a value asked for twice is the first answer, even if the file
    /// changed in between. A command sees one configuration from start to finish.
    #[test]
    fn a_config_is_parsed_once() {
        let tmp = corpus_with_config("[due]\nquestions_after = 3\n");
        let config = Config::at(tmp.path());
        assert_eq!(config.strict().unwrap().due.questions_after, Some(3));
        std::fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[due]\nquestions_after = 9\n",
        )
        .unwrap();
        assert_eq!(config.strict().unwrap().due.questions_after, Some(3));
        assert_eq!(
            Config::at(tmp.path()).strict().unwrap().due.questions_after,
            Some(9),
            "a new Config reads the file as it is now"
        );
    }

    /// Every strict read of a file that does not parse fails with the error a fresh read
    /// built: same message, same cause chain, as `main` prints it with `{:?}`. The second read
    /// is not a flattened copy of the first.
    #[test]
    fn a_strict_read_fails_the_same_way_every_time() {
        let body = "[due]\nquestions_afer = 3\n";
        let tmp = corpus_with_config(body);
        let path = tmp.path().join(".yidam").join("config.toml");
        let fresh = anyhow::Error::new(toml::from_str::<YidamConfig>(body).unwrap_err())
            .context(format!("parsing {}", path.display()));
        let config = Config::at(tmp.path());
        let first = format!("{:?}", config.strict().unwrap_err());
        let second = format!("{:?}", config.strict().unwrap_err());
        assert_eq!(first, format!("{fresh:?}"));
        assert_eq!(first, second);
        assert!(
            first.contains("Caused by"),
            "the cause chain was flattened: {first}"
        );
        assert_eq!(config.strict().unwrap_err().chain().count(), 2);
    }

    /// A lenient read of a file that does not parse is the defaults; of one that does, the
    /// file. Both come from the one parse a strict read would have used.
    #[test]
    fn a_lenient_read_degrades_to_the_defaults() {
        let broken = corpus_with_config("not toml at all [");
        let config = Config::at(broken.path());
        assert!(config.lenient().due.questions_after.is_none());
        assert!(
            config.strict().is_err(),
            "lenient hid the error from a strict reader"
        );

        let fine = corpus_with_config("[due]\nquestions_after = 4\n");
        assert_eq!(
            Config::at(fine.path()).lenient().due.questions_after,
            Some(4)
        );

        let none = tempfile::tempdir().unwrap();
        assert!(Config::at(none.path()).strict().unwrap().vault.is_empty());
    }

    #[test]
    fn a_quantity_is_spelled_as_kubernetes_spells_it() {
        for ok in ["250m", "2", "0.5", "1.5Gi", "512Mi", "1k", "3E"] {
            assert!(is_quantity(ok), "{ok}");
        }
        for bad in [
            "", "Gi", "2 Gi", "2GB", "-1", "1.", ".5", "1e3", "2gi", "1.2.3",
        ] {
            assert!(!is_quantity(bad), "{bad}");
        }
    }

    #[test]
    fn a_pod_table_names_its_bad_key() {
        let pod = ClusterPodConfig {
            cpu_limit: Some("two".into()),
            ..Default::default()
        };
        let err = pod.check("[cluster.pod]").unwrap_err().to_string();
        assert!(err.contains("[cluster.pod] cpu_limit = \"two\""), "{err}");

        let pod = ClusterPodConfig {
            deadline_seconds: Some(0),
            ..Default::default()
        };
        assert!(pod.check("[cluster.pod]").is_err());
        assert!(ClusterPodConfig::default().check("[cluster.pod]").is_ok());
    }

    #[test]
    fn a_records_mapping_reads_a_package_pointer_and_refuses_an_unknown_key() {
        let parse = |t: &str| toml::from_str::<YidamConfig>(t).map(|c| c.derive.records);
        let records = parse(
            "[[derive.records]]\npaths = [\".yidam/runs/intersect/**\"]\n\
             records = [\"/rows/*\"]\npackage = \"0/rests_on\"\n",
        )
        .unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].package.as_deref(), Some("0/rests_on"));
        assert_eq!(records[0].export, None);

        let err = parse("[[derive.records]]\nrecords = [\"/rows/*\"]\npackages = \"0\"\n")
            .unwrap_err()
            .to_string();
        assert!(err.contains("packages"), "{err}");
    }

    #[test]
    fn pod_gc_is_one_of_argos_strategies() {
        for gc in ClusterCleanupConfig::POD_GC {
            let c = ClusterCleanupConfig {
                pod_gc: Some(gc.to_string()),
                ..Default::default()
            };
            assert!(c.check().is_ok(), "{gc}");
        }
        let c = ClusterCleanupConfig {
            pod_gc: Some("OnSuccess".into()),
            ..Default::default()
        };
        let err = c.check().unwrap_err().to_string();
        assert!(
            err.contains("\"OnSuccess\"") && err.contains("OnPodSuccess"),
            "{err}"
        );
    }

    /// Every table refuses a key it does not know, naming the key (#2246). A typo used to
    /// read as absent and leave the feature it was meant to set off.
    #[test]
    fn every_table_refuses_an_unknown_key() {
        for table in [
            "", "index", "lint", "propose", "catalog", "doctor", "schema", "due", "object", "serve",
        ] {
            let text = match table {
                "" => "zz_probe = 1\n".to_string(),
                t => format!("[{t}]\nzz_probe = 1\n"),
            };
            let err = toml::from_str::<YidamConfig>(&text)
                .expect_err(&format!("[{table}] accepted an unknown key"))
                .to_string();
            assert!(err.contains("zz_probe"), "[{table}]: {err}");
        }
    }

    /// A binary built without `vector-read` cannot act on `[index]`, and still parses it: a
    /// config naming a model is not a config the light binary refuses.
    /// [`crate::newer`] reads the message, which is `toml`'s and serde's own. If a release of
    /// either rewords it, this fails here and not in an old binary nobody can fix (#2592).
    #[test]
    fn an_unknown_key_or_word_is_told_from_any_other_fault() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ahead = "[yidam]\nrelease = \"cli/v999.0.0\"\n";
        std::fs::write(tmp.path().join(crate::provenance::MANIFEST), ahead).unwrap();
        let pin = crate::newer::PinAt::Disk(tmp.path().to_path_buf());
        let cause = |text: &str| {
            let error = toml::from_str::<YidamConfig>(text).unwrap_err();
            crate::newer::cause(&error, &pin)
        };
        let coverage = "[[due.coverage]]\nsource = \"s\"\nclass = \"c\"\nproperty = \"p\"\n\
                        except = { field = \"f\", matches = \"m\", a_later_key = 1 }\n";
        for unknown in [
            "a_later_key = 1\n",
            "[due]\na_later_key = 1\n",
            "[a_later_table]\nx = 1\n",
            "[schema]\nowner = \"a_later_word\"\n",
            coverage,
        ] {
            assert!(cause(unknown).is_some(), "{unknown}");
        }
        for other in [
            "nope = [\n",
            "[due]\nquestions_after = \"three\"\n",
            "[serve]\nact = 3\n",
        ] {
            assert_eq!(cause(other), None, "{other}");
        }
    }

    #[test]
    fn every_index_key_parses_in_any_build() {
        let c: YidamConfig = toml::from_str(
            "[index]\nmodel = \"m\"\nbatch_size = 4\nthreads = 2\ncache_dir = \"c\"\n\
             [index.session_options]\nk = \"v\"\n",
        )
        .unwrap();
        assert_eq!(c.index.model.as_deref(), Some("m"));
    }
}
