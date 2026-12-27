//! `cluster network-policy`: what each of a corpus's pods may reach, as NetworkPolicy (#1232).
//!
//! RFC-0026 §7 holds the invariant by mount: only `land` mounts the write key. That holds
//! until a key reaches another pod some other way, such as a webhook that projects the wrong
//! secret, or an overlay that adds the wrong volume. Then nothing but the network stops that
//! pod from pushing. So every template carries a label naming its [`Egress`] kind, and this
//! writes one policy per kind, over a corpus-wide policy that denies everything else.
//!
//! # Addresses, not hosts
//!
//! A NetworkPolicy matches an address. The remote, an `s3://` vault and the API server are
//! hostnames, so a corpus declares each as CIDRs in `[cluster.egress]`. The property that
//! matters does not depend on the remote's: a `step` pod runs a calculator, which is arbitrary
//! code, and it reaches DNS, the API server and the vault, whether the remote is declared or
//! not. Declaring the remote narrows the remote pods to it and takes it out of the internet pods'
//! reach. Both of those run only this binary's own code.
//!
//! # Hosts, on Cilium
//!
//! CIDRs rot: a forge's ranges and S3's both change, and a stale list fails closed. Cilium
//! matches names, so `--flavour cilium` writes `CiliumNetworkPolicy` instead (#1255). The
//! remote's host is read off `[cluster] remote`, the vault's off `[vault.<name>]`, and the API
//! server is an entity Cilium already knows. One table, [`rules`], says what each kind reaches,
//! and each [`Flavour`] renders it, so a kind added later reaches both.
//!
//! One thing still takes a CIDR. Cilium has no "every name but this one": `toFQDNs` cannot
//! exclude, and a deny rule takes no names. So the internet pods' rule is still the address
//! space with `[cluster.egress] remote` excepted, as in the plain form.
//!
//! # Separate from the workflow
//!
//! A one-shot `Workflow` is submitted with `kubectl create -f`, once per run. Policies in the
//! same file would fail the second run with `AlreadyExists`. They are the corpus's standing
//! objects, applied with its overlay, like its secrets.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Result};

use crate::config::{parse_cidr, ClusterEgressConfig};
use crate::paths::{require_yidam_repo, resolve_root_without_flag};

/// The label every pod of a corpus carries, whatever its kind. The corpus-wide policy selects
/// on it alone, so a pod whose kind label is missing or misspelt still reaches nothing.
pub(super) const CORPUS_LABEL: &str = "yidam.dev/corpus";
/// The label naming a pod's [`Egress`] kind, which selects the one policy that widens it.
pub(super) const EGRESS_LABEL: &str = "yidam.dev/egress";

/// What a pod needs to reach, beyond DNS and the API server every pod reaches.
///
/// The table in `docs/cluster-runs.md`, as a type. A template names its kind, and the kind is
/// its whole network: nothing in a template adds a destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Egress {
    /// `admit`, `pin` and `land`: the git remote, and the vault.
    Remote,
    /// `step`, `survey` and `gather`: the vault only. A calculator runs here.
    Vault,
    /// `catalog-fetch` and `ask`: the vault, and the internet but the remote. A source, or a
    /// peer's lock url, can be anywhere.
    Internet,
}

impl Egress {
    pub(super) const ALL: &[Self] = &[Self::Remote, Self::Vault, Self::Internet];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Remote => "remote",
            Self::Vault => "vault",
            Self::Internet => "internet",
        }
    }
}

/// Which policy API the output is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum Flavour {
    /// `networking.k8s.io/v1` NetworkPolicy, which any enforcing CNI reads. Places are CIDRs.
    #[default]
    Plain,
    /// `cilium.io/v2` CiliumNetworkPolicy. The remote and the vault are named by host.
    Cilium,
}

/// One place a Cilium rule names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// One hostname, exactly.
    Name(String),
    /// A hostname pattern, where `*` stands for one or more characters of a label.
    Pattern(String),
    /// An address, as a CIDR, for an endpoint that is configured as an address and so is never
    /// looked up.
    Address(String),
}

/// What the Cilium flavour names by host, where the plain one takes CIDRs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Named {
    /// The remote's host, and the forge's API host when the lander pushes as a GitHub App.
    pub remote: Vec<Place>,
    /// The vault's host. Empty for a `file://` vault.
    pub vault: Vec<Place>,
    /// STS, for a vault on AWS. Empty otherwise.
    pub sts: Vec<Place>,
}

/// Flags that override `[cluster.egress]`, `[cluster] remote` and `[vault.<name>] url`. A list
/// given on the command line replaces the configured one rather than adding to it.
pub(super) struct Overrides {
    pub flavour: Flavour,
    /// The remote's url, which only the Cilium flavour reads.
    pub remote_url: Option<String>,
    pub vault_url: Option<String>,
    pub executor: Vec<String>,
    pub remote: Vec<String>,
    pub vault: Vec<String>,
    pub sts: Vec<String>,
}

