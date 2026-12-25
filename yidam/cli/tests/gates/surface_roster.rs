//! A public name does not leave in silence (#2589, RFC-0099 D2).
//!
//! Every other golden is compared with the same commit's code, so it passes when a name and its
//! golden leave together, and `UPDATE_GOLDENS=1` is how they leave together. The report field
//! `reconciled` left that way in `cli/v0.32.0`, under a `format_version` whose own table calls a
//! removed field a major bump. So this gate reads history: `surface/roster.json` as the last
//! `cli/v*` release carried it, against the one here. A name there and not here fails unless
//! `surface/removals.toml` has a line for it.
//!
//! **After `cli/v1.0.0` the tier picks the rule** (RFC-0099 D1). An `experimental` name still
//! needs only its line. A `stable` one also needs a higher major than the last release, and to
//! have been `deprecated` in that release's roster. What the tier table cannot mark (a report
//! path, a check id, or one value of a closed set) cannot have been deprecated, and a stable one
//! needs the line and the major. A report path has the tier of the command it is
//! written with.
//! A stable name does not become experimental below a major either, since that would be a
//! removal in two steps.
//!
//! `src/surface_roster.rs` keeps the roster true of the code and says how each section is
//! enumerated. The sections are read from the file here, so a new one is covered without an
//! edit. A section that is dropped is every name in it, removed.
//!
//! **A check that can newly fail a corpus is named in an upgrade note** (#2590, RFC-0099 D3). A
//! minor may add a check at error severity, or raise a severity, and a patch may do neither.
//! [`stricter`] says which those are, from the same two rosters. Two limits. `graph-check`
//! reports its issues as text with no id, so a new one of those is not seen here. And a check
//! that keeps its id and declared severity while finding more, or while raising one finding
//! above it, is `mise run fleet-check`'s to see.
//!
//! **The gate starts with the first release that carries a roster.** [`LAST_WITHOUT`] is the
//! last release that has none. Against that release or an older one there is nothing to
//! compare, and the test reports itself skipped. Against a later one a missing roster is a
//! failure, because the way to get there is to move or delete the file, and a gate that took
//! that for "not yet" would never compare anything again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use yidam::git::Git;
use yidam::tiers::Kind;

use crate::common::{canonical_repo_root, tracked_under};
use crate::plugin_version::last_release;

const ROSTER: &str = "yidam/cli/surface/roster.json";
const LEDGER: &str = "yidam/cli/surface/removals.toml";
/// Where an upgrade note waits for its release.
const STAGED: &str = ".changes/upgrading";

/// The last release cut before the roster existed. If another is cut before this file reaches
/// `main`, that one is the last.
const LAST_WITHOUT: &str = "cli/v0.36.0";

/// The surfaces RFC-0099 D2 names besides the keys of a file. A roster may hold more.
const SECTIONS: [&str; 5] = ["commands", "flags", "report", "checks", "environment"];

/// Whether `section` lists the keys of a file, as paths (#2764, #2765). The tier table marks
/// these, and a line for one covers what is below it.
fn is_keys(section: &str) -> bool {
    Kind::FILES.iter().any(|kind| kind.section() == section)
}

/// Major, minor, patch, and whether it is the release itself: a pre-release sorts before it.
pub(crate) type Version = (u64, u64, u64, bool);

/// `cli/v1.2.3` or `cli/v1.2.3-rc.1`, to compare.
pub(crate) fn version(tag: &str) -> Option<Version> {
    let text = tag.strip_prefix("cli/v")?;
    let (numbers, pre) = text
        .split_once('-')
        .map_or((text, None), |(n, p)| (n, Some(p)));
    let mut parts = numbers.split('.').map(|p| p.parse().ok());
    let found = (
        parts.next()??,
        parts.next()??,
        parts.next()??,
        pre.is_none(),
    );
    parts.next().is_none().then_some(found)
}

/// What a roster says of a name besides that it is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    stable: bool,
    deprecated: bool,
}

/// Every name in a roster, by section. A value a path allows is a name too: `path = value`.
type Roster = BTreeMap<String, BTreeMap<String, Mark>>;

fn roster(text: &str) -> Roster {
    let doc: BTreeMap<String, Vec<Value>> = serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("{ROSTER} is not sections of entries ({e})"));
    let names = |entry: &Value| -> Vec<(String, Mark)> {
        let name = entry["name"].as_str().expect("an entry has a name");
        let values = entry["values"].as_array().into_iter().flatten();
        let mark = Mark {
            stable: entry["tier"] != "experimental",
            deprecated: entry["deprecated"].is_string(),
        };
        std::iter::once(name.to_string())
            .chain(values.map(|v| format!("{name} = {}", v.as_str().expect("a value is text"))))
            .map(|name| (name, mark))
            .collect()
    };
    doc.iter()
        .map(|(section, entries)| (section.clone(), entries.iter().flat_map(names).collect()))
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Removal {
    surface: String,
    name: String,
    release: String,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    removed: Vec<Removal>,
}

fn ledger(text: &str) -> Vec<Removal> {
    toml::from_str::<Ledger>(text)
        .unwrap_or_else(|e| panic!("{LEDGER} does not parse: {e}"))
        .removed
}

impl Removal {
    /// Whether this line accounts for `name` leaving `section`: the name itself, or what it was
    /// part of. A command takes its subcommands, their flags and every path of their reports with
    /// it, and a path takes all below it.
    ///
    /// A report path is written `<command>: <path>` (#2789), so a line speaks for one command's
    /// and never for the same path in another's.
    fn covers(&self, section: &str, name: &str) -> bool {
        let below: &[&str] = match (self.surface.as_str(), section) {
            ("commands", "commands" | "flags") => &[" "],
            ("commands", "report") => &[" ", ": "],
            (own, _) if own != section => return false,
            (own, _) if own == "report" || is_keys(own) => &[".", "[]", " = "],
            _ => &[],
        };
        name.strip_prefix(self.name.as_str())
            .is_some_and(|rest| rest.is_empty() || below.iter().any(|b| rest.starts_with(b)))
    }

    fn holds(&self, roster: &Roster) -> bool {
        roster
            .get(&self.surface)
            .is_some_and(|names| names.contains_key(&self.name))
    }
}

/// Whether the tier table can mark this name, and so whether it can have been deprecated.
fn markable(section: &str, name: &str) -> bool {
    (is_keys(section) || ["commands", "flags", "environment"].contains(&section))
        && !name.contains(" = ")
}

