//! `yidam vault status`: what the corpus names, where each artifact goes, and where it is.
//!
//! The entry function, its plan, the ask, the outcome and the renderers, with their tests.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Result};

use super::{
    cache, configured, group, heading, plan, scope, Log, Routed, SelectArgs, Stores, Transport,
};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash, Vaults, Verdict};

pub(super) fn status(
    at: Option<&Path>,
    remote: bool,
    select: &SelectArgs,
    only: Option<&str>,
) -> Result<()> {
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let cache = cache()?;
    let vaults = configured(&root)?;
    if remote && vaults.is_empty() {
        bail!("`--remote` needs a vault, and this repository declares none.");
    }
    let select = select.selection(&root, None)?;
    let planned = plan(&root, &vaults, &select, only)?;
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
            return Err(crate::report::GateFailed::saying(format!(
                "{mismatched} cached {} the digest the corpus records.",
                if mismatched == 1 {
                    "artifact does not match"
                } else {
                    "artifacts do not match"
                }
            ))
            .into());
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

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::tests::{named, quiet, vaults, Fake};
    use super::super::Dest;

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
}
