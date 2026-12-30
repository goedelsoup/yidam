//! A public name does not leave in silence (#2589, RFC-0099 D2).
//!
//! Every other golden is compared with the same commit's code, so it passes when a name and its
//! golden leave together, and `UPDATE_GOLDENS=1` is how they leave together. The report field
//! `reconciled` left that way in `cli/v0.32.0`, under a `format_version` whose own table calls a
//! removed field a major bump. So this gate reads history: `surface/roster.json` as the last
//! `cli/v*` release carried it, against the one here. A name there and not here fails unless
//! `surface/removals.toml` has a line for it, and an upgrade note lists what the line names. No
//! name of either tier leaves in a patch, and `0.x.z` is one where `z` is not 0 (#2772).
//!
//! **The last release is the last final one** (#2750, #2752). A candidate promises nothing, so
//! nothing here is compared with one. A notice only a candidate carried is no notice, a change
//! made between a candidate and its release is a change since the release before both, and a
//! name that came and went between two candidates was never public.
//!
//! **After `cli/v1.0.0` the tier picks the rule** (RFC-0099 D1). An `experimental` name still
//! needs only its line. A `stable` one also needs a higher major than the last release, and to
//! have been `deprecated` in that release's roster. What the tier table cannot mark (a report
//! path, a check id, or one value of a closed set) cannot have been deprecated, and a stable one
//! needs the line and the major. A report path has the tier of the command it is written with.
//! A name of either tier that was deprecated stays until the release its notice gave (#2751), and
//! the notice may move to a later release and not to an earlier one. A stable name becomes
//! experimental only at a major, after a notice of its own, since that is a removal in two steps
//! (#2753). An upgrade note lists it as it does a removal.
//!
//! **A notice is also held to every final release since `cli/v1.0.0`** (#2787, #2976). One that
//! was withdrawn is not in the last release, and a user read it all the same. So a new notice
//! gives no earlier release than any of those rosters did for that name. Nor does the name leave
//! before the latest release any of them gave, with no notice left or with a sooner one (#3033).
//! A marker counts here too: a name told to be stable until a major is there until that major.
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

use crate::common::{self, canonical_repo_root, tracked_under};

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

/// Major, minor, patch, and whether it is the final release: a candidate sorts before it.
///
/// Two candidates of one release compare equal. No rule here tells them apart, since only a
/// final release is compared with, and a candidate answers for the release it is one of.
pub(crate) type Version = (u64, u64, u64, bool);

/// `cli/v1.2.3` or `cli/v1.2.3-rc.1`, to compare.
pub(crate) fn version(tag: &str) -> Option<Version> {
    let text = tag.strip_prefix("cli/v")?;
    let (numbers, pre) = text
        .split_once('-')
        .map_or((text, None), |(n, p)| (n, Some(p)));
    if pre.is_some_and(|p| p.split('.').any(str::is_empty)) {
        return None;
    }
    let mut parts = numbers.split('.').map(|p| p.parse().ok());
    let found = (
        parts.next()??,
        parts.next()??,
        parts.next()??,
        pre.is_none(),
    );
    parts.next().is_none().then_some(found)
}

/// The release a version is, or is a candidate for.
fn core((major, minor, patch, _): Version) -> (u64, u64, u64) {
    (major, minor, patch)
}

/// The tag of the release a version is, or is a candidate for.
fn tag(version: Version) -> String {
    let (major, minor, patch) = core(version);
    format!("cli/v{major}.{minor}.{patch}")
}

/// Whether `next` is a patch of `released`, a final release, or a candidate for one.
fn is_patch(released: Version, next: Version) -> bool {
    next > released && (next.0, next.1) == (released.0, released.1)
}

/// What a roster says of a name besides that it is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    stable: bool,
    /// The release its notice says it leaves in, where it is deprecated.
    leaves: Option<Version>,
    /// The release its notice says it becomes experimental in, where it is stable until one.
    experimental_in: Option<Version>,
}

/// Every name in a roster, by section. A value a path allows is a name too: `path = value`.
type Roster = BTreeMap<String, BTreeMap<String, Mark>>;