/// Whether `now` is a release a promise made at `released` lets a stable name leave in.
///
/// Before 1.0 nothing is promised. From there it is one that opens a major, which the final
/// release still is after its own candidate.
fn may_break(released: Version, now: Version) -> bool {
    let (major, minor, patch, whole) = released;
    released < (1, 0, 0, true) || now.0 > major || (!whole && (minor, patch) == (0, 0))
}

/// Why a stable name may not leave at `now`, or `None` where it may.
fn held(released: Version, now: Version, section: &str, name: &str, mark: Mark) -> Option<String> {
    if !mark.stable || released < (1, 0, 0, true) {
        None
    } else if !may_break(released, now) {
        Some(format!(
            "{section}: `{name}` is stable, and leaves only at a major release"
        ))
    } else if markable(section, name) && !mark.deprecated {
        Some(format!(
            "{section}: `{name}` is stable, and the last release did not ship it deprecated"
        ))
    } else {
        None
    }
}

/// What is wrong between the roster at `released` and the one `here`, in a tree whose manifest
/// says `now`.
///
/// Only a line for a release after the last one speaks for a name leaving now. An older line is
/// about an older removal, and a name that came back and left again needs a line of its own.
/// Such a line also has to be true: its name was in the release and is gone from here. Without
/// that, a line for a command that is still there would excuse every flag taken off it.
fn problems(
    (released, now): (Version, Version),
    then: &Roster,
    here: &Roster,
    ledger: &[Removal],
) -> Vec<String> {
    let pending = ledger
        .iter()
        .filter(|line| version(&line.release).is_some_and(|v| v > released));
    let mut out = Vec::new();
    let mut speaking = Vec::new();
    for line in pending {
        let (surface, name) = (&line.surface, &line.name);
        if line.holds(here) {
            out.push(format!("{surface}: `{name}` has a line and is still here"));
        } else if !line.holds(then) {
            out.push(format!(
                "{surface}: `{name}` has a line and was not in the last release"
            ));
        } else {
            speaking.push(line);
        }
    }
    let none = BTreeMap::new();
    for (section, names) in then {
        let still = here.get(section).unwrap_or(&none);
        for (name, mark) in names {
            if let Some(left) = still.get(name) {
                if mark.stable && !left.stable && !may_break(released, now) {
                    out.push(format!(
                        "{section}: `{name}` was stable, and is experimental only from a major"
                    ));
                }
                continue;
            }
            let line = speaking.iter().find(|line| line.covers(section, name));
            if line.is_none() {
                out.push(format!("{section}: `{name}` is gone and has no line"));
            }
            // The manifest keeps the last release's version until the next one is prepared.
            // Until then the line is what says where the name leaves.
            let planned = line.and_then(|line| version(&line.release));
            let next = planned.filter(|_| now <= released).unwrap_or(now);
            out.extend(held(released, next, section, name, *mark));
        }
    }
    out
}

/// The version this tree will ship as, by the crate's manifest.
pub(crate) fn manifest_version() -> Version {
    version(concat!("cli/v", env!("CARGO_PKG_VERSION"))).expect("the manifest has a version")
}

/// The roster `tag` carries, or `None` where the release came before there was one.
fn released_roster(tag: &str, text: Option<&str>) -> Result<Option<Roster>, String> {
    if let Some(text) = text {
        return Ok(Some(roster(text)));
    }
    let known = version(LAST_WITHOUT).expect("the constant is a release tag");
    match version(tag) {
        Some(v) if v <= known => Ok(None),
        _ => Err(format!(
            "{tag} has no {ROSTER}, and every release after {LAST_WITHOUT} carries one. If the \
             file moved, read it at its old path for the releases that have it there. If {tag} \
             was cut before the roster was merged, raise LAST_WITHOUT to it."
        )),
    }
}

/// The severity each check is declared at, and `None` for one that declares none.
type Severities = BTreeMap<String, Option<String>>;

fn severities(text: &str) -> Severities {
    let doc: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{ROSTER}: {e}"));
    let checks = doc["checks"].as_array().into_iter().flatten();
    checks
        .map(|entry| {
            let name = entry["name"].as_str().expect("an entry has a name");
            (name.into(), entry["severity"].as_str().map(String::from))
        })
        .collect()
}

/// The checks that can fail a corpus the last release passed, and why each can.
///
/// A `doctor` check declares no severity, because its verdict is answered per run, and any of
/// them may answer `fail`. So a new one counts. `cycle` and `propose` declare none either, and
/// neither gates.
fn stricter(then: &Severities, here: &Severities) -> Vec<(String, String)> {
    let rank = |severity: &str| {
        ["info", "warn", "error"]
            .iter()
            .position(|s| *s == severity)
            .unwrap_or_else(|| panic!("`{severity}` is not a severity this gate knows"))
    };
    let why = |name: &str, severity: &Option<String>| match (then.get(name), severity) {
        (None, None) if name.starts_with("doctor:") => Some("is new, and may fail".to_string()),
        (None | Some(None), Some(now)) if now == "error" => Some("is new at error".to_string()),
        (Some(Some(was)), Some(now)) if rank(now) > rank(was) => {
            Some(format!("rose from {was} to {now}"))
        }
        _ => None,
    };
    here.iter()
        .filter_map(|(name, severity)| Some((name.clone(), why(name, severity)?)))
        .collect()
}

/// Whether `notes` names the check `<command>:<id>`, in backticks: with its command, or by the
/// bare id where that can only be a check. A family, `<id><name>`, is named by any member.
///
/// Most `doctor` ids are words such as `path` and `index`, which notes put in backticks about
/// other things. So a `doctor` check, or an id with no hyphen, is named only in full.
fn is_named(check: &str, notes: &str) -> bool {
    let quoted = |n: &str| match n.strip_suffix("<name>") {
        Some(family) => notes.contains(&format!("`{family}")),
        None => notes.contains(&format!("`{n}`")),
    };
    let bare = check
        .split_once(':')
        .filter(|(command, id)| *command != "doctor" && id.contains('-'));
    quoted(check) || bare.is_some_and(|(_, id)| quoted(id))
}