pub(super) fn run(o: &Overrides) -> Result<()> {
    let root = resolve_root_without_flag()?;
    require_yidam_repo(&root)?;
    print!("{}", generate(&root, o)?);
    Ok(())
}

/// What the policies are written from, every key resolved and checked.
pub(super) struct Settings {
    pub slug: String,
    pub namespace: Option<String>,
    /// `None` for a `file://` vault, which is a volume and no address.
    pub vault: Option<Vec<String>>,
    pub executor: Vec<String>,
    pub remote: Vec<String>,
    /// STS, beside the vault, for pods that assume a role. Empty unless the vault is `s3://`.
    pub sts: Vec<String>,
    /// `Some` for the Cilium flavour, which reads these and, of the lists above, `remote` alone.
    pub named: Option<Named>,
}

fn resolve(root: &Path, o: &Overrides) -> Result<Settings> {
    let config = crate::config::Config::at(root);
    let cfg = config.strict()?;
    let pick = |flag: &[String], set: &[String]| match flag.is_empty() {
        true => set.to_vec(),
        false => flag.to_vec(),
    };
    let e = &cfg.cluster.egress;
    let egress = ClusterEgressConfig {
        executor: pick(&o.executor, &e.executor),
        remote: pick(&o.remote, &e.remote),
        vault: pick(&o.vault, &e.vault),
        sts: pick(&o.sts, &e.sts),
    };
    egress.check()?;
    let vault_name = &cfg.cluster.vault;
    let declared = cfg.vault.get(vault_name);
    let vault_url = o
        .vault_url
        .clone()
        .or_else(|| declared.map(|v| v.url.clone()))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "no vault url: pass `--vault-url` or set `[vault.{vault_name}] url` in \
                 .yidam/config.toml. A file:// vault reaches no network and an s3:// one does, \
                 so the policies differ"
            )
        })?;
    let vault_url = super::mountable_vault_url(vault_url)?;
    let slug = super::workflow::slug(root);
    let namespace = cfg.cluster.namespace.clone();
    match o.flavour {
        Flavour::Plain => {
            if o.remote_url.is_some() {
                bail!(
                    "`--remote` names the remote's host, which only `--flavour cilium` can \
                     match. A NetworkPolicy matches addresses: pass `--remote-cidr`"
                );
            }
            Settings::new(slug, namespace, &vault_url, egress)
        }
        Flavour::Cilium => {
            for (flag, list) in [
                ("--executor", &o.executor),
                ("--vault-cidr", &o.vault),
                ("--sts-cidr", &o.sts),
            ] {
                if !list.is_empty() {
                    bail!(
                        "`{flag}` is a CIDR for a place `--flavour cilium` names without one: \
                         the API server as an entity, the vault and STS by host. Drop the flag"
                    );
                }
            }
            let remote = o
                .remote_url
                .clone()
                .or(cfg.cluster.remote.clone())
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "no remote: pass `--remote` or set `[cluster] remote` in \
                         .yidam/config.toml. `--flavour cilium` lets the remote pods reach its \
                         host by name"
                    )
                })?;
            let api = match cfg.cluster.git_auth {
                crate::config::GitAuth::DeployKey => None,
                crate::config::GitAuth::GithubApp => Some(
                    cfg.cluster
                        .github_app
                        .as_ref()
                        .and_then(|a| a.api_url.as_deref())
                        .unwrap_or(super::github_app::DEFAULT_API),
                ),
            };
            let vault = crate::vault::VaultConfig {
                url: vault_url,
                ..declared.cloned().unwrap_or_else(blank_vault)
            };
            let named = Named::of(&remote, api, &vault)?;
            Settings::cilium(slug, namespace, egress.remote, named)
        }
    }
}

/// A vault of which only the url is known, as when `--vault-url` names one the config does not.
fn blank_vault() -> crate::vault::VaultConfig {
    crate::vault::VaultConfig {
        url: String::new(),
        audience: None,
        holds: None,
        region: None,
        endpoint: None,
        path_style: None,
    }
}

/// A host as a place: a name, or an address where the host is one.
fn place(host: &str) -> Place {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<std::net::IpAddr>() {
        Ok(ip) if ip.is_ipv4() => Place::Address(format!("{ip}/32")),
        Ok(ip) => Place::Address(format!("{ip}/128")),
        // DNS names are case-insensitive, and Cilium matches the lower-case form.
        Err(_) => Place::Name(bare.to_ascii_lowercase()),
    }
}

/// An authority's host, without its port.
fn host_of(authority: &str) -> &str {
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    match authority.strip_prefix('[') {
        // `[::1]:9000`
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => authority.split(':').next().unwrap_or(authority),
    }
}

