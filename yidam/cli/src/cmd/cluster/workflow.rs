//! `cluster workflow` — the Argo manifest, from the capability manifest.
//!
//! #460 decision 5: Argo Workflows, and no operator. The DAG is Argo's; what this writes is
//! the arrangement of four container templates over it, and the arrangement is the whole of
//! the invariant's deployment:
//!
//! - `pin` and `admit` mount the read credential.
//! - `step` mounts no git credential and is handed no remote.
//! - `land` mounts the write credential, and is the only template that does.
//!
//! A capability that declares `[capability.<name>.cluster]` gets its own copy of `step`,
//! `step-<name>`, carrying its bounds, so its override reaches no other step's pod (#1231).
//!
//! The steps are [`super::builtin::BUILTINS`] — the catalog's connectors, compiled in — and
//! then the manifest's plan. Every corpus gets the first three whatever it declares, and a
//! corpus whose catalog has nothing to do gets three steps that build nothing.
//!
//! The DAG is a chain, because a run is a chain: `run` invokes each step against the commit
//! the one before it landed, and so does this — `pin`, then `step-a`, `land-a`, `step-b`,
//! `land-b`. A wider DAG that ran independent steps in parallel would have two landers
//! racing one ref, which the lander's lease handles, at the cost of one of them re-parenting
//! on every run. That is a change to make when a corpus has a plan wide enough to want it,
//! and none does.
//!
//! # Hand-formatted rather than serialized
//!
//! A YAML serializer would write a correct manifest with no comments in it, and a manifest a
//! person reads before applying to a cluster is one where the comment beside the write
//! credential's mount is worth more than the guarantee that a value is quoted. The output
//! is parse-checked in the tests, which is the guarantee that matters.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Result};

use super::egress::{Egress, CORPUS_LABEL, EGRESS_LABEL};
use crate::capabilities::{Manifest, Run, MANIFEST};
use crate::config::{ClusterCleanupConfig, ClusterPodConfig};
use crate::paths::{require_yidam_repo, resolve_root_without_flag};

/// Flags that override `[cluster]` and `[vault.<name>]`.
pub(super) struct Overrides {
    pub cron: Option<String>,
    pub on_push: Option<super::on_push::Source>,
    /// The schedule of a sweep that lands drafts, written instead of a run (#429).
    pub sweep: Option<String>,
    pub image: Option<String>,
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub vault_url: Option<String>,
}

/// Where every pod writes its record, and where Argo reads the output parameter from.
const OUT: &str = "/tmp/yidam/out.json";
/// The scratch every pod clones into: an `emptyDir`, and the pod's `TMPDIR`, since the root
/// filesystem is read-only (#1230). [`OUT`] is inside it.
const SCRATCH: &str = "/tmp/yidam";
/// The image's `yidam` user's home, also an `emptyDir`: git and ssh read config from it, and
/// the vault cache a catalog step fetches into is `$HOME/.cache`.
const HOME: &str = "/home/yidam";
/// The image's `yidam` user. The pod asks the cluster to hold it to this rather than trusting
/// the image's `USER`, which a namespace enforcing `restricted` cannot see.
const UID: u32 = 1000;
/// Where a git credential secret is mounted: `key` and `known_hosts` inside it.
const GIT_DIR: &str = "/etc/yidam/git";
/// How often Argo runs a pod again after it fails, on the templates that may be repeated.
const RETRIES: u32 = 2;
const GIT_SSH: &str =
    "ssh -i /etc/yidam/git/key -o UserKnownHostsFile=/etc/yidam/git/known_hosts -o IdentitiesOnly=yes";

pub(super) fn run(o: &Overrides) -> Result<()> {
    let root = resolve_root_without_flag()?;
    require_yidam_repo(&root)?;
    let s = resolve(&root, o)?;
    print!("{}", generate(&s)?);
    // Said on stderr too, so an operator who never reads the YAML still learns that a
    // binding's record or a gather will not land from this workflow (#2326).
    for k in &s.skipped {
        crate::stderr::log_line!("warning: {k}");
    }
    Ok(())
}

struct Settings {
    slug: String,
    image: String,
    remote: String,
    branch: String,
    vault_name: String,
    vault_url: String,
    vault_region: Option<String>,
    vault_endpoint: Option<String>,
    vault_path_style: bool,
    namespace: Option<String>,
    cron: Option<String>,
    /// Where an `--on-push` EventSource hears a push from (#1235).
    on_push: Option<super::on_push::Source>,
    /// Write the sweep on this schedule, and no run (#429).
    sweep: Option<String>,
    steps: Vec<String>,
    /// `.yidam/gathers/<name>.toml`, by name — each a fan-out after the chain (#1217).
    gathers: Vec<String>,
    /// The `intersect/<name>` steps among `steps` whose binding has a dependency seat, so
    /// their pod may fetch a bundle the vault lacks by its lock url (#2286).
    fetching: BTreeSet<String>,
    /// The `intersect/<name>` steps among `steps` that are collations, each with its seats in
    /// the file's order: each seat is its own pod before the step (RFC-0086, Phase 6).
    collations: BTreeMap<String, Vec<String>>,
    /// Each binding with a seat no pod can install, and each gather whose name is refused
    /// (#3376). Neither is a step. The header names it, and `run` warns on stderr (#2326).
    skipped: Vec<super::intersect::Skipped>,
    names: Names,
    /// Every pod's bounds: `[cluster.pod]` over the compiled-in sizes.
    pod: Bounds,
    /// The bounds of each capability that declares its own, by capability name. A step named
    /// here runs from its own template; every other step shares `step`.
    step_pods: BTreeMap<String, Bounds>,
    cleanup: Cleanup,
    /// What the lander pushes with (#1233).
    push: Push,
}

/// The lander's push credential, as `[cluster] git_auth` and `[cluster.github_app]` declare it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Push {
    /// An SSH key in the `git_write` secret, which `GIT_SSH_COMMAND` names.
    DeployKey,
    /// A GitHub App's private key in the `git_write` secret, from which the lander mints an
    /// installation token. Nothing but the App's id and the API reach the manifest; the token
    /// is never a parameter, since Argo records parameters in the Workflow object.
    GithubApp {
        app_id: u64,
        api_url: Option<String>,
    },
}

impl Push {
    fn resolve(cfg: &crate::config::ClusterConfig, remote: &str) -> Result<Self> {
        use crate::config::GitAuth;
        match (cfg.git_auth, &cfg.github_app) {
            (GitAuth::DeployKey, None) => Ok(Self::DeployKey),
            (GitAuth::DeployKey, Some(_)) => bail!(
                "[cluster.github_app] is set and `[cluster] git_auth` is not \"github-app\", so \
                 the lander would ignore it. Set `git_auth = \"github-app\"`, or remove the table."
            ),
            (GitAuth::GithubApp, None) => {
                bail!("`[cluster] git_auth = \"github-app\"` needs `[cluster.github_app] app_id`")
            }
            (GitAuth::GithubApp, Some(app)) => {
                // Checked here as well as in the pod, so a remote the lander would refuse is
                // refused before anything is applied to a cluster.
                super::github_app::Repo::of_remote(remote)?;
                if let Some(url) = &app.api_url {
                    super::github_app::check_api(url)?;
                }
                Ok(Self::GithubApp {
                    app_id: app.app_id,
                    api_url: app.api_url.clone(),
                })
            }
        }
    }

    /// The flags `land` is given for this credential.
    fn land_args(&self) -> Vec<String> {
        match self {
            Self::DeployKey => vec![],
            Self::GithubApp { app_id, api_url } => {
                let mut a = vec![
                    "--git-auth".to_string(),
                    "github-app".to_string(),
                    "--github-app-id".to_string(),
                    app_id.to_string(),
                    "--github-app-key".to_string(),
                    format!("{GIT_DIR}/{}", super::github_app::KEY_FILE),
                ];
                if let Some(url) = api_url {
                    a.extend(["--github-api".to_string(), url.clone()]);
                }
                a
            }
        }
    }
}

/// One pod's resources and deadline, every key resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Bounds {
    cpu_request: String,
    memory_request: String,
    cpu_limit: String,
    memory_limit: String,
    deadline_seconds: u64,
}

impl Bounds {
    /// The sizes a corpus gets when it sets none (#1231).
    ///
    /// Compiled in, unlike a clock, because unset is not a state a cluster has: a namespace
    /// with a `ResourceQuota` refuses a pod that requests nothing, and a pod with no deadline
    /// is a hung calculator holding the corpus's one `concurrencyPolicy: Forbid` slot until a
    /// person deletes it. These are sized for what most pods do — clone, run a shell
    /// calculator, bundle — with headroom, and a corpus that knows better says so.
    fn builtin() -> Self {
        Self {
            cpu_request: "250m".into(),
            memory_request: "512Mi".into(),
            cpu_limit: "2".into(),
            memory_limit: "2Gi".into(),
            deadline_seconds: 3600,
        }
    }

    /// These bounds with each key `o` sets replaced, and every other kept.
    fn over(&self, o: &ClusterPodConfig) -> Self {
        let pick = |set: &Option<String>, kept: &String| set.clone().unwrap_or(kept.clone());
        Self {
            cpu_request: pick(&o.cpu_request, &self.cpu_request),
            memory_request: pick(&o.memory_request, &self.memory_request),
            cpu_limit: pick(&o.cpu_limit, &self.cpu_limit),
            memory_limit: pick(&o.memory_limit, &self.memory_limit),
            deadline_seconds: o.deadline_seconds.unwrap_or(self.deadline_seconds),
        }
    }
}

/// When Argo deletes a finished run's pods and the workflow, every key resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cleanup {
    pod_gc: String,
    seconds_after_success: u64,
    seconds_after_failure: u64,
}

impl Cleanup {
    /// A pod that succeeded goes at once: its record is in the commit, and its logs are not
    /// provenance. A failed one stays with its workflow, a week, for whoever debugs it.
    fn builtin() -> Self {
        Self {
            pod_gc: "OnPodSuccess".into(),
            seconds_after_success: 86_400,
            seconds_after_failure: 604_800,
        }
    }

    fn over(&self, o: &ClusterCleanupConfig) -> Self {
        Self {
            pod_gc: o.pod_gc.clone().unwrap_or(self.pod_gc.clone()),
            seconds_after_success: o
                .seconds_after_success
                .unwrap_or(self.seconds_after_success),
            seconds_after_failure: o
                .seconds_after_failure
                .unwrap_or(self.seconds_after_failure),
        }
    }
}

/// The Kubernetes objects a workflow refers to by name, one set per corpus (#1228).
///
/// These were constants, so a namespace running two corpora held one `yidam-git-write`: either
/// one corpus's lander could not push, or one key could push to both and either lander could
/// land the other's refs. The invariant is which pod holds the credential, and it only holds
/// if the credential is this corpus's alone. The vault's claim and secret are split for the
/// disclosure half of the same argument: RFC-0023 draws a boundary between vaults, and a
/// shared volume erases it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Names {
    service_account: String,
    git_read: String,
    git_write: String,
    vault_secret: String,
    vault_claim: String,
    events_account: String,
    webhook_secret: String,
}

impl Names {
    /// `yidam-<slug>-<role>`: the `metadata.name` prefix the workflow already carries.
    fn derived(slug: &str) -> Self {
        let n = |role: &str| format!("yidam-{slug}-{role}");
        Self {
            service_account: n("run"),
            git_read: n("git-read"),
            git_write: n("git-write"),
            vault_secret: n("vault"),
            vault_claim: n("vault"),
            events_account: n("events"),
            webhook_secret: n("webhook"),
        }
    }

    /// The derived set with each `[cluster.names]` override applied, every name checked.
    fn resolve(slug: &str, o: &crate::config::ClusterNamesConfig) -> Result<Self> {
        let d = Self::derived(slug);
        let pick = |key: &str, set: &Option<String>, default: String| -> Result<String> {
            let Some(name) = set else {
                return Ok(default);
            };
            if !is_object_name(name) {
                bail!(
                    "[cluster.names] {key} = {name:?} is not a Kubernetes object name: lowercase \
                     letters, digits, `-` and `.`, starting and ending with a letter or digit, \
                     at most 253 characters"
                );
            }
            Ok(name.clone())
        };
        Ok(Self {
            service_account: pick("service_account", &o.service_account, d.service_account)?,
            git_read: pick("git_read", &o.git_read, d.git_read)?,
            git_write: pick("git_write", &o.git_write, d.git_write)?,
            vault_secret: pick("vault_secret", &o.vault_secret, d.vault_secret)?,
            vault_claim: pick("vault_claim", &o.vault_claim, d.vault_claim)?,
            events_account: pick("events_account", &o.events_account, d.events_account)?,
            webhook_secret: pick("webhook_secret", &o.webhook_secret, d.webhook_secret)?,
        })
    }
}

