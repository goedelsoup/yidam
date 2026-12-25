//! A public name does not leave in silence (#2589, RFC-0099 D2).
//!
//! Every other golden is compared with the same commit's code, so it passes when a name and its
//! golden leave together, and `UPDATE_GOLDENS=1` is how they leave together. The report field
//! `reconciled` left that way in `cli/v0.32.0`, under a `format_version` whose own table calls a
//! removed field a major bump. So this gate reads history: `surface/roster.json` as the last
//! `cli/v*` release carried it, against the one here. A name there and not here fails unless
//! `surface/removals.toml` has a line for it.
//!
//! `src/surface_roster.rs` keeps the roster true of the code and says how each section is
//! enumerated. The sections are read from the file here, so a new one is covered without an
//! edit. A section that is dropped is every name in it, removed.
//!
//! **The gate starts with the first release that carries a roster.** [`LAST_WITHOUT`] is the
//! last release that has none. Against that release or an older one there is nothing to
//! compare, and the test reports itself skipped. Against a later one a missing roster is a
//! failure, because the way to get there is to move or delete the file, and a gate that took
//! that for "not yet" would never compare anything again.
//!
//! What it does not hold: that a severity did not rise, which is RFC-0099 D3's clause, or that
//! a stable name leaves only at a major, which is D1's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use yidam::git::Git;

use crate::common::{canonical_repo_root, tracked_under};
use crate::plugin_version::last_release;

const ROSTER: &str = "yidam/cli/surface/roster.json";
const LEDGER: &str = "yidam/cli/surface/removals.toml";

/// The last release cut before the roster existed. If another is cut before this file reaches
/// `main`, that one is the last.
const LAST_WITHOUT: &str = "cli/v0.36.0";

/// The surfaces RFC-0099 D2 names. A roster may hold more.
const SECTIONS: [&str; 6] = [
    "commands",
    "flags",
    "report",
    "checks",
    "config",
    "environment",
];

/// Major, minor, patch, and whether it is the release itself: a pre-release sorts before it.
type Version = (u64, u64, u64, bool);

/// `cli/v1.2.3` or `cli/v1.2.3-rc.1`, to compare.
fn version(tag: &str) -> Option<Version> {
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

/// Every name in a roster, by section. A value a path allows is a name too: `path = value`.
type Roster = BTreeMap<String, BTreeSet<String>>;

fn roster(text: &str) -> Roster {
    let doc: BTreeMap<String, Vec<Value>> = serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("{ROSTER} is not sections of entries ({e})"));
    let names = |entry: &Value| -> Vec<String> {
        let name = entry["name"].as_str().expect("an entry has a name");
        let values = entry["values"].as_array().into_iter().flatten();
        std::iter::once(name.to_string())
            .chain(values.map(|v| format!("{name} = {}", v.as_str().expect("a value is text"))))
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
    /// part of. A command takes its subcommands, their flags and the fields of their reports
    /// with it, and a path all below it.
    fn covers(&self, section: &str, name: &str) -> bool {
        let below: &[&str] = match (self.surface.as_str(), section) {
            ("commands", "commands" | "flags") => &[" "],
            ("commands", "report") => return self.emitted(name).is_some(),
            (own, _) if own != section => return false,
            ("report" | "config", _) => &[".", "[]", " = "],
            _ => &[],
        };
        name.strip_prefix(self.name.as_str())
            .is_some_and(|rest| rest.is_empty() || below.iter().any(|b| rest.starts_with(b)))
    }

    /// The field `name` keys to what this line removes: to this line's command or one under it,
    /// or to this line's own `command: field`.
    fn emitted<'a>(&self, name: &'a str) -> Option<&'a str> {
        let (command, field) = name.split_once(": ")?;
        let gone = match self.surface.as_str() {
            "commands" => command
                .strip_prefix(self.name.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' ')),
            "report" => name == self.name,
            _ => false,
        };
        gone.then_some(field)
    }

    /// Whether `name` is a path below a top-level report field this line removes from `then`.
    ///
    /// A path below is not keyed by command, so it goes with the field only where no command in
    /// `here` still emits one of that name. Where one does, the path was lost from a report that
    /// is still there, and needs a line of its own.
    fn covers_below(&self, section: &str, name: &str, then: &Roster, here: &Roster) -> bool {
        let report = |roster: &Roster| -> Vec<String> {
            let names = roster.get("report").into_iter().flatten();
            names.cloned().collect()
        };
        let below = |field: &str| {
            name.strip_prefix(field)
                .is_some_and(|rest| [".", "[]"].iter().any(|b| rest.starts_with(b)))
        };
        let of = |n: &str| n.split_once(": ").is_some_and(|(_, field)| below(field));
        section == "report"
            && report(then)
                .iter()
                .any(|n| self.emitted(n).is_some_and(below))
            && !report(here).iter().any(|n| of(n))
    }

    fn holds(&self, roster: &Roster) -> bool {
        roster
            .get(&self.surface)
            .is_some_and(|names| names.contains(&self.name))
    }
}

