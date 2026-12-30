//! The tier table, the reference page and the surface agree (#2536, RFC-0099 D1).
//!
//! `src/tiers.rs` marks a name `experimental` or deprecated, and `--help` and stderr read it at
//! run time, so they cannot disagree with it. Two things can. `docs/cli-reference.md` is written
//! by hand, and a release date is a sentence until something reads it: the one deprecation this
//! project had run was three variables that "still work until cli/v0.33.0", which nothing but a
//! person remembered. So:
//!
//! - the page's table and the tier table hold the same rows;
//! - every entry, and every replacement one names, is a name on the roster;
//! - a deprecated name whose release is the manifest's version, or an older one, fails while the
//!   roster still has it;
//! - a name that was to become experimental by the manifest's version fails until it is marked so.
//!
//! Once such a name is taken out, its entry names nothing and has to go too. When a stable name
//! may be taken out at all is `surface_roster.rs`'s question.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use yidam::tiers::{standing, Deprecation, Kind, Surface, Tier, SURFACES};

use crate::common::canonical_repo_root;
use crate::surface_roster::{manifest_version, version, Version};

const PAGE: &str = "docs/cli-reference.md";
const ROSTER: &str = "yidam/cli/surface/roster.json";
const HEADER: &str = "| Surface | Kind | Tier | Leaves in | Use instead |";

/// The row the page owes an entry.
fn row(surface: &Surface) -> String {
    let (leaves, instead) = surface.deprecated.map_or_else(
        || (String::new(), String::new()),
        |d| (format!("`{}`", d.leaves), format!("`{}`", d.replacement)),
    );
    let cells = [
        format!("`{}`", surface.name),
        surface.kind.label().to_string(),
        surface.tier.experimental_in().map_or_else(
            || format!("`{}`", surface.tier.as_str()),
            |release| format!("`{}` until `{release}`", surface.tier.as_str()),
        ),
        leaves,
        instead,
    ];
    format!("| {} |", cells.join(" | "))
}

/// The rows of every table on the page under [`HEADER`], spacing evened out.
fn rows(page: &str) -> BTreeSet<String> {
    let even = |line: &str| {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        let cells: Vec<&str> = cells.into_iter().map(str::trim).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut out = BTreeSet::new();
    let mut lines = page.lines();
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with('|') && even(line) == HEADER {
            let below = lines
                .by_ref()
                .take_while(|l| l.trim_start().starts_with('|'));
            out.extend(below.skip(1).map(even));
        }
    }
    out
}

/// Where the page and the table differ.
fn undocumented(table: &[Surface], page: &str) -> Vec<String> {
    let (owed, there) = (table.iter().map(row).collect::<BTreeSet<_>>(), rows(page));
    let missing = owed.difference(&there).map(|r| format!("no row: {r}"));
    let stray = there.difference(&owed).map(|r| format!("no entry: {r}"));
    missing.chain(stray).collect()
}

type Names = BTreeMap<String, BTreeSet<String>>;

fn names(roster: &str) -> Names {
    let doc: BTreeMap<String, Vec<Value>> =
        serde_json::from_str(roster).unwrap_or_else(|e| panic!("{ROSTER} is not JSON ({e})"));
    let name = |e: Value| e["name"].as_str().expect("an entry has a name").to_string();
    doc.into_iter()
        .map(|(section, entries)| (section, entries.into_iter().map(name).collect()))
        .collect()
}