/// A DNS-1123 subdomain, which is what a secret, service account or claim name must be.
fn is_object_name(name: &str) -> bool {
    let ok_end = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    name.len() <= 253
        && ok_end(name.chars().next())
        && ok_end(name.chars().last())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

fn resolve(root: &Path, o: &Overrides) -> Result<Settings> {
    let config = crate::config::Config::at(root);
    let cfg = config.strict()?;
    // A sweep lands drafts and runs no step, so it reads nothing of what a run would do, and a
    // corpus with nothing to run, or no manifest at all, may still have a server.
    let m = match o.sweep {
        Some(_) => Manifest::default(),
        None => Manifest::load(root)?,
    };
    let (plan, (gathers, mut skipped), intersections) = match o.sweep {
        Some(_) => (Vec::new(), (Vec::new(), Vec::new()), Vec::new()),
        None => (
            m.plan(None)?,
            gathers(root),
            super::intersect::intersections(root)?,
        ),
    };
    let mut fetching = BTreeSet::new();
    let mut collations = BTreeMap::new();
    let mut runnable = Vec::new();
    for name in &intersections {
        match super::intersect::on_a_cluster(root, name)? {
            super::intersect::OnACluster::Runs { fetches } => {
                if fetches {
                    fetching.insert(super::intersect::step_name(name));
                }
                let seats = super::intersect::seats(root, name)?;
                if seats.is_collation() {
                    collations.insert(super::intersect::step_name(name), seats.seat_names);
                }
                runnable.push(name.clone());
            }
            super::intersect::OnACluster::Cannot(k) => {
                skipped.push(k);
            }
        }
    }
    let intersections = runnable;
    if o.sweep.is_none() && plan.is_empty() && gathers.is_empty() && intersections.is_empty() {
        // What is not a step is the likeliest surprise here, so each says why.
        let why: String = skipped.iter().map(|k| format!("\n  {k}")).collect();
        bail!(
            "{MANIFEST} declares no capabilities, .yidam/gathers/ holds no gather and \
             .yidam/intersections/ no binding a pod can land, so there is no workflow to write{why}"
        );
    }
    super::builtin::refuse_shadowing(&plan)?;
    cfg.cluster.pod.check("[cluster.pod]")?;
    cfg.cluster.cleanup.check()?;
    let pod = Bounds::builtin().over(&cfg.cluster.pod);
    let mut step_pods = BTreeMap::new();
    for name in &plan {
        let cap = m.get(name)?;
        if let Some(o) = &cap.cluster {
            step_pods.insert(name.to_string(), pod.over(o));
        }
        if let Some(reason) = cap.kind.unrunnable_because() {
            bail!(
                "`{name}` declares `kind = \"{}\"` and a cluster step invokes calculators \
                 only, so this manifest has no workflow.\n  {reason}.",
                cap.kind.as_str()
            );
        }
        // Not [`Capability::unrunnable_because`]: that also asks about *this* build's features,
        // and the pods run an image this binary is not. An unbuilt step is unrunnable in every
        // image, so it is the one build-independent refusal beside the kind's (#1184).
        if let (Run::Unbuilt, Some(reason)) = (&cap.run, cap.run.unrunnable_because()) {
            bail!("`{name}` declares no `run`, so this manifest has no workflow.\n  {reason}.");
        }
    }

    let need = |what: &str, flag: &str, key: &str| {
        anyhow::anyhow!("no {what}: pass `{flag}` or set `{key}` in .yidam/config.toml")
    };
    let image = o
        .image
        .clone()
        .or(cfg.cluster.image.clone())
        .ok_or_else(|| need("image", "--image", "[cluster] image"))?;
    let remote = o
        .remote
        .clone()
        .or(cfg.cluster.remote.clone())
        .ok_or_else(|| need("remote", "--remote", "[cluster] remote"))?;
    let branch = o
        .branch
        .clone()
        .unwrap_or_else(|| cfg.cluster.branch.clone());
    let vault_name = cfg.cluster.vault.clone();
    let vault_cfg = cfg.vault.get(&vault_name);
    let vault_url = o
        .vault_url
        .clone()
        .or_else(|| vault_cfg.map(|v| v.url.clone()))
        .ok_or_else(|| {
            need(
                "vault url",
                "--vault-url",
                &format!("[vault.{vault_name}] url"),
            )
        })?;
    let vault_url = super::mountable_vault_url(vault_url)?;

    let slug = slug(root);
    let names = Names::resolve(&slug, &cfg.cluster.names)?;
    let push = Push::resolve(&cfg.cluster, &remote)?;

    Ok(Settings {
        names,
        slug,
        image,
        remote,
        branch,
        vault_name,
        vault_url,
        vault_region: vault_cfg.and_then(|v| v.region.clone()),
        vault_endpoint: vault_cfg.and_then(|v| v.endpoint.clone()),
        vault_path_style: vault_cfg.and_then(|v| v.path_style).unwrap_or(false),
        namespace: cfg.cluster.namespace.clone(),
        cron: o.cron.clone(),
        on_push: o.on_push,
        sweep: o.sweep.clone(),
        steps: super::builtin::BUILTINS
            .iter()
            .map(|b| b.name)
            .chain(plan.iter().copied())
            .map(str::to_string)
            // After every capability, so a record reads what the chain landed (#2286).
            .chain(intersections.iter().map(|n| super::intersect::step_name(n)))
            .collect(),
        gathers,
        fetching,
        collations,
        skipped,
        pod,
        step_pods,
        cleanup: Cleanup::builtin().over(&cfg.cluster.cleanup),
        push,
    })
}

/// How long Argo keeps a finished run of the corpus, which is how long its records last.
pub(super) fn retention(o: &ClusterCleanupConfig) -> super::status::Retention {
    let c = Cleanup::builtin().over(o);
    super::status::Retention {
        after_success: c.seconds_after_success,
        after_failure: c.seconds_after_failure,
    }
}

/// The lock every run of the corpus holds: Argo scopes it to the namespace, and the name to
/// the corpus, so two corpora in one namespace do not wait on each other.
pub(super) fn mutex(slug: &str) -> String {
    format!("yidam-{slug}")
}

/// The corpus's name in every object a cluster holds for it: its root directory's, lowercased,
/// with every character a name cannot carry made `-`.
pub(super) fn slug(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "corpus".to_string())
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Every gather `.yidam/gathers/` declares, in order: those `yidam gather` would accept, and
/// those it would refuse by name, which no pod could run either (#3376).
fn gathers(root: &Path) -> (Vec<String>, Vec<super::intersect::Skipped>) {
    let Ok(entries) = std::fs::read_dir(crate::cmd::gather::gathers_dir(root)) else {
        return (vec![], vec![]);
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| {
            let name = e.ok()?.file_name().to_string_lossy().to_string();
            // A hidden file is an editor's, and not a gather somebody named.
            let name = name.strip_suffix(".toml").filter(|n| !n.starts_with('.'))?;
            Some(name.to_string())
        })
        .collect();
    names.sort();
    let (names, refused): (Vec<String>, Vec<String>) = names
        .into_iter()
        .partition(|name| crate::cmd::gather::valid_name(name));
    let skipped = refused
        .into_iter()
        .map(|name| super::intersect::Skipped {
            why: crate::cmd::gather::NAME_RULE.to_string(),
            instead: format!("To run it, rename `.yidam/gathers/{name}.toml`"),
            name: format!("gather/{name}"),
        })
        .collect();
    (names, skipped)
}

impl Settings {
    /// Whether the workflow starts with `admit`: every form something other than a person
    /// submits. A person who submits the one-shot form has decided a run is owed.
    fn admitted_first(&self) -> bool {
        self.cron.is_some() || self.on_push.is_some()
    }
}

/// The manifest `settings` describe, as text.
///
/// The one-shot `Workflow` alone, or one document for each trigger asked for: the
/// `CronWorkflow` for `--cron`, the `EventSource` and `Sensor` for `--on-push`. Both triggers
/// submit the same admitted workflow, and its mutex keeps their runs apart.
fn generate(s: &Settings) -> Result<String> {
    if let Some(schedule) = &s.sweep {
        return Ok(sweep_header(s)
            + &cron_workflow(
                s,
                &mutex(&sweep_slug(&s.slug)),
                schedule,
                "  # One sweep at a time: a tick while one is landing is skipped, not queued.\n",
                &sweep_spec(s),
            ));
    }
    let mut docs = Vec::new();
    if let Some(schedule) = &s.cron {
        docs.push(cron_workflow(
            s,
            &format!("yidam-{}", s.slug),
            schedule,
            "  # One tick at a time: a tick while a run is landing is skipped, not queued. The\n  \
             # workflow's mutex is what keeps a cron run and a push run apart.\n",
            &spec(s),
        ));
    }
    if let Some(source) = s.on_push {
        docs.push(super::on_push::generate(&super::on_push::OnPush {
            source,
            slug: &s.slug,
            namespace: s.namespace.as_deref(),
            remote: &s.remote,
            branch: &s.branch,
            events_account: &s.names.events_account,
            webhook_secret: &s.names.webhook_secret,
            workflow: &workflow(s),
        })?);
    }
    if docs.is_empty() {
        docs.push(workflow(s));
    }
    Ok(header(s) + &docs.join("---\n"))
}

/// `spec` on a schedule, one tick at a time.
fn cron_workflow(s: &Settings, name: &str, schedule: &str, why: &str, spec: &str) -> String {
    let mut y = String::from("apiVersion: argoproj.io/v1alpha1\nkind: CronWorkflow\nmetadata:\n");
    let _ = writeln!(y, "  name: {name}");
    metadata(&mut y, s);
    y.push_str("spec:\n");
    // The list form: Argo 3.6 reads `schedule` and `schedules` both, and 4.x refuses the
    // singular outright (#1237).
    let _ = writeln!(y, "  schedules:\n    - {}", quote(schedule));
    y.push_str(why);
    y.push_str("  concurrencyPolicy: Forbid\n");
    y.push_str("  workflowSpec:\n");
    y.push_str(&indent(spec, 4));
    y
}

/// The corpus's name in the sweep's objects, beside its runs' own.
fn sweep_slug(slug: &str) -> String {
    format!("{slug}-sweep")
}

fn sweep_header(s: &Settings) -> String {
    let n = &s.names;
    format!(
        "# Generated by `yidam cluster workflow --sweep`. Regenerate rather than edit.\n\
         #\n\
         # Lands what this corpus's server drafted (RFC-0029 §2.2, #429). The server holds no key\n\
         # that can move a ref: it writes a proposal into the vault's drafts/ area. Each tick of\n\
         # this checks what waits there and pushes it to a new propose/<head>, or records why not.\n\
         #\n\
         #   land  mounts {}, as the lander of a run does, and is the only pod here\n\
         #\n\
         # It never writes {}. A person merges a proposal or deletes it.\n",
        n.git_write, s.branch
    )
}

/// The entrypoint of a sweep, which is how `cluster status` tells one from a run.
pub(super) const SWEEP: &str = "sweep";

/// One pod: the lander, over the drafts area.
fn sweep_spec(s: &Settings) -> String {
    let mut y = preamble(
        s,
        SWEEP,
        &mutex(&sweep_slug(&s.slug)),
        "# One sweep at a time. Not the lock a run holds: a sweep never writes the branch, so a\n\
         # long run does not hold a proposal up.\n",
    );
    y.push_str("volumes:\n");
    git_write_volume(&mut y, s);
    store_volumes(&mut y, s);
    y.push_str("templates:\n");
    y.push_str(
        "  - name: sweep\n    dag:\n      tasks:\n        - name: land\n          template: land\n",
    );
    let push_args = s.push.land_args();
    let args: Vec<&str> = ["--drafts"]
        .into_iter()
        .chain(remote_args())
        .chain(push_args.iter().map(String::as_str))
        .collect();
    y.push_str(&template(
        s,
        &Pod {
            name: "land",
            inputs: &[],
            command: &["cluster", "land"],
            args: &args,
            cred: Credential::Write,
            egress: Egress::Remote,
            vault: true,
            // The next tick is the retry.
            retry: false,
            bounds: &s.pod,
        },
    ));
    y
}

/// One run as a `Workflow`, named by `generateName` so each submission is a new object.
fn workflow(s: &Settings) -> String {
    let mut y = String::from("apiVersion: argoproj.io/v1alpha1\nkind: Workflow\nmetadata:\n");
    let _ = writeln!(y, "  generateName: yidam-{}-", s.slug);
    metadata(&mut y, s);
    y.push_str("spec:\n");
    y.push_str(&indent(&spec(s), 2));
    y
}

fn header(s: &Settings) -> String {
    let mut h = String::new();
    let _ = writeln!(
        h,
        "# Generated by `yidam cluster workflow` from {MANIFEST}. Regenerate rather than edit."
    );
    h.push_str("#\n");
    h.push_str(
        "# One run of this corpus's capability manifest on Argo Workflows (RFC-0026 §7). A pin,\n\
         # then for each step in dependency order a `step` and a `land`. The invariant that a\n\
         # run authors operational commits and only proposes epistemic ones is not a check any\n\
         # of these pods performs; it is which pod holds the credential:\n\
         #\n",
    );
    let n = &s.names;
    // Padded to one width, so the three rows read as a table whatever the corpus is called.
    let w = n.git_read.len().max(n.git_write.len());
    let _ = writeln!(
        h,
        "#   pin, admit  mount  {:w$}  and can read the remote",
        n.git_read
    );
    let _ = writeln!(
        h,
        "#   step        mounts {:w$}  and has no flag that names a ref",
        "no git secret"
    );
    let _ = writeln!(
        h,
        "#   land        mounts {:w$}  and is the only pod that can move one",
        n.git_write
    );
    if let Push::GithubApp { app_id, .. } = &s.push {
        let _ = writeln!(
            h,
            "#\n\
             # land pushes over HTTPS with a token it mints from GitHub App {app_id}'s key. The\n\
             # token expires in an hour and is in no parameter, so the Workflow never records it."
        );
    }
    h.push_str(
        "#\n\
         # Every name is this corpus's own, so no other corpus's lander holds its write key.\n\
         # What crosses between tasks is the vault digest of a git bundle, never a shared\n\
         # volume holding a checkout. Pod logs are not provenance: everything that matters is\n\
         # in the receipt, in the commit, on the ref.\n",
    );
    if s.on_push.is_some() {
        let _ = writeln!(
            h,
            "#\n\
             # On a push to {}, the Sensor creates the run below, and `admit` decides whether it\n\
             # does anything. The lander's own push is a push too: the run it submits finds\n\
             # nothing owed and stops at `admit`.",
            s.branch
        );
    }
    let _ = writeln!(h, "#\n# steps: {}", s.steps.join(" → "));
    if s.steps
        .iter()
        .any(|n| n.starts_with(super::intersect::PREFIX))
    {
        h.push_str(
            "# An intersect/<name> step builds that binding's record at the pin and lands it on\n\
             # the branch as one compute: commit. One with a dependency seat may fetch its\n\
             # bundle by its lock url when the vault does not hold it.\n",
        );
    }
    if !s.collations.is_empty() {
        let _ = writeln!(
            h,
            "# collations: {} — each seat read in its own pod at the pin, then one pod that\n\
             # collates the columns into the record, and a land.",
            s.collations
                .keys()
                .map(|k| k.trim_start_matches(super::intersect::PREFIX))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    for k in &s.skipped {
        let _ = writeln!(h, "# not a step: {}: {}. {}.", k.name, k.why, k.instead);
    }
    if !s.gathers.is_empty() {
        let _ = writeln!(
            h,
            "# gathers: {} — each a survey, one ask per peer, a gather and a land, after the\n\
             # last step and all reading the pin it landed. survey, ask and gather mount no git\n\
             # secret either; an asker reads its peer's bundle from the vault, or its lock url.",
            s.gathers.join(", ")
        );
    }
    h
}

fn metadata(y: &mut String, s: &Settings) {
    if let Some(ns) = &s.namespace {
        let _ = writeln!(y, "  namespace: {}", quote(ns));
    }
    let _ = writeln!(y, "  labels:\n    yidam.dev/corpus: {}", quote(&s.slug));
}

/// What a workflow's spec opens with, whatever it runs: the lock, the accounts, the cleanup and
/// the parameters. `why` is the comment above the lock.
fn preamble(s: &Settings, entrypoint: &str, lock: &str, why: &str) -> String {
    let mut y = String::new();
    let _ = writeln!(
        y,
        "entrypoint: {entrypoint}\n{why}synchronization:\n  mutexes:\n    - name: {}",
        quote(lock)
    );
    let n = &s.names;
    let _ = writeln!(y, "serviceAccountName: {}", quote(&n.service_account));
    y.push_str(
        "# No pod gets a Kubernetes token in its main container; the executor sidecar has \
         its own.\n",
    );
    y.push_str("automountServiceAccountToken: false\n");
    let c = &s.cleanup;
    let _ = writeln!(
        y,
        "# A pod that succeeded is deleted at once; a failed one stays with its workflow.\n\
         podGC:\n  strategy: {}\nttlStrategy:\n  secondsAfterSuccess: {}\n  \
         secondsAfterFailure: {}",
        c.pod_gc, c.seconds_after_success, c.seconds_after_failure
    );
    let _ = writeln!(
        y,
        "executor:\n  serviceAccountName: {}",
        quote(&n.service_account)
    );
    y.push_str("arguments:\n  parameters:\n");
    for (k, v) in [
        ("image", &s.image),
        ("remote", &s.remote),
        ("branch", &s.branch),
        ("vault-url", &s.vault_url),
    ] {
        let _ = writeln!(y, "    - name: {k}\n      value: {}", quote(v));
    }
    y
}

/// The volume holding the write credential.
fn git_write_volume(y: &mut String, s: &Settings) {
    match s.push {
        Push::DeployKey => y.push_str(
            "  # The one credential that can move a ref. Mounted by `land` and by nothing \
             else.\n",
        ),
        Push::GithubApp { .. } => {
            let _ = writeln!(
                y,
                "  # The one credential that can move a ref: a GitHub App's private key, under\n  \
                 # `{}`. Mounted by `land` and by nothing else, which mints an installation\n  \
                 # token from it that expires in an hour.",
                super::github_app::KEY_FILE
            );
        }
    }
    let _ = writeln!(
        y,
        "  - name: git-write\n    secret:\n      secretName: {}\n      defaultMode: 256",
        quote(&s.names.git_write)
    );
}

/// The scratch every pod writes to, and a `file://` vault's claim.
fn store_volumes(y: &mut String, s: &Settings) {
    y.push_str(
        "  # Every root filesystem is read-only, so these are the only places a pod writes.\n  \
         - name: scratch\n    emptyDir: {}\n  - name: home\n    emptyDir: {}\n",
    );
    if let Some(mount) = file_vault_mount(&s.vault_url) {
        let _ = writeln!(
            y,
            "  # A file:// vault: a content-addressed store of immutable bundles, mounted at\n  \
             # {mount} on every pod. This is not a corpus checkout on a shared volume — nothing\n  \
             # in it is a working tree, and no pod writes anything but {} into it.\n  \
             - name: vault\n    persistentVolumeClaim:\n      claimName: {}",
            match s.sweep {
                Some(_) => "a draft's outcome",
                None => "a new digest",
            },
            quote(&s.names.vault_claim)
        );
    }
}

fn spec(s: &Settings) -> String {
    let mut y = preamble(
        s,
        "run",
        &mutex(&s.slug),
        "# One run of this corpus at a time, however it was submitted. A run submitted while\n\
         # another lands waits here, then asks `admit` about the tip the first one left.\n",
    );
    y.push_str("volumes:\n");
    let _ = writeln!(
        y,
        "  - name: git-read\n    secret:\n      secretName: {}\n      defaultMode: 256",
        quote(&s.names.git_read)
    );
    git_write_volume(&mut y, s);
    store_volumes(&mut y, s);

    y.push_str("templates:\n");
    y.push_str("  - name: run\n    dag:\n      tasks:\n");
    // Every edge names `.Succeeded`. A bare `depends: pin` also holds when `pin` is Skipped, as
    // it is on a run not admitted, and the next task then reads an output nothing wrote: the
    // workflow ends in Error where it should end with nothing owed (#1237).
    let mut previous = String::from("pin");
    let mut previous_bundle = "$.bundle";
    if s.admitted_first() {
        y.push_str("        - name: admit\n          template: admit\n");
        y.push_str(
            "        # Nothing below runs unless admission says so. A corpus with nothing owed\n        \
             # submits no run — this task is the whole workflow that ran.\n",
        );
        y.push_str(
            "        - name: pin\n          template: pin\n          depends: admit.Succeeded\n          \
             when: \"{{=jsonpath(tasks['admit'].outputs.parameters.output, '$.admitted') == true}}\"\n",
        );
    } else {
        y.push_str("        - name: pin\n          template: pin\n");
    }
    for step in &s.steps {
        let task = task_name(step);
        if let Some(seats) = s.collations.get(step) {
            collation_tasks(&mut y, step, seats, &previous, previous_bundle);
        } else {
            let template = match s.step_pods.contains_key(step) || s.reaches_the_world(step) {
                true => format!("step-{task}"),
                false => "step".to_string(),
            };
            let _ = writeln!(
                y,
                "        - name: step-{task}\n          template: {template}\n          depends: {previous}.Succeeded\n          \
                 arguments:\n            parameters:\n              - name: step\n                \
                 value: {}\n              - name: bundle\n                \
                 value: \"{{{{=jsonpath({}, '{previous_bundle}')}}}}\"",
                quote(step),
                output_of(&previous)
            );
        }
        let _ = writeln!(
            y,
            "        - name: land-{task}\n          template: land\n          depends: step-{task}.Succeeded\n          \
             arguments:\n            parameters:\n              - name: step-output\n                \
             value: \"{{{{tasks.step-{task}.outputs.parameters.output}}}}\""
        );
        previous = format!("land-{task}");
        previous_bundle = "$.next.bundle";
    }
    for g in &s.gathers {
        gather_tasks(&mut y, g, &previous, previous_bundle);
    }

    // ── the four container templates ──────────────────────────────────────────
    y.push_str(&template(
        s,
        &Pod {
            name: "pin",
            inputs: &[],
            command: &["cluster", "pin"],
            args: &remote_args(),
            cred: Credential::Read,
            egress: Egress::Remote,
            vault: true,
            retry: true,
            bounds: &s.pod,
        },
    ));
    y.push_str(&template(s, &step_pod("step", &s.pod, Egress::Vault)));
    for (step, bounds) in &s.step_pods {
        let name = format!("step-{}", task_name(step));
        y.push_str(&template(s, &step_pod(&name, bounds, Egress::Vault)));
    }
    // A built-in that reads the world gets its own template, so the internet reaches no
    // calculator's pod (#1232). Never one of `step_pods`: a manifest cannot declare a built-in.
    for step in s
        .steps
        .iter()
        .filter(|n| s.reaches_the_world(n) && !s.collations.contains_key(*n))
    {
        let name = format!("step-{}", task_name(step));
        y.push_str(&template(s, &step_pod(&name, &s.pod, Egress::Internet)));
    }
    // A collation's two pods, which may fetch a seat's bundle as a binding's step may.
    for step in s.collations.keys() {
        let task = task_name(step);
        let egress = match s.fetching.contains(step) {
            true => Egress::Internet,
            false => Egress::Vault,
        };
        y.push_str(&template(
            s,
            &seat_pod(&format!("seat-{task}"), &s.pod, egress),
        ));
        y.push_str(&template(
            s,
            &collate_pod(&format!("collate-{task}"), &s.pod, egress),
        ));
    }
    let push_args = s.push.land_args();
    let land_args: Vec<&str> = ["--step-output", "{{inputs.parameters.step-output}}"]
        .into_iter()
        .chain(remote_args())
        .chain(push_args.iter().map(String::as_str))
        .collect();
    y.push_str(&template(
        s,
        &Pod {
            name: "land",
            inputs: &["step-output"],
            command: &["cluster", "land"],
            args: &land_args,
            cred: Credential::Write,
            egress: Egress::Remote,
            vault: true,
            // Never. The lander retries its own compare-and-swap, and refuses when it loses a
            // race it cannot rebuild over; an Argo retry would re-attempt that deliberate
            // refusal and hide it.
            retry: false,
            bounds: &s.pod,
        },
    ));
    if !s.gathers.is_empty() {
        gather_templates(&mut y, s);
    }
    y.push_str(&template(
        s,
        &Pod {
            name: "admit",
            inputs: &[],
            command: &["cluster", "admit"],
            args: &remote_args(),
            cred: Credential::Read,
            egress: Egress::Remote,
            vault: false,
            retry: false,
            bounds: &s.pod,
        },
    ));
    y
}

/// The step template, under `name` and with `bounds`: `step` itself, or a capability's own.
///
/// Repeatable, because a step is a function of its input state: a second run against the same
/// bundle builds the same commit, and nothing it does is visible until a lander moves a ref.
fn step_pod<'a>(name: &'a str, bounds: &'a Bounds, egress: Egress) -> Pod<'a> {
    Pod {
        name,
        inputs: &["step", "bundle"],
        command: &["cluster", "step", "{{inputs.parameters.step}}"],
        args: &[
            "--bundle",
            "{{inputs.parameters.bundle}}",
            "--image",
            "{{workflow.parameters.image}}",
        ],
        cred: Credential::None,
        egress,
        vault: true,
        retry: true,
        bounds,
    }
}

/// A collation's seat pod: one seat, evaluated at the pin, its column put in the vault.
/// Repeatable as a step is: a second run reads the same bundle and puts the same column.
fn seat_pod<'a>(name: &'a str, bounds: &'a Bounds, egress: Egress) -> Pod<'a> {
    Pod {
        name,
        inputs: &["step", "bundle", "seat"],
        command: &["cluster", "step", "{{inputs.parameters.step}}"],
        args: &[
            "--bundle",
            "{{inputs.parameters.bundle}}",
            "--seat",
            "{{inputs.parameters.seat}}",
        ],
        cred: Credential::None,
        egress,
        vault: true,
        retry: true,
        bounds,
    }
}

/// A collation's step pod: the seats' columns, collated into the record on the pin.
fn collate_pod<'a>(name: &'a str, bounds: &'a Bounds, egress: Egress) -> Pod<'a> {
    Pod {
        name,
        inputs: &["step", "bundle", "columns"],
        command: &["cluster", "step", "{{inputs.parameters.step}}"],
        args: &[
            "--bundle",
            "{{inputs.parameters.bundle}}",
            "--columns",
            "{{inputs.parameters.columns}}",
            "--image",
            "{{workflow.parameters.image}}",
        ],
        cred: Credential::None,
        egress,
        vault: true,
        retry: true,
        bounds,
    }
}

/// A collation's step: one seat pod per seat, all reading the same pin, then the step that
/// collates their columns. A seat pod that fails stops the step, since a table without that
/// seat's column is refused (RFC-0086, the Phase 6 amendment). The lander follows, as for
/// every step.
fn collation_tasks(
    y: &mut String,
    step: &str,
    seats: &[String],
    previous: &str,
    previous_bundle: &str,
) {
    let task = task_name(step);
    let items: String = seats
        .iter()
        .map(|seat| format!("            - {}\n", quote(seat)))
        .collect();
    let _ = write!(
        y,
        "        - name: seat-{task}\n          template: seat-{task}\n          depends: {previous}.Succeeded\n          \
         withItems:\n{items}          \
         arguments:\n            parameters:\n              - name: step\n                \
         value: {}\n              - name: bundle\n                \
         value: \"{{{{=jsonpath({}, '{previous_bundle}')}}}}\"\n              - name: seat\n                \
         value: \"{{{{item}}}}\"\n",
        quote(step),
        output_of(previous)
    );
    let _ = writeln!(
        y,
        "        - name: step-{task}\n          template: collate-{task}\n          depends: seat-{task}.Succeeded\n          \
         arguments:\n            parameters:\n              - name: step\n                \
         value: {}\n              - name: bundle\n                \
         value: \"{{{{=jsonpath({}, '{previous_bundle}')}}}}\"\n              - name: columns\n                \
         value: \"{{{{tasks.seat-{task}.outputs.parameters.output}}}}\"",
        quote(step),
        output_of(previous)
    );
}

/// Whether `step` is a built-in that fetches from outside the corpus, so its pod needs the
/// internet. Every other step's pod reaches the vault and nothing else.
fn reaches_the_world(step: &str) -> bool {
    super::builtin::find(step).is_some_and(|b| b.op.reaches_the_world())
}

impl Settings {
    /// [`reaches_the_world`], or an intersection that may fetch a dependency's bundle by its
    /// lock url, as an asker does.
    fn reaches_the_world(&self, step: &str) -> bool {
        reaches_the_world(step) || self.fetching.contains(step)
    }
}

/// One gather's four tasks: plan it, ask every planned peer in its own pod, settle, land.
///
/// The askers are a `withParam` fan-out over the survey's `asks`, and `continueOn: failed` so
/// one peer's pod dying does not stop the others: `gather` runs whichever way they ended, and a
/// peer whose asker left no record is `refused` in the roll call, never missing from it.
fn gather_tasks(y: &mut String, g: &str, previous: &str, previous_bundle: &str) {
    let task = task_name(g);
    let survey = output_of(&format!("survey-{task}"));
    let _ = writeln!(
        y,
        "        - name: survey-{task}\n          template: survey\n          depends: {previous}.Succeeded\n          \
         arguments:\n            parameters:\n              - name: gather\n                \
         value: {}\n              - name: bundle\n                \
         value: \"{{{{=jsonpath({}, '{previous_bundle}')}}}}\"",
        quote(g),
        output_of(previous)
    );
    let _ = writeln!(
        y,
        "        - name: ask-{task}\n          template: ask\n          depends: survey-{task}.Succeeded\n          \
         when: \"{{{{=jsonpath({survey}, '$.asking') > 0}}}}\"\n          \
         withParam: \"{{{{=toJson(jsonpath({survey}, '$.asks'))}}}}\"\n          \
         continueOn:\n            failed: true\n          \
         arguments:\n            parameters:\n              - name: ask\n                \
         value: \"{{{{item}}}}\""
    );
    let _ = writeln!(
        y,
        "        - name: gather-{task}\n          template: gather\n          \
         depends: \"ask-{task}.Succeeded || ask-{task}.Failed\"\n          \
         when: \"{{{{=jsonpath({survey}, '$.asking') > 0}}}}\"\n          \
         arguments:\n            parameters:\n              - name: gather\n                \
         value: {}\n              - name: bundle\n                \
         value: \"{{{{=jsonpath({survey}, '$.bundle')}}}}\"\n              - name: asked\n                \
         value: \"{{{{tasks.ask-{task}.outputs.parameters.output}}}}\"",
        quote(g)
    );
    let _ = writeln!(
        y,
        "        - name: land-gather-{task}\n          template: land\n          depends: gather-{task}.Succeeded\n          \
         arguments:\n            parameters:\n              - name: step-output\n                \
         value: \"{{{{tasks.gather-{task}.outputs.parameters.output}}}}\""
    );
}

/// The three gather templates, written only for a corpus that declares a gather.
fn gather_templates(y: &mut String, s: &Settings) {
    y.push_str(&template(
        s,
        &Pod {
            name: "survey",
            inputs: &["gather", "bundle"],
            command: &["cluster", "survey", "{{inputs.parameters.gather}}"],
            args: &["--bundle", "{{inputs.parameters.bundle}}"],
            cred: Credential::None,
            egress: Egress::Vault,
            vault: true,
            // A plan read from the pin: the same bundle plans the same asks.
            retry: true,
            bounds: &s.pod,
        },
    ));
    y.push_str(&template(
        s,
        &Pod {
            name: "ask",
            inputs: &["ask"],
            command: &["cluster", "ask"],
            args: &[
                "--ask",
                "{{inputs.parameters.ask}}",
                "--image",
                "{{workflow.parameters.image}}",
            ],
            cred: Credential::None,
            egress: Egress::Internet,
            vault: true,
            retry: false,
            bounds: &s.pod,
        },
    ));
    y.push_str(&template(
        s,
        &Pod {
            name: "gather",
            inputs: &["gather", "bundle", "asked"],
            command: &["cluster", "gather", "{{inputs.parameters.gather}}"],
            args: &[
                "--bundle",
                "{{inputs.parameters.bundle}}",
                "--asked",
                "{{inputs.parameters.asked}}",
            ],
            cred: Credential::None,
            egress: Egress::Vault,
            vault: true,
            retry: false,
            bounds: &s.pod,
        },
    ));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Credential {
    None,
    Read,
    Write,
}

fn remote_args() -> Vec<&'static str> {
    vec![
        "--remote",
        "{{workflow.parameters.remote}}",
        "--branch",
        "{{workflow.parameters.branch}}",
    ]
}

/// One container template, as [`template`] writes it.
struct Pod<'a> {
    name: &'a str,
    inputs: &'a [&'a str],
    command: &'a [&'a str],
    args: &'a [&'a str],
    cred: Credential,
    /// What the pod may reach, as its label tells `cluster network-policy`'s policies.
    egress: Egress,
    vault: bool,
    /// Whether Argo runs the pod again when it fails. Only for a pod whose second run computes
    /// what its first would have and moves nothing: `pin`, `survey` and `step` (#1231).
    retry: bool,
    bounds: &'a Bounds,
}