impl Named {
    /// The hosts a corpus's pods call: the `remote`'s, the forge `api`'s when the lander pushes
    /// as a GitHub App, and the `vault`'s.
    pub(super) fn of(
        remote: &str,
        api: Option<&str>,
        vault: &crate::vault::VaultConfig,
    ) -> Result<Self> {
        let (authority, _) = super::github_app::split_remote(remote).map_err(|why| {
            anyhow::anyhow!(
                "`--flavour cilium` lets the remote pods reach the remote's host by name, and \
                 the remote `{remote}` {why}"
            )
        })?;
        let mut named = Self {
            remote: vec![place(host_of(&authority))],
            ..Self::default()
        };
        if let Some(api) = api {
            let authority = api
                .split_once("://")
                .map_or(api, |(_, rest)| rest)
                .split('/')
                .next()
                .unwrap_or_default();
            let api = place(host_of(authority));
            if !named.remote.contains(&api) {
                named.remote.push(api);
            }
        }
        let url = vault.url.trim();
        if url.starts_with("file://") {
            return Ok(named);
        }
        let bucket = url
            .strip_prefix("s3://")
            .map(|rest| rest.trim_matches('/').split('/').next().unwrap_or_default())
            .filter(|b| !b.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "vault url {url:?} is neither `file://` nor `s3://bucket/prefix`, so there \
                     is no host to let the pods reach"
                )
            })?;
        let (_, authority) = vault.s3_place().authority(bucket)?;
        named.vault.push(place(host_of(&authority)));
        // An absent endpoint means AWS, where a pod under a web identity asks STS for the
        // vault's credentials first (#1234). Which regional endpoint it asks is the pod's
        // `AWS_REGION`, which nothing here can read, so every region's is named.
        if vault.endpoint.is_none() {
            named.sts = vec![
                Place::Name("sts.amazonaws.com".into()),
                Place::Pattern("sts.*.amazonaws.com".into()),
            ];
        }
        Ok(named)
    }
}

impl Settings {
    /// The settings for a corpus named `slug` whose vault is at `vault_url`, or why its policies
    /// would stop a pod doing its work.
    pub(super) fn new(
        slug: String,
        namespace: Option<String>,
        vault_url: &str,
        e: ClusterEgressConfig,
    ) -> Result<Self> {
        if e.executor.is_empty() {
            bail!(
                "[cluster.egress] executor is empty. Argo's executor sidecar reports each pod's \
                 output through the Kubernetes API from inside the pod, so a policy without it \
                 fails every task. Set it to the API server's endpoint addresses, as \
                 `kubectl get endpoints kubernetes -n default` lists them, each as a /32, or \
                 pass `--executor`"
            );
        }
        whole_space(&e.remote)?;
        let file = vault_url.trim().starts_with("file://");
        if file && !e.sts.is_empty() {
            bail!(
                "[cluster.egress] sts is set, and the vault is {vault_url}, a volume that needs \
                 no credentials. Remove it, so no pod is let reach an address nothing uses"
            );
        }
        let vault = match file {
            true if !e.vault.is_empty() => bail!(
                "[cluster.egress] vault is set, and the vault is {vault_url}, a volume that \
                 reaches no network. Remove it, so no pod is let reach an address nothing uses"
            ),
            true => None,
            false if e.vault.is_empty() => bail!(
                "[cluster.egress] vault is empty, and the vault is {vault_url}, which every pod \
                 reaches over the network. Set it to the CIDRs its endpoint resolves into, or \
                 pass `--vault-cidr`. On AWS, an S3 interface endpoint gives the bucket private \
                 addresses in your own subnets, and those subnets are the CIDRs. Without one, \
                 the region's S3 prefixes are in ip-ranges.json, under service \"S3\". A gateway \
                 endpoint has no addresses of its own, so it does not help here. A policy that \
                 let every pod reach port 443 anywhere would let a step pod reach the remote"
            ),
            false => Some(e.vault),
        };
        Ok(Self {
            slug,
            namespace,
            vault,
            executor: e.executor,
            remote: e.remote,
            sts: e.sts,
            named: None,
        })
    }

    /// The settings for the Cilium flavour: `named` for the places it matches by host, and
    /// `remote`, the remote's CIDRs, which the internet pods' rule still excepts.
    pub(super) fn cilium(
        slug: String,
        namespace: Option<String>,
        remote: Vec<String>,
        named: Named,
    ) -> Result<Self> {
        whole_space(&remote)?;
        Ok(Self {
            slug,
            namespace,
            vault: None,
            executor: vec![],
            remote,
            sts: vec![],
            named: Some(named),
        })
    }

    /// The corpus-wide policy's name, and each kind's after it.
    pub(super) fn name(&self, kind: Option<Egress>) -> String {
        match kind {
            None => format!("yidam-{}-egress", self.slug),
            Some(k) => format!("yidam-{}-egress-{}", self.slug, k.label()),
        }
    }
}

/// A remote declared as everywhere would be excepted from everywhere.
fn whole_space(remote: &[String]) -> Result<()> {
    if let Some(whole) = remote
        .iter()
        .find(|c| parse_cidr(c).is_ok_and(|(_, l)| l == 0))
    {
        bail!(
            "[cluster.egress] remote holds {whole:?}, the whole address space, which would \
             leave the internet pods nothing. Leave `remote` unset to mean \"not declared\""
        );
    }
    Ok(())
}