/// The entries that name nothing, say nothing, or say what cannot happen.
fn unfounded(table: &[Surface], roster: &Names) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for surface in table {
        let (section, name) = (surface.kind.section(), surface.name);
        let mut say = |what: &str| out.push(format!("{section}: `{name}` {what}"));
        if !roster.get(section).is_some_and(|n| n.contains(name)) {
            say("is not on the roster");
        }
        if seen.contains(&(section, name)) {
            say("is listed twice");
        }
        seen.push((section, name));
        // Its line on stderr gives its own major, and the roster the one that holds.
        if surface.tier.experimental_in().is_some()
            && standing(table, surface.kind, &[name]).tier != surface.tier
        {
            say("is part of a name that is experimental before it is");
        }
        match surface.deprecated {
            None if surface.tier == Tier::Stable => {
                say("is stable and staying, which is what a name not listed is");
            }
            None => {}
            Some(gone) => {
                if !roster.values().any(|n| n.contains(gone.replacement)) {
                    say("has a replacement that is not on the roster");
                }
                match version(gone.leaves) {
                    None => say("leaves in something that is not a `cli/v<x>.<y>.<z>` tag"),
                    Some((.., false)) => say("leaves in a candidate, which is not a release"),
                    Some((major, minor, patch, _))
                        if surface.tier != Tier::Experimental
                            && major > 0
                            && (minor, patch) != (0, 0) =>
                    {
                        say("is stable, and leaves in a release that is not a major");
                    }
                    Some(_) => {}
                }
            }
        }
    }
    out
}

/// The deprecated entries whose release has come and whose name has not gone.
fn outlived(table: &[Surface], roster: &Names, now: Version) -> Vec<String> {
    table
        .iter()
        .filter(|s| {
            let due = s.deprecated.and_then(|d| version(d.leaves));
            let there = roster.get(s.kind.section());
            due.is_some_and(|due| due <= now) && there.is_some_and(|n| n.contains(s.name))
        })
        .map(row)
        .collect()
}

/// The entries still stable in the release they were to become experimental in.
fn undemoted(table: &[Surface], now: Version) -> Vec<String> {
    table
        .iter()
        .filter(|s| {
            let due = s.tier.experimental_in().and_then(|r| version(&r));
            due.is_some_and(|due| due <= now)
        })
        .map(row)
        .collect()
}

#[test]
fn the_page_the_table_and_the_surface_agree() {
    let read = |rel: &str| {
        std::fs::read_to_string(canonical_repo_root().join(rel))
            .unwrap_or_else(|e| panic!("{rel} is unreadable: {e}"))
    };
    let page = read(PAGE);
    assert!(
        page.contains("\n## Stability\n"),
        "{PAGE} has lost the section the tier table is documented in"
    );
    let found = undocumented(SURFACES, &page);
    assert!(
        found.is_empty(),
        "{PAGE} and `yidam/cli/src/tiers.rs` list different names:\n  {}\n\nThe page's table goes \
         under \"Stability\", below this header:\n  {HEADER}",
        found.join("\n  ")
    );
    let roster = names(&read(ROSTER));
    let found = unfounded(SURFACES, &roster);
    assert!(
        found.is_empty(),
        "`yidam/cli/src/tiers.rs` has entries that do not stand:\n  {}",
        found.join("\n  ")
    );
    let found = outlived(SURFACES, &roster, manifest_version());
    assert!(
        found.is_empty(),
        "these were to leave by {}, and are still here:\n  {}\n\nTake each out, or move the \
         release it leaves in.",
        env!("CARGO_PKG_VERSION"),
        found.join("\n  ")
    );
    let found = undemoted(SURFACES, manifest_version());
    assert!(
        found.is_empty(),
        "these were to become experimental by {}, and are still stable:\n  {}\n\nMark each \
         `Tier::Experimental`, or raise the major in its `Tier::StableUntil`.",
        env!("CARGO_PKG_VERSION"),
        found.join("\n  ")
    );
}