fn roster(text: &str) -> Roster {
    let doc: BTreeMap<String, Vec<Value>> = serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("{ROSTER} is not sections of entries ({e})"));
    let names = |entry: &Value| -> Vec<(String, Mark)> {
        let name = entry["name"].as_str().expect("an entry has a name");
        let values = entry["values"].as_array().into_iter().flatten();
        let release = |column: &str| {
            entry[column].as_str().map(|tag| {
                version(tag).unwrap_or_else(|| panic!("{name}: {column} is `{tag}`, not a release"))
            })
        };
        let mark = Mark {
            stable: entry["tier"] != "experimental",
            leaves: release("deprecated"),
            experimental_in: release("experimental_in"),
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

    /// The name as a note lists it, backticks included.
    ///
    /// A command or a flag is written as it is typed. A variable and a check id say themselves
    /// what they are. A key does not say which file it is in, and two files may share one, so it
    /// has the roster's section in front, and a report field has its kind.
    fn as_listed(&self) -> String {
        let name = &self.name;
        match self.surface.as_str() {
            "commands" | "flags" => format!("`yidam {name}`"),
            "environment" | "checks" => format!("`{name}`"),
            "report" => format!("report field `{name}`"),
            file => format!("{file} key `{name}`"),
        }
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

/// Why a promise made of a name at `released`, a final release, still holds at `next`, or `None`
/// where it has ended. `markable` is whether the name could have been deprecated.
///
/// Up to and including 1.0 nothing is promised. After it a stable name is kept until a major that
/// a notice came before, and a deprecated one of either tier until the release its notice gave.
/// A candidate for that release is already without it, or nobody could try the release.
fn held(released: Version, next: Version, markable: bool, mark: Mark) -> Option<String> {
    if released < (1, 0, 0, true) {
        return None;
    }
    if mark.stable && next.0 <= released.0 {
        return Some("is stable, and leaves only at a major release".into());
    }
    match mark.leaves {
        None if mark.stable && markable => {
            Some("is stable, and the last release did not ship it deprecated".into())
        }
        Some(leaves) if core(next) < core(leaves) => Some(format!(
            "was shipped with a notice that it leaves in {}, and stays until then",
            tag(leaves)
        )),
        _ => None,
    }
}

/// Why a stable name may not become experimental at `now`, and what to do, or `None` where it may.
///
/// It may leave in any minor from then on, so this asks what [`held`] asks of a removal, with a
/// notice of its own: `Tier::StableUntil`, and not a deprecation.
fn undemotable(released: Version, now: Version, markable: bool, mark: Mark) -> Option<String> {
    if released < (1, 0, 0, true) {
        return None;
    }
    let wait = mark.experimental_in.map(|due| {
        format!(
            "Keep it so until the manifest says {}, and mark it experimental there",
            tag(due)
        )
    });
    let first = || {
        let advice = if markable {
            "Mark it `Tier::StableUntil` a later major in `tiers.rs`, and experimental in that \
             major once a final release has shipped the notice"
        } else {
            "It has the tier of its command, or of the name it is a value of, so that is what to \
             mark at a major"
        };
        advice.to_string()
    };
    if now.0 <= released.0 {
        let advice = wait.unwrap_or_else(first);
        return Some(format!(
            "is stable, and becomes experimental only at a major release. {advice}"
        ));
    }
    match mark.experimental_in {
        None if markable => Some(format!(
            "is stable, and the last release did not say that it becomes experimental. {}",
            first()
        )),
        Some(due) if core(now) < core(due) => Some(format!(
            "was shipped with a notice that it is stable until {}. {}",
            tag(due),
            wait.unwrap_or_default()
        )),
        _ => None,
    }
}

/// The notices of a name that is still here which now give an earlier release than the one the
/// last release shipped. A later one, or none, takes nothing from a user who was told.
///
/// A name that was to be stable until a release may not leave in an earlier one either (#3033).
fn hastened(released: Version, then: Mark, here: Mark) -> Vec<String> {
    if released < (1, 0, 0, true) {
        return Vec::new();
    }
    let earlier = |was: Option<Version>, is: Option<Version>| {
        let (was, is) = (was?, is?);
        (core(is) < core(was)).then(|| (tag(was), tag(is)))
    };
    let moved = [
        ("leaves", then.leaves, here.leaves),
        (
            "becomes experimental",
            then.experimental_in,
            here.experimental_in,
        ),
    ]
    .into_iter()
    .filter_map(|(what, was, is)| {
        let (was, is) = earlier(was, is)?;
        Some(format!(
            "was shipped with a notice that it {what} in {was}, and the notice may not move \
             earlier, to {is}"
        ))
    });
    let cut_short = earlier(then.experimental_in, here.leaves).map(|(was, is)| {
        format!(
            "was shipped with a notice that it is stable until {was}, and may not leave before \
             then, in {is}"
        )
    });
    moved.chain(cut_short).collect()
}

/// The notices `here` that give an earlier release than one in `shipped` did for the same name:
/// [`hastened`], asked of every release and not of the last one.
///
/// A notice many releases carried is reported once, for the first of them.
fn earlier_than_promised(shipped: &[(String, Roster)], here: &Roster) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (tag, then) in shipped {
        let released = version(tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
        for (section, names) in here {
            for (name, now) in names.iter().filter(|(name, _)| markable(section, name)) {
                let Some(was) = then.get(section).and_then(|names| names.get(name)) else {
                    continue;
                };
                for why in hastened(released, *was, *now) {
                    let found = format!("{section}: `{name}` {why}");
                    if seen.insert(found.clone()) {
                        out.push(format!("{found} (shipped in {tag})"));
                    }
                }
            }
        }
    }
    out
}

/// The release a name that is gone leaves in. The manifest keeps the last release's version until
/// the next one is prepared, and until then the ledger's line is what says it.
fn leaves_in((released, now): (Version, Version), line: Option<&Removal>) -> Version {
    line.and_then(|line| version(&line.release))
        .filter(|_| now <= released)
        .unwrap_or(now)
}

/// The names the last release had, `then`, that leave before a release any of `shipped` gave.
///
/// [`held`] asks this of the last release alone. A notice withdrawn before it is not there, and a
/// user read it all the same (#3033). Each name is reported once, for the latest release it was
/// given: that is the one to wait for.
fn left_early(
    shipped: &[(String, Roster)],
    (released, now): (Version, Version),
    then: &Roster,
    here: &Roster,
    ledger: &[Removal],
) -> Vec<String> {
    let mut out = Vec::new();
    for (section, names) in then {
        let still = here.get(section);
        let gone = |name: &&String| !still.is_some_and(|names| names.contains_key(*name));
        for name in names.keys().filter(gone) {
            let line = pending(released, ledger).find(|line| line.covers(section, name));
            let next = leaves_in((released, now), line);
            let promised = shipped.iter().flat_map(|(tag, roster)| {
                let mark = roster.get(section).and_then(|names| names.get(name));
                let given = mark.map(|m| {
                    [
                        ("leaves in", m.leaves),
                        ("is stable until", m.experimental_in),
                    ]
                });
                let given = given.into_iter().flatten();
                given.filter_map(move |(what, due)| Some((due?, what, tag)))
            });
            // The first release that gave it, where several gave the same one.
            let latest = promised.rev().max_by_key(|(due, ..)| core(*due));
            if let Some((due, what, shipped_in)) =
                latest.filter(|(due, ..)| core(next) < core(*due))
            {
                out.push(format!(
                    "{section}: `{name}` was shipped with a notice that it {what} {}, and leaves \
                     before then, in {} (shipped in {shipped_in})",
                    tag(due),
                    tag(next)
                ));
            }
        }
    }
    out
}

/// What is wrong between the roster at `released` and the one `here`, in a tree whose manifest
/// says `now`.
///
/// Only a line for a release after the last one speaks for a name leaving now. An older line is
/// about an older removal, and a name that came back and left again needs a line of its own.
/// Such a line also has to be true: its name was in the release and is gone from here. Without
/// that, a line for a command that is still there would excuse every flag taken off it.
///
/// A demotion has no line to say which release it is for, so the manifest has to say it.
fn problems(
    (released, now): (Version, Version),
    then: &Roster,
    here: &Roster,
    ledger: &[Removal],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut speaking = Vec::new();
    for line in pending(released, ledger) {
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
            let markable = markable(section, name);
            if let Some(left) = still.get(name) {
                let mut wrong = Vec::new();
                if mark.stable && !left.stable {
                    wrong.extend(undemotable(released, now, markable, *mark));
                }
                if markable {
                    wrong.extend(hastened(released, *mark, *left));
                }
                let wrong = wrong.iter();
                out.extend(wrong.map(|why| format!("{section}: `{name}` {why}")));
                continue;
            }
            let line = speaking.iter().find(|line| line.covers(section, name));
            if line.is_none() {
                out.push(format!("{section}: `{name}` is gone and has no line"));
            }
            let next = leaves_in((released, now), line.copied());
            let why = held(released, next, markable, *mark).or_else(|| {
                let patch = "leaves in a patch, and a name leaves only in a minor or a major";
                is_patch(released, next).then(|| patch.into())
            });
            out.extend(why.map(|why| format!("{section}: `{name}` {why}")));
        }
    }
    out
}

/// The lines about a release later than `released`.
fn pending(released: Version, ledger: &[Removal]) -> impl Iterator<Item = &Removal> {
    ledger
        .iter()
        .filter(move |line| version(&line.release).is_some_and(|v| v > released))
}

/// What a note's list of removed names starts with.
const REMOVED: &str = "Removed:";
/// What its list of names that were stable until now starts with.
const DEMOTED: &str = "Now experimental:";

/// The removals since `released` that no note lists (#2754).
///
/// Asked of the ledger and not of the rosters, so a note owes what its line does: one that lists
/// a command answers for its flags and its report. A name that is gone with no line at all is
/// [`problems`]'s to refuse.
fn unnoted(released: Version, ledger: &[Removal], notes: &str) -> Vec<String> {
    let listed = listed_in(notes, REMOVED);
    pending(released, ledger)
        .filter(|line| !listed.contains(&line.as_listed()))
        .map(|line| {
            format!(
                "{}: no upgrade note has a paragraph that starts `{REMOVED}` and lists {}",
                line.surface,
                line.as_listed()
            )
        })
        .collect()
}

/// The names that became experimental and that no note lists. One that lists a command answers for
/// its subcommands and flags, and a key for the keys below it, as a line in the ledger does.
fn undeclared(then: &Roster, here: &Roster, notes: &str) -> Vec<String> {
    let listed = listed_in(notes, DEMOTED);
    let mut demoted = Vec::new();
    for (section, names) in then {
        for (name, was) in names.iter().filter(|(name, _)| markable(section, name)) {
            let is = here.get(section).and_then(|names| names.get(name));
            if was.stable && is.is_some_and(|is| !is.stable) {
                // A line in all but the release: it is what says which names are below which.
                demoted.push(Removal {
                    surface: section.clone(),
                    name: name.clone(),
                    release: String::new(),
                    reason: String::new(),
                });
            }
        }
    }
    let within = |part: &Removal| {
        demoted.iter().any(|whole| {
            let itself = (&whole.surface, &whole.name) == (&part.surface, &part.name);
            !itself && whole.covers(&part.surface, &part.name)
        })
    };
    demoted
        .iter()
        .filter(|name| !within(name) && !listed.contains(&name.as_listed()))
        .map(|name| {
            format!(
                "{}: no upgrade note has a paragraph that starts `{DEMOTED}` and lists {}",
                name.surface,
                name.as_listed()
            )
        })
        .collect()
}

/// The names in the lists of `notes` that start with `start`, one of the two above, each as
/// [`Removal::as_listed`] writes it.
///
/// Only there does a name say what became of it. Notes name commands for every other reason: one
/// about speed says `yidam query`, and one about `intersect` says "`intersect check`, `run` and
/// `diff`". The rest of the paragraph is read as prose, so what to use instead is not listed.
fn listed_in(notes: &str, start: &str) -> BTreeSet<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut inside = false;
    for text in notes.lines().map(str::trim) {
        if text.is_empty() {
            inside = false;
        } else if text.starts_with(start) {
            inside = true;
            paragraphs.push(String::new());
        }
        if let Some(paragraph) = paragraphs.last_mut().filter(|_| inside) {
            // A code span of several words may be wrapped.
            paragraph.push_str(text);
            paragraph.push(' ');
        }
    }
    paragraphs
        .iter()
        .flat_map(|p| leading_list(&p[start.len()..]))
        .collect()
}

/// The code spans `text` opens with, each with the kind in front of it. A comma or an "and"
/// goes between two, and the first other word ends the list.
fn leading_list(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut parts = text.split('`');
    while let (Some(before), Some(name)) = (parts.next(), parts.next()) {
        let mut before = before.trim();
        if !out.is_empty() {
            let after_comma = before.strip_prefix(',').map(str::trim_start);
            let after_and = after_comma.unwrap_or(before).strip_prefix("and");
            let Some(rest) = after_and.or(after_comma) else {
                break;
            };
            before = rest.trim_start();
        }
        let kind = before
            .strip_suffix(" key")
            .is_some_and(|k| !k.contains(' '));
        match before {
            "" => out.push(format!("`{name}`")),
            _ if kind || before == "report field" => out.push(format!("{before} `{name}`")),
            _ => break,
        }
    }
    out
}

fn is_quoted(name: &str, notes: &str) -> bool {
    notes.contains(&format!("`{name}`"))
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
        None => is_quoted(n, notes),
    };
    let bare = check
        .split_once(':')
        .filter(|(command, id)| *command != "doctor" && id.contains('-'));
    quoted(check) || bare.is_some_and(|(_, id)| quoted(id))
}