/// What got stricter and may not have, or not without a word.
///
/// The manifest keeps the last release's version until the next is prepared, so only a manifest
/// that has moved says the next release is a patch.
fn unannounced(
    (released, now): (Version, Version),
    then: &Severities,
    here: &Severities,
    notes: &str,
) -> Vec<String> {
    let patch = now > released && released.3 && (now.0, now.1) == (released.0, released.1);
    stricter(then, here)
        .into_iter()
        .filter_map(|(name, why)| {
            let wrong = if patch {
                "in a patch release"
            } else if is_named(&name, notes) {
                return None;
            } else {
                "and no upgrade note names it"
            };
            Some(format!("`{name}` {why}, {wrong}"))
        })
        .collect()
}

/// The sections of `docs/upgrading.md` filed under a release later than `released`: what a
/// release being cut has already moved out of the staging directory.
fn filed_since(page: &str, released: Version) -> String {
    let mut out = String::new();
    let mut later = false;
    for line in page.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            later = version(heading.trim()).is_some_and(|v| v > released);
        }
        if later {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Every upgrade note the next release will carry, staged or already filed.
fn notes_since(root: &Path, released: Version) -> String {
    let mut out = filed_since(&read(root, "docs/upgrading.md"), released);
    for file in tracked_under(root, STAGED) {
        if file.ends_with(".md") && !file.ends_with("/README.md") {
            out.push_str(&read(root, &file));
        }
    }
    out
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel} is unreadable: {e}"))
}

/// The last release and the roster it carried, as text.
///
/// Skipped where there is no release to compare with, and where the last release is older than
/// the roster. Under CI the first is a failure: every job that runs this fetches the whole
/// history, and one that stopped would pass here for good.
fn last_carried(root: &Path) -> Option<(String, String)> {
    let Some(tag) = last_release(root) else {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: the public names are compared with the \
             last `cli/v*` release, and no such tag is reachable here",
        );
        return None;
    };
    // Asked of the tree first, so that an unreadable object is an error and not an absence.
    let carried = Git::new(root)
        .args(["ls-tree", "--name-only"])
        .rev(&tag)
        .paths([ROSTER])
        .run()
        .expect("the tree of a reachable tag is readable");
    let text = (!carried.trim().is_empty()).then(|| {
        Git::new(root)
            .arg("show")
            .rev(format!("{tag}:{ROSTER}"))
            .run()
            .expect("a file the release lists is readable")
    });
    match released_roster(&tag, text.as_deref()) {
        Ok(Some(_)) => text.map(|text| (tag, text)),
        Ok(None) => {
            ci_report::skipped(&format!(
                "release a version after {LAST_WITHOUT} first: {tag} was cut before {ROSTER} \
                 existed, so there are no released names to compare with"
            ));
            None
        }
        Err(why) => panic!("{why}"),
    }
}