/// What is wrong between the roster at `released` and the one `here`.
///
/// Only a line for a release after the last one speaks for a name leaving now. An older line is
/// about an older removal, and a name that came back and left again needs a line of its own.
/// Such a line also has to be true: its name was in the release and is gone from here. Without
/// that, a line for a command that is still there would excuse every flag taken off it.
fn problems(released: Version, then: &Roster, here: &Roster, ledger: &[Removal]) -> Vec<String> {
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
    let none = BTreeSet::new();
    for (section, names) in then {
        let now = here.get(section).unwrap_or(&none);
        for name in names.difference(now) {
            let recorded = |line: &&Removal| {
                line.covers(section, name) || line.covers_below(section, name, then, here)
            };
            if !speaking.iter().any(recorded) {
                out.push(format!("{section}: `{name}` is gone and has no line"));
            }
        }
    }
    out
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

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel} is unreadable: {e}"))
}

/// Skipped where there is no release to compare with, and where the last release is older than
/// the roster. Under CI the first is a failure: every job that runs this fetches the whole
/// history, and one that stopped would pass here for good.
#[test]
fn no_public_name_left_since_the_last_release_without_a_line() {
    let root = canonical_repo_root();
    let Some(tag) = last_release(&root) else {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: the public names are compared with the \
             last `cli/v*` release, and no such tag is reachable here",
        );
        return;
    };
    // Asked of the tree first, so that an unreadable object is an error and not an absence.
    let carried = Git::new(&root)
        .args(["ls-tree", "--name-only"])
        .rev(&tag)
        .paths([ROSTER])
        .run()
        .expect("the tree of a reachable tag is readable");
    let text = (!carried.trim().is_empty()).then(|| {
        Git::new(&root)
            .arg("show")
            .rev(format!("{tag}:{ROSTER}"))
            .run()
            .expect("a file the release lists is readable")
    });
    let then = match released_roster(&tag, text.as_deref()) {
        Ok(Some(then)) => then,
        Ok(None) => {
            ci_report::skipped(&format!(
                "release a version after {LAST_WITHOUT} first: {tag} was cut before {ROSTER} \
                 existed, so there are no released names to compare with"
            ));
            return;
        }
        Err(why) => panic!("{why}"),
    };
    let released = version(&tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
    let found = problems(
        released,
        &then,
        &roster(&read(&root, ROSTER)),
        &ledger(&read(&root, LEDGER)),
    );
    assert!(
        found.is_empty(),
        "public names and {LEDGER} disagree about what left since {tag}:\n  {}\n\nA script, an \
         editor or a corpus may use any of these. Put the name back, or add a line to {LEDGER} \
         with the release it will be gone from and the reason.",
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
        rostered.iter().any(|entry| {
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
        assert!(SECTIONS.contains(&line.surface.as_str()), "{line:?}");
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
        assert!(here.get_mut(*section).unwrap().remove(*name), "{name}");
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
            problems(RELEASED, &then, &here, &[]),
            [format!("{section}: `{name}` is gone and has no line")]
        );
        let recorded = [line(section, name, "cli/v0.38.0")];
        assert!(problems(RELEASED, &then, &here, &recorded).is_empty());
    }
    assert!(problems(RELEASED, &then, &then, &[]).is_empty());
}

#[test]
fn a_new_name_needs_no_line() {
    let then = without(&[("commands", "catalogue"), ("report", "state = shut")]);
    assert!(problems(RELEASED, &then, &roster(THEN), &[]).is_empty());
}

#[test]
fn a_section_that_is_gone_is_every_name_in_it() {
    let mut here = roster(THEN);
    here.remove("flags");
    assert_eq!(problems(RELEASED, &roster(THEN), &here, &[]).len(), 2);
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
    assert!(problems(RELEASED, &then, &without(&command), &recorded).is_empty());
    let more = [&command[..], &[("commands", "catalogue")]].concat();
    assert_eq!(
        problems(RELEASED, &then, &without(&more), &recorded),
        ["commands: `catalogue` is gone and has no line"]
    );

    let path = [
        ("report", "state"),
        ("report", "state = open"),
        ("report", "state = shut"),
    ];
    let recorded = [line("report", "state", "cli/v0.38.0")];
    assert!(problems(RELEASED, &then, &without(&path), &recorded).is_empty());
    let both = without(&[("report", "rows[].id"), ("report", "rows[].idle")]);
    assert_eq!(
        problems(
            RELEASED,
            &then,
            &both,
            &[line("report", "rows[].id", "cli/v0.38.0")]
        ),
        ["report: `rows[].idle` is gone and has no line"]
    );
}

/// `status: nodes` leaving is a removal while `graph: nodes` stays. The paths below the field are
/// shared, so they go with the last command that has it and not before.
#[test]
fn a_report_field_leaves_one_command_at_a_time() {
    let then = roster(
        r#"{"report": [
            {"name": "graph: nodes"}, {"name": "status: nodes"},
            {"name": "nodes[].id"}, {"name": "nodes_total"}
        ]}"#,
    );
    let gone = |names: &[&str]| {
        let mut here = then.clone();
        let report = here.get_mut("report").unwrap();
        names.iter().for_each(|n| assert!(report.remove(*n), "{n}"));
        here
    };
    let status = line("report", "status: nodes", "cli/v0.38.0");
    let graph = line("report", "graph: nodes", "cli/v0.38.0");
    assert_eq!(
        problems(RELEASED, &then, &gone(&["status: nodes"]), &[]),
        ["report: `status: nodes` is gone and has no line"]
    );
    let shared = gone(&["status: nodes", "nodes[].id"]);
    assert_eq!(
        problems(RELEASED, &then, &shared, &[status]),
        ["report: `nodes[].id` is gone and has no line"]
    );
    let status = line("report", "status: nodes", "cli/v0.38.0");
    let all = gone(&["status: nodes", "graph: nodes", "nodes[].id", "nodes_total"]);
    assert_eq!(
        problems(RELEASED, &then, &all, &[status, graph]),
        ["report: `nodes_total` is gone and has no line"]
    );
}