/// What got stricter and may not have, or not without a word.
///
/// The manifest keeps the last release's version until the next is prepared, so only a manifest
/// that has moved says the next release is a patch. `released` is final, so what a candidate for
/// a patch made stricter is still asked about when the patch itself is cut.
fn unannounced(
    (released, now): (Version, Version),
    then: &Severities,
    here: &Severities,
    notes: &str,
) -> Vec<String> {
    let patch = is_patch(released, now);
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
    let mut headings = common::note_headings(page).into_iter().peekable();
    for (n, line) in page.lines().enumerate() {
        if let Some((_, heading)) = headings.next_if(|(at, _)| *at == n + 1) {
            if let Some(tag) = heading.strip_prefix("## ") {
                later = version(tag).is_some_and(|v| v > released);
            }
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
            out.push('\n');
        }
    }
    out
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel} is unreadable: {e}"))
}

/// The nearest final `cli/v*` release this checkout can reach. A tag with a hyphen is a candidate.
fn last_final(root: &Path) -> Option<String> {
    Git::new(root)
        .args(["describe", "--tags", "--abbrev=0"])
        .args(["--match", "cli/v*", "--exclude", "cli/v*-*"])
        .try_run()
}

/// The roster file `tag` carries, or `None` where its tree has none.
fn roster_text(root: &Path, tag: &str) -> Option<String> {
    // Asked of the tree first, so that an unreadable object is an error and not an absence.
    let carried = Git::new(root)
        .args(["ls-tree", "--name-only"])
        .rev(tag)
        .paths([ROSTER])
        .run()
        .expect("the tree of a reachable tag is readable");
    (!carried.trim().is_empty()).then(|| {
        Git::new(root)
            .arg("show")
            .rev(format!("{tag}:{ROSTER}"))
            .run()
            .expect("a file the release lists is readable")
    })
}

/// Every final release from `cli/v1.0.0` on that this checkout can reach, oldest first, with its
/// roster. Reachable, as in [`last_final`]: a later release says nothing about an older tree.
fn shipped_since_one(root: &Path) -> Vec<(String, Roster)> {
    let tags = Git::new(root)
        .args(["tag", "--merged", "HEAD", "--list", "cli/v*"])
        .run()
        .expect("the tags of a repository are readable");
    let mut finals: Vec<(Version, &str)> = tags
        .lines()
        .filter_map(|tag| Some((version(tag)?, tag)))
        .filter(|(v, _)| v.3 && *v >= (1, 0, 0, true))
        .collect();
    finals.sort_unstable();
    finals
        .into_iter()
        .map(|(_, tag)| {
            let carried = released_roster(tag, roster_text(root, tag).as_deref());
            let roster = carried.unwrap_or_else(|why| panic!("{why}"));
            (tag.into(), roster.expect("LAST_WITHOUT is before 1.0"))
        })
        .collect()
}

/// The last final release and the roster it carried, as text.
///
/// Skipped where there is no release to compare with, and where the last release is older than
/// the roster. Under CI the first is a failure: every job that runs this fetches the whole
/// history, and one that stopped would pass here for good.
fn last_carried(root: &Path) -> Option<(String, String)> {
    let Some(tag) = last_final(root) else {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: the public names are compared with the \
             last final `cli/v*` release, and no such tag is reachable here",
        );
        return None;
    };
    let text = roster_text(root, &tag);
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
         marked deprecated in `yidam/cli/src/tiers.rs` for one final release first.",
        found.join("\n  ")
    );
}

/// Every roster whose notices bind, or `None` where the test is to be skipped.
///
/// The comparison above reads one release, and a notice withdrawn before it is not there (#2976).
/// A clone that lacks some of the history would pass for what it cannot see, so it is skipped
/// like one with no release at all, and under CI both are failures.
fn binding(root: &Path) -> Option<Vec<(String, Roster)>> {
    if last_final(root).is_none() || yidam::git::is_shallow(root) {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: a notice is compared with the ones every \
             final `cli/v*` release carried, and this clone does not have them all",
        );
        return None;
    }
    let shipped = shipped_since_one(root);
    if shipped.is_empty() {
        ci_report::skipped(
            "release cli/v1.0.0 first: a notice binds from that release on, and no final release \
             reachable here is that one or later",
        );
        return None;
    }
    Some(shipped)
}