#[test]
fn no_public_name_left_since_the_last_release_without_a_line() {
    let root = canonical_repo_root();
    let Some((tag, text)) = last_carried(&root) else {
        return;
    };
    let then = roster(&text);
    let released = version(&tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
    let found = problems(
        (released, manifest_version()),
        &then,
        &roster(&read(&root, ROSTER)),
        &ledger(&read(&root, LEDGER)),
    );
    assert!(
        found.is_empty(),
        "public names and {LEDGER} disagree about what left since {tag}:\n  {}\n\nA script, an \
         editor or a corpus may use any of these. Put the name back, or add a line to {LEDGER} \
         with the release it will be gone from and the reason. A stable name that has to go is \
         marked deprecated in `yidam/cli/src/tiers.rs` for one release first.",
        found.join("\n  ")
    );
}

/// RFC-0099 D3, reported as skipped where the comparison above is and for the same reasons.
#[test]
fn no_check_got_stricter_since_the_last_release_without_a_note() {
    let root = canonical_repo_root();
    let Some((tag, text)) = last_carried(&root) else {
        return;
    };
    let released = version(&tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
    let now = version(concat!("cli/v", env!("CARGO_PKG_VERSION"))).expect("a manifest version");
    let found = unannounced(
        (released, now),
        &severities(&text),
        &severities(&read(&root, ROSTER)),
        &notes_since(&root, released),
    );
    assert!(
        found.is_empty(),
        "a corpus that passed under {tag} may fail on these:\n  {}\n\nThat is allowed in a minor \
         release, and not in a patch. Name each one in a note under {STAGED}/, in backticks and \
         as it is written here.",
        found.join("\n  ")
    );
}

#[test]
fn the_roster_holds_every_surface_and_a_tier_for_each_name() {
    let text = read(&canonical_repo_root(), ROSTER);
    let names = roster(&text);
    for section in SECTIONS {
        assert!(
            names.get(section).is_some_and(|n| n.len() > 20),
            "{ROSTER} lists almost nothing under `{section}`"
        );
    }
    // Only `config` has a floor. Every other file's section is compared with its parser, key by
    // key, by a test in `src/cmd/file_keys.rs`, and the smallest of them holds one key.
    for section in Kind::FILES.map(Kind::section) {
        let floor = if section == Kind::Config.section() {
            20
        } else {
            0
        };
        assert!(
            names.get(section).is_some_and(|n| n.len() > floor),
            "{ROSTER} lists nothing under `{section}`"
        );
    }
    let doc: Value = serde_json::from_str(&text).expect("read as JSON above");
    for (section, entries) in doc.as_object().expect("sections") {
        for entry in entries.as_array().expect("entries") {
            assert!(entry["tier"].is_string(), "{section}: no tier on {entry}");
            let declares = section == "checks"
                && entry["name"].as_str().is_some_and(|n| {
                    ["lint:", "derive:", "check-diff:"]
                        .iter()
                        .any(|command| n.starts_with(command))
                });
            assert_eq!(
                entry["severity"].is_string(),
                declares,
                "{section}: a severity where the command declares one, and nowhere else: {entry}"
            );
        }
    }
}

/// A command that starts to report under an id of its own is found by its golden report, and
/// not by somebody remembering `declared_checks`.
#[test]
fn every_check_a_golden_report_carries_is_on_the_roster() {
    fn checks(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                out.extend(map.get("check").and_then(Value::as_str).map(String::from));
                map.values().for_each(|v| checks(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| checks(v, out)),
            _ => {}
        }
    }
    let root = canonical_repo_root();
    let mut carried = BTreeSet::new();
    for file in tracked_under(&root, "yidam/sdks/parity/fixtures/reports") {
        if file.contains("/expected/") && file.ends_with(".json") {
            let doc = serde_json::from_str(&read(&root, &file))
                .unwrap_or_else(|e| panic!("{file} is not JSON ({e})"));
            checks(&doc, &mut carried);
        }
    }
    assert!(
        carried.contains("unmodelled-concept"),
        "the golden reports were not read: {carried:?}"
    );
    let rostered = &roster(&read(&root, ROSTER))["checks"];
    let known = |check: &str| {
        rostered.keys().any(|entry| {
            let id = entry.split_once(':').map_or(entry.as_str(), |(_, id)| id);
            match id.strip_suffix("<name>") {
                Some(family) => check.starts_with(family),
                None => check == id,
            }
        })
    };
    let missing: Vec<&String> = carried.iter().filter(|c| !known(c)).collect();
    assert!(
        missing.is_empty(),
        "reports carry checks `declared_checks` does not list: {missing:?}"
    );
}

#[test]
fn every_ledger_line_names_a_surface_a_release_and_a_reason() {
    let lines = ledger(&read(&canonical_repo_root(), LEDGER));
    let first = lines.first().expect("the ledger has lines");
    assert_eq!(
        (
            first.surface.as_str(),
            first.name.as_str(),
            first.release.as_str()
        ),
        ("report", "reconciled", "cli/v0.32.0"),
        "the ledger opens with the exception VERSIONING.md points at"
    );
    let mut seen = BTreeSet::new();
    for line in &lines {
        let surface = line.surface.as_str();
        assert!(SECTIONS.contains(&surface) || is_keys(surface), "{line:?}");
        assert!(version(&line.release).is_some(), "{line:?}");
        assert!(!line.reason.trim().is_empty(), "{line:?}");
        assert!(
            seen.insert((&line.surface, &line.name, &line.release)),
            "listed twice: {line:?}"
        );
    }
}

// ── the rule, over constructed rosters ────────────────────────────────────────

const RELEASED: Version = (0, 37, 0, true);
/// The last release and the next, before 1.0.
const EARLY: (Version, Version) = (RELEASED, (0, 38, 0, true));

const THEN: &str = r#"{
  "commands": [{"name": "catalog"}, {"name": "catalog fetch"}, {"name": "catalogue"}],
  "flags": [{"name": "catalog fetch --root"}, {"name": "catalogue --root"}],
  "report": [
    {"name": "rows"}, {"name": "rows[].id"}, {"name": "rows[].idle"},
    {"name": "state", "values": ["open", "shut"]}
  ]
}"#;

fn line(surface: &str, name: &str, release: &str) -> Removal {
    Removal {
        surface: surface.into(),
        name: name.into(),
        release: release.into(),
        reason: "a reason".into(),
    }
}

/// [`THEN`] without `gone`, each a `(section, name)`.
fn without(gone: &[(&str, &str)]) -> Roster {
    let mut here = roster(THEN);
    for (section, name) in gone {
        assert!(
            here.get_mut(*section).unwrap().remove(*name).is_some(),
            "{name}"
        );
    }
    here
}

#[test]
fn a_removal_fails_without_a_line_and_passes_with_one() {
    let then = roster(THEN);
    for (section, name) in [
        ("commands", "catalogue"),
        ("flags", "catalogue --root"),
        ("report", "rows[].id"),
        ("report", "state = shut"),
    ] {
        let here = without(&[(section, name)]);
        assert_eq!(
            problems(EARLY, &then, &here, &[]),
            [format!("{section}: `{name}` is gone and has no line")]
        );
        let recorded = [line(section, name, "cli/v0.38.0")];
        assert!(problems(EARLY, &then, &here, &recorded).is_empty());
    }
    assert!(problems(EARLY, &then, &then, &[]).is_empty());
}

#[test]
fn a_new_name_needs_no_line() {
    let then = without(&[("commands", "catalogue"), ("report", "state = shut")]);
    assert!(problems(EARLY, &then, &roster(THEN), &[]).is_empty());
}

#[test]
fn a_section_that_is_gone_is_every_name_in_it() {
    let mut here = roster(THEN);
    here.remove("flags");
    assert_eq!(problems(EARLY, &roster(THEN), &here, &[]).len(), 2);
}

/// A line covers what its name contained, and not a name that only starts with the same letters.
#[test]
fn a_line_covers_what_was_below_it_and_no_neighbour() {
    let then = roster(THEN);
    let command = [
        ("commands", "catalog"),
        ("commands", "catalog fetch"),
        ("flags", "catalog fetch --root"),
    ];
    let recorded = [line("commands", "catalog", "cli/v0.38.0")];
    assert!(problems(EARLY, &then, &without(&command), &recorded).is_empty());
    let more = [&command[..], &[("commands", "catalogue")]].concat();
    assert_eq!(
        problems(EARLY, &then, &without(&more), &recorded),
        ["commands: `catalogue` is gone and has no line"]
    );

    let path = [
        ("report", "state"),
        ("report", "state = open"),
        ("report", "state = shut"),
    ];
    let recorded = [line("report", "state", "cli/v0.38.0")];
    assert!(problems(EARLY, &then, &without(&path), &recorded).is_empty());
    let both = without(&[("report", "rows[].id"), ("report", "rows[].idle")]);
    assert_eq!(
        problems(
            EARLY,
            &then,
            &both,
            &[line("report", "rows[].id", "cli/v0.38.0")]
        ),
        ["report: `rows[].idle` is gone and has no line"]
    );
}

/// A field of one command's report leaves with all below it, on one line, while the same field of
/// another command stays. Each is refused without a line of its own.
#[test]
fn a_report_field_leaves_one_command_at_a_time() {
    let then = roster(
        r#"{"report": [
            {"name": "graph: nodes"}, {"name": "graph: nodes[].id"},
            {"name": "status: nodes"}, {"name": "status: nodes[].id"},
            {"name": "status: nodes_total"}
        ]}"#,
    );
    let gone = |names: &[&str]| {
        let mut here = then.clone();
        let report = here.get_mut("report").unwrap();
        names
            .iter()
            .for_each(|n| assert!(report.remove(*n).is_some(), "{n}"));
        here
    };
    let of = |name: &str| [line("report", name, "cli/v0.38.0")];
    let status = gone(&["status: nodes", "status: nodes[].id"]);
    assert_eq!(
        problems(EARLY, &then, &status, &[]),
        [
            "report: `status: nodes` is gone and has no line",
            "report: `status: nodes[].id` is gone and has no line",
        ]
    );
    assert_eq!(
        problems(EARLY, &then, &status, &of("status: nodes")),
        [""; 0]
    );
    let all = gone(&[
        "graph: nodes",
        "graph: nodes[].id",
        "status: nodes",
        "status: nodes[].id",
        "status: nodes_total",
    ]);
    assert_eq!(
        problems(EARLY, &then, &all, &of("status: nodes")),
        [
            "report: `graph: nodes` is gone and has no line",
            "report: `graph: nodes[].id` is gone and has no line",
            "report: `status: nodes_total` is gone and has no line",
        ]
    );
}