/// A command's line takes the fields of its reports, and of its subcommands', and the paths
/// below them that no other command has. A command that only starts with the same letters keeps
/// its own.
#[test]
fn a_command_takes_its_report_fields_with_it() {
    let then = roster(
        r#"{
          "commands": [{"name": "log"}, {"name": "log show"}, {"name": "logs"}],
          "report": [
            {"name": "log: rows"}, {"name": "log show: kind", "values": ["x"]},
            {"name": "logs: rows"}, {"name": "log: only"},
            {"name": "only.deep"}, {"name": "rows[].id"}
        ]}"#,
    );
    let mut here = then.clone();
    here.get_mut("commands").unwrap().retain(|n| n == "logs");
    let report = here.get_mut("report").unwrap();
    report.retain(|n| ["logs: rows", "rows[].id"].contains(&n.as_str()));
    let recorded = || [line("commands", "log", "cli/v0.38.0")];
    assert_eq!(
        problems(RELEASED, &then, &here, &recorded()),
        [""; 0],
        "one line for the command"
    );
    let mut more = here.clone();
    more.get_mut("report").unwrap().clear();
    assert_eq!(
        problems(RELEASED, &then, &more, &recorded()),
        ["report: `logs: rows` is gone and has no line"],
        "`rows[].id` went with the last command that had `rows`, and `logs` is another command"
    );
    let mut lost = here;
    lost.get_mut("report").unwrap().remove("rows[].id");
    assert_eq!(
        problems(RELEASED, &then, &lost, &recorded()),
        ["report: `rows[].id` is gone and has no line"],
        "`logs` still has `rows`"
    );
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
    assert!(report.remove("status: mode = x"));
    assert_eq!(
        problems(RELEASED, &then, &here, &[]),
        ["report: `status: mode = x` is gone and has no line"]
    );
    let value = [line("report", "status: mode = x", "cli/v0.38.0")];
    assert!(problems(RELEASED, &then, &here, &value).is_empty());
    let report = here.get_mut("report").unwrap();
    report.retain(|n| !n.starts_with("status: "));
    let field = [line("report", "status: mode", "cli/v0.38.0")];
    assert!(problems(RELEASED, &then, &here, &field).is_empty());
}

/// The line for an earlier removal does not excuse a later one, and a line about a name that is
/// still here, or never was, is refused rather than ignored.
#[test]
fn a_line_has_to_be_about_this_removal() {
    let then = roster(THEN);
    let here = without(&[("commands", "catalogue")]);
    for old in ["cli/v0.36.0", "cli/v0.37.0"] {
        assert_eq!(
            problems(
                RELEASED,
                &then,
                &here,
                &[line("commands", "catalogue", old)]
            )
            .len(),
            1,
            "{old}"
        );
    }
    let flag = without(&[("flags", "catalog fetch --root")]);
    let still = [line("commands", "catalog fetch", "cli/v0.38.0")];
    assert_eq!(
        problems(RELEASED, &then, &flag, &still),
        [
            "commands: `catalog fetch` has a line and is still here",
            "flags: `catalog fetch --root` is gone and has no line",
        ]
    );
    assert_eq!(
        problems(
            RELEASED,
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