/// A withdrawn notice still holds a removal, where the last release shows none (#3033).
#[test]
fn no_name_leaves_before_a_release_that_any_release_since_one_gave() {
    let root = canonical_repo_root();
    let Some(shipped) = binding(&root) else {
        return;
    };
    let (tag, then) = shipped.last().expect("`binding` gives none that is empty");
    let released = version(tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
    let found = left_early(
        &shipped,
        (released, manifest_version()),
        then,
        &roster(&read(&root, ROSTER)),
        &ledger(&read(&root, LEDGER)),
    );
    assert!(
        found.is_empty(),
        "these names leave before a release that a user was told to expect them until:\n  {}\n\n\
         Put the name back and keep it until that release. Withdrawing the notice does not make \
         the name free to leave sooner.",
        found.join("\n  ")
    );
}

#[test]
fn no_notice_gives_an_earlier_release_than_any_release_since_one_did() {
    let root = canonical_repo_root();
    let Some(shipped) = binding(&root) else {
        return;
    };
    let found = earlier_than_promised(&shipped, &roster(&read(&root, ROSTER)));
    assert!(
        found.is_empty(),
        "these notices give less time than a user was told, in a release that may since have \
         been followed by one without the notice:\n  {}\n\nName that release or a later one in \
         `yidam/cli/src/tiers.rs`, and regenerate {ROSTER}.",
        found.join("\n  ")
    );
}

/// Skipped where the first comparison is and for the same reasons.
#[test]
fn no_public_name_left_or_was_demoted_since_the_last_release_without_a_note() {
    let root = canonical_repo_root();
    let Some((tag, text)) = last_carried(&root) else {
        return;
    };
    let released = version(&tag).unwrap_or_else(|| panic!("{tag} is not cli/v<x>.<y>.<z>"));
    let notes = notes_since(&root, released);
    let mut found = unnoted(released, &ledger(&read(&root, LEDGER)), &notes);
    let here = roster(&read(&root, ROSTER));
    found.extend(undeclared(&roster(&text), &here, &notes));
    assert!(
        found.is_empty(),
        "these left or became experimental since {tag}, and nobody who upgrades is told:\n  \
         {}\n\nList each one in a note under {STAGED}/, in backticks and as it is written here.",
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
    assert_eq!(version("cli/v1.0.0-rc.1"), version("cli/v1.0.0-rc.2"));
    for not in [
        "cli/v1.0",
        "cli/v1.0.0.0",
        "cli/v1.0.0-",
        "cli/v1.0.0-rc.",
        "v1.0.0",
        "cli/vnext",
    ] {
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
        assert_eq!(left(section, name, "cli/v1.4.0", "cli/v2.0.0-rc.1"), want);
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
                let mark = Mark {
                    stable,
                    leaves: None,
                    experimental_in: None,
                };
                then.get_mut(section)
                    .unwrap()
                    .insert(name.to_string(), mark);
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
    binding
        .values_mut()
        .for_each(|mark| mark.leaves = version("cli/v2.0.0"));
    assert_eq!(problems(major, &shipped, &gone, &recorded), [""; 0]);
}

/// A user was told a release, so the name is there until that one, whatever its tier (#2751).
#[test]
fn a_deprecated_name_stays_until_the_release_its_notice_gave() {
    let v = |tag: &str| version(tag).expect(tag);
    let left = |tier: &str, leaves: &str, released: &str, now: &str| {
        let then = roster(&format!(
            r#"{{"config": [{{"name": "mode", "tier": "{tier}", "deprecated": "{leaves}",
                "values": ["a"]}}]}}"#
        ));
        let recorded = [line("config", "mode", now)];
        problems((v(released), v(now)), &then, &Roster::new(), &recorded)
    };
    for (tier, leaves, released, now, may) in [
        ("stable", "cli/v3.0.0", "cli/v1.4.0", "cli/v2.0.0", false),
        ("stable", "cli/v3.0.0", "cli/v2.9.0", "cli/v3.0.0", true),
        ("stable", "cli/v3.0.0", "cli/v3.0.0", "cli/v4.0.0", true),
        (
            "stable",
            "cli/v3.0.0",
            "cli/v1.4.0",
            "cli/v3.0.0-rc.1",
            true,
        ),
        (
            "stable",
            "cli/v3.0.0",
            "cli/v1.4.0",
            "cli/v2.0.0-rc.1",
            false,
        ),
        // One before it, it, and its candidate, where a minor may be named.
        (
            "experimental",
            "cli/v1.6.0",
            "cli/v1.4.0",
            "cli/v1.5.0",
            false,
        ),
        (
            "experimental",
            "cli/v1.6.0",
            "cli/v1.5.0",
            "cli/v1.6.0",
            true,
        ),
        (
            "experimental",
            "cli/v1.6.0",
            "cli/v1.5.0",
            "cli/v1.6.0-rc.1",
            true,
        ),
        (
            "experimental",
            "cli/v1.6.1",
            "cli/v1.5.0",
            "cli/v1.6.0",
            false,
        ),
        (
            "experimental",
            "cli/v2.0.0",
            "cli/v1.4.0",
            "cli/v1.5.0",
            false,
        ),
        // Nothing is promised up to 1.0 and including it.
        ("stable", "cli/v3.0.0", "cli/v0.37.0", "cli/v1.0.0", true),
        ("stable", "cli/v3.0.0", "cli/v1.0.0", "cli/v2.0.0", false),
    ] {
        let want: Vec<String> = ["mode", "mode = a"]
            .iter()
            .filter(|_| !may)
            .map(|name| {
                format!(
                    "config: `{name}` was shipped with a notice that it leaves in {leaves}, and \
                     stays until then"
                )
            })
            .collect();
        assert_eq!(
            left(tier, leaves, released, now),
            want,
            "{tier}, to leave in {leaves}: {released} to {now}"
        );
    }
    // Before the manifest moves, the line says which release it is for.
    let then =
        roster(r#"{"config": [{"name": "mode", "tier": "stable", "deprecated": "cli/v3.0.0"}]}"#);
    let at = |planned: &str| {
        let recorded = [line("config", "mode", planned)];
        let last = v("cli/v1.4.0");
        problems((last, last), &then, &Roster::new(), &recorded).len()
    };
    assert_eq!((at("cli/v2.0.0"), at("cli/v3.0.0")), (1, 0));
}

/// An experimental name may leave in any minor, so a demotion takes what a removal does (#2753).
#[test]
fn a_stable_name_is_demoted_only_at_a_major_and_after_its_own_notice() {
    let v = |tag: &str| version(tag).expect(tag);
    let demoted = |section: &str, notice: &str, released: &str, now: &str| {
        let at = |tier: &str, notice: &str| {
            roster(&format!(
                r#"{{"{section}": [{{"name": "kept", "tier": "{tier}"{notice}}}]}}"#
            ))
        };
        let (then, here) = (at("stable", notice), at("experimental", ""));
        assert!(problems((v(released), v(now)), &here, &then, &[]).is_empty());
        problems((v(released), v(now)), &then, &here, &[])
    };
    let two = r#", "experimental_in": "cli/v2.0.0""#;
    let three = r#", "experimental_in": "cli/v3.0.0""#;
    let leaving = r#", "deprecated": "cli/v2.0.0""#;
    let first = "Mark it `Tier::StableUntil`";
    let wait = "until the manifest says cli/v2.0.0";
    let later = "until the manifest says cli/v3.0.0";
    for (section, notice, released, now, refused) in [
        // Up to and including 1.0 nothing is promised.
        ("commands", "", "cli/v0.37.0", "cli/v0.38.0", None),
        ("commands", "", "cli/v0.37.0", "cli/v1.0.0", None),
        // A minor, noticed or not, and a manifest nobody has moved.
        ("commands", "", "cli/v1.0.0", "cli/v1.1.0", Some(first)),
        ("commands", two, "cli/v1.4.0", "cli/v1.5.0", Some(wait)),
        ("commands", two, "cli/v1.4.0", "cli/v1.4.0", Some(wait)),
        // A major: with no notice, with one, before the release it gave, and after it.
        ("commands", "", "cli/v1.4.0", "cli/v2.0.0", Some(first)),
        ("commands", two, "cli/v1.4.0", "cli/v2.0.0", None),
        ("commands", two, "cli/v1.4.0", "cli/v2.0.0-rc.1", None),
        ("commands", three, "cli/v1.4.0", "cli/v2.0.0", Some(later)),
        ("commands", two, "cli/v2.1.0", "cli/v3.0.0", None),
        // Told that it leaves is not told that it stays with no promise.
        ("commands", leaving, "cli/v1.4.0", "cli/v2.0.0", Some(first)),
        // A report path cannot be marked, and goes with its command.
        ("report", "", "cli/v1.4.0", "cli/v2.0.0", None),
        (
            "report",
            "",
            "cli/v1.4.0",
            "cli/v1.5.0",
            Some("tier of its command"),
        ),
    ] {
        let found = demoted(section, notice, released, now);
        let as_wanted = match refused {
            None => found.is_empty(),
            Some(advice) => matches!(&found[..], [one] if one.contains(advice)),
        };
        assert!(
            as_wanted,
            "{section}{notice}, {released} to {now}: {found:?}"
        );
    }
}