fn template(s: &Settings, pod: &Pod) -> String {
    let Pod {
        name,
        inputs,
        command,
        args,
        cred,
        egress,
        vault,
        retry,
        bounds,
    } = *pod;
    let mut y = String::new();
    let _ = writeln!(y, "  - name: {name}");
    // Argo puts a template's labels on its pod, and the policies select on these (#1232).
    let _ = writeln!(
        y,
        "    metadata:\n      labels:\n        {CORPUS_LABEL}: {}\n        {EGRESS_LABEL}: {}",
        quote(&s.slug),
        quote(egress.label())
    );
    match cred {
        Credential::None => y.push_str(
            "    # No git secret and no remote: this pod computes a commit it cannot land.\n",
        ),
        Credential::Write => y.push_str(
            "    # The lander. It classifies the commit by its own subject line, chooses the ref\n    \
             # the class permits, and writes it with a compare-and-swap. No retryStrategy: it\n    \
             # retries its own race, and a refusal it reaches is the answer, not a fault.\n",
        ),
        Credential::Read => {}
    }
    if !inputs.is_empty() {
        y.push_str("    inputs:\n      parameters:\n");
        for i in inputs {
            let _ = writeln!(y, "        - name: {i}");
        }
    }
    let _ = writeln!(
        y,
        "    outputs:\n      parameters:\n        - name: output\n          valueFrom:\n            path: {OUT}"
    );
    // Per attempt: a retried pod gets its own deadline, so a hang costs at most one each.
    let _ = writeln!(y, "    activeDeadlineSeconds: {}", bounds.deadline_seconds);
    if retry {
        let _ = writeln!(
            y,
            "    retryStrategy:\n      limit: {RETRIES}\n      retryPolicy: Always\n      \
             backoff:\n        duration: \"30s\"\n        factor: 2"
        );
    }
    // The `restricted` Pod Security Standard, so a namespace enforcing it admits the pod
    // (#1230). `fsGroup` is what makes a `file://` vault's claim writable by the user.
    let _ = writeln!(
        y,
        "    securityContext:\n      runAsNonRoot: true\n      runAsUser: {UID}\n      \
         runAsGroup: {UID}\n      fsGroup: {UID}\n      seccompProfile:\n        type: RuntimeDefault"
    );
    y.push_str("    container:\n      image: \"{{workflow.parameters.image}}\"\n");
    let _ = writeln!(
        y,
        "      command: [{}]",
        std::iter::once("yidam")
            .chain(command.iter().copied())
            .map(quote)
            .collect::<Vec<_>>()
            .join(", ")
    );
    y.push_str("      args:\n");
    let mut all: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if vault {
        if s.vault_name != "default" {
            all.extend(["--vault".to_string(), s.vault_name.clone()]);
        }
        all.extend([
            "--vault-url".to_string(),
            "{{workflow.parameters.vault-url}}".to_string(),
        ]);
        if let Some(r) = &s.vault_region {
            all.extend(["--vault-region".to_string(), r.clone()]);
        }
        if let Some(e) = &s.vault_endpoint {
            all.extend(["--vault-endpoint".to_string(), e.clone()]);
        }
        if s.vault_path_style {
            all.push("--vault-path-style".to_string());
        }
    }
    all.extend(["--out".to_string(), OUT.to_string()]);
    for a in &all {
        let _ = writeln!(y, "        - {}", quote(a));
    }
    let _ = writeln!(
        y,
        "      securityContext:\n        allowPrivilegeEscalation: false\n        \
         readOnlyRootFilesystem: true\n        capabilities:\n          drop: [\"ALL\"]"
    );
    let _ = writeln!(
        y,
        "      resources:\n        requests:\n          cpu: {}\n          memory: {}\n        \
         limits:\n          cpu: {}\n          memory: {}",
        quote(&bounds.cpu_request),
        quote(&bounds.memory_request),
        quote(&bounds.cpu_limit),
        quote(&bounds.memory_limit)
    );
    // This is `yidam`'s environment in the pod, and not a calculator's. A step pod runs `yidam
    // cluster step`, which spawns the calculator through `exec::process`, and that hands it only
    // `env::CHILD_BASE`, `LC_*`, its contract and its `pass_env` (RFC-0082). So the vault secret
    // `envFrom` loads below reaches a calculator only when its declaration names it.
    let _ = writeln!(
        y,
        "      env:\n        - name: TMPDIR\n          value: {}\n        - name: HOME\n          \
         value: {}",
        quote(SCRATCH),
        quote(HOME)
    );
    // A key file for ssh to use: the read key, and the write key unless the lander pushes over
    // HTTPS with an App token, when the mount holds no SSH key at all.
    if cred == Credential::Read || (cred == Credential::Write && s.push == Push::DeployKey) {
        let _ = writeln!(
            y,
            "        - name: GIT_SSH_COMMAND\n          value: {}",
            quote(GIT_SSH)
        );
    }
    if vault {
        let _ = writeln!(
            y,
            "      # Vault credentials, for an s3:// vault; absent for file://, which needs none.\n      \
             envFrom:\n        - secretRef:\n            name: {}\n            optional: true",
            quote(&s.names.vault_secret)
        );
    }
    let mut mounts: Vec<String> = vec![
        format!("        - name: scratch\n          mountPath: {SCRATCH}"),
        format!("        - name: home\n          mountPath: {HOME}"),
    ];
    match cred {
        Credential::Read => mounts.push(format!(
            "        - name: git-read\n          mountPath: {GIT_DIR}\n          readOnly: true"
        )),
        Credential::Write => mounts.push(format!(
            "        - name: git-write\n          mountPath: {GIT_DIR}\n          readOnly: true"
        )),
        Credential::None => {}
    }
    if vault {
        if let Some(mount) = file_vault_mount(&s.vault_url) {
            mounts.push(format!(
                "        - name: vault\n          mountPath: {}",
                quote(&mount)
            ));
        }
    }
    y.push_str("      volumeMounts:\n");
    for m in mounts {
        let _ = writeln!(y, "{m}");
    }
    y
}

