//! `yidam vault push`: upload what the corpus names and the vault lacks.
//!
//! The entry function, its plan, its walk, the renderers and the summary, with their tests.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::{
    cache, configured, group, heading, plan, scope, verdict_key, Aside, Log, Routed, SelectArgs,
    Stores, Transport,
};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, Vaults};
use anyhow::{bail, Context as _, Result};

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
            crate::stderr::log_line!("  not cached, nothing to send: {} ({})", a.hash, a.rel);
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

pub(super) fn push(
    at: Option<&Path>,
    dry_run: bool,
    select: &SelectArgs,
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
    let private = vault::read_private_paths(&root).context("refusing to push to a vault")?;
    let select = select.selection(&root, artifact)?;
    let planned = plan(&root, &vaults, &select, only)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::tests::{named, quiet, vaults, Fake};
    use super::super::KEPT_LOCAL;

    // ── push through a fake transport (#1643) ────────────────────────────────

    /// A guard that refuses every artifact whose record path contains `word`.
    fn refusing(word: &'static str) -> impl FnMut(&vault::Named) -> Result<Option<String>> {
        move |a| Ok(a.rel.contains(word).then(|| format!("{word} is refused")))
    }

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
}