pub(super) fn generate(root: &Path, o: &Overrides) -> Result<String> {
    Ok(policies(&resolve(root, o)?))
}

/// Every policy for one corpus, as YAML documents.
/// One thing a policy lets its pods reach. What a rule looks like is its [`Flavour`]'s business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    Dns,
    /// The API server, which Argo's executor sidecar reports through.
    ApiServer,
    Remote,
    /// Anywhere but the remote.
    World,
    Vault,
    /// STS, where a pod exchanges its web identity token for the vault's credentials.
    Sts,
}

/// What a policy allows: the corpus-wide one for `None`, else one kind's. This is the table,
/// and both flavours render it.
pub(super) fn rules(s: &Settings, kind: Option<Egress>) -> Vec<Rule> {
    let mut rules = match kind {
        None => return vec![Rule::Dns, Rule::ApiServer],
        Some(Egress::Remote) => vec![Rule::Remote],
        Some(Egress::Vault) => vec![],
        Some(Egress::Internet) => vec![Rule::World],
    };
    let (vault, sts) = match &s.named {
        Some(n) => (!n.vault.is_empty(), !n.sts.is_empty()),
        None => (s.vault.is_some(), !s.sts.is_empty()),
    };
    if vault {
        rules.push(Rule::Vault);
        if sts {
            rules.push(Rule::Sts);
        }
    }
    rules
}

pub(super) fn policies(s: &Settings) -> String {
    let mut y = String::new();
    y.push_str(
        "# Generated by `yidam cluster network-policy`. Regenerate rather than edit.\n\
         #\n\
         # What each of this corpus's pods may reach (#1232). The workflow labels every pod\n\
         # with its corpus and its kind. The first policy selects the corpus alone: DNS and the\n\
         # API server, which Argo's executor sidecar reports through, and nothing else. Each\n\
         # policy after it selects one kind and adds what that kind needs. Policies add up, so\n\
         # a pod reaches what the first allows and what its own kind's allows.\n\
         #\n\
         # Only the lander mounts the write key, and that mount is the invariant. These keep a\n\
         # key that reached another pod by some other route from pushing anywhere: a step pod,\n\
         # where a calculator runs, reaches the vault and nothing else.\n\
         #\n",
    );
    y.push_str(match s.named {
        None => "# A CNI that enforces NetworkPolicy is required. kind's default one does not.\n",
        Some(_) => {
            "# These are CiliumNetworkPolicy, so Cilium is required. The remote, the vault and\n\
             # STS are named by host, and Cilium learns their addresses from the pods' own DNS\n\
             # lookups. A name cannot be excepted, so the internet pods' rule is still CIDRs.\n"
        }
    });
    for kind in std::iter::once(None).chain(Egress::ALL.iter().copied().map(Some)) {
        if kind.is_some() {
            y.push_str("---\n");
        }
        document(&mut y, s, kind);
        let mut body = String::new();
        for rule in rules(s, kind) {
            match &s.named {
                None => plain(&mut body, s, rule),
                Some(named) => cilium(&mut body, s, named, rule),
            }
        }
        match (body.is_empty(), s.named.is_some()) {
            (false, _) => {
                y.push_str("  egress:\n");
                y.push_str(&body);
            }
            (true, false) => y.push_str(
                "  # Nothing past what every pod reaches: the vault is a volume.\n  egress: []\n",
            ),
            // An empty list would read as "no egress section", which fences nothing. One empty
            // rule is Cilium's form for a section that is there and allows nothing.
            (true, true) => y.push_str(
                "  # Nothing past what every pod reaches: the vault is a volume.\n  egress:\n    \
                 - {}\n",
            ),
        }
    }
    y
}

/// The remote's CIDRs of one address family, which the internet pods' rule excepts.
fn excepted(s: &Settings, v4: bool) -> Vec<&String> {
    s.remote
        .iter()
        .filter(|c| parse_cidr(c).is_ok_and(|(a, _)| a.is_ipv4() == v4))
        .collect()
}

/// What the internet pods' rule says of itself.
fn world_comment(s: &Settings) -> &'static str {
    match s.remote.is_empty() {
        true => {
            "    # Anywhere. [cluster.egress] remote is not declared, so the remote is not\n    \
             # excepted, and this pod could reach it with a key.\n"
        }
        false => "    # Anywhere but the remote.\n",
    }
}