/// The two marks the owner decided on 2026-12-25 (#2765), as the committed roster carries them. A
/// key added to a dispatch declaration is experimental too, or fails here. `serve.announce` is the
/// third, decided on 2026-12-28 when RFC-0104 was accepted with every one of its names
/// experimental.
#[test]
fn scopes_supported_serve_announce_and_every_dispatch_key_are_experimental_and_no_other_key_is() {
    let text = std::fs::read_to_string(canonical_repo_root().join(ROSTER)).unwrap();
    let doc: BTreeMap<String, Vec<Value>> = serde_json::from_str(&text).unwrap();
    assert!(!doc["dispatch"].is_empty());
    for section in Kind::FILES.map(Kind::section) {
        for entry in &doc[section] {
            let name = entry["name"].as_str().unwrap();
            let marked = section == "dispatch"
                || [("oauth", "scopes_supported"), ("config", "serve.announce")]
                    .contains(&(section, name));
            let want = if marked { "experimental" } else { "stable" };
            assert_eq!(entry["tier"], want, "{section}: `{name}`");
        }
    }
}

// ── the rules, over a constructed table ───────────────────────────────────────

const fn entry(
    kind: Kind,
    name: &'static str,
    tier: Tier,
    gone: Option<(&'static str, &'static str)>,
) -> Surface {
    let deprecated = match gone {
        Some((leaves, replacement)) => Some(Deprecation {
            leaves,
            replacement,
        }),
        None => None,
    };
    Surface {
        kind,
        name,
        tier,
        deprecated,
    }
}

const LAB: Surface = entry(Kind::Command, "lab", Tier::Experimental, None);
const OLD: Surface = entry(
    Kind::Flag,
    "lab --old",
    Tier::Stable,
    Some(("cli/v2.0.0", "lab --new")),
);

/// An upgrade note has to write `<section> key` (`listed_in`), and stderr and the page use the
/// label. A label of its own would have a reader copy a kind that the note's gate refuses.
#[test]
fn a_file_key_has_the_label_an_upgrade_note_needs() {
    for kind in Kind::FILES {
        assert_eq!(kind.label(), format!("{} key", kind.section()));
    }
}

fn surface() -> Names {
    names(
        r#"{"commands": [{"name": "lab"}], "flags": [{"name": "lab --old"}, {"name": "lab --new"}],
            "config": [{"name": "mode"}]}"#,
    )
}

#[test]
fn a_row_missing_stray_or_wrong_is_found() {
    let page = "| Command | What |\n|---|---|\n| `lab` | x |\n\n\
                | Surface | Kind | Tier | Leaves in | Use instead |\n|---|---|---|---|---|\n\
                | `lab`  | command | `experimental` | | |\n\
                | `lab --old` | flag | `stable` | `cli/v2.0.0` | `lab --new` |\n\nAfter.\n";
    assert!(undocumented(&[LAB, OLD], page).is_empty());
    assert_eq!(
        undocumented(&[LAB], page),
        ["no entry: | `lab --old` | flag | `stable` | `cli/v2.0.0` | `lab --new` |"]
    );
    assert_eq!(
        undocumented(&[LAB], "No table.\n"),
        ["no row: | `lab` | command | `experimental` |  |  |"]
    );
    let moved = page.replace("v2.0.0", "v3.0.0");
    assert_eq!(undocumented(&[LAB, OLD], &moved).len(), 2);
    assert!(undocumented(&[], "No table.\n").is_empty());
}

/// Its row says until when, in the columns there were, so that every row written before stands.
#[test]
fn a_name_that_becomes_experimental_has_a_row_and_a_release_to_do_it_in() {
    let lab = entry(Kind::Command, "lab", Tier::StableUntil(2), None);
    assert_eq!(
        row(&lab),
        "| `lab` | command | `stable` until `cli/v2.0.0` |  |  |"
    );
    assert!(
        unfounded(&[lab], &surface()).is_empty(),
        "it needs no replacement"
    );
    let page = "| Surface | Kind | Tier | Leaves in | Use instead |\n|---|---|---|---|---|\n\
                | `lab` | command | `stable` until `cli/v2.0.0` | | |\n";
    assert!(undocumented(&[lab], page).is_empty());
    assert_eq!(undocumented(&[LAB], page).len(), 2);

    let at = |tag: &str| undemoted(&[lab, LAB, OLD], version(tag).expect(tag)).len();
    assert_eq!(at("cli/v1.9.0"), 0);
    assert_eq!(at("cli/v2.0.0-rc.1"), 0);
    assert_eq!(at("cli/v2.0.0"), 1);
    assert_eq!(at("cli/v2.1.0"), 1);
}

