//! `yidam gather` — ask pinned peers one question, and land what they said as a question (#476).
//!
//! `tonpa` pins a corpus and `query --across` can read one, but nothing could *ask* a peer
//! anything: `--across` matches classes by name, which is an alignment nobody authored, and it
//! returns rows rather than landing anything a corpus keeps. A gather is the other half.
//!
//! # What it does
//!
//! A person commits `.yidam/gathers/<name>.toml`: a question in words, an RFC-0018 query in
//! **this corpus's own classes**, the property whose value is the answer, and — per peer — a
//! correspondence saying which of the peer's classes and properties mean the same thing. The
//! gather translates the query through each correspondence, runs it once per peer through the
//! same check and executor `query --across` uses, and lands one `? …` question node (RFC-0037)
//! citing every answer verbatim (RFC-0019), on a `propose/*` branch.
//!
//! # What it refuses to do
//!
//! **Nothing is imported and no claim is merged.** A peer's answer is a `cites:` entry — a
//! pointer with a quoted span — and never a `links:` edge, a copied node, or a tag. Where two
//! peers give different answers for the same key, the gather does not pick one: it lands a
//! second question citing both, because deciding between them is the resolution event
//! Article V confines to a sangha.
//!
//! **Alignment is authored, never inferred.** A class or property the correspondence does not
//! name is not guessed at by spelling; the peer is reported `unaligned` and not asked.
//!
//! **Every peer is reported.** A peer that answered nothing, could not be aligned, was
//! refused, is declared but not installed, or is installed but not named — each has an
//! outcome in the report and in the landed node's description. A gather that silently asked
//! fewer peers than it names would read as a consensus it does not have.
//!
//! **A live path dependency is refused.** It is a working tree, not a pinned commit, so a
//! citation into it could not say what it quoted. A pinned path (`path` + `rev`, #1466) is
//! asked like a fetched bundle, from its copy under `.yidam/tonpa/`, and cited at the commit
//! that copy was written from (#2153). A cluster refuses it: an asker fetches its peer by the
//! lock's url, and a pinned path has no bundle there to fetch.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::capabilities::{Capability, Kind, Run};
use crate::cmd::intersect::maps::{self, Maps, Translation};
use crate::cmd::lint::citations;
use crate::cmd::propose::write::{self, TempIndex};
use crate::cmd::query::{check, exec, lang, Foreign, Graph};
use crate::cmd::run::receipt::{self, File, Input, Receipt};
use crate::deps::DependencyKind;
use crate::paths::require_yidam_repo;

#[cfg(test)]
mod tests;

/// The author every gathered commit carries — the tool drafted it; whoever ran it commits.
fn who() -> crate::git::Author {
    crate::git::author("gather")
}

pub struct Options {
    /// The gather to run: `.yidam/gathers/<name>.toml`.
    pub name: String,
    /// Ask every peer and report; write no branch.
    pub dry_run: bool,
    /// Replace an existing gather branch at this HEAD whose content differs.
    pub force: bool,
    pub format: crate::report::Format,
}

/// `yidam gather`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct GatherArgs {
    /// The gather to run, as .yidam/gathers/<name>.toml names it
    name: String,
    /// Ask every peer and report, writing no branch
    #[arg(long)]
    dry_run: bool,
    /// Replace an existing gather branch at this HEAD that holds a different answer
    #[arg(long)]
    force: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl GatherArgs {
    /// Run `yidam gather` as these arguments ask.
    pub fn run(self) -> Result<()> {
        gather(Options {
            name: self.name,
            dry_run: self.dry_run,
            force: self.force,
            format: self.format.value,
        })
    }
}

#[cfg(test)]
mod args_tests {
    use super::GatherArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: GatherArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<GatherArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("gather").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn a_bare_name_is_a_real_run_as_text() {
        let a = try_parse(&["upstream"]).unwrap();
        assert_eq!(a.name, "upstream");
        assert!(!a.dry_run);
        assert!(!a.force);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&["upstream", "--force", "--format", "json"]).unwrap();
        assert!(a.force && !a.dry_run && a.format.value.is_json());
        let a = try_parse(&["--dry-run", "upstream"]).unwrap();
        assert!(a.dry_run && !a.force);
    }

    #[test]
    fn a_gather_with_no_name_is_refused() {
        let e = try_parse(&["--dry-run"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}

// ── the spec ──────────────────────────────────────────────────────────────────

/// `.yidam/gathers/<name>.toml`, as a person wrote it.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Spec {
    /// The question in words. The landed node's label is this, prefixed `? `.
    pub question: String,
    /// A path of RFC-0018, in this corpus's classes. It may hop and count over a relationship a
    /// peer's maps bind (RFC-0086 §9); a peer whose maps do not is unaligned. No anchor: it
    /// ranks by a model the peer did not embed with.
    pub query: String,
    /// The local property whose value is the answer, on the query's last class. Its peer
    /// counterpart's value is the span.
    pub answer: String,
    /// The local property two answers must share to be about the same thing. Without it, no
    /// disagreement can be detected, and none is claimed.
    #[serde(default)]
    pub key: Option<String>,
    /// The local class the question node is written as. Must be declared here.
    pub lands_as: String,
    /// One correspondence per peer, keyed by the dependency name `tonpa.toml` uses.
    #[serde(default)]
    pub peers: BTreeMap<String, Correspondence>,
    /// Each peer's correspondence as the maps it is translated through, read by [`load`].
    #[serde(skip)]
    pub(crate) maps: BTreeMap<String, Maps>,
    /// The sha256 of the file as committed, which every peer's receipt records.
    #[serde(skip)]
    pub digest: String,
}

impl Spec {
    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let spec = toml::from_str(text)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Gather, text);
        Ok(spec)
    }
}

/// Which of a peer's classes, properties and relationships mean the same as this corpus's.
/// Local name on the left, the peer's on the right; a name missing here is a name this gather
/// cannot ask about.
///
/// The flat spelling (#476) and the spelling of a binding's layer (RFC-0086 §9) are both read,
/// and a peer may be written in either.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Correspondence {
    /// A local class, and the one peer class or the several it is asked of.
    #[serde(default)]
    pub classes: BTreeMap<String, Classes>,
    /// Flat — a local property and the peer's name for it, for every pair of classes — or
    /// nested per pair, local class then peer class, where one property has two names in one
    /// peer. Not both in one peer.
    #[serde(default)]
    pub properties: BTreeMap<String, Property>,
    /// A local relationship, the peer's name for it, and which way the peer writes it. With
    /// one bound, the query may hop over it and count it.
    #[serde(default)]
    pub relationships: maps::RelationshipMap,
}

/// One peer class, or a list of them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(untagged, expecting = "a class name, or a list of class names")]
pub enum Classes {
    One(String),
    Many(Vec<String>),
}

impl Classes {
    fn names(&self) -> &[String] {
        match self {
            Self::One(c) => std::slice::from_ref(c),
            Self::Many(cs) => cs,
        }
    }
}

/// A `properties` entry: a property's one name in the peer, or a table per pair of classes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(
    untagged,
    expecting = "a property name, or a table of peer classes to tables of property names"
)]
pub enum Property {
    Flat(String),
    PerPair(BTreeMap<String, BTreeMap<String, String>>),
}

impl Correspondence {
    /// The maps this correspondence is read as (RFC-0086 §9). A class is the set of classes it
    /// names. A flat property is that property for every pair of classes `classes` gives, and
    /// a nested one is that property for its own pair.
    pub(crate) fn maps(&self) -> Maps {
        let flat: BTreeMap<String, String> = self
            .properties
            .iter()
            .filter_map(|(local, p)| match p {
                Property::Flat(peer) => Some((local.clone(), peer.clone())),
                Property::PerPair(_) => None,
            })
            .collect();
        let mut properties: maps::PropertyMap = BTreeMap::new();
        for (local, peers) in &self.classes {
            for peer in peers.names() {
                if !flat.is_empty() {
                    properties
                        .entry(local.clone())
                        .or_default()
                        .insert(peer.clone(), flat.clone());
                }
            }
        }
        for (local, p) in &self.properties {
            let Property::PerPair(pairs) = p else {
                continue;
            };
            for (peer, props) in pairs {
                properties
                    .entry(local.clone())
                    .or_default()
                    .entry(peer.clone())
                    .or_default()
                    .extend(props.clone());
            }
        }
        Maps {
            classes: self
                .classes
                .iter()
                .map(|(local, peers)| (local.clone(), peers.names().to_vec()))
                .collect(),
            properties,
            relationships: self.relationships.clone(),
        }
    }