/// One rule as `networking.k8s.io/v1` writes it.
fn plain(y: &mut String, s: &Settings, rule: Rule) {
    match rule {
        Rule::Dns => y.push_str(
            "    # DNS, wherever the cluster serves it from.\n    \
             - ports:\n        - protocol: UDP\n          port: 53\n        \
             - protocol: TCP\n          port: 53\n",
        ),
        Rule::ApiServer => {
            y.push_str(
                "    # The API server, for the executor sidecar. [cluster.egress] executor.\n",
            );
            to(y, &s.executor);
        }
        Rule::Remote if s.remote.is_empty() => y.push_str(
            "    # The remote, which [cluster.egress] remote does not place, so anywhere.\n    \
             - {}\n",
        ),
        Rule::Remote => {
            y.push_str("    # The remote. [cluster.egress] remote.\n");
            to(y, &s.remote);
        }
        Rule::World => {
            y.push_str(world_comment(s));
            y.push_str("    - to:\n");
            for (all, v4) in [("0.0.0.0/0", true), ("::/0", false)] {
                let _ = writeln!(y, "        - ipBlock:\n            cidr: {}", quote(all));
                let except = excepted(s, v4);
                if !except.is_empty() {
                    y.push_str("            except:\n");
                    for c in except {
                        let _ = writeln!(y, "              - {}", quote(c));
                    }
                }
            }
        }
        Rule::Vault => {
            y.push_str("    # The vault. [cluster.egress] vault.\n");
            to(y, s.vault.as_deref().unwrap_or_default());
        }
        Rule::Sts => {
            y.push_str(
                "    # STS, where a pod exchanges its web identity token for the vault's \
                 credentials.\n    # [cluster.egress] sts.\n",
            );
            to(y, &s.sts);
        }
    }
}

/// One rule as `cilium.io/v2` writes it.
fn cilium(y: &mut String, s: &Settings, named: &Named, rule: Rule) {
    match rule {
        Rule::Dns => y.push_str(
            "    # DNS, from the cluster's resolver. The `dns` rule passes each lookup through\n    \
             # Cilium's proxy, which is where it learns the addresses behind the names below.\n    \
             - toEndpoints:\n        \
             - matchLabels:\n            \
             \"k8s:io.kubernetes.pod.namespace\": \"kube-system\"\n            \
             \"k8s:k8s-app\": \"kube-dns\"\n      \
             toPorts:\n        \
             - ports:\n            \
             - port: \"53\"\n              protocol: ANY\n          \
             rules:\n            dns:\n              - matchPattern: \"*\"\n",
        ),
        Rule::ApiServer => y.push_str(
            "    # The API server, for the executor sidecar, as the entity Cilium knows it by.\n    \
             - toEntities:\n        - kube-apiserver\n",
        ),
        Rule::Remote => {
            y.push_str("    # The remote, by host. [cluster] remote.\n");
            places(y, &named.remote);
        }
        Rule::World => {
            y.push_str(world_comment(s));
            y.push_str("    - toCIDRSet:\n");
            for (all, v4) in [("0.0.0.0/0", true), ("::/0", false)] {
                let _ = writeln!(y, "        - cidr: {}", quote(all));
                let except = excepted(s, v4);
                if !except.is_empty() {
                    y.push_str("          except:\n");
                    for c in except {
                        let _ = writeln!(y, "            - {}", quote(c));
                    }
                }
            }
        }
        Rule::Vault => {
            y.push_str("    # The vault, by host. [vault.<name>] url, region and endpoint.\n");
            places(y, &named.vault);
        }
        Rule::Sts => {
            y.push_str(
                "    # STS, where a pod exchanges its web identity token for the vault's \
                 credentials.\n    # The global endpoint and every region's.\n",
            );
            places(y, &named.sts);
        }
    }
}

/// The rules reaching `places`, on any port. Cilium takes one kind of destination per rule, so
/// names and addresses are a rule each.
fn places(y: &mut String, places: &[Place]) {
    let mut names = String::new();
    let mut addresses = String::new();
    for p in places {
        let _ = match p {
            Place::Name(n) => writeln!(names, "        - matchName: {}", quote(n)),
            Place::Pattern(n) => writeln!(names, "        - matchPattern: {}", quote(n)),
            Place::Address(c) => writeln!(addresses, "        - {}", quote(c)),
        };
    }
    if !names.is_empty() {
        y.push_str("    - toFQDNs:\n");
        y.push_str(&names);
    }
    if !addresses.is_empty() {
        y.push_str("    - toCIDR:\n");
        y.push_str(&addresses);
    }
}

/// One policy's header and selector: the corpus's, or one kind's within it.
fn document(y: &mut String, s: &Settings, kind: Option<Egress>) {
    y.push_str(match s.named {
        None => "apiVersion: networking.k8s.io/v1\nkind: NetworkPolicy\nmetadata:\n",
        Some(_) => "apiVersion: cilium.io/v2\nkind: CiliumNetworkPolicy\nmetadata:\n",
    });
    let _ = writeln!(y, "  name: {}", s.name(kind));
    if let Some(ns) = &s.namespace {
        let _ = writeln!(y, "  namespace: {}", quote(ns));
    }
    let _ = writeln!(y, "  labels:\n    {CORPUS_LABEL}: {}", quote(&s.slug));
    y.push_str("spec:\n");
    match kind {
        None => y.push_str("  # Every pod of this corpus.\n"),
        Some(k) => {
            let _ = writeln!(y, "  # This corpus's {} pods.", k.label());
        }
    }
    let selector = match s.named {
        None => "podSelector",
        Some(_) => "endpointSelector",
    };
    let _ = writeln!(
        y,
        "  {selector}:\n    matchLabels:\n      {CORPUS_LABEL}: {}",
        quote(&s.slug)
    );
    if let Some(k) = kind {
        let _ = writeln!(y, "      {EGRESS_LABEL}: {}", quote(k.label()));
    }
    if s.named.is_none() {
        y.push_str("  policyTypes: [\"Egress\"]\n");
    }
}