/// The promises one command used to hide for another (#2789): a path, and a value, leaves the
/// first and stays in the second.
#[test]
fn a_shared_path_does_not_leave_one_command_behind_another() {
    let then = roster(
        r#"{"report": [
            {"name": "cohort: skipped[].reason"}, {"name": "propose: skipped[].reason"},
            {"name": "check-diff: findings[].check"}, {"name": "migrate: findings[].check"},
            {"name": "intersect run: violations[].node"}, {"name": "migrate: violations[].node"},
            {"name": "dispatch: seats[].seat"}, {"name": "intersect diff: seats[].seat"},
            {"name": "cohort: norms[].norm"}, {"name": "intersect run: norms[].norm"},
            {"name": "graph: checks[].level", "values": ["high", "low"]},
            {"name": "lint: checks[].level", "values": ["high", "low"]}
        ]}"#,
    );
    let names: Vec<&String> = then["report"].keys().collect();
    for name in names.iter().filter(|n| !n.ends_with(".level")) {
        let mut here = then.clone();
        here.get_mut("report").unwrap().remove(*name);
        let (_, path) = name.split_once(": ").unwrap();
        let kept = |n: &&String| n.ends_with(&format!(": {path}"));
        assert!(here["report"].keys().any(|n| kept(&n)), "{name}");
        let missing = [format!("report: `{name}` is gone and has no line")];
        assert_eq!(problems(EARLY, &then, &here, &[]), missing);
        // A line for the path without its command, or for the other's, says nothing of this one.
        let other = names.iter().find(|n| **n != *name && kept(n)).unwrap();
        for wrong in [path, other.as_str()] {
            let recorded = [line("report", wrong, "cli/v0.38.0")];
            let found = problems(EARLY, &then, &here, &recorded);
            assert!(found.contains(&missing[0]), "{wrong}: {found:?}");
        }
        let own = [line("report", name, "cli/v0.38.0")];
        assert_eq!(problems(EARLY, &then, &here, &own), [""; 0]);
    }
}

/// A command's line takes the paths of its reports, and of its subcommands', and no other
/// command's: not one that shares the path, and not one whose name starts with the same letters.
#[test]
fn a_command_takes_its_report_fields_with_it() {
    let then = roster(
        r#"{
          "commands": [{"name": "log"}, {"name": "log show"}, {"name": "logs"}],
          "report": [
            {"name": "log: rows"}, {"name": "log: rows[].id"},
            {"name": "log show: kind", "values": ["x"]}, {"name": "log show: kind.deep"},
            {"name": "logs: rows"}, {"name": "logs: rows[].id"},
            {"name": "root"}
        ]}"#,
    );
    let mut here = then.clone();
    here.get_mut("commands").unwrap().retain(|n, _| n == "logs");
    let report = here.get_mut("report").unwrap();
    report.retain(|n, _| n.starts_with("logs: ") || n == "root");
    let recorded = || [line("commands", "log", "cli/v0.38.0")];
    assert_eq!(
        problems(EARLY, &then, &here, &recorded()),
        [""; 0],
        "one line for the command"
    );
    here.get_mut("report").unwrap().clear();
    assert_eq!(
        problems(EARLY, &then, &here, &recorded()),
        [
            "report: `logs: rows` is gone and has no line",
            "report: `logs: rows[].id` is gone and has no line",
            "report: `root` is gone and has no line",
        ]
    );
}

/// The two rules together, from 1.0: one line takes a deprecated command and its report at a
/// major. Below one it is refused for every name, since a stable command's report is stable.
#[test]
fn one_line_takes_a_deprecated_command_and_its_report_at_a_major_only() {
    let then = roster(
        r#"{
          "commands": [{"name": "log", "tier": "stable", "deprecated": "cli/v1.3.0"}],
          "report": [{"name": "log: rows"}, {"name": "log: rows[].id"}]
        }"#,
    );
    let v = |tag: &str| version(tag).unwrap();
    let left = |release: &str| {
        let now = (v("cli/v1.4.0"), v(release));
        problems(
            now,
            &then,
            &Roster::new(),
            &[line("commands", "log", release)],
        )
    };
    assert_eq!(left("cli/v2.0.0"), [""; 0]);
    let refused = left("cli/v1.5.0");
    assert_eq!(refused.len(), 3, "{refused:?}");
    assert!(refused.iter().all(|r| r.contains("only at a major")));
}

/// After 1.0 an experimental command may drop a path in a minor, or leave with its report. The
/// same path of a stable command still waits for a major, and each removal needs its line.
#[test]
fn an_experimental_report_may_shrink_in_a_minor() {
    let then = roster(
        r#"{
          "commands": [
            {"name": "graph", "tier": "stable"}, {"name": "lab", "tier": "experimental"}
          ],
          "report": [
            {"name": "graph: rows", "tier": "stable"},
            {"name": "graph: rows[].id", "tier": "stable"},
            {"name": "lab: own", "values": ["x"], "tier": "experimental"},
            {"name": "lab: rows", "tier": "experimental"},
            {"name": "lab: rows[].id", "tier": "experimental"}
          ]
        }"#,
    );
    let v = |tag: &str| version(tag).unwrap();
    let minor = (v("cli/v1.4.0"), v("cli/v1.5.0"));
    let left = |gone: &[(&str, &str)], recorded: &[Removal]| {
        let mut here = then.clone();
        for (section, name) in gone {
            let names = here.get_mut(*section).unwrap();
            assert!(names.remove(*name).is_some(), "{name}");
        }
        problems(minor, &then, &here, recorded)
    };
    for name in ["lab: rows[].id", "lab: own = x"] {
        let gone = [("report", name)];
        assert_eq!(left(&gone, &[line("report", name, "cli/v1.5.0")]), [""; 0]);
        assert_eq!(
            left(&gone, &[]),
            [format!("report: `{name}` is gone and has no line")]
        );
    }
    for name in ["graph: rows", "graph: rows[].id"] {
        let recorded = [line("report", name, "cli/v1.5.0")];
        assert_eq!(
            left(&[("report", name)], &recorded),
            [format!(
                "report: `{name}` is stable, and leaves only at a major release"
            )]
        );
    }
    let whole = [
        ("commands", "lab"),
        ("report", "lab: own"),
        ("report", "lab: own = x"),
        ("report", "lab: rows"),
        ("report", "lab: rows[].id"),
    ];
    let recorded = [line("commands", "lab", "cli/v1.5.0")];
    assert_eq!(left(&whole, &recorded), [""; 0]);
}