    /// What is wrong with this correspondence as written, before any query is put through it.
    fn problem(&self) -> Option<String> {
        if let Some((local, _)) = self.classes.iter().find(|(_, c)| c.names().is_empty()) {
            return Some(format!("`classes.{local}` is an empty list"));
        }
        let nested = |p: &Property| matches!(p, Property::PerPair(_));
        if self.properties.values().any(nested) && !self.properties.values().all(nested) {
            return Some(
                "`properties` is flat in one entry and per pair of classes in another — \
                 write it one way"
                    .into(),
            );
        }
        for (local, p) in &self.properties {
            let Property::PerPair(pairs) = p else {
                continue;
            };
            let Some(peers) = self.classes.get(local) else {
                return Some(format!(
                    "`properties.{local}` is per pair of classes, and `classes` gives no `{local}`"
                ));
            };
            if let Some(peer) = pairs.keys().find(|k| !peers.names().contains(k)) {
                return Some(format!(
                    "`properties.{local}.{peer}` names a class `classes.{local}` does not give"
                ));
            }
        }
        None
    }
}

pub fn gathers_dir(root: &Path) -> std::path::PathBuf {
    root.join(".yidam").join("gathers")
}

/// Whether a gather can be called `name`. It is part of the name of every node the gather writes,
/// so it is held to the rule `name-not-a-slug` holds a node's name to (#3376).
pub(crate) fn valid_name(name: &str) -> bool {
    yidam_core::uri::is_slug(name)
}

/// What a gather may be called, and why, where [`valid_name`] says no.
pub(crate) const NAME_RULE: &str = "a gather's name is part of the name of each node it writes, \
                                    so it is lowercase letters and digits, with single hyphens \
                                    between them";

/// Read and validate a gather against the local corpus.
///
/// Everything that can be wrong with the *spec* is refused here, before any peer is read, so
/// a peer outcome is always about the peer.
pub fn load(root: &Path, name: &str, local: &Graph) -> Result<(Spec, lang::Query)> {
    if !valid_name(name) {
        let rename = match gathers_dir(root).join(format!("{name}.toml")).is_file() {
            true => format!("\n  Rename `.yidam/gathers/{name}.toml`, and run it by its new name."),
            false => String::new(),
        };
        bail!("`{name}` is not a gather name: {NAME_RULE}.{rename}");
    }
    let path = gathers_dir(root).join(format!("{name}.toml"));
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no gather named `{name}` — expected {}", path.display()))?;
    let mut spec = Spec::parse(&text)
        .with_context(|| format!("{} does not parse", path.display()))
        .map_err(|e| crate::newer::explain(e, &crate::newer::PinAt::Disk(root.to_path_buf())))?;
    spec.digest = receipt::sha256(text.as_bytes());
    for (peer, corr) in &spec.peers {
        if let Some(why) = corr.problem() {
            bail!("{}: `[peers.{peer}]`: {why}", path.display());
        }
    }
    spec.maps = spec
        .peers
        .iter()
        .map(|(peer, corr)| (peer.clone(), corr.maps()))
        .collect();

    let question = spec.question.trim();
    if question.is_empty() {
        bail!("{}: `question` is empty", path.display());
    }
    if question.starts_with('?') {
        bail!(
            "{}: write `question` without the leading `?` — the gather adds it",
            path.display()
        );
    }
    if spec.peers.is_empty() {
        bail!(
            "{}: names no `[peers.<name>]` — there is nobody to ask",
            path.display()
        );
    }

    let query = lang::parse(&spec.query)
        .map_err(|e| anyhow::anyhow!("{}: `query` does not parse: {e}", path.display()))?;
    // A hop is not refused here: a peer whose maps bind its relationship is asked it, and one
    // whose maps do not is unaligned (RFC-0086 §9).
    if query.steps.iter().any(|s| s.anchor.is_some()) {
        bail!(
            "{}: a gather's query takes no `~\"…\"` anchor — similarity ranks by an \
             embedding the peer did not compute",
            path.display()
        );
    }
    if query.steps.iter().any(|s| s.class == "*") {
        bail!(
            "{}: a gather's query names a class at every step — `*` has no single \
             correspondence",
            path.display()
        );
    }
    // The answer is read where the query lands.
    let step = query.steps.last().context("a parsed query has a step")?;

    if local.classes.is_empty() {
        bail!("this corpus declares no classes, so a gather has nothing to write its question in");
    }
    let schema = check::Schema {
        classes: &local.classes,
        universal: &local.universal,
        authored: exec::authored(&local.nodes),
    };
    if let Err(r) = check::check(&query, &schema) {
        bail!(
            "{}: `query` is not a question this corpus can ask: {}",
            path.display(),
            r.message
        );
    }
    let class = local.classes.iter().find(|c| c.name == step.class);
    for (field, prop) in
        std::iter::once(("answer", &spec.answer)).chain(spec.key.iter().map(|k| ("key", k)))
    {
        if local.universal.declared_type_for(class, prop).is_none() {
            bail!(
                "{}: `{field} = \"{prop}\"` is not a property `{}` declares",
                path.display(),
                step.class
            );
        }
    }
    if !local.classes.iter().any(|c| c.name == spec.lands_as) {
        bail!(
            "{}: `lands_as = \"{}\"` is not a class this corpus declares",
            path.display(),
            spec.lands_as
        );
    }
    Ok((spec, query))
}

// ── the report ────────────────────────────────────────────────────────────────

/// What happened when a peer was asked — or why it was not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Asked, and at least one answer was cited.
    Answered,
    /// Asked, and nothing matched — or nothing that matched could be quoted.
    Empty,
    /// Not asked: the maps do not reach a class, property or relationship the query needs, or
    /// the peer's own schema rejected the translated query.
    Unaligned,
    /// Not asked: a path dependency, a bundle with no commit, or one that is not what
    /// `tonpa.lock` pins.
    Refused,
    /// Named by the gather, not installed.
    Missing,
    /// Installed, not named by the gather, so not asked.
    Undeclared,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::Empty => "empty",
            Self::Unaligned => "unaligned",
            Self::Refused => "refused",
            Self::Missing => "missing",
            Self::Undeclared => "undeclared",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerReport {
    pub package: String,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The bundle's `commit`, which every citation into this peer carries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// The query as the peer was asked it, after translation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
    pub matched: usize,
    pub cited: usize,
    /// Matched nodes whose answer could not be quoted verbatim, and so were not cited.
    pub unquotable: Vec<String>,
}

impl PeerReport {
    fn not_asked(package: &str, outcome: Outcome, reason: String) -> Self {
        Self {
            package: package.to_string(),
            outcome,
            reason: Some(reason),
            pin: None,
            asked: None,
            matched: 0,
            cited: 0,
            unquotable: vec![],
        }
    }
}

/// One `cites:` entry, in RFC-0019's shape. No `tag`: a peer's standing is recorded by the
/// peer, and the weakest-claim rule cannot be computed across the boundary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Cite {
    pub package: String,
    pub node: String,
    pub commit: String,
    pub span: String,
}

