//! `yidam vault list`: the stores this repository declares, what each holds, and who can read it.
//!
//! The entry function, its plan, the open, the renderers and the empty-configuration text, with
//! their tests.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;

use super::{cache, configured, plan, Dest, Log, Opened, Routed, Selection, Stores, Transport};
use crate::paths::{require_yidam_repo, resolve_root};
use crate::vault::{self, Vaults};

pub(super) fn list(at: Option<&Path>) -> Result<()> {
    let cache = cache()?;
    let root = resolve_root(at)?;
    require_yidam_repo(&root)?;
    let vaults = configured(&root)?;
    if vaults.is_empty() {
        print!("{}", list_unconfigured(cache.root()));
        return Ok(());
    }

    // What actually routes where, rather than what each vault claims. The two differ wherever
    // a record names a vault itself, and the claim alone would not show that.
    let routed = plan(&root, &vaults, &Selection::all(), None).unwrap_or_default();
    let plan = plan_list(&vaults, &routed);
    open_list(&plan, &Stores, &mut render_list_step);
    println!("{}", list_cache_line(cache.root()));
    Ok(())
}

// ── list: decide, then open, then say (#1643) ────────────────────────────────
//
// The same three steps as a status. A **plan** says which vaults are listed and how many
// artifacts the corpus routes to each; it reads nothing but the configuration and what the
// corpus names. An **open** is the only code in this path that opens a store, and it says
// whether each one opened as a value, handed on as each vault is done. **Rendering** prints
// each vault's block as it is handed on, and then the cache.

/// What a `vault list` lists, settled before any store is opened.
struct ListPlan<'a> {
    /// Every declared vault, in name order.
    vaults: Vec<VaultList<'a>>,
}

/// One declared vault, and what the corpus routes to it.
struct VaultList<'a> {
    name: &'a str,
    cfg: &'a vault::VaultConfig,
    /// How many artifacts the corpus routes here, by record or by kind.
    routed: usize,
}

/// Count what routes to each declared vault. Reads nothing; opens nothing.
fn plan_list<'a>(vaults: &'a Vaults, routed: &[Routed]) -> ListPlan<'a> {
    ListPlan {
        vaults: vaults
            .iter()
            .map(|(name, cfg)| VaultList {
                name,
                cfg,
                routed: routed
                    .iter()
                    .filter(|r| matches!(&r.dest, Dest::Vault(v) if v == name))
                    .count(),
            })
            .collect(),
    }
}

/// One vault a `vault list` has opened: what it declares, what routes to it, and whether its
/// store opened.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListStep {
    name: String,
    url: String,
    audience: String,
    holds: String,
    routed: usize,
    store: Opened,
}

/// Open each vault's store in name order and hand on what each declares and whether it opened.
///
/// Whether the store can actually be opened is worth knowing here, because the alternative is
/// learning it from the first `get` that needed it. A store that cannot be opened is reported,
/// not fatal: the vaults after it are still opened.
fn open_list(
    plan: &ListPlan<'_>,
    transport: &dyn Transport,
    emit: &mut dyn FnMut(&ListStep),
) -> Vec<ListStep> {
    let mut log = Log::new(emit);
    for v in &plan.vaults {
        let store = match transport.open(v.name, v.cfg) {
            Ok(_) => Opened::Ready,
            Err(e) => Opened::Unusable(e.to_string()),
        };
        log.push(ListStep {
            name: v.name.to_string(),
            url: v.cfg.url.clone(),
            audience: v.cfg.audience().to_string(),
            holds: v.cfg.holds_display(),
            routed: v.routed,
            store,
        });
    }
    log.steps
}