#[test]
fn an_entry_has_to_name_something_and_say_something() {
    assert!(unfounded(&[LAB, OLD], &surface()).is_empty());
    let stable = Tier::Stable;
    for (bad, why) in [
        (
            entry(Kind::Command, "gone", Tier::Experimental, None),
            "is not on the roster",
        ),
        // The name exists, as something else.
        (
            entry(Kind::Flag, "lab", Tier::Experimental, None),
            "is not on the roster",
        ),
        (
            entry(Kind::Config, "mode", stable, None),
            "is stable and staying",
        ),
        (
            entry(
                Kind::Config,
                "mode",
                stable,
                Some(("cli/v2.0.0", "nowhere")),
            ),
            "has a replacement that is not on the roster",
        ),
        (
            entry(Kind::Config, "mode", stable, Some(("v2", "lab"))),
            "leaves in something that is not",
        ),
        (
            entry(
                Kind::Config,
                "mode",
                stable,
                Some(("cli/v2.0.0-rc.1", "lab")),
            ),
            "leaves in a candidate",
        ),
        (
            entry(Kind::Config, "mode", stable, Some(("cli/v1.4.0", "lab"))),
            "leaves in a release that is not a major",
        ),
    ] {
        let found = unfounded(&[bad], &surface());
        assert!(
            matches!(&found[..], [one] if one.contains(why)),
            "{why}: {found:?}"
        );
    }
    // Until it is experimental, a name leaves as a stable one does.
    let early = Some(("cli/v1.4.0", "lab"));
    let both = entry(Kind::Config, "mode", Tier::StableUntil(2), early);
    assert_eq!(unfounded(&[both], &surface()).len(), 1);
    // A part of `lab` may become experimental before it does, or with it, and not after it.
    let part = |major| entry(Kind::Flag, "lab --old", Tier::StableUntil(major), None);
    let lab = entry(Kind::Command, "lab", Tier::StableUntil(3), None);
    for (whole, major, stands) in [
        (lab, 2, true),
        (lab, 3, true),
        (lab, 4, false),
        (LAB, 2, false),
    ] {
        let found = unfounded(&[whole, part(major)], &surface());
        let why = "flags: `lab --old` is part of a name that is experimental before it is";
        assert_eq!(found, if stands { vec![] } else { vec![why] }, "{major}");
    }
    assert_eq!(unfounded(&[LAB, LAB], &surface()).len(), 1);
    // Before 1.0 a stable name may leave in a minor, and an experimental one always may.
    for (tier, leaves) in [(stable, "cli/v0.40.0"), (Tier::Experimental, "cli/v1.4.0")] {
        let fine = entry(Kind::Config, "mode", tier, Some((leaves, "lab")));
        assert!(unfounded(&[fine], &surface()).is_empty(), "{leaves}");
    }
}

#[test]
fn a_deprecated_name_fails_from_the_release_it_was_to_leave_in() {
    let at = |tag: &str| outlived(&[LAB, OLD], &surface(), version(tag).expect(tag)).len();
    assert_eq!(at("cli/v1.9.0"), 0);
    assert_eq!(at("cli/v2.0.0-rc.1"), 0);
    assert_eq!(at("cli/v2.0.0"), 1);
    assert_eq!(at("cli/v2.1.0"), 1);
    let mut without = surface();
    without.get_mut("flags").unwrap().remove("lab --old");
    let now = version("cli/v2.0.0").unwrap();
    assert!(outlived(&[OLD], &without, now).is_empty());
    assert_eq!(
        unfounded(&[OLD], &without).len(),
        1,
        "and its entry has to go"
    );
}