/// The closed values of a keyed field are names of that command's.
#[test]
fn a_keyed_field_carries_its_values() {
    let then = roster(
        r#"{"report": [
            {"name": "due: mode", "values": ["x", "y"]},
            {"name": "status: mode", "values": ["x", "y"]}
        ]}"#,
    );
    let mut here = then.clone();
    let report = here.get_mut("report").unwrap();
    assert!(report.remove("status: mode = x").is_some());
    assert_eq!(
        problems(EARLY, &then, &here, &[]),
        ["report: `status: mode = x` is gone and has no line"]
    );
    let value = [line("report", "status: mode = x", "cli/v0.38.0")];
    assert!(problems(EARLY, &then, &here, &value).is_empty());
    let report = here.get_mut("report").unwrap();
    report.retain(|n, _| !n.starts_with("status: "));
    let field = [line("report", "status: mode", "cli/v0.38.0")];
    assert!(problems(EARLY, &then, &here, &field).is_empty());
}

/// The line for an earlier removal does not excuse a later one, and a line about a name that is
/// still here, or never was, is refused rather than ignored.
#[test]
fn a_line_has_to_be_about_this_removal() {
    let then = roster(THEN);
    let here = without(&[("commands", "catalogue")]);
    for old in ["cli/v0.36.0", "cli/v0.37.0"] {
        assert_eq!(
            problems(EARLY, &then, &here, &[line("commands", "catalogue", old)]).len(),
            1,
            "{old}"
        );
    }
    let flag = without(&[("flags", "catalog fetch --root")]);
    let still = [line("commands", "catalog fetch", "cli/v0.38.0")];
    assert_eq!(
        problems(EARLY, &then, &flag, &still),
        [
            "commands: `catalog fetch` has a line and is still here",
            "flags: `catalog fetch --root` is gone and has no line",
        ]
    );
    assert_eq!(
        problems(
            EARLY,
            &then,
            &then,
            &[line("commands", "never", "cli/v0.38.0")]
        ),
        ["commands: `never` has a line and was not in the last release"]
    );
}

#[test]
fn a_release_is_later_than_its_own_candidates() {
    let ordered = ["cli/v0.9.0", "cli/v0.10.0", "cli/v1.0.0-rc.1", "cli/v1.0.0"].map(version);
    assert!(ordered.is_sorted() && ordered.iter().all(Option::is_some));
    for not in ["cli/v1.0", "cli/v1.0.0.0", "v1.0.0", "cli/vnext"] {
        assert_eq!(version(not), None, "{not}");
    }
}

/// D2's table in RFC-0099, a row to a tier and a column to a release. Every name has its line.
#[test]
fn after_1_0_the_tier_decides_when_a_name_may_leave() {
    let then = roster(
        r#"{
          "commands": [
            {"name": "kept", "tier": "stable"},
            {"name": "going", "tier": "stable", "deprecated": "cli/v2.0.0"},
            {"name": "trial", "tier": "experimental"}
          ],
          "report": [{"name": "rows", "values": ["a"], "tier": "stable"}],
          "config": [{"name": "mode", "values": ["b"], "tier": "stable"}]
        }"#,
    );
    let v = |tag: &str| version(tag).expect(tag);
    let left = |section: &str, name: &str, released: &str, now: &str| {
        let mut here = then.clone();
        here.get_mut(section).unwrap().remove(name).expect(name);
        let recorded = [line(section, name, now)];
        problems((v(released), v(now)), &then, &here, &recorded)
    };
    let major = |section: &str, name: &str| {
        vec![format!(
            "{section}: `{name}` is stable, and leaves only at a major release"
        )]
    };
    let every = [
        ("commands", "kept"),
        ("commands", "going"),
        ("commands", "trial"),
        ("report", "rows = a"),
        ("config", "mode = b"),
    ];
    // Before 1.0, and at 1.0 itself, the line is the whole rule.
    for (section, name) in every {
        for now in ["cli/v0.38.0", "cli/v1.0.0"] {
            assert!(left(section, name, "cli/v0.37.0", now).is_empty(), "{name}");
        }
        assert!(left(section, name, "cli/v1.0.0-rc.1", "cli/v1.0.0").is_empty());
    }
    // In a minor after it, only what was experimental may go.
    for (section, name) in every {
        let want = if name == "trial" {
            Vec::new()
        } else {
            major(section, name)
        };
        assert_eq!(left(section, name, "cli/v1.0.0", "cli/v1.1.0"), want);
    }
    // At a major, a name the table can mark also has to have been deprecated.
    for (section, name) in every {
        let want: &[&str] = if name == "kept" {
            &["commands: `kept` is stable, and the last release did not ship it deprecated"]
        } else {
            &[]
        };
        assert_eq!(left(section, name, "cli/v1.4.0", "cli/v2.0.0"), want);
        assert_eq!(left(section, name, "cli/v2.0.0-rc.1", "cli/v2.0.0"), want);
    }
    // Between releases the manifest still says the last one, so the line answers for it. Once
    // the manifest moves, it does.
    let early = |planned: &str, now: &str| {
        let mut here = then.clone();
        here.get_mut("commands").unwrap().remove("going");
        let recorded = [line("commands", "going", planned)];
        problems((v("cli/v1.4.0"), v(now)), &then, &here, &recorded)
    };
    assert!(early("cli/v2.0.0", "cli/v1.4.0").is_empty());
    assert_eq!(
        early("cli/v1.5.0", "cli/v1.4.0"),
        major("commands", "going")
    );
    assert_eq!(
        early("cli/v2.0.0", "cli/v1.5.0"),
        major("commands", "going")
    );
    // And the line is still owed at a major.
    let mut here = then.clone();
    here.get_mut("commands").unwrap().remove("going");
    assert_eq!(
        problems((v("cli/v1.4.0"), v("cli/v2.0.0")), &then, &here, &[]),
        ["commands: `going` is gone and has no line"]
    );
}

