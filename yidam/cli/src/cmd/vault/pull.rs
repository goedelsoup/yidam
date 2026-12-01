//! `yidam vault pull`: fetch what the corpus names and the cache lacks.
//!
//! The entry function, its plan, its walk, the renderers and the summary, with their tests.

use std::path::Path;

use super::{
    cache, configured, fetch_into, group, plan, scope, Aside, Log, Routed, Stores, Transport,
    KEPT_LOCAL,
};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, Vaults};
use anyhow::{bail, Result};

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

pub(super) fn pull(at: Option<&Path>, only: Option<&str>) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    use super::super::tests::{files_under, h8, named, quiet, two_vaults, Fake};
    use super::super::{Dest, NO_ROUTE};
    use crate::vault::ContentHash;

    // ── pull through a fake transport (#1643) ────────────────────────────────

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
}