/// The marker is not a deprecation, so a name that only has it may not leave (#2753).
#[test]
fn a_name_that_becomes_experimental_may_not_leave_instead() {
    let v = |tag: &str| version(tag).expect(tag);
    let then = roster(
        r#"{"commands": [{"name": "lab", "tier": "stable", "experimental_in": "cli/v2.0.0"}]}"#,
    );
    let now = (v("cli/v1.4.0"), v("cli/v2.0.0"));
    let recorded = [line("commands", "lab", "cli/v2.0.0")];
    assert_eq!(
        problems(now, &then, &Roster::new(), &recorded),
        ["commands: `lab` is stable, and the last release did not ship it deprecated"]
    );
}

/// A user was told a release, so the next one may give more time and not less.
#[test]
fn a_notice_moves_later_and_never_earlier() {
    let v = |tag: &str| version(tag).expect(tag);
    for (column, what) in [
        ("deprecated", "leaves"),
        ("experimental_in", "becomes experimental"),
    ] {
        let at = |notice: Option<&str>| {
            let notice = notice.map_or_else(String::new, |tag| format!(r#", "{column}": "{tag}""#));
            roster(&format!(
                r#"{{"config": [{{"name": "mode", "tier": "stable", "values": ["a"]{notice}}}]}}"#
            ))
        };
        let moved = |from: Option<&str>, to: Option<&str>, released: &str| {
            problems((v(released), v("cli/v1.5.0")), &at(from), &at(to), &[])
        };
        let three = Some("cli/v3.0.0");
        assert_eq!(
            moved(three, Some("cli/v2.0.0"), "cli/v1.4.0"),
            [format!(
                "config: `mode` was shipped with a notice that it {what} in cli/v3.0.0, and the \
                 notice may not move earlier, to cli/v2.0.0"
            )]
        );
        // The same, later, withdrawn and new.
        for (from, to) in [
            (three, three),
            (three, Some("cli/v4.0.0")),
            (three, None),
            (None, Some("cli/v2.0.0")),
        ] {
            assert_eq!(moved(from, to, "cli/v1.4.0"), [""; 0], "{from:?} to {to:?}");
        }
        // Nothing is promised up to 1.0.
        assert_eq!(moved(three, Some("cli/v2.0.0"), "cli/v0.37.0"), [""; 0]);
        assert_eq!(moved(three, Some("cli/v2.0.0"), "cli/v1.0.0").len(), 1);
    }
}

/// The two columns of a notice, and what each says of the name.
const NOTICES: [(&str, &str); 2] = [
    ("deprecated", "leaves"),
    ("experimental_in", "becomes experimental"),
];

/// A roster with one command, `old`, and `notice` as its `(column, release)`.
fn noticed(notice: Option<(&str, &str)>) -> String {
    let notice = notice.map_or_else(String::new, |(column, release)| {
        format!(r#", "{column}": "{release}""#)
    });
    format!(r#"{{"commands": [{{"name": "old", "tier": "stable"{notice}}}]}}"#)
}

/// Every release a user may have read a notice in counts, and not the last one only (#2976).
#[test]
fn a_withdrawn_notice_still_holds_the_next_one() {
    for (column, what) in NOTICES {
        let found = |shipped: &[(&str, Option<&str>)], here: &str| {
            let shipped: Vec<_> = shipped
                .iter()
                .map(|(tag, to)| (tag.to_string(), roster(&noticed(to.map(|to| (column, to))))))
                .collect();
            earlier_than_promised(&shipped, &roster(&noticed(Some((column, here)))))
        };
        let refused = |was: &str, is: &str, tag: &str| {
            format!(
                "commands: `old` was shipped with a notice that it {what} in {was}, and the \
                 notice may not move earlier, to {is} (shipped in {tag})"
            )
        };
        // Shipped, withdrawn, and then given an earlier release.
        let three = Some("cli/v3.0.0");
        let withdrawn = [("cli/v1.4.0", three), ("cli/v1.5.0", None)];
        assert_eq!(
            found(&withdrawn, "cli/v2.0.0"),
            [refused("cli/v3.0.0", "cli/v2.0.0", "cli/v1.4.0")]
        );
        // The same release and a later one take nothing from anyone.
        for allowed in ["cli/v3.0.0", "cli/v4.0.0"] {
            assert_eq!(found(&withdrawn, allowed), [""; 0], "{column} {allowed}");
        }
        // One notice in two releases is one line. An earlier one that shipped all the same does
        // not lower the bar.
        let lowered = [
            ("cli/v1.4.0", three),
            ("cli/v1.5.0", three),
            ("cli/v1.6.0", Some("cli/v2.0.0")),
        ];
        assert_eq!(
            found(&lowered, "cli/v2.0.0"),
            [refused("cli/v3.0.0", "cli/v2.0.0", "cli/v1.4.0")]
        );
        // 1.0.0 is the first release whose notice binds.
        assert_eq!(found(&[("cli/v1.0.0", three)], "cli/v2.0.0").len(), 1);
        assert_eq!(found(&[("cli/v0.40.0", three)], "cli/v2.0.0"), [""; 0]);
    }
    // Another name's notice binds nothing here.
    let shipped = |text: &str| [("cli/v1.4.0".to_string(), roster(text))];
    let here = roster(&noticed(Some(("deprecated", "cli/v2.0.0"))));
    let other = noticed(Some(("deprecated", "cli/v3.0.0"))).replace("old", "older");
    assert_eq!(earlier_than_promised(&shipped(&other), &here), [""; 0]);
}

/// Told that a name is stable until a major, a user is not then told that it leaves in an earlier
/// one (#3033). The other way round takes nothing: a name that was to leave stays, with no promise.
#[test]
fn a_name_stable_until_a_release_may_not_be_noticed_to_leave_before_it() {
    let mark = |column: &str, tag: &str| roster(&noticed(Some((column, tag))));
    let marked = |tag: &str| vec![(tag.to_string(), mark("experimental_in", "cli/v3.0.0"))];
    let refused = "commands: `old` was shipped with a notice that it is stable until cli/v3.0.0, \
                   and may not leave before then, in cli/v2.0.0";
    let sooner = mark("deprecated", "cli/v2.0.0");
    // Straight after the marker, and with a release between that carried neither.
    let mut shipped = marked("cli/v1.4.0");
    let want = [format!("{refused} (shipped in cli/v1.4.0)")];
    assert_eq!(earlier_than_promised(&shipped, &sooner), want);
    shipped.push(("cli/v1.5.0".into(), roster(&noticed(None))));
    assert_eq!(earlier_than_promised(&shipped, &sooner), want);
    let v = |tag: &str| version(tag).expect(tag);
    let (then, now) = (mark("experimental_in", "cli/v3.0.0"), v("cli/v1.5.0"));
    assert_eq!(
        problems((v("cli/v1.4.0"), now), &then, &sooner, &[]),
        [refused]
    );

    // That release and a later one, and a marker from before 1.0.
    for leaves in ["cli/v3.0.0", "cli/v4.0.0"] {
        let here = mark("deprecated", leaves);
        assert_eq!(earlier_than_promised(&shipped, &here), [""; 0], "{leaves}");
    }
    assert_eq!(
        earlier_than_promised(&marked("cli/v0.40.0"), &sooner),
        [""; 0]
    );
    let leaving = [("cli/v1.4.0".to_string(), mark("deprecated", "cli/v3.0.0"))];
    let marker = mark("experimental_in", "cli/v2.0.0");
    assert_eq!(earlier_than_promised(&leaving, &marker), [""; 0]);
}

/// The first path of #3033: a notice is withdrawn, and the next minor drops the name.
#[test]
fn a_withdrawn_notice_still_holds_the_removal() {
    let v = |tag: &str| version(tag).expect(tag);
    let named = |tier: &str, notice: &str| {
        roster(&format!(
            r#"{{"commands": [{{"name": "lab", "tier": "{tier}"{notice}}}]}}"#
        ))
    };
    let three = r#", "deprecated": "cli/v3.0.0""#;
    let four = r#", "deprecated": "cli/v4.0.0""#;
    let until = r#", "experimental_in": "cli/v3.0.0""#;
    let release = |tag: &str, roster: Roster| (tag.to_string(), roster);
    let left = |shipped: &[(String, Roster)], now: &str, planned: &str| {
        let (last, then) = shipped.last().unwrap();
        let recorded = [line("commands", "lab", planned)];
        let at = (v(last), v(now));
        left_early(shipped, at, then, &Roster::new(), &recorded)
    };
    let refused = |says: &str, now: &str, tag: &str| {
        [format!(
            "commands: `lab` was shipped with a notice that it {says}, and leaves before then, in \
             {now} (shipped in {tag})"
        )]
    };

    let withdrawn = [
        release("cli/v1.4.0", named("experimental", three)),
        release("cli/v1.5.0", named("experimental", "")),
    ];
    let early = refused("leaves in cli/v3.0.0", "cli/v1.6.0", "cli/v1.4.0");
    assert_eq!(left(&withdrawn, "cli/v1.6.0", "cli/v1.6.0"), early);
    // The manifest has not moved, so the line says which release it is for.
    assert_eq!(left(&withdrawn, "cli/v1.5.0", "cli/v1.6.0"), early);
    // The last release's comparison sees no notice, which is why this one is needed.
    let recorded = [line("commands", "lab", "cli/v1.6.0")];
    let last = (v("cli/v1.5.0"), v("cli/v1.6.0"));
    assert_eq!(
        problems(last, &withdrawn[1].1, &Roster::new(), &recorded),
        [""; 0]
    );
    // The release it gave, its candidate, and one after it.
    for now in ["cli/v3.0.0", "cli/v3.0.0-rc.1", "cli/v3.1.0"] {
        assert_eq!(left(&withdrawn, now, now), [""; 0], "{now}");
    }

    // A marker holds as a notice does. The latest release given is the one to wait for, and the
    // first release that gave it is the one named.
    let marked = [
        release("cli/v1.4.0", named("stable", until)),
        release("cli/v1.5.0", named("experimental", "")),
    ];
    let early = refused("is stable until cli/v3.0.0", "cli/v2.0.0", "cli/v1.4.0");
    assert_eq!(left(&marked, "cli/v2.0.0", "cli/v2.0.0"), early);
    let several = [
        release("cli/v1.4.0", named("experimental", three)),
        release("cli/v1.5.0", named("experimental", four)),
        release("cli/v1.6.0", named("experimental", four)),
        release("cli/v1.7.0", named("experimental", "")),
    ];
    let early = refused("leaves in cli/v4.0.0", "cli/v3.0.0", "cli/v1.5.0");
    assert_eq!(left(&several, "cli/v3.0.0", "cli/v3.0.0"), early);

    // A name that is still here, and one that no release gave a notice, are held to nothing.
    let here = named("experimental", "");
    let at = (v("cli/v1.5.0"), v("cli/v1.6.0"));
    assert_eq!(
        left_early(&withdrawn, at, &withdrawn[1].1, &here, &[]),
        [""; 0]
    );
    let plain = [release("cli/v1.5.0", here)];
    assert_eq!(left(&plain, "cli/v1.6.0", "cli/v1.6.0"), [""; 0]);
}

/// The same, over the tags of a repository, which is where the gate gets its rosters.
#[test]
fn every_final_release_since_one_is_read_and_no_candidate() {
    for (column, _) in NOTICES {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("whole");
        std::fs::create_dir_all(root.join(ROSTER).parent().unwrap()).unwrap();
        common::git::init(&root, "gate@example.invalid", "gate");
        let cut = |tag: &str, release: Option<&str>| {
            let text = noticed(release.map(|release| (column, release)));
            std::fs::write(root.join(ROSTER), text).unwrap();
            common::git::git(&root, &["add", "-A"]);
            common::git::git(&root, &["commit", "-q", "--allow-empty", "-m", tag]);
            common::git::git(&root, &["tag", tag]);
        };
        let read = |root: &Path| -> Vec<String> {
            let shipped = shipped_since_one(root);
            shipped.into_iter().map(|(tag, _)| tag).collect()
        };
        let found = |release: &str| {
            let here = roster(&noticed(Some((column, release))));
            earlier_than_promised(&shipped_since_one(&root), &here).len()
        };

        // No tag, and then none that binds.
        common::git::git(&root, &["commit", "-q", "--allow-empty", "-m", "start"]);
        assert_eq!(read(&root), [""; 0]);
        cut("cli/v0.40.0", Some("cli/v9.0.0"));
        cut("cli/v1.0.0-rc.1", Some("cli/v9.0.0"));
        assert_eq!((read(&root), found("cli/v2.0.0")), (vec![], 0));

        cut("cli/v1.0.0", None);
        cut("cli/v1.4.0-rc.1", Some("cli/v5.0.0"));
        cut("cli/v1.4.0", Some("cli/v3.0.0"));
        cut("cli/v1.5.0", None);
        // By number and not by text.
        cut("cli/v1.10.0", None);
        // A release this tree does not come after.
        common::git::git(&root, &["checkout", "-q", "-b", "later"]);
        cut("cli/v1.11.0", Some("cli/v7.0.0"));
        common::git::git(&root, &["checkout", "-q", "main"]);
        assert_eq!(
            read(&root),
            ["cli/v1.0.0", "cli/v1.4.0", "cli/v1.5.0", "cli/v1.10.0"]
        );
        assert_eq!((found("cli/v2.0.0"), found("cli/v3.0.0")), (1, 0));

        // What the comparison with the last release says of the same step.
        let (tag, text) = last_carried(&root).expect("a final release with a roster");
        let now = (version(&tag).unwrap(), version("cli/v1.11.0").unwrap());
        let here = roster(&noticed(Some((column, "cli/v2.0.0"))));
        assert_eq!(problems(now, &roster(&text), &here, &[]), [""; 0]);

        // A shallow clone has the last release and not the notice, so the gate does not trust it.
        let from = format!("file://{}", root.display());
        let clone = ["clone", "-q", "--depth", "1", "-b", "main", &from, "part"];
        common::git::git(tmp.path(), &clone);
        let part = tmp.path().join("part");
        assert_eq!(read(&part), ["cli/v1.10.0"]);
        assert!(yidam::git::is_shallow(&part) && !yidam::git::is_shallow(&root));
    }
}

/// A patch takes nothing away, of either tier and before 1.0 too (#2772).
#[test]
fn no_name_leaves_in_a_patch() {
    let v = |tag: &str| version(tag).expect(tag);
    let then = roster(
        r#"{"commands": [
            {"name": "kept", "tier": "stable"}, {"name": "trial", "tier": "experimental"}
        ], "report": [{"name": "trial: rows", "tier": "experimental"}]}"#,
    );
    let left = |section: &str, name: &str, released: &str, planned: &str, now: &str| {
        let mut here = then.clone();
        here.get_mut(section).unwrap().remove(name).expect(name);
        let recorded = [line(section, name, planned)];
        problems((v(released), v(now)), &then, &here, &recorded)
    };
    let refused = |section: &str, name: &str| {
        [format!(
            "{section}: `{name}` leaves in a patch, and a name leaves only in a minor or a major"
        )]
    };
    for (section, name) in [("commands", "trial"), ("report", "trial: rows")] {
        for (released, now, may) in [
            ("cli/v1.4.0", "cli/v1.4.1", false),
            ("cli/v1.4.0", "cli/v1.4.1-rc.1", false),
            ("cli/v1.4.2", "cli/v1.4.3", false),
            ("cli/v1.4.0", "cli/v1.5.0-rc.1", true),
            ("cli/v1.4.0", "cli/v1.5.0", true),
            ("cli/v1.4.2", "cli/v1.5.0", true),
            ("cli/v1.4.0", "cli/v2.0.0", true),
            ("cli/v0.37.0", "cli/v0.37.1", false),
            ("cli/v0.37.0", "cli/v0.38.0-rc.1", true),
            ("cli/v0.37.0", "cli/v0.38.0", true),
            ("cli/v0.37.0", "cli/v1.0.0", true),
        ] {
            let found = left(section, name, released, now, now);
            if may {
                assert_eq!(found, [""; 0], "{released} to {now}");
            } else {
                assert_eq!(found, refused(section, name), "{released} to {now}");
            }
        }
        // Before the manifest moves, the line says which release it is for.
        let planned = |tag: &str| left(section, name, "cli/v1.4.0", tag, "cli/v1.4.0");
        assert_eq!(planned("cli/v1.4.1"), refused(section, name));
        assert_eq!(planned("cli/v1.5.0"), [""; 0]);
    }
    // A stable name too, where 1.0 has not yet given it a rule of its own.
    let kept = |released: &str, now: &str| left("commands", "kept", released, now, now);
    assert_eq!(
        kept("cli/v0.37.0", "cli/v0.37.1"),
        refused("commands", "kept")
    );
    assert_eq!(kept("cli/v0.37.0", "cli/v0.38.0"), [""; 0]);
    assert_eq!(
        kept("cli/v1.4.0", "cli/v1.4.1"),
        ["commands: `kept` is stable, and leaves only at a major release"]
    );
}

/// A demotion has no line in the ledger, so the rosters say what the note has to list.
#[test]
fn a_demotion_has_to_be_listed_in_a_note() {
    let at = |tier: &str| {
        roster(&format!(
            r#"{{
              "commands": [
                {{"name": "lab", "tier": "{tier}"}}, {{"name": "lab mix", "tier": "{tier}"}},
                {{"name": "laboratory", "tier": "stable"}}, {{"name": "old", "tier": "experimental"}}
              ],
              "flags": [{{"name": "lab mix --deep", "tier": "{tier}"}}],
              "report": [
                {{"name": "lab: rows", "tier": "{tier}"}}, {{"name": "lab: rows[].id", "tier": "{tier}"}}
              ],
              "config": [
                {{"name": "serve", "tier": "{tier}", "values": ["a"]}},
                {{"name": "serve.act", "tier": "{tier}"}}
              ]
            }}"#
        ))
    };
    let (then, here) = (at("stable"), at("experimental"));
    let owed = |section: &str, listed: &str| {
        format!(
            "{section}: no upgrade note has a paragraph that starts `Now experimental:` and lists \
             {listed}"
        )
    };
    let both = [
        owed("commands", "`yidam lab`"),
        owed("config", "config key `serve`"),
    ];
    for silent in [
        "",
        "`yidam lab` and `serve` are faster.",
        "Removed: `yidam lab`, config key `serve`.",
        "Now experimental: `lab`, `serve`, collation key `serve`.",
        "Now experimental: `lab`, `yidam serve`.",
        "Now experimental: yidam lab, config key serve.",
        "Now experimental:\nRemoved: `yidam lab`, config key `serve`.",
    ] {
        assert_eq!(undeclared(&then, &here, silent), both, "{silent}");
    }
    let noted = "### Two names\n\nWhy.\n\nNow experimental: `yidam lab`, config key\n`serve`.\n";
    assert_eq!(undeclared(&then, &here, noted), [""; 0]);
    assert_eq!(
        undeclared(&then, &here, "Now experimental: config key `serve`."),
        both[..1]
    );
    // Neither staying as it was, nor a promotion, nor a removal.
    assert_eq!(undeclared(&then, &then, ""), [""; 0]);
    assert_eq!(undeclared(&here, &then, ""), [""; 0]);
    assert_eq!(undeclared(&then, &Roster::new(), ""), [""; 0]);
    // A flag on its own is listed on its own.
    let mut flag = then.clone();
    let mark = here["flags"]["lab mix --deep"];
    flag.get_mut("flags")
        .unwrap()
        .insert("lab mix --deep".into(), mark);
    assert_eq!(
        undeclared(&then, &flag, noted),
        [owed("flags", "`yidam lab mix --deep`")]
    );
    // And a removal is not answered by the other list.
    let gone = [line("config", "serve", "cli/v0.38.0")];
    assert_eq!(unnoted(RELEASED, &gone, noted).len(), 1);
}