/// An answer with the key it was given under, for disagreement detection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    pub cite: Cite,
    pub value: String,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Disagreement {
    pub key: String,
    /// Every cited answer given under this key, across the peers that disagree.
    pub answers: Vec<Cite>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Landed {
    pub branch: String,
    /// Short shas, oldest first. Empty when `unchanged`.
    pub commits: Vec<String>,
    /// Repo-relative paths of the question nodes proposed.
    pub nodes: Vec<String>,
    /// Repo-relative paths of the question nodes that changed since this gather wrote them, which
    /// it left as they are and did not propose (#3375).
    pub left: Vec<String>,
    /// Repo-relative paths of the receipts, one per peer that answered or said nothing (#1217).
    pub receipts: Vec<String>,
    /// The branch already held exactly this — or HEAD does, or every question was [`left`] —
    /// so nothing was written.
    ///
    /// [`left`]: Self::left
    pub unchanged: bool,
}

#[derive(Debug, Serialize)]
pub struct GatherReport {
    /// Always `gather`.
    pub kind: &'static str,
    pub gather: String,
    pub question: String,
    pub query: String,
    pub peers: Vec<PeerReport>,
    pub cites: Vec<Cite>,
    pub disagreements: Vec<Disagreement>,
    /// `null` on `--dry-run`, and when no peer answered.
    pub landed: Option<Landed>,
    pub dry_run: bool,
}

// ── asking ────────────────────────────────────────────────────────────────────

/// A quote of `value` from the node's own bytes, or `None` when it is not there verbatim.
///
/// `peer_prop: value` first, because it says what the number is; the bare value when YAML
/// quoting or folding kept that form out of the text. The test is `citation::flatten`'s —
/// the one `external-citation-span-drift` applies — so a span chosen here is one the gate
/// will hold to.
fn quote(text: &str, peer_prop: &str, value: &str) -> Option<String> {
    // Not from a finding record: its `detail` is a sentence about the node (#2360).
    let flat = crate::citation::flatten(&crate::findings::mask(text));
    let labelled = format!("{peer_prop}: {value}");
    [labelled, value.to_string()].into_iter().find(|s| {
        !crate::citation::flatten(s).is_empty() && flat.contains(&crate::citation::flatten(s))
    })
}

/// One query a peer is asked, in the peer's words, and where its answer is read: the class
/// the query lands on, and that class's names for the answer and key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asking {
    /// RFC-0018, in the peer's classes, properties and relationships.
    pub query: String,
    pub class: String,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Translate the local query into the queries the peer can answer, through the peer's maps,
/// or say what is missing. The translation is [`maps::translate`]'s, the one `intersect` uses:
/// one query per combination of the peer's classes. What is added here is the answer and key
/// properties, and a reason for a query it cannot put.
///
/// A peer is asked every combination or none. One the maps cannot put, or a class the query
/// lands on with no answer or key bound, makes the peer unaligned: asking the rest would read
/// as all of what the peer holds.
fn translate(
    query: &lang::Query,
    maps: &Maps,
    spec: &Spec,
) -> std::result::Result<Vec<(lang::Query, Asking)>, String> {
    let queries = match maps::translate(query, maps) {
        Translation::Unaligned(unbound) => {
            let name = unbound.first().map(String::as_str).unwrap_or_default();
            let class = query.steps.iter().any(|s| s.class == name)
                && maps.subject_classes(name).is_empty();
            let qualified = query.hops.iter().any(|h| h.spelled_filter() == name);
            return Err(match (class, qualified) {
                (true, _) => format!("no class corresponds to `{name}`"),
                (_, true) => format!(
                    "no correspondence carries a link qualifier, so `{name}` cannot be asked"
                ),
                _ => format!("no relationship corresponds to `{name}`"),
            });
        }
        Translation::Translated { queries, unasked }
            if queries.is_empty() || !unasked.is_empty() =>
        {
            return Err(unput(query, maps));
        }
        Translation::Translated { queries, .. } => queries,
    };
    let Some(local) = query.steps.last().map(|s| s.class.as_str()) else {
        return Err("the query has no step".into());
    };
    let several = maps.subject_classes(local).len() > 1;
    queries
        .into_iter()
        .map(|q| {
            let class = q.steps.last().map(|s| s.class.clone()).unwrap_or_default();
            let map = |prop: &str| {
                maps.property(local, &class, prop)
                    .map(str::to_string)
                    .ok_or_else(|| match several {
                        false => format!("no property corresponds to `{prop}`"),
                        true => format!("no property of `{class}` corresponds to `{prop}`"),
                    })
            };
            let asking = Asking {
                query: show(&q),
                answer: map(&spec.answer)?,
                key: spec.key.as_deref().map(map).transpose()?,
                class,
            };
            Ok((q, asking))
        })
        .collect()
}

/// Why a query whose classes and relationships all correspond could not be put to the peer:
/// its first predicate, at the first step and peer class, the maps give no name for.
fn unput(query: &lang::Query, maps: &Maps) -> String {
    for step in &query.steps {
        let peers = maps.subject_classes(&step.class);
        for peer in peers {
            let missing = step.filter.iter().find(|pred| match pred.degree {
                Some(_) => !maps.relationships.contains_key(&pred.prop),
                None => maps.property(&step.class, peer, &pred.prop).is_none(),
            });
            match missing {
                // A count of links is carried under the relationship's name, so a
                // relationship the maps do not bind leaves it no name.
                Some(pred) if pred.degree.is_some() => {
                    return format!(
                        "no relationship corresponds to `{}`, which `{}` counts",
                        pred.prop,
                        pred.spelled()
                    )
                }
                Some(pred) if peers.len() > 1 => {
                    return format!("no property of `{peer}` corresponds to `{}`", pred.prop)
                }
                Some(pred) => return format!("no property corresponds to `{}`", pred.prop),
                None => {}
            }
        }
    }
    let first = query.steps.first().map(|s| s.class.as_str());
    format!("`{}` has no translation", first.unwrap_or_default())
}

/// The query as text, for the report — rebuilt rather than rewritten, so what is shown is what
/// ran.
pub(crate) fn show(q: &lang::Query) -> String {
    let step = |s: &lang::Step| {
        let preds: Vec<String> = s.filter.iter().map(lang::Pred::spelled).collect();
        match preds.is_empty() {
            true => s.class.clone(),
            false => format!("{}[{}]", s.class, preds.join(",")),
        }
    };
    let mut out = String::new();
    for (i, s) in q.steps.iter().enumerate() {
        if let Some(hop) = i.checked_sub(1).and_then(|h| q.hops.get(h)) {
            let _ = write!(out, " {} ", hop.spelled());
        }
        out.push_str(&step(s));
    }
    out
}

/// Ask one installed, pinned peer every query of its ask, already in its own words.
///
/// Every query is checked against the peer's schema before any is run, so a peer is asked all
/// of them or none, and its matches, citations and unquotable nodes are the sum of them.
fn ask(
    foreign: &Foreign,
    pin: &str,
    askings: &[(lang::Query, &Asking)],
    deps: &BTreeMap<String, citations::Installed>,
) -> (PeerReport, Vec<Answer>) {
    let package = foreign.package.as_str();
    let shown: Vec<&str> = askings.iter().map(|(_, a)| a.query.as_str()).collect();
    let mut report = PeerReport {
        pin: Some(pin.to_string()),
        asked: Some(shown.join("; ")),
        ..PeerReport::not_asked(package, Outcome::Unaligned, String::new())
    };
    let schema = check::Schema {
        classes: &foreign.classes,
        universal: &foreign.universal,
        authored: exec::authored(&foreign.nodes),
    };
    let mut checked = Vec::new();
    for (q, asking) in askings {
        let class = asking.class.as_str();
        let declared = foreign.classes.iter().find(|c| c.name == class);
        if declared.is_none() {
            report.reason = Some(format!("`{package}` declares no class `{class}`"));
            return (report, vec![]);
        }
        for prop in std::iter::once(&asking.answer).chain(&asking.key) {
            if foreign
                .universal
                .declared_type_for(declared, prop)
                .is_none()
            {
                report.reason = Some(format!(
                    "`{package}`'s `{class}` declares no property `{prop}`"
                ));
                return (report, vec![]);
            }
        }
        match check::check(q, &schema) {
            Ok(c) => checked.push((q, *asking, c)),
            Err(r) => {
                report.reason = Some(format!(
                    "`{package}` rejects the translated query: {}",
                    r.message
                ));
                return (report, vec![]);
            }
        }
    }

    let by_id: BTreeMap<String, &crate::corpus::Node> = foreign
        .nodes
        .iter()
        .map(|n| (exec::id_of(n, &foreign.corpus_dir), n))
        .collect();
    let mut answers = Vec::new();
    for (q, asking, checked) in checked {
        let (answer, key) = (asking.answer.as_str(), asking.key.as_deref());
        let outcome = exec::execute(
            q,
            &checked,
            &foreign.nodes,
            &foreign.edges,
            &foreign.corpus_dir,
            None,
        );
        report.matched += outcome.matched.len();
        for id in &outcome.matched {
            let Some(node) = by_id.get(id) else { continue };
            let node_ref = crate::corpus::NodeId::written(id).into_string();
            let keys = key.map(|k| exec::node_scalars(node, k)).unwrap_or_default();
            let mut quoted = false;
            for value in exec::node_scalars(node, answer) {
                let Some(span) = quote(&node.text, answer, &value) else {
                    continue;
                };
                let cite = Cite {
                    package: package.to_string(),
                    node: node_ref.clone(),
                    commit: pin.to_string(),
                    span,
                };
                // The gate's own verdict, asked before writing. A citation it would fault is
                // not landed — failing closed costs a report line; landing it costs a red gate.
                let ext = crate::parse::ExternalCitation {
                    package: Some(cite.package.clone()),
                    node: Some(cite.node.clone()),
                    commit: Some(cite.commit.clone()),
                    tag: None,
                    span: Some(cite.span.clone()),
                };
                if !citations::findings(&ext, deps).is_empty() {
                    continue;
                }
                quoted = true;
                answers.push(Answer {
                    cite,
                    value,
                    keys: keys.clone(),
                });
            }
            if !quoted && !report.unquotable.contains(&node_ref) {
                report.unquotable.push(node_ref);
            }
        }
    }
    report.cited = answers.len();
    report.outcome = match answers.is_empty() {
        true => Outcome::Empty,
        false => Outcome::Answered,
    };
    report.reason = match (report.outcome, report.matched) {
        (Outcome::Empty, 0) => Some("nothing matched".into()),
        (Outcome::Empty, n) => Some(format!("{n} matched and none could be quoted verbatim")),
        _ => None,
    };
    (report, answers)
}

/// Where peers answered the same key differently.
///
/// Per peer, the *set* of values given under a key: a peer that says one thing twice agrees
/// with itself, and two peers disagree when their sets differ. Only peers are compared — a
/// peer inconsistent with itself is that peer's question, not this corpus's.
fn disagreements(answers: &[Answer]) -> Vec<Disagreement> {
    let mut by_key: BTreeMap<&str, BTreeMap<&str, BTreeSet<&str>>> = BTreeMap::new();
    for a in answers {
        for k in &a.keys {
            by_key
                .entry(k.as_str())
                .or_default()
                .entry(a.cite.package.as_str())
                .or_default()
                .insert(a.value.as_str());
        }
    }
    let mut out = Vec::new();
    for (key, peers) in by_key {
        let distinct: BTreeSet<&BTreeSet<&str>> = peers.values().collect();
        if peers.len() < 2 || distinct.len() < 2 {
            continue;
        }
        let mut cites: Vec<Cite> = answers
            .iter()
            .filter(|a| a.keys.iter().any(|k| k == key))
            .map(|a| a.cite.clone())
            .collect();
        cites.sort();
        cites.dedup();
        out.push(Disagreement {
            key: key.to_string(),
            answers: cites,
        });
    }
    out
}

// ── the plan, the asking, and the roll call ─────────────────────────────────────
//
// A gather is three phases, and they are three functions because a cluster runs them in three
// kinds of pod (#1217). The gathering side *plans*: it decides who is asked and translates the
// query, so the correspondence never leaves the one place that knows both vocabularies. Each
// peer's asker *answers* from the peer's own bytes, in the peer's own words. The gathering side
// then *settles*: every plan entry gets exactly one outcome, whether or not its asker came back.
// On one machine the three run in one process, and the result is the same tree.

/// Where the gathering side learns which peers exist and what they are pinned at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The bundles `tonpa install` unpacked under `.yidam/tonpa/`, pinned by their manifests.
    Local,
    /// `tonpa.lock`, pinned by its `commit`. A cluster's pin is a git bundle of the corpus,
    /// which carries the lock and not what an install unpacked beside it; each asker fetches
    /// its peer by the lock entry.
    Cluster,
}