/// The block a vault's step prints, every newline included: the name, what it declares, what
/// routes to it, whether its store opened, and a blank line under it.
///
/// The url is already on its own line, so the store line says only whether it worked — and
/// when it did not, says why, at the width the rest of the block uses.
fn list_step_text(step: &ListStep) -> String {
    let mut out = String::new();
    let n = step.routed;
    let _ = writeln!(out, "{}", step.name);
    let _ = writeln!(out, "  url       {}", step.url);
    let _ = writeln!(out, "  audience  {}", step.audience);
    let _ = writeln!(out, "  holds     {}", step.holds);
    let _ = writeln!(
        out,
        "  routed    {n} artifact{} the corpus names",
        if n == 1 { "" } else { "s" }
    );
    match &step.store {
        Opened::Ready => {
            let _ = writeln!(out, "  store     ready");
        }
        Opened::Unusable(why) => {
            let mut lines = why.lines();
            let _ = writeln!(
                out,
                "  store     unusable — {}",
                lines.next().unwrap_or_default()
            );
            for rest in lines {
                let _ = writeln!(out, "            {}", rest.trim());
            }
        }
    }
    let _ = writeln!(out);
    out
}

fn render_list_step(step: &ListStep) {
    print!("{}", list_step_text(step));
}

/// The line under every vault's block: where this machine's cache is, without its newline.
fn list_cache_line(cache: &Path) -> String {
    format!("  cache     {}", cache.display())
}