/// The shape the two marks of #2765 take: one key of a file, and every key of another.
#[test]
fn an_experimental_key_leaves_in_a_minor_with_a_line_and_its_stable_neighbour_does_not() {
    let then = roster(
        r#"{
          "oauth": [
            {"name": "issuer", "tier": "stable"},
            {"name": "scopes", "tier": "experimental"}
          ],
          "dispatch": [
            {"name": "model", "tier": "experimental"},
            {"name": "run", "tier": "experimental"}
          ]
        }"#,
    );
    let minor = (
        version("cli/v1.4.0").unwrap(),
        version("cli/v1.5.0").unwrap(),
    );
    let left = |section: &str, names: &[&str], recorded: &[Removal]| {
        let mut here = then.clone();
        let keys = here.get_mut(section).unwrap();
        keys.retain(|name, _| !names.contains(&name.as_str()));
        problems(minor, &then, &here, recorded)
    };
    let went = |section: &str, name: &str| line(section, name, "cli/v1.5.0");
    for (section, names) in [("oauth", &["scopes"][..]), ("dispatch", &["model", "run"])] {
        let lines: Vec<Removal> = names.iter().map(|name| went(section, name)).collect();
        assert_eq!(left(section, names, &lines), [""; 0]);
        let owed = names.iter();
        let owed = owed.map(|name| format!("{section}: `{name}` is gone and has no line"));
        assert_eq!(left(section, names, &[]), owed.collect::<Vec<_>>());
    }
    assert_eq!(
        left("oauth", &["issuer"], &[went("oauth", "issuer")]),
        ["oauth: `issuer` is stable, and leaves only at a major release"]
    );
}

/// A key of each kind of file, taken off a roster that has it (#2764, #2765). It needs a line
/// before 1.0, waits for a major after it, and may go in a minor where it is experimental.
#[test]
fn a_key_of_any_file_leaves_as_a_config_key_does() {
    let v = |tag: &str| version(tag).expect(tag);
    let minor = (v("cli/v1.4.0"), v("cli/v1.5.0"));
    for section in Kind::FILES.map(Kind::section) {
        let here = roster(&format!(
            r#"{{"{section}": [{{"name": "kept"}}, {{"name": "rows[].*.way", "values": ["up"]}}]}}"#
        ));
        for name in ["kept", "rows[].*.way = up"] {
            let mut gone = here.clone();
            gone.get_mut(section).unwrap().remove(name);
            let unrecorded = [format!("{section}: `{name}` is gone and has no line")];
            assert_eq!(problems(EARLY, &here, &gone, &[]), unrecorded);
            let early = [line(section, name, "cli/v0.38.0")];
            assert_eq!(problems(EARLY, &here, &gone, &early), [""; 0]);

            let recorded = [line(section, name, "cli/v1.5.0")];
            let at = |stable: bool, recorded: &[Removal]| {
                let mut then = here.clone();
                then.get_mut(section).unwrap().get_mut(name).unwrap().stable = stable;
                problems(minor, &then, &gone, recorded)
            };
            assert_eq!(
                at(true, &recorded),
                [format!(
                    "{section}: `{name}` is stable, and leaves only at a major release"
                )]
            );
            assert_eq!(at(false, &recorded), [""; 0]);
            assert_eq!(at(false, &[]), unrecorded);
        }
        // At a major, a stable key also has to have shipped deprecated.
        let gone = Roster::from([(section.to_string(), BTreeMap::new())]);
        let lines = ["kept", "rows[].*.way"].map(|name| line(section, name, "cli/v2.0.0"));
        let refused = problems((v("cli/v1.4.0"), v("cli/v2.0.0")), &here, &gone, &lines);
        let undeprecated = |r: &&String| r.contains("did not ship it deprecated");
        assert_eq!(
            refused.iter().filter(undeprecated).count(),
            2,
            "{refused:?}"
        );
    }
    // A table's line takes the keys below it, and not the same path in the other file.
    let here = roster(
        r#"{
          "binding": [
            {"name": "precedence"}, {"name": "precedence[].over"}, {"name": "subject"}
          ],
          "collation": [{"name": "seats"}]
        }"#,
    );
    let mut gone = here.clone();
    let binding = gone.get_mut("binding").unwrap();
    binding.retain(|name, _| !name.starts_with("precedence"));
    let table = [line("binding", "precedence", "cli/v0.38.0")];
    assert_eq!(problems(EARLY, &here, &gone, &table), [""; 0]);
    let elsewhere = [line("collation", "precedence", "cli/v0.38.0")];
    assert!(problems(EARLY, &here, &gone, &elsewhere).len() > 1);
    // At a major, a stable key also has to have shipped deprecated.
    let recorded = [line("binding", "precedence", "cli/v2.0.0")];
    let major = (v("cli/v1.4.0"), v("cli/v2.0.0"));
    let refused = problems(major, &here, &gone, &recorded);
    assert_eq!(refused.len(), 2, "{refused:?}");
    let undeprecated = |r: &String| r.contains("did not ship it deprecated");
    assert!(refused.iter().all(undeprecated), "{refused:?}");
    let mut shipped = here;
    let binding = shipped.get_mut("binding").unwrap();
    binding.values_mut().for_each(|mark| mark.deprecated = true);
    assert_eq!(problems(major, &shipped, &gone, &recorded), [""; 0]);
}

#[test]
fn a_stable_name_is_not_demoted_below_a_major() {
    let at = |tier: &str| {
        roster(&format!(
            r#"{{"commands": [{{"name": "kept", "tier": "{tier}"}}]}}"#
        ))
    };
    let v = |tag: &str| version(tag).expect(tag);
    let moved = |from: &str, to: &str, released: &str, now: &str| {
        problems((v(released), v(now)), &at(from), &at(to), &[]).len()
    };
    let (stable, trial) = ("stable", "experimental");
    assert_eq!(moved(stable, trial, "cli/v1.0.0", "cli/v1.1.0"), 1);
    assert_eq!(moved(stable, trial, "cli/v1.0.0", "cli/v2.0.0"), 0);
    assert_eq!(moved(stable, trial, "cli/v0.37.0", "cli/v0.38.0"), 0);
    assert_eq!(moved(trial, stable, "cli/v1.0.0", "cli/v1.1.0"), 0);
}