/// The lock entry an asker fetches its peer by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locked {
    pub url: String,
    /// The `.yiz`'s sha256, which is also the key a vault stores those bytes under.
    pub sha256: String,
}

/// One peer the gathering side decided to ask, and everything its asker needs.
///
/// The query is **already translated**. An asker is handed the peer's own class and property
/// names and never the correspondence, so there is one place that maps one vocabulary onto the
/// other, and it is `.yidam/gathers/<name>.toml` on the gathering side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub gather: String,
    pub peer: String,
    /// The commit every citation into this peer carries.
    pub pin: String,
    /// Where the peer's bundle can be fetched, and what it must hash to. `None` for a peer
    /// installed without a lock entry, which only a local gather asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<Locked>,
    /// RFC-0018, in the peer's classes and properties.
    pub query: String,
    pub class: String,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The rest of the queries, where a class of the query is asked of several of the peer's
    /// (RFC-0086 §9). Each is asked as `query` is, and every answer is this one peer's. Empty,
    /// and not written, for a peer whose maps give one class each, so its ask reads as it did.
    /// An asker that does not know the field drops it, and its record is then refused as one
    /// that answers a different ask.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Asking>,
}

impl Ask {
    /// Every query this peer is asked, `query` first.
    pub fn askings(&self) -> Vec<Asking> {
        let first = Asking {
            query: self.query.clone(),
            class: self.class.clone(),
            answer: self.answer.clone(),
            key: self.key.clone(),
        };
        std::iter::once(first)
            .chain(self.also.iter().cloned())
            .collect()
    }
}

/// The version of [`Asked`]. An asker and its gatherer run one image, so a mismatch is a
/// workflow assembled from two releases, and the peer is refused rather than half-read.
pub const ASKED_VERSION: u32 = 1;

/// What asking one peer produced: the record an asker hands back to the gathering side.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asked {
    pub format_version: u32,
    /// The ask this answers, whole. The gathering side holds it to the plan it derives itself,
    /// so a record answering some other question is refused and not cited.
    pub ask: Ask,
    pub report: PeerReport,
    pub answers: Vec<Answer>,
    /// The sha256 of the `.yiz` the answer was read from, where there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_sha256: Option<String>,
    /// The version of the binary that answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The image it ran in, where the asker's pod was started from a digest reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_digest: Option<String>,
}

impl Asked {
    /// A peer that was not asked after all. It keeps its place in the roll call, with the reason.
    pub(crate) fn refused(ask: &Ask, reason: String, image_digest: Option<String>) -> Self {
        Self {
            format_version: ASKED_VERSION,
            ask: ask.clone(),
            report: PeerReport::not_asked(&ask.peer, Outcome::Refused, reason),
            answers: vec![],
            bundle_sha256: None,
            version: receipt::this_version(),
            image_digest,
        }
    }
}

const PATH_DEPENDENCY: &str = "a path dependency with no rev is a working tree, not a pinned \
                               commit — a citation into it could not say what it quoted; pin it \
                               with `yidam tonpa add <path>@<commit>` or install it as a fetched \
                               bundle";
const PINNED_PATH_ON_CLUSTER: &str = "a pinned path has no bundle an asker can fetch — its copy \
                                      is written from a sibling checkout, which a cluster does \
                                      not have; install it as a fetched bundle";
const NOT_THE_LOCKED_COPY: &str =
    "the copy under .yidam/tonpa/ is not the one tonpa.lock pins — run `yidam tonpa install`";
const NOT_NAMED: &str = "installed, and the gather names no correspondence for it — not asked";
const NOT_INSTALLED: &str = "named by the gather and not installed — declare it in \
                             .yidam/tonpa.toml and run `yidam tonpa install`";
const NO_MANIFEST_COMMIT: &str =
    "its manifest.yml records no commit, so a citation could not be pinned";
const NO_LOCKED_COMMIT: &str =
    "tonpa.lock records no commit for it, so a citation could not be pinned";
const NOT_THE_LOCKED_BUNDLE: &str =
    "the unpacked bundle is not the one tonpa.lock pins — run `yidam tonpa install`";

/// Every peer's name, and for each either an [`Ask`] or the outcome that means it is not asked.
///
/// Names come from the gather, from what is installed (or locked, on a cluster), and from the
/// live path dependencies. A pinned path is installed and locked, so it is named by both of
/// those and planned like a fetched bundle (#2153). Refused, undeclared, missing and unaligned are all decided here, before
/// any peer's bytes are read — so the same pin plans the same roll call wherever it is planned.
pub(crate) fn plan(
    root: &Path,
    name: &str,
    spec: &Spec,
    query: &lang::Query,
    mode: Mode,
) -> Result<(Vec<PeerReport>, Vec<Ask>)> {
    // Refused rather than read as no path dependencies: every peer the file declared would
    // be planned as not installed, and the roll call would be a misreading (#1616).
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    // Refused for the same reason (#1657): on a cluster the roll call is the lock's packages,
    // so an unreadable lock would plan nobody, and locally every peer would read as unlocked.
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    let deps = citations::installed(root)?;
    let locked = |n: &str| lock.packages.iter().find(|p| p.name == n);

    let mut names: BTreeSet<String> = spec.peers.keys().cloned().collect();
    match mode {
        Mode::Local => names.extend(deps.keys().cloned()),
        Mode::Cluster => names.extend(lock.packages.iter().map(|p| p.name.clone())),
    }
    names.extend(
        config
            .dependencies
            .iter()
            .filter(|(_, d)| d.is_live_path())
            .map(|(n, _)| n.clone()),
    );

    let mut peers = Vec::new();
    let mut asks = Vec::new();
    for peer in names {
        let is_path = config
            .dependencies
            .get(&peer)
            .is_some_and(|d| d.is_live_path())
            || deps
                .get(&peer)
                .is_some_and(|d| d.kind == DependencyKind::Path);
        let not = |outcome, why: &str| PeerReport::not_asked(&peer, outcome, why.to_string());
        if is_path {
            peers.push(not(Outcome::Refused, PATH_DEPENDENCY));
            continue;
        }
        if !spec.peers.contains_key(&peer) {
            peers.push(not(Outcome::Undeclared, NOT_NAMED));
            continue;
        }
        // `None`: not there. `Some(None)`: there, and pinned to nothing.
        let pin: Option<Option<String>> = match mode {
            Mode::Local => deps.get(&peer).map(|d| d.pin.clone()),
            Mode::Cluster => locked(&peer).map(|l| l.commit.clone()),
        };
        let pin = match pin {
            None => {
                peers.push(not(Outcome::Missing, NOT_INSTALLED));
                continue;
            }
            Some(None) => {
                let why = match mode {
                    Mode::Local => NO_MANIFEST_COMMIT,
                    Mode::Cluster => NO_LOCKED_COMMIT,
                };
                peers.push(not(Outcome::Refused, why));
                continue;
            }
            Some(Some(pin)) => pin,
        };
        let pinned_path = locked(&peer).is_some_and(|l| l.rev.is_some());
        if pinned_path && matches!(mode, Mode::Cluster) {
            peers.push(not(Outcome::Refused, PINNED_PATH_ON_CLUSTER));
            continue;
        }
        let askings = translate(query, &spec.maps[&peer], spec).and_then(|a| {
            let mut a = a.into_iter().map(|(_, asking)| asking);
            let first = a
                .next()
                .ok_or_else(|| "the maps give no query to ask".to_string())?;
            Ok((first, a.collect::<Vec<_>>()))
        });
        match askings {
            Err(why) => peers.push(not(Outcome::Unaligned, &why)),
            Ok((first, also)) => asks.push(Ask {
                gather: name.to_string(),
                pin,
                // A pinned path's entry has a path for a url and a tree digest for a sha256:
                // not a bundle an asker could fetch, so it is checked where it is asked.
                lock: locked(&peer).filter(|l| l.rev.is_none()).map(|l| Locked {
                    url: l.url.clone(),
                    sha256: l.sha256.clone(),
                }),
                query: first.query,
                class: first.class,
                answer: first.answer,
                key: first.key,
                also,
                peer,
            }),
        }
    }
    Ok((peers, asks))
}

