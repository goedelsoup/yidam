//! `yidam vault get`: fetch one artifact by content address, from the cache or else a vault.
//!
//! The entry function, its plan, its route, the fetch, the renderers and `first_line`, with their
//! tests.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::{cache, configured, fetch_into, Log, Stores, Transport};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Cache, ContentHash, Route, Vaults};

/// Fetch one artifact by content address.
pub(super) fn get(at: Option<&Path>, sha256: &str, out: Option<&Path>) -> Result<()> {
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
        fetch_into(store.as_ref(), cache, hash, false, |got| {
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
        GetStep::Fetched { .. } | GetStep::Held | GetStep::Passed(_) => {
            crate::stderr::log_line!("{text}")
        }
    }
}

/// The first line of an error, for a message that has its own structure.
fn first_line(e: &anyhow::Error) -> String {
    e.to_string().lines().next().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::tests::{abc, cfg, files_under, h8, named, two_vaults, vaults, Fake, Faulty};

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
}