/// What `vault list` prints when no vault is declared, every newline included: where
/// artifacts are kept instead, and the shape of a declaration.
fn list_unconfigured(cache: &Path) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "No vault configured.");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "  Artifacts are kept in the local cache at {} and go nowhere else.",
        cache.display()
    );
    let _ = writeln!(
        out,
        "  Declare a store in `.yidam/config.toml` to keep them somewhere durable:"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    [vault.{}]", vault::DEFAULT_VAULT);
    let _ = writeln!(out, "    url      = \"file:///mnt/archive/yidam\"");
    let _ = writeln!(
        out,
        "    audience = \"Who can read this store, and why that is acceptable.\""
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "  A second vault declares `holds` — one of {} — and so does the first.",
        vault::ARTIFACT_KINDS.join(", ")
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::tests::{abc, cfg, named, vaults, Fake, Faulty};
    use super::super::Dest;
    use crate::vault::Cache;

    // ── list through a fake transport (#1643) ────────────────────────────────

    /// What a list open did: every step it handed on, in order, and what it returned.
    fn run_list(plan: &ListPlan<'_>, transport: &dyn Transport) -> Vec<ListStep> {
        let mut emitted = Vec::new();
        let returned = open_list(plan, transport, &mut |s: &ListStep| emitted.push(s.clone()));
        assert_eq!(emitted, returned, "each step is handed on as it is taken");
        returned
    }

    fn list_step(
        name: &str,
        audience: &str,
        holds: &str,
        routed: usize,
        store: Opened,
    ) -> ListStep {
        ListStep {
            name: name.to_string(),
            url: "file:///nowhere".to_string(),
            audience: audience.to_string(),
            holds: holds.to_string(),
            routed,
            store,
        }
    }

    #[test]
    fn a_list_plan_counts_what_routes_to_each_vault_in_name_order() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = vaults(&[
            ("sources", "the sangha", &["index"]),
            ("default", "anyone", &["catalog"]),
            ("unused", "nobody", &["bundle"]),
        ]);
        let mut routed = vec![
            named(&cache, tmp.path(), "one", None, false),
            named(&cache, tmp.path(), "two", Some("sources"), false),
            named(&cache, tmp.path(), "three", None, false),
            named(&cache, tmp.path(), "four", Some("sources"), false),
            named(&cache, tmp.path(), "five", None, false),
            named(&cache, tmp.path(), "kept", Some("none"), false),
        ];
        let mut lost = named(&cache, tmp.path(), "lost", None, false);
        lost.dest = Dest::Nowhere("no vault holds it".to_string());
        routed.push(lost);

        let plan = plan_list(&v, &routed);
        let said: Vec<_> = plan
            .vaults
            .iter()
            .map(|l| (l.name, l.routed, l.cfg.clone()))
            .collect();
        assert_eq!(
            said,
            [
                ("default", 3, cfg("anyone", &["catalog"])),
                ("sources", 2, cfg("the sangha", &["index"])),
                ("unused", 0, cfg("nobody", &["bundle"])),
            ]
        );
    }

    #[test]
    fn a_list_opens_every_vault_in_name_order_and_one_that_does_not_open_stops_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let v = abc();
        let routed = vec![
            named(&cache, tmp.path(), "to-c", Some("c"), false),
            named(&cache, tmp.path(), "to-a", Some("a"), false),
            named(&cache, tmp.path(), "to-c-too", Some("c"), false),
        ];
        let plan = plan_list(&v, &routed);
        let fake = Fake::default();
        let steps = run_list(&plan, &Faulty(fake.clone()));

        assert_eq!(
            steps,
            [
                list_step(
                    "a",
                    "anyone",
                    "catalog",
                    1,
                    Opened::Unusable(
                        "no credentials for `a`\n  set YIDAM_VAULT_A_ACCESS_KEY_ID".to_string()
                    )
                ),
                list_step("b", "anyone", "index", 0, Opened::Ready),
                list_step("c", "anyone", "bundle", 2, Opened::Ready),
            ]
        );
        // `b` opens a store that is never asked anything; only `c` reaches the fake.
        assert_eq!(fake.calls(), ["open c"]);
    }

    #[test]
    fn a_list_step_prints_its_vault_as_a_block_with_a_blank_line_under_it() {
        assert_eq!(
            list_step_text(&list_step("default", "anyone", "catalog", 1, Opened::Ready)),
            "default\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     catalog\n\
             \x20 routed    1 artifact the corpus names\n\
             \x20 store     ready\n\
             \n"
        );
        assert_eq!(
            list_step_text(&list_step(
                "sources",
                "the sangha",
                "everything",
                0,
                Opened::Ready
            )),
            "sources\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  the sangha\n\
             \x20 holds     everything\n\
             \x20 routed    0 artifacts the corpus names\n\
             \x20 store     ready\n\
             \n"
        );
    }

    #[test]
    fn a_list_step_whose_store_did_not_open_says_why_under_the_store_line() {
        let step = list_step(
            "a",
            "anyone",
            "index, bundle",
            2,
            Opened::Unusable("no credentials for `a`\n  set this  \n\tor that".to_string()),
        );
        assert_eq!(
            list_step_text(&step),
            "a\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     index, bundle\n\
             \x20 routed    2 artifacts the corpus names\n\
             \x20 store     unusable — no credentials for `a`\n\
             \x20           set this\n\
             \x20           or that\n\
             \n"
        );
        let one_line = list_step("a", "anyone", "index", 2, Opened::Unusable("down".into()));
        assert_eq!(
            list_step_text(&one_line),
            "a\n\
             \x20 url       file:///nowhere\n\
             \x20 audience  anyone\n\
             \x20 holds     index\n\
             \x20 routed    2 artifacts the corpus names\n\
             \x20 store     unusable — down\n\
             \n"
        );
    }

    #[test]
    fn a_list_with_no_vault_says_where_artifacts_are_kept_and_shows_the_shape() {
        assert_eq!(
            list_unconfigured(Path::new("/var/cache/yidam")),
            "No vault configured.\n\
             \n\
             \x20 Artifacts are kept in the local cache at /var/cache/yidam and go nowhere else.\n\
             \x20 Declare a store in `.yidam/config.toml` to keep them somewhere durable:\n\
             \n\
             \x20   [vault.default]\n\
             \x20   url      = \"file:///mnt/archive/yidam\"\n\
             \x20   audience = \"Who can read this store, and why that is acceptable.\"\n\
             \n\
             \x20 A second vault declares `holds` — one of catalog, index, embeddings, bundle — \
             and so does the first.\n"
        );
        assert_eq!(
            list_cache_line(Path::new("/var/cache/yidam")),
            "  cache     /var/cache/yidam"
        );
    }
}