/// Stop where a later yidam wrote the receipt of a peer this gather would ask (#3292).
///
/// Asked once the plan is known, so no peer is asked and no pod starts for an answer that could
/// not be recorded. The proposal for this head is read too, which `--force` replaces. A dry run
/// writes no receipt, so it is not held to this.
fn refuse_later_receipts(root: &Path, name: &str, asks: &[Ask]) -> Result<()> {
    if asks.is_empty() {
        return Ok(());
    }
    let (_, short) = write::head(root)?;
    let names: Vec<String> = ["HEAD".to_string(), branch_for(name, &short)]
        .iter()
        .flat_map(|rev| {
            asks.iter()
                .map(move |ask| format!("{rev}:{}", Receipt::path(&receipt_step(name, &ask.peer))))
        })
        .collect();
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    crate::cmd::run::refuse_later(root, &names, "no peer was asked", &pin)
}

/// Ask one peer from a root where it is unpacked under `.yidam/tonpa/<peer>/`.
///
/// **Never fails.** Every way asking can go wrong is an outcome for this peer; an asker that
/// errored out of the roll call would leave a gather reporting fewer peers than it named, which
/// reads as a consensus it does not have.
pub(crate) fn answer(root: &Path, ask: &Ask, image_digest: Option<String>) -> Asked {
    // A `tonpa.lock` that does not load is this peer's refusal, naming the lock (#1995):
    // read as no dependencies, the peer would be answered as not installed.
    let read = Graph::foreign(root).and_then(|f| Ok((f, citations::installed(root)?)));
    let (foreign, deps) = match read {
        Ok(read) => read,
        Err(e) => return Asked::refused(ask, format!("{e:#}"), image_digest),
    };
    let foreign: Vec<Foreign> = foreign
        .into_iter()
        .filter(|f| f.package == ask.peer)
        .collect();
    answer_from(root, ask, foreign.first(), &deps, image_digest)
}

fn answer_from(
    root: &Path,
    ask: &Ask,
    foreign: Option<&Foreign>,
    deps: &BTreeMap<String, citations::Installed>,
    image_digest: Option<String>,
) -> Asked {
    let refuse = |why: String| Asked::refused(ask, why, image_digest.clone());
    let bundle_sha256 = std::fs::read(
        crate::paths::tonpa_dir(root)
            .join(&ask.peer)
            .join("bundle.yiz"),
    )
    .ok()
    .map(|b| crate::deps::sha256_hex(&b));
    if let Some(l) = &ask.lock {
        if bundle_sha256.as_deref() != Some(l.sha256.as_str()) {
            return refuse(NOT_THE_LOCKED_BUNDLE.into());
        }
    } else {
        // A pinned path is planned with no `Locked` (it has no bundle), and is held to its
        // lock entry here instead, by the digest `tonpa install` wrote it with (#2153).
        let lock = match crate::deps::load_lock(&crate::paths::tonpa_lock_path(root)) {
            Ok(lock) => lock,
            Err(e) => return refuse(format!("{e:#}")),
        };
        let pinned = lock
            .packages
            .iter()
            .find(|p| p.name == ask.peer && p.rev.is_some());
        if let Some(l) = pinned {
            match crate::deps::verify_installed(&ask.peer, &crate::paths::tonpa_dir(root), l) {
                Ok(true) => {}
                Ok(false) => return refuse(NOT_THE_LOCKED_COPY.into()),
                Err(e) => return refuse(format!("{e:#}")),
            }
        }
    }
    let Some(foreign) = foreign else {
        return refuse(NOT_INSTALLED.into());
    };
    match deps.get(&ask.peer).and_then(|d| d.pin.as_deref()) {
        None => return refuse(NO_MANIFEST_COMMIT.into()),
        Some(p) if p != ask.pin => {
            return refuse(format!(
                "its manifest.yml records commit {p}, and the gather was planned against {}",
                ask.pin
            ))
        }
        Some(_) => {}
    }
    let askings = ask.askings();
    let mut parsed = Vec::new();
    for asking in &askings {
        match lang::parse(&asking.query) {
            Ok(q) => parsed.push((q, asking)),
            Err(e) => {
                return refuse(format!(
                    "the translated query `{}` does not parse: {e}",
                    asking.query
                ))
            }
        }
    }
    let (report, answers) = self::ask(foreign, &ask.pin, &parsed, deps);
    Asked {
        format_version: ASKED_VERSION,
        ask: ask.clone(),
        report,
        answers,
        bundle_sha256,
        version: receipt::this_version(),
        image_digest,
    }
}

/// The plan and every asker's record, as one roll call.
pub(crate) struct Settled {
    pub peers: Vec<PeerReport>,
    pub cites: Vec<Cite>,
    pub found: Vec<Disagreement>,
    /// The records of peers that were asked and answered — or said nothing — in name order.
    /// Each gets a receipt.
    pub asked: Vec<Asked>,
}

/// Give every planned ask exactly one outcome, whatever came back for it.
///
/// A plan entry with no record is `refused`, never dropped: on a cluster that is a pod that
/// failed before it could say why, and it stays in the roll call saying so. A record is held
/// to the ask the gathering side planned, and to the peer and pin it was asked about; one that
/// is not is refused rather than cited.
pub(crate) fn settle(
    mut peers: Vec<PeerReport>,
    asks: &[Ask],
    mut records: BTreeMap<String, Asked>,
) -> Settled {
    let mut answers = Vec::new();
    let mut asked = Vec::new();
    for ask in asks {
        let refused = |why: String| Asked::refused(ask, why, None);
        let record = match records.remove(&ask.peer) {
            None => {
                refused("its asker returned no record — it failed before it could say why".into())
            }
            Some(r) if r.format_version != ASKED_VERSION => refused(format!(
                "its asker's record is format_version {}, and this binary reads {ASKED_VERSION}",
                r.format_version
            )),
            Some(r) if r.ask != *ask => {
                refused("its asker's record answers a different ask than this pin plans".into())
            }
            Some(r)
                if r.report.package != ask.peer
                    || r.answers
                        .iter()
                        .any(|a| a.cite.package != ask.peer || a.cite.commit != ask.pin) =>
            {
                refused("its asker's record cites a peer or a commit it was not asked".into())
            }
            Some(r) => r,
        };
        peers.push(record.report.clone());
        if matches!(record.report.outcome, Outcome::Answered | Outcome::Empty) {
            answers.extend(record.answers.iter().cloned());
            asked.push(record);
        }
    }
    peers.sort_by(|a, b| a.package.cmp(&b.package));
    let found = disagreements(&answers);
    let mut cites: Vec<Cite> = answers.into_iter().map(|a| a.cite).collect();
    cites.sort();
    Settled {
        peers,
        cites,
        found,
        asked,
    }
}

/// The plan, asked in this process against what is unpacked here.
fn survey(
    root: &Path,
    name: &str,
    spec: &Spec,
    query: &lang::Query,
    dry_run: bool,
) -> Result<Settled> {
    let (peers, asks) = plan(root, name, spec, query, Mode::Local)?;
    if !dry_run {
        refuse_later_receipts(root, name, &asks)?;
    }
    let deps = citations::installed(root)?;
    let foreign: BTreeMap<String, Foreign> = Graph::foreign(root)?
        .into_iter()
        .map(|f| (f.package.clone(), f))
        .collect();
    let records = asks
        .iter()
        .map(|a| {
            (
                a.peer.clone(),
                answer_from(root, a, foreign.get(&a.peer), &deps, None),
            )
        })
        .collect();
    Ok(settle(peers, &asks, records))
}

// ── landing ───────────────────────────────────────────────────────────────────

/// The node file a question is written as. Serialised through serde so a label with a colon
/// or a quote in it cannot break the YAML.
#[derive(Serialize)]
struct QuestionNode<'a> {
    class: &'a str,
    label: String,
    description: String,
    cites: &'a [Cite],
}

/// The account of who was asked, written into every landed node: absence is part of the
/// answer, and a reader of the node alone must be able to see it.
fn roll_call(peers: &[PeerReport]) -> String {
    let mut out = String::new();
    for p in peers {
        let _ = write!(out, "\n- {}: {}", p.package, p.outcome.as_str());
        if p.outcome == Outcome::Answered {
            let _ = write!(out, " ({} cited)", p.cited);
        }
        if let Some(r) = &p.reason {
            let _ = write!(out, " — {r}");
        }
    }
    out
}

/// One commit's worth of a gather: the question node it opens, and every file it adds.
pub(crate) struct Draft {
    /// The node's repo-relative path.
    pub path: String,
    /// `(repo-relative path, content)`, the node first. The first draft also carries every
    /// peer's receipt, so the receipts land with the question that cites them.
    pub files: Vec<(String, String)>,
    pub subject: String,
}