/// The release before the roster is the one absence that passes.
#[test]
fn only_a_release_older_than_the_roster_may_lack_one() {
    assert_eq!(released_roster("cli/v0.9.0", None), Ok(None));
    assert_eq!(released_roster(LAST_WITHOUT, None), Ok(None));
    for later in ["cli/v0.36.1", "cli/v0.37.0", "cli/v1.0.0", "cli/vnext"] {
        let refused = released_roster(later, None).expect_err(later);
        assert!(
            refused.contains(later) && refused.contains(ROSTER),
            "{refused}"
        );
    }
    assert_eq!(
        released_roster("cli/v0.37.0", Some(THEN)),
        Ok(Some(roster(THEN)))
    );
    // Carried by a release this gate thought had none: compared, not skipped.
    assert_eq!(
        released_roster(LAST_WITHOUT, Some(THEN)),
        Ok(Some(roster(THEN)))
    );
}

// ── the severity clause, over constructed rosters and notes ───────────────────

/// `checks` as [`severities`] reads them: `(name, severity)`, with "" for none declared.
fn declared(checks: &[(&str, &str)]) -> Severities {
    let entries: Vec<Value> = checks
        .iter()
        .map(|(name, severity)| match *severity {
            "" => serde_json::json!({ "name": name }),
            severity => serde_json::json!({ "name": name, "severity": severity }),
        })
        .collect();
    severities(&serde_json::json!({ "checks": entries }).to_string())
}

#[test]
fn a_new_error_or_a_raised_severity_has_to_be_named_in_a_note() {
    let minor = (RELEASED, (0, 38, 0, true));
    let then = declared(&[
        ("lint:a", "warn"),
        ("lint:b", "error"),
        ("lint:c", "info"),
        ("doctor:d", ""),
    ]);
    for (name, severity, why) in [
        ("lint:new", "error", "is new at error"),
        ("derive:new", "error", "is new at error"),
        ("lint:a", "error", "rose from warn to error"),
        ("lint:c", "warn", "rose from info to warn"),
        ("doctor:new", "", "is new, and may fail"),
        ("doctor:d", "error", "is new at error"),
    ] {
        let mut here = then.clone();
        here.extend(declared(&[(name, severity)]));
        assert_eq!(
            unannounced(minor, &then, &here, "A note about `lint:newer`."),
            [format!("`{name}` {why}, and no upgrade note names it")]
        );
        let note = format!("Now `{name}` fails.");
        assert!(unannounced(minor, &then, &here, &note).is_empty(), "{note}");
    }
}

#[test]
fn a_check_that_can_fail_nothing_new_needs_no_note() {
    let minor = (RELEASED, (0, 38, 0, true));
    let then = declared(&[
        ("lint:a", "warn"),
        ("lint:b", "error"),
        ("lint:gone", "error"),
    ]);
    let here = declared(&[
        ("lint:a", "info"),
        ("lint:b", "warn"),
        ("lint:new", "warn"),
        ("cycle:new", ""),
        ("propose:new", ""),
    ]);
    assert!(unannounced(minor, &then, &here, "").is_empty());
}

#[test]
fn a_patch_release_makes_no_check_stricter_whatever_the_notes_say() {
    let (then, here) = (
        declared(&[("lint:a", "warn")]),
        declared(&[("lint:a", "error")]),
    );
    let at = |now| unannounced((RELEASED, now), &then, &here, "`lint:a`");
    assert_eq!(
        at((0, 37, 1, true)),
        ["`lint:a` rose from warn to error, in a patch release"]
    );
    // Not yet prepared, a minor, and a major.
    for now in [RELEASED, (0, 38, 0, true), (1, 0, 0, true)] {
        assert!(at(now).is_empty(), "{now:?}");
    }
}

/// A note about the `cluster` command, or a `path` dependency, says nothing of a check.
#[test]
fn a_word_that_is_also_a_check_id_does_not_name_the_check() {
    let minor = (RELEASED, (0, 38, 0, true));
    let here = declared(&[("doctor:cluster", "")]);
    let about_the_command = "`cluster` takes a `path` now, and `yidam doctor` is as it was.";
    assert_eq!(
        unannounced(minor, &Severities::new(), &here, about_the_command),
        ["`doctor:cluster` is new, and may fail, and no upgrade note names it"]
    );
    assert!(unannounced(minor, &Severities::new(), &here, "New: `doctor:cluster`.").is_empty());

    for (check, note, named) in [
        ("lint:edge-cycle", "`edge-cycle`", true),
        ("lint:edge-cycle", "`lint:edge-cycle`", true),
        ("lint:edge-cycle", "edge-cycle", false),
        ("lint:edge-cycle", "`edge-cycles`", false),
        ("lint:cycle", "`cycle`", false),
        ("doctor:two-words", "`two-words`", false),
        ("doctor:two-words", "`doctor:two-words`", true),
        ("lint:my-policy:<name>", "`my-policy:no-drafts`", true),
        ("lint:my-policy:<name>", "`my-policies`", false),
    ] {
        assert_eq!(is_named(check, note), named, "{check} in {note}");
    }
}

/// A note filed for a release that shipped is about that release.
#[test]
fn only_a_note_for_a_release_not_yet_cut_counts() {
    let page = "Intro `a`.\n\n## cli/v0.38.0\n\n### New\n\n`b`\n\n## cli/v0.37.0\n\n`c`\n";
    let found = filed_since(page, RELEASED);
    assert!(found.contains("`b`"), "{found}");
    assert!(!found.contains("`a`") && !found.contains("`c`"), "{found}");
}

/// The real roster, so that the clause is not reading a column that moved.
#[test]
fn the_severity_column_is_read_from_the_roster_there_is() {
    let here = severities(&read(&canonical_repo_root(), ROSTER));
    let errors = here.values().flatten().filter(|s| *s == "error").count();
    assert!(errors > 20, "only {errors} checks read as error");
    let found = stricter(&Severities::new(), &here);
    assert!(
        found.len() > errors,
        "every error check and every doctor check is new"
    );
}