/// One egress rule reaching every CIDR in `cidrs`, on any port.
fn to(y: &mut String, cidrs: &[String]) {
    y.push_str("    - to:\n");
    for c in cidrs {
        let _ = writeln!(y, "        - ipBlock:\n            cidr: {}", quote(c));
    }
}

fn quote(s: &str) -> String {
    super::workflow::quote(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::VaultConfig;

    fn egress(executor: &[&str], remote: &[&str], vault: &[&str]) -> ClusterEgressConfig {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        ClusterEgressConfig {
            executor: v(executor),
            remote: v(remote),
            vault: v(vault),
            sts: vec![],
        }
    }

    fn refusal(vault_url: &str, e: ClusterEgressConfig) -> String {
        match Settings::new("c".into(), None, vault_url, e) {
            Ok(_) => panic!("{vault_url} was not refused"),
            Err(e) => e.to_string(),
        }
    }

    /// Each refusal is a policy that would stop a pod doing its work, or let one reach what
    /// nothing in it uses. None of them is a warning, because the cluster would not warn.
    #[test]
    fn a_policy_that_would_break_a_pod_is_refused() {
        let err = refusal("file:///v", egress(&[], &[], &[]));
        assert!(
            err.contains("executor") && err.contains("endpoints"),
            "{err}"
        );

        let err = refusal("s3://bucket/p", egress(&["192.0.2.1/32"], &[], &[]));
        assert!(
            err.contains("interface endpoint") && err.contains("ip-ranges.json"),
            "{err}"
        );

        let err = refusal("file:///v", egress(&["192.0.2.1/32"], &[], &["10.0.0.0/8"]));
        assert!(err.contains("reaches no network"), "{err}");

        let err = refusal("file:///v", egress(&["192.0.2.1/32"], &["0.0.0.0/0"], &[]));
        assert!(err.contains("whole address space"), "{err}");

        let mut e = egress(&["192.0.2.1/32"], &[], &[]);
        e.sts = vec!["10.30.0.0/24".into()];
        let err = refusal("file:///v", e);
        assert!(
            err.contains("sts is set") && err.contains("no credentials"),
            "{err}"
        );
    }

    /// Under a web identity every pod that reads the vault first asks STS for credentials, so
    /// STS rides with the vault into every kind's policy (#1234). Unset, nothing changes: a
    /// corpus on keys gets the policies it had.
    #[test]
    fn sts_is_reached_wherever_the_vault_is() {
        let mut e = egress(&["192.0.2.1/32"], &[], &["10.20.0.0/16"]);
        let without = policies(&Settings::new("c".into(), None, "s3://b/p", e.clone()).unwrap());
        assert!(!without.contains("STS"), "{without}");

        e.sts = vec!["10.30.0.0/24".into()];
        let text = policies(&Settings::new("c".into(), None, "s3://b/p", e).unwrap());
        let docs: Vec<&str> = text.split("\n---\n").collect();
        for doc in &docs[1..] {
            assert!(doc.contains("cidr: \"10.30.0.0/24\""), "{doc}");
        }
        assert!(
            !docs[0].contains("10.30.0.0/24"),
            "the corpus-wide policy widened"
        );
    }

    /// An `s3://` vault's CIDRs reach every kind, since every pod but `admit` reads the vault.
    #[test]
    fn an_s3_vault_is_reached_by_every_kind() {
        let s = Settings::new(
            "c".into(),
            Some("ns".into()),
            "s3://bucket/p",
            egress(&["192.0.2.1/32"], &[], &["10.20.0.0/16"]),
        )
        .unwrap();
        let text = policies(&s);
        let docs: Vec<&str> = text.split("\n---\n").collect();
        assert_eq!(docs.len(), 1 + Egress::ALL.len());
        for doc in &docs[1..] {
            assert!(doc.contains("cidr: \"10.20.0.0/16\""), "{doc}");
            assert!(doc.contains("namespace: \"ns\""), "{doc}");
        }
        assert!(
            !docs[0].contains("10.20.0.0/16"),
            "the corpus-wide policy widened"
        );
    }

    /// With the remote undeclared, a remote pod reaches anywhere, and the internet pods' rule says
    /// it does not except the remote.
    #[test]
    fn an_undeclared_remote_leaves_the_git_pods_open_and_says_so() {
        let s = Settings::new(
            "c".into(),
            None,
            "file:///v",
            egress(&["192.0.2.1/32"], &[], &[]),
        )
        .unwrap();
        let text = policies(&s);
        let git = text
            .split("\n---\n")
            .find(|d| d.contains("egress-remote\n"))
            .unwrap();
        assert!(git.ends_with("    - {}"), "{git}");
        assert!(!text.contains("except:"), "{text}");
        assert!(text.contains("is not\n    # excepted"), "{text}");
    }

    fn vault(url: &str, endpoint: Option<&str>, path_style: Option<bool>) -> VaultConfig {
        VaultConfig {
            url: url.into(),
            region: Some("eu-west-1".into()),
            endpoint: endpoint.map(str::to_string),
            path_style,
            ..blank_vault()
        }
    }

    fn name(n: &str) -> Place {
        Place::Name(n.into())
    }

    const REMOTE: &str = "git@github.com:acme/corpus.git";

    /// #1255: the vault's host is the one the S3 client signs for, since both read
    /// `VaultConfig::s3_place`. A policy naming any other host would fence the pod off its vault.
    #[test]
    fn the_vault_host_is_the_one_the_client_calls() {
        let of = |v: &VaultConfig| Named::of(REMOTE, None, v).unwrap();
        // AWS: the bucket is a label of the host, and STS rides with it.
        let aws = of(&vault("s3://bucket/prefix", None, None));
        assert_eq!(aws.vault, [name("bucket.s3.eu-west-1.amazonaws.com")]);
        assert_eq!(
            aws.sts,
            [
                name("sts.amazonaws.com"),
                Place::Pattern("sts.*.amazonaws.com".into())
            ]
        );
        // Path-style on AWS: the bucket is in the path.
        let path = of(&vault("s3://bucket/prefix", None, Some(true)));
        assert_eq!(path.vault, [name("s3.eu-west-1.amazonaws.com")]);
        // An endpoint of one's own is path-style unless told otherwise, loses its port, and
        // has no STS that anything here knows of.
        let minio = of(&vault(
            "s3://bucket",
            Some("https://MinIO.internal:9000"),
            None,
        ));
        assert_eq!(minio.vault, [name("minio.internal")]);
        assert_eq!(minio.sts, []);
        let hosted = of(&vault(
            "s3://bucket",
            Some("https://minio.internal:9000"),
            Some(false),
        ));
        assert_eq!(hosted.vault, [name("bucket.minio.internal")]);
        // An address is never looked up, so no name would ever match it.
        let ip = of(&vault("s3://bucket", Some("http://10.0.0.9:9000"), None));
        assert_eq!(ip.vault, [Place::Address("10.0.0.9/32".into())]);
        let v6 = of(&vault("s3://bucket", Some("http://[fd00::9]:9000"), None));
        assert_eq!(v6.vault, [Place::Address("fd00::9/128".into())]);
        // A volume is on no network.
        let file = of(&vault("file:///var/vault", None, None));
        assert_eq!((file.vault, file.sts), (vec![], vec![]));

        let err = Named::of(REMOTE, None, &vault("gs://bucket", None, None)).unwrap_err();
        assert!(err.to_string().contains("neither"), "{err}");
    }

    /// The remote's host in each form a remote is written in, without its user or port. The
    /// forge's API host joins it only for a lander that pushes as a GitHub App.
    #[test]
    fn the_remote_host_is_read_off_the_remote() {
        let v = vault("file:///v", None, None);
        for (remote, host) in [
            ("git@github.com:acme/corpus.git", "github.com"),
            ("https://GitHub.com/acme/corpus.git", "github.com"),
            (
                "ssh://git@git.example.com:2222/acme/corpus.git",
                "git.example.com",
            ),
            (
                "https://git.example.com:8443/acme/corpus.git",
                "git.example.com",
            ),
        ] {
            let named = Named::of(remote, None, &v).unwrap();
            assert_eq!(named.remote, [name(host)], "{remote}");
        }
        let app = Named::of(REMOTE, Some("https://api.github.com"), &v).unwrap();
        assert_eq!(app.remote, [name("github.com"), name("api.github.com")]);
        // GitHub Enterprise serves its API from the remote's own host.
        let ghe = Named::of(
            "https://ghe.example.com/acme/corpus.git",
            Some("https://ghe.example.com/api/v3"),
            &v,
        )
        .unwrap();
        assert_eq!(ghe.remote, [name("ghe.example.com")]);

        let err = Named::of("/srv/git/corpus.git", None, &v).unwrap_err();
        assert!(err.to_string().contains("by name"), "{err}");
    }

    fn cilium_docs(remote_cidrs: &[&str], v: &VaultConfig) -> Vec<yidam_core::yaml::Value> {
        let named = Named::of(REMOTE, None, v).unwrap();
        let cidrs = remote_cidrs.iter().map(|c| c.to_string()).collect();
        let text =
            policies(&Settings::cilium("c".into(), Some("ns".into()), cidrs, named).unwrap());
        yidam_core::yaml::documents(&text)
            .map(|d| d.expect("a policy parses"))
            .collect()
    }

    /// The table of #1232, as Cilium writes it. No CIDR names the remote, the vault or the API
    /// server. The one that is left is the internet pods' exception, which a name cannot make.
    #[test]
    fn cilium_names_each_place_by_host() {
        let docs = cilium_docs(&["198.51.100.0/24"], &vault("s3://bucket/p", None, None));
        assert_eq!(docs.len(), 1 + Egress::ALL.len());
        for d in &docs {
            assert_eq!(d["apiVersion"].as_str(), Some("cilium.io/v2"));
            assert_eq!(d["kind"].as_str(), Some("CiliumNetworkPolicy"));
            assert_eq!(d["metadata"]["namespace"].as_str(), Some("ns"));
            assert!(d["spec"].get("podSelector").is_none());
            assert_eq!(
                d["spec"]["endpointSelector"]["matchLabels"][CORPUS_LABEL].as_str(),
                Some("c")
            );
        }
        let corpus = docs[0]["spec"]["egress"].as_sequence().unwrap();
        assert_eq!(corpus.len(), 2);
        // Without the `dns` rule Cilium sees no lookups, and no name below would ever match.
        assert_eq!(
            corpus[0]["toPorts"][0]["rules"]["dns"][0]["matchPattern"].as_str(),
            Some("*")
        );
        assert_eq!(
            corpus[0]["toPorts"][0]["ports"][0]["port"].as_str(),
            Some("53")
        );
        assert_eq!(corpus[1]["toEntities"][0].as_str(), Some("kube-apiserver"));

        let vault_rule = "- toFQDNs:\n  - matchName: bucket.s3.eu-west-1.amazonaws.com\n";
        let sts_rule =
            "- toFQDNs:\n  - matchName: sts.amazonaws.com\n  - matchPattern: sts.*.amazonaws.com\n";
        let own = [
            "- toFQDNs:\n  - matchName: github.com\n",
            "",
            "- toCIDRSet:\n  - cidr: 0.0.0.0/0\n    except:\n    - 198.51.100.0/24\n  - cidr: \"::/0\"\n",
        ];
        for ((d, &kind), own) in docs[1..].iter().zip(Egress::ALL).zip(own) {
            assert_eq!(
                d["spec"]["endpointSelector"]["matchLabels"][EGRESS_LABEL].as_str(),
                Some(kind.label())
            );
            assert_eq!(
                yidam_core::yaml::to_string(&d["spec"]["egress"]).unwrap(),
                format!("{own}{vault_rule}{sts_rule}"),
                "{kind:?}"
            );
        }
    }

    /// Over a volume the vault pods' policy is one empty rule: a section that is there, so the
    /// pod is fenced, and allows nothing. An undeclared remote is excepted from nothing, and
    /// the output says so, as the plain form does.
    #[test]
    fn cilium_fences_a_pod_that_reaches_nothing() {
        let docs = cilium_docs(&[], &vault("file:///v", None, None));
        assert_eq!(
            yidam_core::yaml::to_string(&docs[2]["spec"]["egress"]).unwrap(),
            "- {}\n"
        );
        assert_eq!(
            yidam_core::yaml::to_string(&docs[3]["spec"]["egress"]).unwrap(),
            "- toCIDRSet:\n  - cidr: 0.0.0.0/0\n  - cidr: \"::/0\"\n"
        );
        let named = Named::of(REMOTE, None, &vault("file:///v", None, None)).unwrap();
        let text = policies(&Settings::cilium("c".into(), None, vec![], named.clone()).unwrap());
        assert!(text.contains("the remote is not\n    # excepted"), "{text}");

        // An address and a name are a rule each: Cilium refuses a rule holding both.
        let mut mixed = named;
        mixed.remote.push(Place::Address("10.0.0.9/32".into()));
        let text = policies(&Settings::cilium("c".into(), None, vec![], mixed).unwrap());
        assert!(
            text.contains("    - toFQDNs:\n        - matchName: \"github.com\"\n    - toCIDR:\n        - \"10.0.0.9/32\"\n"),
            "{text}"
        );

        let err = Settings::cilium("c".into(), None, vec!["0.0.0.0/0".into()], Named::default());
        assert!(err.is_err_and(|e| e.to_string().contains("whole address space")));
    }

    /// Both flavours read one table, so a kind reaches the same places under each.
    #[test]
    fn both_flavours_read_one_table() {
        let plain = Settings::new(
            "c".into(),
            None,
            "s3://b/p",
            ClusterEgressConfig {
                sts: vec!["10.30.0.0/24".into()],
                ..egress(&["192.0.2.1/32"], &[], &["10.20.0.0/16"])
            },
        )
        .unwrap();
        let named = Named::of(REMOTE, None, &vault("s3://b/p", None, None)).unwrap();
        let cilium = Settings::cilium("c".into(), None, vec![], named).unwrap();
        for kind in std::iter::once(None).chain(Egress::ALL.iter().copied().map(Some)) {
            assert_eq!(rules(&plain, kind), rules(&cilium, kind), "{kind:?}");
        }
        assert_eq!(rules(&plain, Some(Egress::Vault)), [Rule::Vault, Rule::Sts]);
    }
}