/// Where a gather's receipt for one peer is written: `.yidam/runs/gather/<name>/<peer>.yml`.
pub fn receipt_step(name: &str, peer: &str) -> String {
    format!("gather/{name}/{peer}")
}

/// A receipt for one peer's answer (#1217): what it was asked from, and what answered.
///
/// A gather is a connector in RFC-0026's sense — its answer depends on bytes this repository
/// does not hold — so its receipt records the peer's bundle by digest beside the gather spec
/// that planned the ask. Two runs over the same pins give the same input state; a new binary
/// or a new image does not, by the rule [`Receipt`] states, change it.
///
/// Where all that differs from the `committed` one is a file this run left alone, that one stands.
/// It is true of the run that wrote it, and a gather with nothing else to say lands nothing.
fn peer_receipt(
    name: &str,
    spec: &Spec,
    asked: &Asked,
    outputs: Vec<File>,
    committed: Option<&Committed>,
) -> Result<String> {
    let peer = &asked.ask.peer;
    let spec_path = format!(".yidam/gathers/{name}.toml");
    let cap = Capability {
        kind: Kind::Connector,
        run: Run::Argv(vec!["yidam".into(), "gather".into(), name.into()]),
        reads: vec![spec_path.clone(), format!(".yidam/tonpa/{peer}/**")],
        writes: vec![format!(
            ".yidam/corpus/{}/gather-{name}*.yml",
            spec.lands_as
        )],
        verb: "open".into(),
        after: vec![],
        ageing_days: None,
        cluster: None,
        stamps_input_commit: vec![],
        pass_env: vec![],
        deadline_seconds: None,
    };
    let mut files = vec![File {
        path: spec_path,
        sha256: spec.digest.clone(),
    }];
    if let Some(sha) = &asked.bundle_sha256 {
        files.push(File {
            path: format!(".yidam/tonpa/{peer}/bundle.yiz"),
            sha256: sha.clone(),
        });
    }
    let config_sha256 = receipt::sha256(b"");
    let input_state =
        Receipt::input_state(&cap, &spec.digest, &config_sha256, &files, None, None, None)?;
    let mut receipt = Receipt {
        format_version: receipt::FORMAT_VERSION,
        step: receipt_step(name, peer),
        kind: "gather",
        verb: cap.verb.clone(),
        run: cap.run.clone(),
        input_state,
        input: Input {
            commit: asked.ask.pin.clone(),
            manifest_sha256: spec.digest.clone(),
            config_sha256,
            reads: cap.reads.clone(),
            files,
            resolved_graph_sha256: None,
            script_sha256: None,
            tables_sha256: None,
        },
        writes: cap.writes.clone(),
        outputs,
        model: None,
        version: asked.version.clone(),
        config: None,
        image_digest: asked.image_digest.clone(),
    };
    let to_yaml = |receipt: &Receipt, earlier_outputs: &[File]| {
        yidam_core::yaml::to_string(&PeerReceipt {
            receipt,
            earlier_outputs,
        })
        .context("serializing the receipt")
    };
    let Some(committed) = committed else {
        return to_yaml(&receipt, &[]);
    };
    let holds = |files: &[File], f: &File| files.iter().any(|h| h.path == f.path);
    let mut earlier: Vec<File> = Vec::new();
    for f in committed.wrote() {
        if !holds(&receipt.outputs, f) && !holds(&earlier, f) {
            earlier.push(f.clone());
        }
    }
    let text = to_yaml(&receipt, &earlier)?;
    let nothing_new = receipt.outputs.iter().all(|f| {
        let same = |c: &File| c.path == f.path && c.sha256 == f.sha256;
        committed.outputs.iter().any(same)
    });
    receipt.outputs = committed.outputs.clone();
    match nothing_new && to_yaml(&receipt, &committed.earlier)? == committed.text {
        true => Ok(committed.text.clone()),
        false => Ok(text),
    }
}

/// A gather's receipt as it is written: the record every step has, and one key of its own.
///
/// A reader that does not know the key ignores it, so it is not a new `format_version`.
#[derive(Serialize)]
struct PeerReceipt<'a> {
    #[serde(flatten)]
    receipt: &'a Receipt,
    /// The files that earlier runs wrote and this one did not, by the digest they were last
    /// written with (#3375). Without it, the run after one that left a file alone would find
    /// nothing that says the gather wrote it.
    #[serde(skip_serializing_if = "<[File]>::is_empty")]
    earlier_outputs: &'a [File],
}

/// A receipt of this gather as a commit holds it.
struct Committed {
    text: String,
    outputs: Vec<File>,
    earlier: Vec<File>,
}

impl Committed {
    /// Every file it says the gather wrote, in that run or before it.
    fn wrote(&self) -> impl Iterator<Item = &File> {
        self.outputs.iter().chain(&self.earlier)
    }
}

/// Every receipt of the gather `name` at `base`, by path. A peer it no longer asks has one too.
fn committed_receipts(root: &Path, name: &str, base: &str) -> Result<BTreeMap<String, Committed>> {
    #[derive(Deserialize)]
    struct Earlier {
        #[serde(default)]
        earlier_outputs: Vec<File>,
    }
    let listed = crate::git::Git::new(root)
        .args(["ls-tree", "-r", "--name-only"])
        .rev(base)
        .paths([format!("{RECEIPTS}{name}")])
        .nul_fields()?;
    let names: Vec<String> = listed.iter().map(|p| format!("{base}:{p}")).collect();
    let mut held = crate::cmd::lint::history::files_at(root, &names)?;
    Ok(listed
        .into_iter()
        .zip(&names)
        .filter_map(|(path, at)| {
            let text = held.remove(at)?;
            let outputs = Receipt::landed(&text)?.outputs;
            let earlier = yidam_core::yaml::from_str::<Earlier>(&text).ok()?;
            let committed = Committed {
                text,
                outputs,
                earlier: earlier.earlier_outputs,
            };
            Some((path, committed))
        })
        .collect())
}

/// The longest file name a disagreement is given, `.yml` included.
///
/// A file system takes 255 characters in one name. Windows takes 260 in a whole path unless it is
/// told otherwise, so this leaves 100 for the directories above.
const LONGEST_FILE_NAME: usize = 160;

/// The file name of the disagreement over `key` (#3315).
///
/// It is a function of the gather and the key alone. A suffix given only on a collision would move
/// a question to another file on the day a second key began to disagree.
///
/// A key that is its own slug is named by it. Any other lost something on the way to a name, as
/// `C`, `C++` and `C#` did when all three were `c`, so its name ends in a hash of the exact key.
fn question_file(name: &str, key: &str) -> String {
    use crate::slug::{slug, Cap};
    let plain = format!("gather-{name}-{key}.yml");
    if slug(key, Cap::None, "key") == key && plain.len() <= LONGEST_FILE_NAME {
        return plain;
    }
    let hash = &crate::deps::sha256_hex(key.as_bytes())[..12];
    let around = format!("gather-{name}--{hash}.yml").len();
    let readable = slug(
        key,
        Cap::Word(LONGEST_FILE_NAME.saturating_sub(around)),
        "key",
    );
    format!("gather-{name}-{readable}-{hash}.yml")
}

/// What [`draft`] writes before the gather's name in every node's description. Every release that
/// could gather wrote it, so [`refuse_anothers_files`] reads a file's gather from it.
const GATHERED_BY: &str = "Gathered by `yidam gather ";

/// Stop where `base` holds a file that another gather wrote and this one would replace (#3315).
///
/// Two gathers can share a file name: `peaks` with a key `c`, and `peaks-c`. The description says
/// which gather wrote a file. Where a person rewrote it, the receipts at `base` that list the file
/// say. A file neither one speaks for is a person's own, and the proposal shows that it changes.
fn refuse_anothers_files(
    root: &Path,
    name: &str,
    base: &str,
    questions: &[Question],
    held: &HashMap<String, String>,
) -> Result<()> {
    for q in questions {
        let Some(text) = held.get(&format!("{base}:{}", q.path)) else {
            continue;
        };
        let wrote = match gathered_by(text) {
            Some(gather) => BTreeSet::from([gather]),
            None => receipted_by(root, base, &q.path)?,
        };
        if wrote.contains(name) {
            continue;
        }
        if let Some(other) = wrote.first() {
            bail!(
                "the gather `{other}` wrote {path}, and the gather `{name}` would replace it. \
                 Nothing was written.\n  Rename `.yidam/gathers/{name}.toml` so that its files \
                 get other names, and run it again.\n  If `{name}` is the new name of `{other}`, \
                 write `{name}` in that file's description instead.",
                path = q.path
            );
        }
    }
    Ok(())
}

/// Where every gather's receipts are, one directory for each.
const RECEIPTS: &str = ".yidam/runs/gather/";

/// The gather a question's description says wrote it.
fn gathered_by(text: &str) -> Option<String> {
    let description = crate::parse::parse_instance(text).description?;
    let (_, after) = description.split_once(GATHERED_BY)?;
    Some(after.split_once('`')?.0.to_string())
}