/// A repository whose every release carries a roster, so that which one is read shows (#2752).
#[test]
fn a_candidate_is_never_the_release_compared_with() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    common::git::init(root, "gate@example.invalid", "gate");
    std::fs::create_dir_all(root.join(ROSTER).parent().unwrap()).unwrap();
    let cut = |tag: &str, notice: &str| {
        let text = format!(r#"{{"commands": [{{"name": "old", "tier": "stable"{notice}}}]}}"#);
        std::fs::write(root.join(ROSTER), &text).unwrap();
        common::git::git(root, &["add", "-A"]);
        common::git::git(root, &["commit", "-q", "--allow-empty", "-m", tag]);
        common::git::git(root, &["tag", tag]);
        text
    };
    let v = |tag: &str| version(tag).expect(tag);
    let notice = r#", "deprecated": "cli/v2.0.0""#;
    let removed_at_two = || {
        let (tag, text) = last_carried(root).expect("a final release with a roster");
        let recorded = [line("commands", "old", "cli/v2.0.0")];
        let now = (v(&tag), v("cli/v2.0.0"));
        problems(now, &roster(&text), &Roster::new(), &recorded)
    };

    let plain = cut("cli/v1.4.0", "");
    assert_eq!(
        last_carried(root),
        Some(("cli/v1.4.0".into(), plain.clone()))
    );
    for candidate in ["cli/v2.0.0-rc.1", "cli/v2.0.0-rc.2"] {
        cut(candidate, notice);
        assert_eq!(
            last_carried(root),
            Some(("cli/v1.4.0".into(), plain.clone()))
        );
        assert_eq!(
            removed_at_two(),
            ["commands: `old` is stable, and the last release did not ship it deprecated"]
        );
    }
    // The candidate's 2.0.0 binds nothing, so what follows may give an earlier release.
    let earlier =
        r#"{"commands": [{"name": "old", "tier": "stable", "deprecated": "cli/v1.9.0"}]}"#;
    let (tag, text) = last_carried(root).unwrap();
    let now = (v(&tag), v("cli/v2.0.0"));
    assert_eq!(
        problems(now, &roster(&text), &roster(earlier), &[]),
        [""; 0]
    );
    let shipped = cut("cli/v1.5.0", notice);
    let (tag, text) = last_carried(root).unwrap();
    let now = (v(&tag), v("cli/v2.0.0"));
    assert_eq!(
        problems(now, &roster(&text), &roster(earlier), &[]).len(),
        1
    );
    assert_eq!(last_carried(root), Some(("cli/v1.5.0".into(), shipped)));
    assert!(removed_at_two().is_empty());

    // A name a candidate already went without: its line still speaks at the release.
    std::fs::write(root.join(ROSTER), "{}").unwrap();
    common::git::git(root, &["commit", "-qam", "gone"]);
    common::git::git(root, &["tag", "cli/v2.0.0-rc.3"]);
    assert!(removed_at_two().is_empty());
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

/// The last final release answers for a patch and for a minor alike, so a candidate between it
/// and the release changes nothing (#2750).
#[test]
fn a_candidate_does_not_open_a_patch_to_a_stricter_check() {
    let v = |tag: &str| version(tag).expect(tag);
    let then = declared(&[("lint:a", "warn")]);
    for here in [
        declared(&[("lint:a", "error")]),
        declared(&[("lint:a", "warn"), ("lint:new", "error")]),
    ] {
        let at = |now: &str, notes: &str| unannounced((RELEASED, v(now)), &then, &here, notes);
        let noted = "`lint:a` and `lint:new`";
        for patch in ["cli/v0.37.1-rc.1", "cli/v0.37.1", "cli/v0.37.2"] {
            let found = at(patch, noted);
            assert!(
                matches!(&found[..], [one] if one.ends_with("in a patch release")),
                "{patch}: {found:?}"
            );
        }
        for open in ["cli/v0.38.0-rc.1", "cli/v0.38.0", "cli/v1.0.0-rc.1"] {
            assert!(at(open, noted).is_empty(), "{open}");
            assert_eq!(at(open, "").len(), 1, "{open}");
        }
    }
}

/// A line in the ledger is for maintainers, and the note is what a user reads (#2754).
#[test]
fn a_removal_has_to_be_named_in_a_note() {
    let next = "cli/v0.38.0";
    let asked = |surface: &str, name: &str, notes: &str| {
        unnoted(RELEASED, &[line(surface, name, next)], notes).is_empty()
    };
    for (surface, name, listed) in [
        ("commands", "lab", "`yidam lab`"),
        ("flags", "lab mix --deep", "`yidam lab mix --deep`"),
        ("config", "vaults.*.url", "config key `vaults.*.url`"),
        ("config", "mode = b", "config key `mode = b`"),
        ("environment", "YIDAM_V_<NAME>_ARN", "`YIDAM_V_<NAME>_ARN`"),
        ("report", "lab: rows", "report field `lab: rows`"),
        ("report", "lab: rows[].id", "report field `lab: rows[].id`"),
        ("checks", "doctor:path", "`doctor:path`"),
        ("checks", "lint:edge-cycle", "`lint:edge-cycle`"),
    ] {
        let note = format!("### Gone\n\nWhy.\n\nRemoved: `other`, {listed}.\n");
        assert!(asked(surface, name, &note), "{name}");
        let in_passing = note.replace("Removed:", "Faster:");
        for silent in ["", &in_passing, &note.replace('`', "")] {
            assert_eq!(
                unnoted(RELEASED, &[line(surface, name, next)], silent),
                [format!(
                    "{surface}: no upgrade note has a paragraph that starts `Removed:` and lists \
                     {listed}"
                )]
            );
        }
    }
    // A command as somebody types it, so not the key or the word that is spelled the same.
    assert!(!asked("commands", "lab", "Removed: `lab`."));
    assert!(!asked("config", "lab", "Removed: `yidam lab`."));
    // Two files with a key of one name, and a command with a field of it: each is said apart.
    let gone = [
        line("dispatch", "run", next),
        line("role", "run", next),
        line("report", "dispatch: run", next),
    ];
    for (note, owed) in [
        ("Removed: `run`.", 3),
        ("Removed: dispatch key `run`.", 2),
        ("Removed: `dispatch: run`, `dispatch.run`.", 3),
        ("Removed: report field `dispatch: run`.", 2),
        ("Removed: dispatch key `run`, role key\n`run`.", 1),
    ] {
        assert_eq!(unnoted(RELEASED, &gone, note).len(), owed, "{note}");
    }
    let one = unnoted(RELEASED, &gone[..2], "Removed: dispatch key `run`.");
    assert!(matches!(&one[..], [r] if r.starts_with("role:") && r.ends_with("role key `run`")));
    // What to use instead is prose, and so is all that follows it.
    for (after, listed) in [
        (", `yidam new`.", true),
        (" and `yidam new`.", true),
        (",\nand `yidam new`.", true),
        (". Use `yidam new`.", false),
        (". Use `yidam other`, `yidam new`.", false),
        (",\n\n`yidam new`", false),
        (",\n### `yidam new`", false),
        (",\nNow experimental: `yidam new`.", false),
        (".\nRemoved: `yidam new`.", true),
        ("; use `yidam new` instead.", false),
        (" (now `yidam new`).", false),
        (" `yidam new`.", false),
        (", use `yidam new`.", false),
        (", use `yidam other`, `yidam new`.", false),
        (", use config key `x`, `yidam new`.", false),
    ] {
        let note = format!("Removed: config key `mode`, `yidam old`{after}");
        assert!(asked("commands", "old", &note), "{note}");
        assert!(asked("config", "mode", &note), "{note}");
        assert_eq!(asked("commands", "new", &note), listed, "{note}");
    }
    assert!(!asked("commands", "new", "Removed: use `yidam new`."));
    // Wrapped, in a longer list, and part of another name.
    let wrapped = "Text.\n\nRemoved: `yidam lab`, `yidam lab\nmix --deep`.\n\nconfig key `mode`";
    assert!(asked("commands", "lab", wrapped));
    assert!(asked("flags", "lab mix --deep", wrapped));
    assert!(!asked("commands", "lab mix", wrapped));
    // The paragraph ends at a blank line, and at the next note's heading.
    assert!(!asked("config", "mode", wrapped));
    assert!(!asked(
        "config",
        "mode",
        "Removed: `x`\n### About config key `mode`\nconfig key `mode`"
    ));
    assert!(!asked(
        "config",
        "mode",
        "The word Removed: config key `mode`."
    ));
    // Two notes staged for `cli/v0.37.0`, about other things.
    let faster = "A one-hop `yidam query` over 64,000 generated nodes takes 3 seconds.";
    let circle = "Now `intersect check`, `run` and `diff` exit 2 and name the entries.";
    for (name, note) in [("query", faster), ("run", circle), ("diff", circle)] {
        assert!(!asked("commands", name, note), "{name}");
        assert!(!asked("config", name, note), "{name}");
    }
    // A line for a release that shipped had its note then.
    for (shipped, owed) in [("cli/v0.36.0", 0), ("cli/v0.37.0", 0), ("cli/v0.37.1", 1)] {
        let recorded = [line("commands", "lab", shipped)];
        assert_eq!(unnoted(RELEASED, &recorded, "").len(), owed, "{shipped}");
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
    let page = "Intro `a`.\n\n## cli/v0.38.0\n\n### New\n\n`b`\n\n## cli/v0.38.0-rc.1\n\n`d`\n\n\
                ## cli/v0.37.0\n\n`c`\n\n## cli/v0.37.0-rc.1\n\n`c`\n";
    let found = filed_since(page, RELEASED);
    assert!(found.contains("`b`") && found.contains("`d`"), "{found}");
    assert!(!found.contains("`a`") && !found.contains("`c`"), "{found}");
}

/// An example of a heading in a code block neither ends a release's notes nor begins another's.
#[test]
fn a_heading_in_a_code_block_is_not_a_release() {
    let page = "## cli/v0.38.0\n\n### New\n\n~~~md\n## An example\n~~~\n\n`b`\n\n\
                ## cli/v0.37.0\n\n```md\n## cli/v0.99.0\n```\n\n`c`\n";
    let found = filed_since(page, RELEASED);
    assert!(found.contains("`b`"), "{found}");
    assert!(!found.contains("`c`"), "{found}");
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