/// The path a `file://` vault url names, which is where its volume is mounted, or `None`.
fn file_vault_mount(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("file://")?;
    let path = if rest.starts_with('/') {
        rest.to_string()
    } else {
        format!("/{rest}")
    };
    Some(path.trim_end_matches('/').to_string())
}

/// An Argo task name from a capability name: the characters a DNS label allows.
/// A task's output inside an Argo `{{=…}}` expression.
///
/// Bracketed, since expr reads `tasks.land-x` as `tasks.land - x`: the parameter never
/// resolves, and the DAG waits on it with nothing failed (#1237). A plain `{{tasks.…}}`
/// substitution is not parsed, and takes the dotted form.
fn output_of(task: &str) -> String {
    format!("tasks['{task}'].outputs.parameters.output")
}

fn task_name(step: &str) -> String {
    step.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// A double-quoted YAML scalar, as every in-place editor writes one.
pub(super) fn quote(s: &str) -> String {
    crate::yaml_text::quoted(s)
}

pub(super) fn indent(text: &str, by: usize) -> String {
    let pad = " ".repeat(by);
    text.lines()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("{pad}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2703: a quote and a backslash were escaped and nothing else, so a line break in a quoted
    /// string was folded to a space and a control character was not YAML.
    #[test]
    fn a_quoted_string_reads_back_whatever_it_holds() {
        for text in ["plain", "a \"b\" \\ c", "one\ntwo", "a\tb", "bell\u{7}"] {
            let read: yidam_core::yaml::Value =
                yidam_core::yaml::from_str(&format!("k: {}\n", quote(text))).unwrap();
            assert_eq!(read["k"].as_str(), Some(text));
        }
        assert_eq!(quote("a \"b\" \\ c"), r#""a \"b\" \\ c""#);
    }

    fn overrides() -> Overrides {
        Overrides {
            cron: None,
            on_push: None,
            sweep: None,
            image: Some("ghcr.io/example/yidam:test".into()),
            remote: Some("git@example.com:corpus.git".into()),
            branch: None,
            vault_url: Some("file:///vault".into()),
        }
    }

    /// #3376: a gather no pod could run was left out of the workflow and nothing said so.
    #[test]
    fn a_gather_whose_name_is_refused_is_left_out_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let gathers = root.join(".yidam/gathers");
        std::fs::create_dir_all(&gathers).unwrap();
        std::fs::write(root.join(crate::capabilities::MANIFEST), "").unwrap();
        let put = |file: &str| std::fs::write(gathers.join(file), "").unwrap();
        let named = [
            "gather/a--b is not a step",
            "rename `.yidam/gathers/a--b.toml`",
        ];
        for file in ["a--b.toml", ".#units.toml", "units.toml~", "notes.md"] {
            put(file);
        }
        // Alone, it is why there is no workflow.
        let err = resolve(root, &overrides()).map(|_| ()).unwrap_err();
        let err = err.to_string();
        for wanted in named {
            assert!(err.contains(wanted), "no {wanted} in: {err}");
        }
        assert!(!err.contains(".#units"), "{err}");

        put("units.toml");
        let s = resolve(root, &overrides()).unwrap();
        assert_eq!(s.gathers, ["units"]);
        let said: Vec<String> = s.skipped.iter().map(|k| k.to_string()).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        for wanted in named {
            assert!(said[0].contains(wanted), "no {wanted} in: {said:?}");
        }
        let text = generate(&s).unwrap();
        assert!(text.contains("\n# not a step: gather/a--b: "), "{text}");
        assert!(!text.contains("survey-a--b"), "{text}");
    }

    #[test]
    fn a_file_vault_is_mounted_where_its_url_points() {
        assert_eq!(file_vault_mount("file:///vault").as_deref(), Some("/vault"));
        assert_eq!(
            file_vault_mount("file:///mnt/bundles/").as_deref(),
            Some("/mnt/bundles")
        );
        assert_eq!(file_vault_mount("s3://bucket/prefix"), None);
    }

    #[test]
    fn every_derived_name_is_the_corpus_own_and_an_object_name() {
        let a = Names::derived("streamflow");
        let b = Names::derived("rivergage");
        let all = |n: &Names| {
            [
                n.service_account.clone(),
                n.git_read.clone(),
                n.git_write.clone(),
                n.vault_secret.clone(),
                n.vault_claim.clone(),
                n.events_account.clone(),
                n.webhook_secret.clone(),
            ]
        };
        for name in all(&a).iter().chain(all(&b).iter()) {
            assert!(is_object_name(name), "{name}");
        }
        for name in all(&a) {
            assert!(!all(&b).contains(&name), "{name} is both corpora's");
        }
        // A slug that begins or ends in `-` still derives a valid name, since the prefix and
        // the role bracket it.
        for name in all(&Names::derived("-odd-")) {
            assert!(is_object_name(&name), "{name}");
        }
    }

    #[test]
    fn object_names_follow_dns_1123() {
        for ok in ["a", "yidam-git-write", "a.b-c", "0x"] {
            assert!(is_object_name(ok), "{ok}");
        }
        let long = "a".repeat(254);
        for bad in [
            "",
            "Upper",
            "under_score",
            "-lead",
            "trail-",
            ".dot",
            long.as_str(),
        ] {
            assert!(!is_object_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_names_override_replaces_one_name_and_is_checked() {
        let o = crate::config::ClusterNamesConfig {
            git_write: Some("yidam-git-write".into()),
            ..Default::default()
        };
        let n = Names::resolve("streamflow", &o).unwrap();
        assert_eq!(n.git_write, "yidam-git-write");
        assert_eq!(n.git_read, "yidam-streamflow-git-read");

        // #1235's two, each reaching its own name and not the other's.
        let o = crate::config::ClusterNamesConfig {
            events_account: Some("argo-events-sa".into()),
            webhook_secret: Some("github-hook".into()),
            ..Default::default()
        };
        let n = Names::resolve("streamflow", &o).unwrap();
        assert_eq!(n.events_account, "argo-events-sa");
        assert_eq!(n.webhook_secret, "github-hook");
        assert_eq!(n.service_account, "yidam-streamflow-run");

        let o = crate::config::ClusterNamesConfig {
            vault_claim: Some("Vault".into()),
            ..Default::default()
        };
        let err = Names::resolve("streamflow", &o).unwrap_err().to_string();
        assert!(
            err.contains("vault_claim") && err.contains("\"Vault\""),
            "{err}"
        );
    }

    #[test]
    fn task_names_are_dns_labels() {
        assert_eq!(task_name("travel-tier"), "travel-tier");
        assert_eq!(task_name("Rate_Card.v2"), "rate-card-v2");
    }

    #[test]
    fn indenting_leaves_blank_lines_blank() {
        assert_eq!(indent("a\n\nb\n", 2), "  a\n\n  b\n");
    }

    /// The generated YAML parses, and only `land` mounts the write credential.
    #[test]
    fn the_write_credential_is_mounted_by_the_lander_alone() {
        let s = Settings {
            slug: "corpus".into(),
            image: "img".into(),
            remote: "r".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: None,
            on_push: None,
            sweep: None,
            steps: vec!["a".into(), "b".into()],
            gathers: vec![],
            fetching: BTreeSet::new(),
            collations: BTreeMap::new(),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::new(),
            cleanup: Cleanup::builtin(),
            push: Push::DeployKey,
        };
        let text = spec(&s);
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&text).expect("the spec parses");
        let templates = doc["templates"].as_sequence().expect("templates");
        for t in templates {
            let name = t["name"].as_str().unwrap();
            let mounts: Vec<&str> = t["container"]["volumeMounts"]
                .as_sequence()
                .map(|m| m.iter().filter_map(|v| v["name"].as_str()).collect())
                .unwrap_or_default();
            match name {
                "land" => assert!(mounts.contains(&"git-write"), "{name}: {mounts:?}"),
                "step" | "survey" | "ask" | "gather" => assert!(
                    !mounts.iter().any(|m| m.starts_with("git-")),
                    "{name}: {mounts:?}"
                ),
                "run" => {}
                _ => assert!(
                    mounts.contains(&"git-read") && !mounts.contains(&"git-write"),
                    "{name}: {mounts:?}"
                ),
            }
            if matches!(name, "step" | "survey" | "ask" | "gather") {
                let args = yidam_core::yaml::to_string(&t["container"]).unwrap();
                assert!(!args.contains("--remote"), "step names a remote:\n{args}");
            }
        }
        let tasks = doc["templates"][0]["dag"]["tasks"].as_sequence().unwrap();
        let names: Vec<&str> = tasks.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["pin", "step-a", "land-a", "step-b", "land-b"]);
        assert_eq!(tasks[3]["depends"].as_str(), Some("land-a.Succeeded"));
        assert!(tasks[3]["arguments"]["parameters"][1]["value"]
            .as_str()
            .unwrap()
            .contains("$.next.bundle"));
        let _ = overrides();
    }

    /// A step is told the image it was started from by the parameter that started it, so the
    /// digest its receipt records is the one the pod ran and never a tag read from a registry.
    #[test]
    fn an_app_key_is_mounted_by_the_lander_alone_and_named_only_there() {
        let s = Settings {
            slug: "corpus".into(),
            image: "img".into(),
            remote: "git@github.com:acme/corpus.git".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: None,
            on_push: None,
            sweep: None,
            steps: vec!["a".into()],
            gathers: vec!["g".into()],
            fetching: BTreeSet::new(),
            collations: BTreeMap::new(),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::new(),
            cleanup: Cleanup::builtin(),
            push: Push::GithubApp {
                app_id: 4242,
                api_url: Some("https://ghe.example.com/api/v3".into()),
            },
        };
        let text = spec(&s);
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&text).expect("the spec parses");
        let mut landed = false;
        for t in doc["templates"].as_sequence().expect("templates") {
            let name = t["name"].as_str().unwrap();
            let c = &t["container"];
            let mounts: Vec<&str> = c["volumeMounts"]
                .as_sequence()
                .map(|m| m.iter().filter_map(|v| v["name"].as_str()).collect())
                .unwrap_or_default();
            let env: Vec<&str> = c["env"]
                .as_sequence()
                .map(|e| e.iter().filter_map(|v| v["name"].as_str()).collect())
                .unwrap_or_default();
            let body = yidam_core::yaml::to_string(c).unwrap();
            if name == "land" {
                landed = true;
                assert!(mounts.contains(&"git-write"), "{mounts:?}");
                // The key is not an SSH identity, so ssh is not pointed at it.
                assert!(!env.contains(&"GIT_SSH_COMMAND"), "{body}");
                let args: Vec<&str> = c["args"]
                    .as_sequence()
                    .unwrap()
                    .iter()
                    .filter_map(|a| a.as_str())
                    .collect();
                let after = |flag: &str| {
                    let i = args.iter().position(|a| *a == flag).unwrap_or_else(|| {
                        panic!("land has no {flag}: {args:?}");
                    });
                    args[i + 1]
                };
                assert_eq!(after("--git-auth"), "github-app");
                assert_eq!(after("--github-app-id"), "4242");
                assert_eq!(after("--github-app-key"), "/etc/yidam/git/private-key.pem");
                assert_eq!(after("--github-api"), "https://ghe.example.com/api/v3");
            } else {
                assert!(!mounts.contains(&"git-write"), "{name}: {mounts:?}");
                assert!(
                    !body.contains("github-app"),
                    "{name} names the App:\n{body}"
                );
                if mounts.contains(&"git-read") {
                    // A reading pod still clones over SSH with the read key.
                    assert!(env.contains(&"GIT_SSH_COMMAND"), "{name}: {body}");
                }
            }
        }
        assert!(landed, "no land template");
        assert!(header(&s).contains("GitHub App 4242"), "{}", header(&s));
        assert!(!header(&Settings {
            push: Push::DeployKey,
            ..s
        })
        .contains("GitHub App"));
    }

    #[test]
    fn app_auth_is_all_or_nothing_and_checked_before_apply() {
        use crate::config::{ClusterConfig, ClusterGithubAppConfig, GitAuth};
        let remote = "git@github.com:acme/corpus.git";
        let app = |api: Option<&str>| ClusterGithubAppConfig {
            app_id: 7,
            api_url: api.map(str::to_string),
        };
        let cfg = |git_auth, github_app| ClusterConfig {
            git_auth,
            github_app,
            ..ClusterConfig::default()
        };
        assert_eq!(
            Push::resolve(&cfg(GitAuth::DeployKey, None), remote).unwrap(),
            Push::DeployKey
        );
        assert!(Push::DeployKey.land_args().is_empty());
        let e = Push::resolve(&cfg(GitAuth::DeployKey, Some(app(None))), remote).unwrap_err();
        assert!(e.to_string().contains("would ignore it"), "{e}");
        let e = Push::resolve(&cfg(GitAuth::GithubApp, None), remote).unwrap_err();
        assert!(e.to_string().contains("app_id"), "{e}");
        let ok = Push::resolve(&cfg(GitAuth::GithubApp, Some(app(None))), remote).unwrap();
        assert_eq!(
            ok.land_args(),
            [
                "--git-auth",
                "github-app",
                "--github-app-id",
                "7",
                "--github-app-key",
                "/etc/yidam/git/private-key.pem"
            ]
        );
        // A remote the lander could not turn into a repository, and an API it would refuse to
        // send a JWT to, are refused while the manifest is written, not in the pod.
        let gh = cfg(GitAuth::GithubApp, Some(app(None)));
        assert!(Push::resolve(&gh, "/srv/corpus.git").is_err());
        let plain = cfg(
            GitAuth::GithubApp,
            Some(app(Some("http://api.example.com"))),
        );
        assert!(Push::resolve(&plain, remote).is_err());
    }

    #[test]
    fn a_step_names_its_image_by_the_parameter_its_container_runs() {
        let s = Settings {
            slug: "corpus".into(),
            image: format!("img@sha256:{}", "a".repeat(64)),
            remote: "r".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: None,
            on_push: None,
            sweep: None,
            steps: vec!["a".into()],
            gathers: vec![],
            fetching: BTreeSet::new(),
            collations: BTreeMap::new(),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::new(),
            cleanup: Cleanup::builtin(),
            push: Push::DeployKey,
        };
        let doc: yidam_core::yaml::Value = yidam_core::yaml::from_str(&spec(&s)).unwrap();
        let step = doc["templates"]
            .as_sequence()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "step")
            .unwrap();
        let image = step["container"]["image"].as_str().unwrap();
        let args: Vec<&str> = step["container"]["args"]
            .as_sequence()
            .unwrap()
            .iter()
            .filter_map(|a| a.as_str())
            .collect();
        let at = args.iter().position(|a| *a == "--image").expect("--image");
        assert_eq!(args[at + 1], image);
    }

    /// A gather runs after the chain, from the pin its last land moved: one survey, one asker
    /// per planned peer that is allowed to fail without stopping the rest, a gather that runs
    /// either way, and the same lander as a step. None of the three mounts a git secret.
    #[test]
    fn a_gather_fans_out_after_the_chain_and_mounts_no_git_secret() {
        let s = Settings {
            slug: "corpus".into(),
            image: "img".into(),
            remote: "r".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: None,
            on_push: None,
            sweep: None,
            steps: vec!["a".into()],
            gathers: vec!["units".into()],
            fetching: BTreeSet::new(),
            collations: BTreeMap::new(),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::new(),
            cleanup: Cleanup::builtin(),
            push: Push::DeployKey,
        };
        let text = spec(&s);
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&text).expect("the spec parses");
        let tasks = doc["templates"][0]["dag"]["tasks"].as_sequence().unwrap();
        let names: Vec<&str> = tasks.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "pin",
                "step-a",
                "land-a",
                "survey-units",
                "ask-units",
                "gather-units",
                "land-gather-units"
            ]
        );
        let task = |n: &str| tasks.iter().find(|t| t["name"] == n).unwrap();
        assert_eq!(
            task("survey-units")["depends"].as_str(),
            Some("land-a.Succeeded")
        );
        assert!(task("survey-units")["arguments"]["parameters"][1]["value"]
            .as_str()
            .unwrap()
            .contains("tasks['land-a'].outputs.parameters.output, '$.next.bundle'"));
        let ask = task("ask-units");
        assert!(ask["withParam"].as_str().unwrap().contains("'$.asks'"));
        assert_eq!(ask["continueOn"]["failed"].as_bool(), Some(true));
        assert_eq!(
            task("gather-units")["depends"].as_str(),
            Some("ask-units.Succeeded || ask-units.Failed")
        );
        assert_eq!(task("land-gather-units")["template"].as_str(), Some("land"));
        let templates: Vec<&str> = doc["templates"]
            .as_sequence()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for t in ["survey", "ask", "gather"] {
            assert!(templates.contains(&t), "{t} missing from {templates:?}");
        }
        assert!(header(&s).contains("# gathers: units"));
    }

    /// An intersection is a step after every capability (#2286): its pod is `cluster step
    /// intersect/<name>`, its lander the one every step has, and only one whose binding has a
    /// dependency seat gets a template of its own that may reach the internet for a bundle.
    #[test]
    fn an_intersection_is_a_step_after_the_chain() {
        let mut s = every_template();
        s.fetching.insert("intersect/evidence".into());
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&spec(&s)).expect("the spec parses");
        let tasks = doc["templates"][0]["dag"]["tasks"].as_sequence().unwrap();
        let names: Vec<&str> = tasks.iter().map(|t| t["name"].as_str().unwrap()).collect();
        let at = |n: &str| names.iter().position(|t| *t == n).unwrap();
        assert!(at("land-b") < at("step-intersect-evidence"), "{names:?}");
        assert!(at("land-intersect-own") < at("survey-units"), "{names:?}");
        let task = |n: &str| tasks.iter().find(|t| t["name"] == n).unwrap();
        assert_eq!(
            task("step-intersect-evidence")["depends"].as_str(),
            Some("land-b.Succeeded")
        );
        assert_eq!(
            task("step-intersect-evidence")["arguments"]["parameters"][0]["value"].as_str(),
            Some("intersect/evidence")
        );
        assert_eq!(
            task("step-intersect-evidence")["template"].as_str(),
            Some("step-intersect-evidence")
        );
        assert_eq!(
            task("step-intersect-own")["template"].as_str(),
            Some("step")
        );
        assert_eq!(
            task("land-intersect-own")["template"].as_str(),
            Some("land")
        );
        let fetching = doc["templates"]
            .as_sequence()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "step-intersect-evidence")
            .expect("a template for the fetching intersection");
        assert_eq!(
            fetching["metadata"]["labels"][EGRESS_LABEL].as_str(),
            Some(Egress::Internet.label())
        );
        assert!(header(&s).contains("intersect/<name> step"));
    }

    /// A collation is a step with one pod per seat before it (RFC-0086, the Phase 6
    /// amendment): every seat pod reads the pin the step reads, the step waits for all of them
    /// and is handed their outputs, and the lander follows it as it follows every step.
    #[test]
    fn a_collation_reads_each_seat_in_its_own_pod_before_its_step() {
        let mut s = every_template();
        s.fetching.insert("intersect/reviewing".into());
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&spec(&s)).expect("the spec parses");
        let tasks = doc["templates"][0]["dag"]["tasks"].as_sequence().unwrap();
        let names: Vec<&str> = tasks.iter().map(|t| t["name"].as_str().unwrap()).collect();
        let at = |n: &str| names.iter().position(|t| *t == n).unwrap();
        assert!(
            at("land-intersect-own") < at("seat-intersect-reviewing"),
            "{names:?}"
        );
        assert!(
            at("seat-intersect-reviewing") < at("step-intersect-reviewing"),
            "{names:?}"
        );
        let task = |n: &str| tasks.iter().find(|t| t["name"] == n).unwrap();
        let seats = task("seat-intersect-reviewing");
        assert_eq!(
            seats["depends"].as_str(),
            Some("land-intersect-own.Succeeded")
        );
        let items: Vec<&str> = seats["withItems"]
            .as_sequence()
            .unwrap()
            .iter()
            .map(|i| i.as_str().unwrap())
            .collect();
        assert_eq!(items, ["harbor", "ridgeline"]);
        let param = |t: &yidam_core::yaml::Value, name: &str| {
            t["arguments"]["parameters"]
                .as_sequence()
                .unwrap()
                .iter()
                .find(|p| p["name"] == name)
                .and_then(|p| p["value"].as_str().map(str::to_string))
                .unwrap_or_else(|| panic!("no parameter {name}"))
        };
        let step = task("step-intersect-reviewing");
        assert_eq!(
            step["template"].as_str(),
            Some("collate-intersect-reviewing")
        );
        assert_eq!(
            step["depends"].as_str(),
            Some("seat-intersect-reviewing.Succeeded")
        );
        assert_eq!(param(seats, "bundle"), param(step, "bundle"));
        assert_eq!(param(seats, "seat"), "{{item}}");
        assert_eq!(
            param(step, "columns"),
            "{{tasks.seat-intersect-reviewing.outputs.parameters.output}}"
        );
        assert_eq!(
            task("land-intersect-reviewing")["depends"].as_str(),
            Some("step-intersect-reviewing.Succeeded")
        );
        let template = |n: &str| {
            doc["templates"]
                .as_sequence()
                .unwrap()
                .iter()
                .find(|t| t["name"] == n)
                .unwrap_or_else(|| panic!("no template {n}"))
                .clone()
        };
        for name in ["seat-intersect-reviewing", "collate-intersect-reviewing"] {
            let t = template(name);
            assert_eq!(
                t["metadata"]["labels"][EGRESS_LABEL].as_str(),
                Some(Egress::Internet.label()),
                "{name}"
            );
        }
        let args = |n: &str| -> Vec<String> {
            template(n)["container"]["args"]
                .as_sequence()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect()
        };
        assert!(args("seat-intersect-reviewing").contains(&"--seat".to_string()));
        assert!(args("collate-intersect-reviewing").contains(&"--columns".to_string()));
        // No `step-` template is written for it: its step runs from `collate-`.
        assert!(doc["templates"]
            .as_sequence()
            .unwrap()
            .iter()
            .all(|t| t["name"] != "step-intersect-reviewing"));
        assert!(header(&s).contains("# collations: reviewing"));
    }

    /// Every pod the workflow starts is one a namespace enforcing the `restricted` Pod Security
    /// Standard admits, and every path it writes is a volume, since its root is read-only
    /// (#1230). The templates are walked, not named, so one added later is held to this without
    /// joining a list; and the fixture must write as many as the generator has call sites, so a
    /// template behind a condition this fixture does not meet cannot pass unread.
    #[test]
    fn every_pod_satisfies_the_restricted_profile() {
        let doc = every_pod();
        // The volume types `restricted` allows; a hostPath, say, fails admission.
        const ALLOWED: &[&str] = &[
            "configMap",
            "csi",
            "downwardAPI",
            "emptyDir",
            "ephemeral",
            "persistentVolumeClaim",
            "projected",
            "secret",
        ];
        let mut volumes = std::collections::BTreeMap::new();
        for v in doc["volumes"].as_sequence().expect("volumes") {
            let name = v["name"].as_str().unwrap();
            let kind = v
                .as_mapping()
                .unwrap()
                .keys()
                .filter_map(|k| k.as_str())
                .find(|k| *k != "name")
                .unwrap();
            assert!(ALLOWED.contains(&kind), "{name} is a {kind} volume");
            volumes.insert(name, kind);
        }
        assert_eq!(volumes.get("scratch"), Some(&"emptyDir"));
        assert_eq!(volumes.get("home"), Some(&"emptyDir"));
        assert!(
            OUT.starts_with(&format!("{SCRATCH}/")),
            "{OUT} is not in scratch"
        );

        let mut checked = vec![];
        for t in doc["templates"].as_sequence().expect("templates") {
            let name = t["name"].as_str().unwrap();
            if t.get("dag").is_some() {
                continue;
            }
            let c = &t["container"];
            assert!(
                c.is_mapping(),
                "{name} is neither a dag nor a container template, so this cannot check it"
            );

            let pod = &t["securityContext"];
            assert_eq!(pod["runAsNonRoot"].as_bool(), Some(true), "{name}");
            assert_eq!(pod["runAsUser"].as_u64(), Some(UID.into()), "{name}");
            assert_eq!(pod["runAsGroup"].as_u64(), Some(UID.into()), "{name}");
            assert_eq!(pod["fsGroup"].as_u64(), Some(UID.into()), "{name}");
            assert_eq!(
                pod["seccompProfile"]["type"].as_str(),
                Some("RuntimeDefault"),
                "{name}"
            );
            assert_ne!(UID, 0);

            let sc = &c["securityContext"];
            assert_eq!(
                sc["allowPrivilegeEscalation"].as_bool(),
                Some(false),
                "{name}"
            );
            assert_eq!(sc["readOnlyRootFilesystem"].as_bool(), Some(true), "{name}");
            let drop: Vec<&str> = sc["capabilities"]["drop"]
                .as_sequence()
                .map(|d| d.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            assert_eq!(drop, ["ALL"], "{name}");
            assert!(sc["capabilities"].get("add").is_none(), "{name}");
            assert!(sc.get("privileged").is_none(), "{name}");

            let env = |k: &str| {
                c["env"]
                    .as_sequence()
                    .and_then(|e| e.iter().find(|v| v["name"] == k))
                    .and_then(|v| v["value"].as_str())
            };
            assert_eq!(env("TMPDIR"), Some(SCRATCH), "{name}");
            assert_eq!(env("HOME"), Some(HOME), "{name}");
            let mounts: Vec<(&str, &str)> = c["volumeMounts"]
                .as_sequence()
                .expect("volumeMounts")
                .iter()
                .map(|m| {
                    (
                        m["name"].as_str().unwrap(),
                        m["mountPath"].as_str().unwrap(),
                    )
                })
                .collect();
            for (vol, _) in &mounts {
                assert!(volumes.contains_key(vol), "{name} mounts undeclared {vol}");
            }
            assert!(mounts.contains(&("scratch", SCRATCH)), "{name}: {mounts:?}");
            assert!(mounts.contains(&("home", HOME)), "{name}: {mounts:?}");
            checked.push(name);
        }
        let call_sites = include_str!("workflow.rs")
            .matches(concat!("y.push_str(&", "template("))
            .count();
        assert_eq!(
            checked.len(),
            call_sites,
            "the fixture wrote {checked:?}, and the generator has {call_sites} templates"
        );
    }

    /// A sweep is the lander and nothing else (#429): one pod, holding the write credential and
    /// no other, under a lock that is not a run's.
    #[test]
    fn a_sweep_is_one_lander_and_reads_nothing_a_run_would_do() {
        let mut o = overrides();
        o.sweep = Some("*/5 * * * *".into());
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("streamflow");
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        // No capability, gather or binding: a corpus that only serves.
        let s = resolve(&root, &o).unwrap();
        let text = generate(&s).unwrap();
        let doc: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text).unwrap();
        assert_eq!(doc["kind"], "CronWorkflow");
        assert_eq!(doc["metadata"]["name"], "yidam-streamflow-sweep");
        assert_eq!(doc["spec"]["concurrencyPolicy"], "Forbid");
        assert_eq!(doc["spec"]["schedules"][0], "*/5 * * * *");
        let spec = &doc["spec"]["workflowSpec"];
        assert_eq!(spec["entrypoint"], SWEEP);
        assert_eq!(
            spec["synchronization"]["mutexes"][0]["name"],
            "yidam-streamflow-sweep"
        );
        let names = |v: &yidam_core::yaml::Value| -> Vec<String> {
            v.as_sequence()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(names(&spec["templates"]), ["sweep", "land"]);
        assert_eq!(
            names(&spec["volumes"]),
            ["git-write", "scratch", "home", "vault"],
            "a sweep needs no read credential, so its spec names none"
        );
        let land = &spec["templates"][1];
        assert_eq!(land["metadata"]["labels"][EGRESS_LABEL], "remote");
        assert!(land.get("retryStrategy").is_none());
        let args = names_of(&land["container"]["args"]);
        assert!(args.contains(&"--drafts".to_string()), "{args:?}");
        assert!(!args.contains(&"--step-output".to_string()), "{args:?}");
        assert!(names(&land["container"]["volumeMounts"]).contains(&"git-write".to_string()));

        // The same corpus has no run to write, and still says so.
        std::fs::write(root.join(MANIFEST), "").unwrap();
        o.sweep = None;
        let Err(e) = resolve(&root, &o) else {
            panic!("a corpus with nothing to run has no workflow")
        };
        assert!(e.to_string().contains("no workflow to write"), "{e}");
    }

    fn names_of(v: &yidam_core::yaml::Value) -> Vec<String> {
        v.as_sequence()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect()
    }

    /// #1235. Every form holds the corpus's mutex, so a run on push and a run on the cron
    /// queue on one lock. Every form something other than a person submits asks `admit`
    /// first, and the one-shot form does not, since a person who submits it has decided.
    #[test]
    fn every_run_holds_the_corpus_mutex_and_an_unattended_one_admits_first() {
        use super::super::on_push::Source;
        for (cron, on_push, admits) in [
            (None, None, false),
            (Some("0 6 * * *"), None, true),
            (None, Some(Source::Github), true),
            (Some("0 6 * * *"), Some(Source::Webhook), true),
        ] {
            let mut s = every_template();
            s.cron = cron.map(str::to_string);
            s.on_push = on_push;
            let doc: yidam_core::yaml::Value = yidam_core::yaml::from_str(&spec(&s)).unwrap();
            let mutexes = doc["synchronization"]["mutexes"].as_sequence().unwrap();
            assert_eq!(mutexes.len(), 1);
            assert_eq!(mutexes[0]["name"].as_str(), Some("yidam-corpus"));
            let first = &doc["templates"][0]["dag"]["tasks"][0];
            assert_eq!(
                first["name"].as_str() == Some("admit"),
                admits,
                "cron {cron:?}, on push {on_push:?}: {first:?}"
            );
        }
        assert_ne!(
            mutex("a"),
            mutex("b"),
            "two corpora would wait on each other"
        );
    }

    /// Every template the generator has: a cron, a gather, a built-in that reads the world and
    /// a capability with its own bounds, so no template sits behind a condition this does not
    /// meet.
    /// [`every_template`]'s spec, with the sweep's lander beside the run's: a document of its
    /// own, and held to everything a run's pods are.
    fn every_pod() -> yidam_core::yaml::Value {
        let s = every_template();
        let parse = |text: &str| -> yidam_core::yaml::Value {
            yidam_core::yaml::from_str(text).expect("the spec parses")
        };
        let (mut doc, mut sweep) = (parse(&spec(&s)), parse(&sweep_spec(&s)));
        let of = |v: &mut yidam_core::yaml::Value| match v.get_mut("templates") {
            Some(yidam_core::yaml::Value::Sequence(t)) => std::mem::take(t),
            _ => panic!("a spec has templates"),
        };
        let mut all = of(&mut doc);
        all.extend(of(&mut sweep).into_iter().skip(1));
        doc["templates"] = yidam_core::yaml::Value::Sequence(all);
        doc
    }

    fn every_template() -> Settings {
        let mut wide = Bounds::builtin();
        wide.memory_limit = "8Gi".into();
        Settings {
            slug: "corpus".into(),
            image: "img".into(),
            remote: "r".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: Some("0 6 * * *".into()),
            on_push: None,
            sweep: None,
            steps: vec![
                "catalog-fetch".into(),
                "a".into(),
                "b".into(),
                "intersect/evidence".into(),
                "intersect/own".into(),
                "intersect/reviewing".into(),
            ],
            gathers: vec!["units".into()],
            // Empty, so the fixture writes one template per call site: a fetching
            // intersection is a second world-reaching `step` template, as `catalog-fetch` is.
            fetching: BTreeSet::new(),
            collations: BTreeMap::from([(
                "intersect/reviewing".into(),
                vec!["harbor".into(), "ridgeline".into()],
            )]),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::from([("b".into(), wide)]),
            cleanup: Cleanup::builtin(),
            push: Push::DeployKey,
        }
    }

    /// The `yidam cluster` subcommand a container template runs: what it *is*, whatever it is
    /// called.
    fn subcommand(t: &yidam_core::yaml::Value) -> Option<&str> {
        t["container"]["command"].as_sequence()?.get(2)?.as_str()
    }

    /// No pod that runs `cluster land` carries a `retryStrategy`, and nothing hands it one.
    ///
    /// The lander retries its own compare-and-swap and refuses when it loses a race it cannot
    /// rebuild over. That refusal is the answer — the next admission runs the step over — and
    /// an Argo retry on top would attempt it again and bury it. Landers are found by the
    /// command they run, so one under another name is still a lander; and the pods that may
    /// repeat are asserted to, so a walk that read nothing cannot pass.
    #[test]
    fn no_land_template_carries_a_retry_strategy() {
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&spec(&every_template())).expect("the spec parses");
        assert!(
            doc.get("templateDefaults").is_none(),
            "templateDefaults would reach the lander too"
        );
        assert!(
            doc.get("retryStrategy").is_none(),
            "a workflow retryStrategy would reach the lander too"
        );
        let mut retried = vec![];
        let mut landers = 0;
        for t in doc["templates"].as_sequence().expect("templates") {
            let Some(cmd) = subcommand(t) else { continue };
            let name = t["name"].as_str().unwrap();
            if cmd == "land" {
                landers += 1;
                assert!(
                    t.get("retryStrategy").is_none(),
                    "{name} runs `cluster land` and carries a retryStrategy"
                );
            } else if let Some(r) = t.get("retryStrategy") {
                assert_eq!(r["limit"].as_u64(), Some(RETRIES.into()), "{name}");
                retried.push(cmd);
            }
        }
        assert_eq!(landers, 1);
        // The overridden step and the fetch are second and third `step` templates, and a
        // collation's seat and collate pods a fourth and a fifth, and they retry too.
        retried.sort();
        assert_eq!(
            retried,
            ["pin", "step", "step", "step", "step", "step", "survey"]
        );
    }

    /// Every pod requests, is limited and has a deadline, and the workflow cleans up after
    /// itself. A namespace with a `ResourceQuota` refuses a pod that requests nothing.
    #[test]
    fn every_pod_is_bounded_and_every_run_is_collected() {
        let doc = every_pod();
        assert_eq!(doc["podGC"]["strategy"].as_str(), Some("OnPodSuccess"));
        assert_eq!(
            doc["ttlStrategy"]["secondsAfterSuccess"].as_u64(),
            Some(86_400)
        );
        assert_eq!(
            doc["ttlStrategy"]["secondsAfterFailure"].as_u64(),
            Some(604_800)
        );
        let mut bounded = 0;
        for t in doc["templates"].as_sequence().expect("templates") {
            if t.get("dag").is_some() {
                continue;
            }
            let name = t["name"].as_str().unwrap();
            let r = &t["container"]["resources"];
            for side in ["requests", "limits"] {
                for key in ["cpu", "memory"] {
                    assert!(
                        r[side][key].as_str().is_some(),
                        "{name} has no {side}.{key}"
                    );
                }
            }
            assert_eq!(t["activeDeadlineSeconds"].as_u64(), Some(3600), "{name}");
            bounded += 1;
        }
        let call_sites = include_str!("workflow.rs")
            .matches(concat!("y.push_str(&", "template("))
            .count();
        assert_eq!(
            bounded, call_sites,
            "a template this fixture does not write"
        );
    }

    /// A capability's bounds reach its own step's template and no other, and its task runs
    /// from it. Two steps, only the second overridden, so a template chosen by position or
    /// shared by all would both be wrong here.
    #[test]
    fn a_capability_bounds_reach_only_its_own_step() {
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&spec(&every_template())).expect("the spec parses");
        let templates = doc["templates"].as_sequence().unwrap();
        let memory = |name: &str| {
            templates
                .iter()
                .find(|t| t["name"] == name)
                .unwrap_or_else(|| panic!("no template {name}"))["container"]["resources"]["limits"]
                ["memory"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(memory("step-b"), "8Gi");
        for other in ["step", "step-catalog-fetch", "pin", "land"] {
            assert_eq!(memory(other), "2Gi", "{other}");
        }
        assert!(templates.iter().all(|t| t["name"] != "step-a"));
        let tasks = templates[0]["dag"]["tasks"].as_sequence().unwrap();
        let uses = |task: &str| {
            tasks.iter().find(|t| t["name"] == task).unwrap()["template"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(uses("step-a"), "step");
        assert_eq!(uses("step-b"), "step-b");
    }

    /// A capability's key replaces the corpus's, and every key it leaves unset is the
    /// corpus's, not the compiled-in one.
    #[test]
    fn bounds_layer_key_by_key() {
        let corpus = Bounds::builtin().over(&ClusterPodConfig {
            cpu_request: Some("1".into()),
            ..Default::default()
        });
        let cap = corpus.over(&ClusterPodConfig {
            memory_limit: Some("8Gi".into()),
            deadline_seconds: Some(600),
            ..Default::default()
        });
        assert_eq!(cap.cpu_request, "1");
        assert_eq!(cap.memory_limit, "8Gi");
        assert_eq!(cap.deadline_seconds, 600);
        assert_eq!(cap.memory_request, Bounds::builtin().memory_request);
        assert_eq!(corpus.deadline_seconds, 3600);
    }

    /// The container templates `spec` writes, by name.
    fn containers(doc: &yidam_core::yaml::Value) -> Vec<&yidam_core::yaml::Value> {
        doc["templates"]
            .as_sequence()
            .expect("templates")
            .iter()
            .filter(|t| t.get("dag").is_none())
            .collect()
    }

    /// The policies for [`every_template`]'s corpus, parsed, with the remote declared so every
    /// kind's rules are written in full.
    fn every_policy() -> Vec<yidam_core::yaml::Value> {
        let s = super::super::egress::Settings::new(
            "corpus".into(),
            None,
            "file:///vault",
            crate::config::ClusterEgressConfig {
                executor: vec!["192.0.2.1/32".into()],
                remote: vec!["198.51.100.0/24".into()],
                vault: vec![],
                sts: vec![],
            },
        )
        .unwrap();
        parsed(&super::super::egress::policies(&s))
    }

    fn parsed(text: &str) -> Vec<yidam_core::yaml::Value> {
        yidam_core::yaml::documents(text)
            .map(|d| d.expect("a policy parses"))
            .collect()
    }

    /// [`every_policy`] as Cilium writes it (#1255).
    fn every_cilium_policy() -> Vec<yidam_core::yaml::Value> {
        use super::super::egress::{Named, Place, Settings};
        let named = Named {
            remote: vec![Place::Name("git.example.com".into())],
            ..Named::default()
        };
        let s = Settings::cilium("corpus".into(), None, vec!["198.51.100.0/24".into()], named);
        parsed(&super::super::egress::policies(&s.unwrap()))
    }

    /// #1232: every pod's labels select the corpus-wide policy and exactly one kind's, and every
    /// kind's policy selects some pod.
    ///
    /// The templates are the generator's, every one it has, and counted against its call sites,
    /// so a template added later is held to this without joining a list. A template with no
    /// kind label, or one no policy names, would reach only DNS and the API server, and fail on
    /// a cluster in a way no test here would show.
    #[test]
    fn every_template_is_selected_by_exactly_one_kind_policy() {
        let doc = every_pod();
        for (policies, field) in [
            (every_policy(), "podSelector"),
            (every_cilium_policy(), "endpointSelector"),
        ] {
            selected_by_exactly_one(&doc, &policies, field);
        }
    }

    fn selected_by_exactly_one(
        doc: &yidam_core::yaml::Value,
        policies: &[yidam_core::yaml::Value],
        field: &str,
    ) {
        let selector = |p: &yidam_core::yaml::Value| -> Vec<(String, String)> {
            p["spec"][field]["matchLabels"]
                .as_mapping()
                .expect("matchLabels")
                .iter()
                .map(|(k, v)| (k.as_str().unwrap().into(), v.as_str().unwrap().into()))
                .collect()
        };
        let mut selected = vec![0usize; policies.len()];
        let templates = containers(doc);
        for t in &templates {
            let name = t["name"].as_str().unwrap();
            let labels = t["metadata"]["labels"].as_mapping().expect("labels");
            let has = |(k, v): &(String, String)| labels.get(k.as_str()) == Some(&v.clone().into());
            let mut kinds = vec![];
            let mut corpus = false;
            for (i, p) in policies.iter().enumerate() {
                let sel = selector(p);
                if !sel.iter().all(has) {
                    continue;
                }
                selected[i] += 1;
                match sel.iter().any(|(k, _)| k == EGRESS_LABEL) {
                    true => kinds.push(p["metadata"]["name"].as_str().unwrap()),
                    false => corpus = true,
                }
            }
            assert!(corpus, "{name} is not selected by the corpus-wide policy");
            assert_eq!(kinds.len(), 1, "{name} is selected by {kinds:?}");
        }
        for (p, n) in policies.iter().zip(&selected) {
            assert!(
                *n > 0,
                "{field}: {:?} selects no pod",
                p["metadata"]["name"]
            );
        }
        assert_eq!(policies.len(), 1 + Egress::ALL.len());
        let call_sites = include_str!("workflow.rs")
            .matches(concat!("y.push_str(&", "template("))
            .count();
        assert_eq!(
            templates.len(),
            call_sites,
            "a template this fixture does not write"
        );
    }

    /// The property that matters (#1232): no pod a calculator runs in reaches past the vault.
    /// Every step task is followed to its template, and only a built-in that reads the world is
    /// let out. Landers and the pods holding a read key are found by their command.
    #[test]
    fn a_calculator_pod_reaches_the_vault_alone() {
        let doc: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&spec(&every_template())).expect("the spec parses");
        let kind = |template: &str| {
            containers(&doc)
                .into_iter()
                .find(|t| t["name"] == template)
                .unwrap_or_else(|| panic!("no template {template}"))["metadata"]["labels"]
                [EGRESS_LABEL]
                .as_str()
                .unwrap()
                .to_string()
        };
        let tasks = doc["templates"][0]["dag"]["tasks"].as_sequence().unwrap();
        // A collation's seat pods name its step too, so a step is counted once by name.
        let mut steps = BTreeSet::new();
        for t in tasks {
            let Some(step) = t["arguments"]["parameters"]
                .as_sequence()
                .and_then(|p| p.iter().find(|p| p["name"] == "step"))
                .and_then(|p| p["value"].as_str())
            else {
                continue;
            };
            steps.insert(step.to_string());
            let want = match every_template().reaches_the_world(step) {
                true => Egress::Internet,
                false => Egress::Vault,
            };
            assert_eq!(
                kind(t["template"].as_str().unwrap()),
                want.label(),
                "step {step}"
            );
        }
        assert_eq!(steps.len(), every_template().steps.len());
        assert!(super::super::builtin::BUILTINS
            .iter()
            .any(|b| b.op.reaches_the_world()));
        for t in containers(&doc) {
            let want = match subcommand(t).unwrap() {
                "admit" | "pin" | "land" => Egress::Remote,
                "survey" | "gather" => Egress::Vault,
                "ask" => Egress::Internet,
                "step" => continue,
                other => panic!("{other} has no expected kind here"),
            };
            assert_eq!(
                t["metadata"]["labels"][EGRESS_LABEL].as_str(),
                Some(want.label()),
                "{:?}",
                t["name"]
            );
        }
    }

    /// What each kind's policy lets out, with the remote declared: the remote pods reach it, the
    /// internet pods reach everywhere but it in both families, and the vault pods, over a
    /// `file://` vault, reach nothing past DNS and the API server.
    #[test]
    fn each_kind_reaches_what_the_table_says() {
        let policies = every_policy();
        let by = |n: &str| {
            policies
                .iter()
                .find(|p| p["metadata"]["name"] == n)
                .unwrap_or_else(|| panic!("no policy {n}"))["spec"]
                .clone()
        };
        let corpus = by("yidam-corpus-egress");
        let rules = corpus["egress"].as_sequence().unwrap();
        assert_eq!(rules[0]["ports"][0]["port"].as_u64(), Some(53));
        assert!(rules[0].get("to").is_none(), "DNS is wherever it is served");
        assert_eq!(
            rules[1]["to"][0]["ipBlock"]["cidr"].as_str(),
            Some("192.0.2.1/32")
        );
        assert_eq!(rules.len(), 2);

        let git = by("yidam-corpus-egress-remote");
        assert_eq!(
            yidam_core::yaml::to_string(&git["egress"]).unwrap(),
            "- to:\n  - ipBlock:\n      cidr: 198.51.100.0/24\n"
        );
        assert_eq!(
            by("yidam-corpus-egress-vault")["egress"]
                .as_sequence()
                .map(Vec::len),
            Some(0)
        );
        let internet = &by("yidam-corpus-egress-internet")["egress"][0]["to"];
        assert_eq!(internet[0]["ipBlock"]["cidr"].as_str(), Some("0.0.0.0/0"));
        assert_eq!(
            internet[0]["ipBlock"]["except"][0].as_str(),
            Some("198.51.100.0/24")
        );
        assert_eq!(internet[1]["ipBlock"]["cidr"].as_str(), Some("::/0"));
        assert!(
            internet[1]["ipBlock"].get("except").is_none(),
            "a v4 range excepted from v6"
        );
        for p in &policies {
            assert_eq!(p["spec"]["policyTypes"][0].as_str(), Some("Egress"));
        }
    }

    /// A corpus with no gather gets none of the gather templates, so its workflow is unchanged.
    #[test]
    fn no_gather_writes_no_gather_template() {
        let s = Settings {
            slug: "corpus".into(),
            image: "img".into(),
            remote: "r".into(),
            branch: "main".into(),
            vault_name: "default".into(),
            vault_url: "file:///vault".into(),
            vault_region: None,
            vault_endpoint: None,
            vault_path_style: false,
            namespace: None,
            cron: None,
            on_push: None,
            sweep: None,
            steps: vec!["a".into()],
            gathers: vec![],
            fetching: BTreeSet::new(),
            collations: BTreeMap::new(),
            skipped: vec![],
            names: Names::derived("corpus"),
            pod: Bounds::builtin(),
            step_pods: BTreeMap::new(),
            cleanup: Cleanup::builtin(),
            push: Push::DeployKey,
        };
        let text = spec(&s);
        for t in ["survey", "ask", "gather"] {
            assert!(!text.contains(&format!("- name: {t}\n")), "{t} written");
        }
    }
}