/// The gathers whose receipts at `base` list `path` among what they wrote.
fn receipted_by(root: &Path, base: &str, path: &str) -> Result<BTreeSet<String>> {
    let out = crate::git::Git::new(root)
        .args(["grep", "--full-name", "--name-only", "-F", "-e", path, base])
        .paths_from_top([RECEIPTS])
        .output()?;
    // `git grep` exits 1 when it finds nothing, which is an answer. Any other failure is not.
    if !matches!(out.status.code(), Some(0 | 1)) {
        bail!(
            "`git grep` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| Some(line.split_once(RECEIPTS)?.1.split_once('/')?.0.to_string()))
        .collect())
}

/// The questions whose file at `base` is not what this gather last wrote there (#3375).
///
/// The receipts hold the digest of each file they list, so the bytes decide, and not a label or a
/// description, which a person may have kept or rewritten. A file that no receipt lists is not
/// answered for here: it is proposed over, for review.
fn changed_since(
    root: &Path,
    base: &str,
    questions: &[Question],
    held: &HashMap<String, String>,
    receipts: &BTreeMap<String, Committed>,
) -> Vec<String> {
    let mut wrote: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for f in receipts.values().flat_map(Committed::wrote) {
        wrote.entry(&f.path).or_default().insert(&f.sha256);
    }
    let changed = |q: &&Question| {
        let Some(digests) = wrote.get(q.path.as_str()) else {
            return false;
        };
        let at = format!("{base}:{}", q.path);
        match held.get(&at) {
            Some(text) => {
                let now = receipt::sha256(text.as_bytes());
                *text != q.content && !digests.contains(now.as_str())
            }
            // Removed, or not UTF-8, which nothing here ever wrote.
            None => crate::git::Git::new(root)
                .args(["cat-file", "-e"])
                .rev(at)
                .succeeded(),
        }
    };
    questions
        .iter()
        .filter(changed)
        .map(|q| q.path.clone())
        .collect()
}

/// A question this gather asks, as the node that would hold it.
struct Question {
    /// The node's repo-relative path.
    path: String,
    content: String,
    /// Its label, which is the subject of the commit that opens it.
    subject: String,
    /// The peers it cites.
    cited: BTreeSet<String>,
}

/// Every question the answers give: the one the spec asks, then one for each disagreement.
fn questions(name: &str, spec: &Spec, settled: &Settled) -> Result<Vec<Question>> {
    let dir = format!(".yidam/corpus/{}", spec.lands_as);
    let asked = format!(
        "{GATHERED_BY}{name}`. Each answer below is cited, not imported: nothing \
         was merged and no claim was re-tagged. Peers:{}",
        roll_call(&settled.peers)
    );
    let mut nodes = Vec::new();
    let label = format!("? {}", spec.question.trim());
    let node = QuestionNode {
        class: &spec.lands_as,
        label: label.clone(),
        description: asked.clone(),
        cites: &settled.cites,
    };
    nodes.push(Question {
        path: format!("{dir}/gather-{name}.yml"),
        content: yidam_core::yaml::to_string(&node)?,
        subject: label,
        cited: settled.cites.iter().map(|c| c.package.clone()).collect(),
    });
    for d in &settled.found {
        let packages: BTreeSet<&str> = d.answers.iter().map(|c| c.package.as_str()).collect();
        let label = format!(
            "? {} disagree on {} for {} = {}",
            packages.iter().copied().collect::<Vec<_>>().join(", "),
            spec.answer,
            spec.key.as_deref().unwrap_or("key"),
            d.key
        );
        let node = QuestionNode {
            class: &spec.lands_as,
            label: label.clone(),
            description: format!(
                "The peers cited here give different answers under one key, and this corpus \
                 does not decide between them. {asked}"
            ),
            cites: &d.answers,
        };
        nodes.push(Question {
            path: format!("{dir}/{}", question_file(name, &d.key)),
            content: yidam_core::yaml::to_string(&node)?,
            subject: label,
            cited: packages.into_iter().map(str::to_string).collect(),
        });
    }
    // A key can be spelled as the name another key's hash gives it. Nothing else brings two here.
    let mut paths = BTreeSet::new();
    if let Some(q) = nodes.iter().find(|q| !paths.insert(&q.path)) {
        bail!(
            "two disagreements would both be written as `{}`, so nothing was written",
            q.path
        );
    }
    Ok(nodes)
}

/// What a gather proposes on top of a commit, and what it found there and left alone.
struct Proposal {
    /// One per commit, with every receipt in the first. Empty where every question was left.
    drafts: Vec<Draft>,
    /// The files [`changed_since`] names.
    left: Vec<String>,
}

/// Every node this gather lands on `base`, once each file there may be replaced.
fn draft(root: &Path, name: &str, base: &str, spec: &Spec, settled: &Settled) -> Result<Proposal> {
    let mut questions = questions(name, spec, settled)?;
    let names: Vec<String> = questions
        .iter()
        .map(|q| format!("{base}:{}", q.path))
        .collect();
    let held = crate::cmd::lint::history::files_at(root, &names)?;
    refuse_anothers_files(root, name, base, &questions, &held)?;
    let committed = committed_receipts(root, name, base)?;
    let left = changed_since(root, base, &questions, &held, &committed);
    questions.retain(|q| !left.contains(&q.path));

    let mut receipts = Vec::new();
    for a in &settled.asked {
        let outputs = questions
            .iter()
            .filter(|q| q.cited.contains(&a.ask.peer))
            .map(|q| File {
                path: q.path.clone(),
                sha256: receipt::sha256(q.content.as_bytes()),
            })
            .collect();
        let path = Receipt::path(&receipt_step(name, &a.ask.peer));
        let text = peer_receipt(name, spec, a, outputs, committed.get(&path))?;
        receipts.push((path, text));
    }
    let mut drafts: Vec<Draft> = questions
        .into_iter()
        .map(|q| Draft {
            files: vec![(q.path.clone(), q.content)],
            path: q.path,
            subject: q.subject,
        })
        .collect();
    if let Some(first) = drafts.first_mut() {
        first.files.extend(receipts);
    }
    Ok(Proposal { drafts, left })
}

pub fn branch_for(name: &str, short_head: &str) -> String {
    format!("propose/gather/{name}/{short_head}")
}

fn tree_of(root: &Path, rev: &str) -> Option<String> {
    write::git(root, None, &["rev-parse", &format!("{rev}^{{tree}}")], None).ok()
}

/// The tree after each draft, built on `base` in a temporary index.
fn trees(root: &Path, base: &str, drafts: &[Draft]) -> Result<Vec<String>> {
    let scratch = TempIndex::new(root, "gather")?;
    let index = scratch.path().to_path_buf();
    write::git(root, Some(&index), &["read-tree", base], None)?;
    let mut trees = Vec::new();
    for d in drafts {
        for (path, content) in &d.files {
            let blob = write::git(
                root,
                Some(&index),
                &["hash-object", "-w", "--stdin"],
                Some(content),
            )?;
            write::git(
                root,
                Some(&index),
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("100644,{blob},{path}"),
                ],
                None,
            )?;
        }
        trees.push(write::git(root, Some(&index), &["write-tree"], None)?);
    }
    Ok(trees)
}

/// One `open:` commit per draft on top of `base`. Full shas, oldest first.
fn chain(
    root: &Path,
    name: &str,
    base: &str,
    short: &str,
    drafts: &[Draft],
    trees: &[String],
) -> Result<Vec<String>> {
    let mut parent = base.to_string();
    let mut commits = Vec::new();
    for (d, tree) in drafts.iter().zip(trees) {
        let message = format!(
            "open: {}\n\nGathered by `yidam gather {name}`: {}\n\nNothing was imported and no \
             claim was merged — every answer is a `cites:` entry pinned to the peer's \
             commit.\n\nProposed-from: {short}\n",
            d.subject, d.path
        );
        let sha = write::commit_tree(root, tree, &parent, &message, who().pair())?;
        commits.push(sha.clone());
        parent = sha;
    }
    Ok(commits)
}

fn receipts_of(drafts: &[Draft]) -> Vec<String> {
    drafts
        .iter()
        .flat_map(|d| d.files.iter().skip(1).map(|(p, _)| p.clone()))
        .collect()
}

/// One `open:` commit per question node, on `propose/gather/<name>/<head>`.
///
/// **Unchanged is a result, not a refusal.** The tree is built first; if HEAD or the branch
/// already holds exactly it, nothing is committed and no ref moves — a repeat gather over
/// peers that have not moved writes nothing. A branch holding something *else* is refused
/// unless `force`, for the reason `propose` refuses: it may be somebody's review in progress.
///
/// **The refusal is the write, not the check before it** (#2216). The branch is read once, as
/// a sha, and the ref moves only if it still stands there — under `force`, the branch a person
/// could see and not one written since. A writer that arrived in between and wrote this same
/// tree is the unchanged result; one that wrote another tree is the refusal the check gives.
///
/// **A new head is held to `[cluster] max_open_proposals`** (#2225), as every other writer of a
/// `propose/*` head is: it counts against the cap, so it is refused at the cap.
///
/// Where every question was left there is nothing to propose, and so no branch.
fn land(root: &Path, name: &str, proposal: Proposal, force: bool) -> Result<Landed> {
    let Proposal { drafts, left } = proposal;
    let drafts = drafts.as_slice();
    let (full, short) = write::head(root)?;
    let branch = branch_for(name, &short);
    let nodes: Vec<String> = drafts.iter().map(|d| d.path.clone()).collect();
    let receipts = receipts_of(drafts);
    let unchanged = |branch: String| Landed {
        branch,
        commits: vec![],
        nodes: nodes.clone(),
        left: left.clone(),
        receipts: receipts.clone(),
        unchanged: true,
    };
    if drafts.is_empty() {
        return Ok(unchanged(branch));
    }

    let trees = trees(root, "HEAD", drafts)?;
    let last = trees.last().cloned().unwrap_or_default();
    let standing = write::branch_tip(root, &branch);
    let existing = standing.as_deref().and_then(|sha| tree_of(root, sha));
    if tree_of(root, "HEAD").as_deref() == Some(&last) || existing.as_deref() == Some(&last) {
        return Ok(unchanged(branch));
    }
    if existing.is_some() && !force {
        bail!("{}", holds_another_answer(&branch));
    }
    write::require_room(root, &branch)?;

    let commits = chain(root, name, &full, &short, drafts, &trees)?;
    let tip = commits.last().cloned().unwrap_or(full);
    match write::swap_branch(root, &branch, &tip, standing.as_deref())? {
        write::Swap::Moved => {}
        write::Swap::Lost { now } => {
            if write::holds_tree(root, now.as_deref(), &last) {
                return Ok(unchanged(branch));
            }
            bail!("{}", holds_another_answer(&branch));
        }
    }
    if standing.is_none() {
        write::settle_room(root, &branch, &tip)?;
    }
    Ok(Landed {
        branch,
        commits: commits.iter().map(|c| write::short_of(root, c)).collect(),
        nodes,
        left: left.clone(),
        receipts,
        unchanged: false,
    })
}

/// The refusal of a gather branch that holds something else: from the check, and from a
/// write that lost the race to it.
fn holds_another_answer(branch: &str) -> String {
    format!(
        "{branch} already exists and holds a different answer — the peers moved, or it was \
         edited.\n  Review it with `git log --reverse HEAD..{branch}`, delete it, or re-run \
         with --force to replace it."
    )
}

/// A gather on a cluster, from the gathering pod's clone at `input` (#1217).
///
/// Plans from `tonpa.lock` and settles against the askers' records, then commits on `input`
/// without moving any ref: the tip is shipped through the vault, and the lander alone pushes
/// it. `None` for the tip when nothing answered, or when `input` already holds exactly this
/// tree — the repeat run over pins that have not moved.
pub(crate) fn gather_at(
    root: &Path,
    name: &str,
    input: &str,
    records: BTreeMap<String, Asked>,
) -> Result<(GatherReport, Option<String>)> {
    let local = Graph::load(root);
    let (spec, query) = load(root, name, &local)?;
    let (peers, asks) = plan(root, name, &spec, &query, Mode::Cluster)?;
    refuse_later_receipts(root, name, &asks)?;
    let settled = settle(peers, &asks, records);
    let short = write::short_of(root, input);
    let mut tip = None;
    let landed = if settled.cites.is_empty() {
        None
    } else {
        let Proposal { drafts, left } = draft(root, name, input, &spec, &settled)?;
        let trees = trees(root, input, &drafts)?;
        let unchanged = drafts.is_empty() || trees.last() == tree_of(root, input).as_ref();
        let commits = if unchanged {
            vec![]
        } else {
            chain(root, name, input, &short, &drafts, &trees)?
        };
        tip = commits.last().cloned();
        Some(Landed {
            branch: branch_for(name, &short),
            commits: commits.iter().map(|c| write::short_of(root, c)).collect(),
            nodes: drafts.iter().map(|d| d.path.clone()).collect(),
            left,
            receipts: receipts_of(&drafts),
            unchanged,
        })
    };
    Ok((report(name, &spec, settled, landed, false), tip))
}

/// The plan alone, from the gathering pod's clone — who is asked, and what.
pub(crate) fn plan_at(root: &Path, name: &str) -> Result<(Vec<PeerReport>, Vec<Ask>)> {
    let local = Graph::load(root);
    let (spec, query) = load(root, name, &local)?;
    let (peers, asks) = plan(root, name, &spec, &query, Mode::Cluster)?;
    refuse_later_receipts(root, name, &asks)?;
    Ok((peers, asks))
}

fn report(
    name: &str,
    spec: &Spec,
    settled: Settled,
    landed: Option<Landed>,
    dry_run: bool,
) -> GatherReport {
    GatherReport {
        kind: "gather",
        gather: name.to_string(),
        question: spec.question.trim().to_string(),
        query: spec.query.clone(),
        peers: settled.peers,
        cites: settled.cites,
        disagreements: settled.found,
        landed,
        dry_run,
    }
}

// ── the command ───────────────────────────────────────────────────────────────

pub fn gather(opts: Options) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    let report = run(&root, &opts)?;
    crate::report::finish(&root, opts.format, report, |r| println!("{}", render(r)))
}

pub(crate) fn run(root: &Path, opts: &Options) -> Result<GatherReport> {
    require_yidam_repo(root)?;
    crate::projection::refuse_if_projection(root, "gather")?;
    write::require_committed_corpus(root)?;
    let local = Graph::load(root);
    let (spec, query) = load(root, &opts.name, &local)?;
    let settled = survey(root, &opts.name, &spec, &query, opts.dry_run)?;

    let landed = match opts.dry_run || settled.cites.is_empty() {
        true => None,
        false => {
            let proposal = draft(root, &opts.name, "HEAD", &spec, &settled)?;
            Some(land(root, &opts.name, proposal, opts.force)?)
        }
    };
    Ok(report(&opts.name, &spec, settled, landed, opts.dry_run))
}

pub fn render(r: &GatherReport) -> String {
    let mut out = format!(
        "gather {} — ? {}\n  query: {}\n",
        r.gather, r.question, r.query
    );
    for p in &r.peers {
        let _ = write!(out, "\n  {:<10} {}", p.outcome.as_str(), p.package);
        if let Some(asked) = &p.asked {
            let _ = write!(out, "  asked {asked}");
        }
        if p.outcome == Outcome::Answered {
            let _ = write!(out, "  {} matched, {} cited", p.matched, p.cited);
        }
        if let Some(reason) = &p.reason {
            let _ = write!(out, "\n             {reason}");
        }
        if !p.unquotable.is_empty() {
            let _ = write!(
                out,
                "\n             not quotable verbatim: {}",
                p.unquotable.join(", ")
            );
        }
    }
    out.push('\n');
    for d in &r.disagreements {
        let packages: BTreeSet<&str> = d.answers.iter().map(|c| c.package.as_str()).collect();
        let _ = write!(
            out,
            "\n  disagree on {}: {}",
            d.key,
            packages.into_iter().collect::<Vec<_>>().join(", ")
        );
    }
    match (&r.landed, r.dry_run, r.cites.is_empty()) {
        (_, true, _) => out.push_str("\n  dry run — nothing written"),
        (None, _, true) => out.push_str("\n  no peer answered — nothing to land"),
        (Some(l), _, _) if l.nodes.is_empty() => {
            out.push_str("\n  unchanged — there is nothing else to propose");
        }
        (Some(l), _, _) if l.unchanged => {
            let _ = write!(
                out,
                "\n  unchanged — {} already holds this answer",
                l.branch
            );
        }
        (Some(l), _, _) => {
            let _ = write!(
                out,
                "\n  {} commit(s) on {} — review with `git log --reverse HEAD..{}`",
                l.commits.len(),
                l.branch,
                l.branch
            );
        }
        (None, _, _) => {}
    }
    if let Some(left) = left_alone(r) {
        let _ = write!(out, "\n\n{left}");
    }
    out
}

/// Which files the gather left as they are, and how to get a question back all the same.
pub(crate) fn left_alone(r: &GatherReport) -> Option<String> {
    let left = &r.landed.as_ref()?.left;
    (!left.is_empty()).then(|| {
        format!(
            "  changed since this gather wrote them, so left alone:\n    {}\n  To ask a \
             question again, remove its file, commit that, and run `yidam gather {}`.",
            left.join("\n    "),
            r.gather
        )
    })
}

/// This file's keys, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::*;
    use crate::file_keys::File;
    use crate::tiers::Kind as Key;

    const FULL: &str = r#"
question = "Which papers?"
query = "paper"
answer = "venue"
key = "doi"
lands_as = "question"

[peers.up]
classes = { paper = ["submission"] }
properties = { venue = "journal" }
relationships = { by = { relationship = "written-by", direction = "same" } }
"#;

    pub(crate) fn file() -> File {
        File::toml::<Spec>(Key::Gather, ".yidam/gathers/<name>.toml", FULL)
            .reader("Spec::parse", |text| {
                drop(Spec::parse(text).expect("it parses"))
            })
    }
}
