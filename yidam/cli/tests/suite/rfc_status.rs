//! An RFC's status is written twice — once in its own header, once in the README's index
//! table row — and nothing before this file compared them.
//!
//! #483 found all 27 RFCs reading `Status: Draft`, including nine whose command already ships.
//! The fix is not a mass rewrite (a `Draft` that should read `Accepted` and one that should read
//! `Implemented` are different claims, and telling them apart is a per-RFC judgement, not a sed)
//! but a guard against the failure mode #483 named: "two copies of one fact with nothing holding
//! them together... it will drift the first time somebody updates one and not the other." A
//! reader who opens the RFC sees one status; a reader who only reads the index sees the other;
//! nothing before this file could tell them apart.
//!
//! Both sides are **discovered**, not enumerated: the RFC set comes from `docs/rfcs/*.md`
//! (README.md excluded by the filename pattern, not by name), and the legal status vocabulary
//! comes from the "Status legend" section of the README itself. A new RFC, a renamed one, or a
//! legend addition all take effect the moment the file changes — never a second list to remember
//! to update alongside them.
//!
//! ## And the status against the binary (#941)
//!
//! Two copies agreeing with each other is still two copies of a claim nothing outside the
//! documents can check. #941 found three RFCs reading `Draft` or `Accepted` while the commands
//! they specify were in `main.rs` and in a cut release — RFC-0026's `run` and `phase` shipped
//! under a release commit that names the phase surface in its own subject line, and the RFC
//! above it still said the design was under review.
//!
//! What made that undecidable is that an RFC's commands were only ever in its prose, and prose
//! names commands it does not specify: every RFC here mentions `lint` or `vault` somewhere, and
//! a scan over those would flag two thirds of the directory. So an RFC that specifies commands
//! now declares them in its header, as a `- **Commands:**` bullet, and the checks below
//! read that line against the built binary's own `--help-all`. The README's "The Commands line"
//! section is the rule those checks enforce.
//!
//! The gate is one-directional by construction: it fires on a status that lags behind a shipped
//! command, and it cannot fire on an RFC that specifies a command and declines to say so. That
//! hole is real and is not closable from here — which command an RFC *specifies*, as against
//! mentions, is the judgement the line exists to record. What holds it is review, plus the
//! population floor below and the title check, which takes the one case the documents make
//! decidable: an RFC advertising a command in its own H1 has to declare it.
//!
//! ## And a group built one subcommand at a time (#1329)
//!
//! RFC-0048 specifies one group, `source`, with four subcommands, and #1315 shipped `check`
//! alone. A line that could only say `source` read as fully built that day, so the status had
//! to move to `Implemented` with three quarters of the surface still open. An entry may now be
//! `group sub` as well as a bare name, and the subcommand half is asked of the group's own
//! `--help`, so an RFC that lands across several PRs keeps its true status until the last one.
//!
//! ## And a surface that is not a command (#1678)
//!
//! Most RFCs here specify no command at all: they add a lint check, a format, a guideline file
//! or a parity fixture, so the Commands line could not hold them. #1678 found six of them
//! reading `Draft` with what they specify shipped, and the checks above could not fire for any
//! of them. A `- **Surface:**` line now names the rest of what an RFC specifies as `<kind>
//! <name>` entries, and each kind is asked of one record the tree already keeps: a check id of
//! the lint catalog golden, a tool of `mcp-contract.json`, an export format of `yidam export
//! --help`, a path of the working tree. A `Draft` RFC may declare nothing that exists, on either
//! line, and an `Implemented` one nothing that does not.

use crate::common;
use crate::common::repo_root;

use crate::common::yidam;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn rfcs_dir() -> PathBuf {
    repo_root().join("docs/rfcs")
}

fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()))
}

/// Every `NNNN-*.md` file under `docs/rfcs/`, keyed by its four-digit number.
///
/// The pattern is the same one the index table's own links use
/// (`[0001](0001-report-contract.md)`) — a real RFC file, not `README.md` or the template
/// fragment inside it, which lives in a fenced code block and carries no filename of its own.
fn discover_rfc_files() -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(rfcs_dir())
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", rfcs_dir().display()))
    {
        let entry = entry.expect("directory entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_numbered_rfc = name.len() >= 5
            && name.as_bytes()[..4].iter().all(u8::is_ascii_digit)
            && name.as_bytes()[4] == b'-'
            && name.ends_with(".md");
        if is_numbered_rfc {
            found.insert(name[..4].to_string(), entry.path());
        }
    }
    assert!(
        found.len() >= 20,
        "found only {} files matching docs/rfcs/NNNN-*.md — the discovery pattern likely broke, \
         not the RFC directory shrinking that far",
        found.len()
    );
    found
}

/// The value of the `- **Status:** X` line in an RFC's own header.
///
/// Only the first match counts: RFC-0011 discusses the old universal `Status: Draft` in prose
/// (`` `Status: Draft` `` inside a sentence, no `- **` prefix), which this pattern does not match.
fn header_status(text: &str) -> String {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("- **Status:**"))
        .unwrap_or_else(|| panic!("no `- **Status:**` header line found"))
        .trim()
        .to_string()
}

/// The `Status` column of the README index table, one entry per RFC number.
///
/// Parsed rather than matched line-by-line against a known set of numbers: a row is any table
/// line whose first cell is a Markdown link `[NNNN](...)`, and the number and the last cell are
/// read out of it. A row for an RFC nobody wrote a file for, or a file with no row, both surface
/// as a mismatch between this map and `discover_rfc_files()` rather than silently passing.
fn index_table_statuses(readme: &str) -> BTreeMap<String, String> {
    let mut statuses = BTreeMap::new();
    for line in readme.lines() {
        let line = line.trim();
        if !line.starts_with("| [") {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let Some(first) = cells.first() else { continue };
        // first cell looks like "[0001](0001-report-contract.md)"
        let Some(number) = first
            .strip_prefix('[')
            .and_then(|s| s.split(']').next())
            .filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let Some(status) = cells.last() else { continue };
        statuses.insert(number.to_string(), status.trim().to_string());
    }
    statuses
}

/// The status words the "Status legend" section defines, in the order it defines them.
///
/// Read out of the README rather than retyped here — the legend line is the one place this
/// vocabulary is declared, and a fifth status added there should not require a second edit to a
/// test file before it is legal to use.
fn legend_statuses(readme: &str) -> Vec<String> {
    let legend = readme
        .split_once("## Status legend")
        .expect("README.md has no `## Status legend` section")
        .1;
    // Stop at the next heading so the RFC template's own `Status: Draft` line below doesn't leak in.
    let legend = legend.split("\n## ").next().unwrap_or(legend);
    let mut names = Vec::new();
    let mut rest = legend;
    while let Some((_, after)) = rest.split_once('`') {
        let Some((name, after)) = after.split_once('`') else {
            break;
        };
        names.push(name.to_string());
        rest = after;
    }
    assert!(
        names.len() >= 5,
        "found only {} backtick-quoted names in the Status legend ({:?}); expected the five \
         states the legend prose lists",
        names.len(),
        names
    );
    names
}

/// The header status and the index-table status agree, for every RFC — discovered, not listed.
///
/// This is the guard #483 asked for first: cheap, and it removes the second-copy hazard
/// outright regardless of what is ever decided about the vocabulary itself. Mutate one file's
/// `Status:` line without touching the other and this test is what turns red.
#[test]
fn header_and_index_status_agree_for_every_rfc() {
    let files = discover_rfc_files();
    let readme = read(&repo_root().join("docs/rfcs/README.md"));
    let index = index_table_statuses(&readme);

    let file_numbers: Vec<&String> = files.keys().collect();
    let index_numbers: Vec<&String> = index.keys().collect();
    assert_eq!(
        file_numbers, index_numbers,
        "docs/rfcs/README.md's index table and the docs/rfcs/ directory name different RFC sets \
         — a file with no index row, or an index row with no file, either way one copy of the \
         set is stale"
    );

    let mut disagreements = Vec::new();
    for (number, path) in &files {
        let header = header_status(&read(path));
        let row = index
            .get(number)
            .unwrap_or_else(|| panic!("no index row for RFC-{number}"));
        if &header != row {
            disagreements.push(format!(
                "RFC-{number}: header says `{header}`, README index says `{row}`"
            ));
        }
    }

    assert!(
        disagreements.is_empty(),
        "header and index-table status disagree for {} RFC(s):\n{}",
        disagreements.len(),
        disagreements.join("\n")
    );
}

/// Every header status is a word the legend actually defines.
///
/// Catches a typo (`Implemeted`) or a status invented ad hoc that the legend never explains —
/// the same silent-drift shape as the agreement check above, one layer earlier: an index and a
/// header can agree with each other and still both be a word nobody defined.
#[test]
fn every_header_status_is_a_legend_status() {
    let readme = read(&repo_root().join("docs/rfcs/README.md"));
    let legend = legend_statuses(&readme);

    for (number, path) in discover_rfc_files() {
        let header = header_status(&read(&path));
        assert!(
            legend.contains(&header),
            "RFC-{number}'s header status `{header}` is not one of the legend's {legend:?}"
        );
    }
}

/// The commands an RFC's header declares it specifies, or `None` where it declares none.
///
/// The line reads `- **Commands:**` followed by top-level names as `--help-all` spells them, or
/// `group sub` pairs as the group's own `--help` spells the second word, comma-separated,
/// backticks optional. Nothing else may be on it — a trailing clause would be
/// parsed as a command name, and `every_declared_command_is_spelled_like_a_command` rejects it
/// rather than ignoring it, because a name this file cannot recognise is a name it cannot check
/// the status against.
///
/// `None` and an empty list are different answers and both are kept: `None` is an RFC that
/// specifies no command, which is two thirds of the directory, and an empty list is a line
/// somebody left blank.
fn declared_commands(text: &str) -> Option<Vec<String>> {
    let value = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("- **Commands:**"))?;
    Some(
        value
            .split(',')
            .map(|c| c.trim().trim_matches('`').trim().to_string())
            .filter(|c| !c.is_empty())
            .collect(),
    )
}

/// Every RFC that declares commands, keyed by number.
fn rfcs_declaring_commands() -> BTreeMap<String, (PathBuf, Vec<String>)> {
    discover_rfc_files()
        .into_iter()
        .filter_map(|(number, path)| {
            let commands = declared_commands(&read(&path))?;
            Some((number, (path, commands)))
        })
        .collect()
}

/// The commands an RFC advertises in its own H1, as `` `yidam <name>` ``.
///
/// Five titles do — `yidam sync`, `yidam log --epistemic`, `yidam query`, `yidam propose`,
/// `yidam check-diff`. RFC-0016's bare `` `yidam` `` names no command and does not match, which
/// is the distinction the leading space carries: a backticked `yidam` with nothing after it is
/// the tool, not a subcommand of it.
fn commands_in_title(text: &str) -> Vec<String> {
    let title = text.lines().next().unwrap_or_default();
    let mut found = Vec::new();
    let mut rest = title;
    while let Some((_, after)) = rest.split_once("`yidam ") {
        let (inside, after) = after.split_once('`').unwrap_or((after, ""));
        if let Some(name) = inside.split_whitespace().next() {
            found.push(name.to_string());
        }
        rest = after;
    }
    found
}

/// The subcommands a group's own `--help` lists, or an empty set where it is not a group.
///
/// A group's `--help` is clap's flat document, not [`yidam::help`]'s template, so this reads a
/// different shape from [`common::commands_from_help`]: a `Commands:` heading, then one row per
/// subcommand indented two spaces, ending at the first blank line. `help` is clap's own and is
/// dropped, as it is from the top-level roster. A name that exits nonzero, being no command at
/// all, has no subcommands.
fn subcommands_of(group: &str) -> BTreeSet<String> {
    let out = yidam()
        .args([group, "--help"])
        .output()
        .unwrap_or_else(|e| panic!("running `yidam {group} --help` ({e})"));
    if !out.status.success() {
        return BTreeSet::new();
    }
    let help = String::from_utf8(out.stdout).expect("--help is utf-8");
    let Some((_, rows)) = help.split_once("\nCommands:\n") else {
        return BTreeSet::new();
    };
    rows.lines()
        .take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.strip_prefix("  ")?.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

/// Every entry a `- **Commands:**` line could name that this binary has.
///
/// The top-level roster, plus `group sub` for every subcommand of each group some RFC declares a
/// subcommand of. One set, so the checks below ask `contains` of a bare name and a pair alike.
/// Only declared groups are asked, because each one costs a run of the binary.
fn built_surface(declaring: &BTreeMap<String, (PathBuf, Vec<String>)>) -> BTreeSet<String> {
    let mut built = common::commands_from_help();
    let groups: BTreeSet<&str> = declaring
        .values()
        .flat_map(|(_, commands)| commands)
        .filter_map(|c| c.split_once(' ').map(|(group, _)| group))
        .collect();
    for group in groups {
        for sub in subcommands_of(group) {
            built.insert(format!("{group} {sub}"));
        }
    }
    built
}

/// The top-level command an entry belongs to: the name itself, or a pair's group.
fn top_level(entry: &str) -> &str {
    entry.split(' ').next().unwrap_or(entry)
}

/// Commands absent from a `--no-default-features` build, so absence proves nothing about them.
///
/// `tonpa` alone, for `cli_reference.rs`'s reason: it is the one command gated at the clap
/// level, and every other feature-gated path is always present and refuses at runtime.
fn feature_gated(name: &str) -> bool {
    name == "tonpa"
}

/// The scan sees a population, and every name in it is shaped like a command.
///
/// Both halves are the floor under the two checks below, which are assertions over a filtered
/// set and pass vacuously on an empty one. A parser that stopped matching the header line, or a
/// line that grew a trailing clause, would otherwise take the gate quietly out of service.
#[test]
fn every_declared_command_is_spelled_like_a_command() {
    let declaring = rfcs_declaring_commands();
    assert!(
        declaring.len() >= 10,
        "only {} RFC(s) declare a `- **Commands:**` line — thirteen did when #941 landed, and \
         this dropping is the parser breaking rather than the directory shrinking that far",
        declaring.len()
    );

    let built = built_surface(&declaring);
    let mut malformed = Vec::new();
    for (number, (_, commands)) in &declaring {
        assert!(
            !commands.is_empty(),
            "RFC-{number}'s `- **Commands:**` line names nothing. Remove the line, or name the \
             commands it specifies."
        );
        for name in commands {
            let words: Vec<&str> = name.split(' ').collect();
            let looks_like_one = words.len() <= 2
                && words.iter().all(|w| {
                    !w.is_empty()
                        && w.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                        && !w.starts_with('-')
                        && !w.ends_with('-')
                });
            if !looks_like_one {
                malformed.push(format!("RFC-{number}: `{name}`"));
            }
        }
    }
    assert!(
        malformed.is_empty(),
        "these entries on a `- **Commands:**` line are not command names:\n  {}\nThe line takes \
         comma-separated top-level names as `yidam --help-all` spells them, or `group sub` pairs \
         separated by one space, and nothing else — a clause explaining them belongs in the \
         RFC's body.",
        malformed.join("\n  ")
    );

    // The subcommand reader's floor: a group the binary has, which some RFC declares a
    // subcommand of, lists at least one. Without it a change to clap's layout would leave every
    // pair unbuilt, and an `Implemented` RFC declaring pairs would go red for the wrong reason
    // while an `Accepted` one went quietly unchecked.
    for (number, (_, commands)) in &declaring {
        for name in commands {
            let group = top_level(name);
            if name != group && built.contains(group) {
                assert!(
                    built.iter().any(|b| b.starts_with(&format!("{group} "))),
                    "RFC-{number} declares `{name}`, and `yidam {group} --help` parsed to no \
                     subcommands at all — the reader in `subcommands_of` has stopped matching \
                     clap's layout"
                );
            }
        }
    }

    assert!(
        declaring
            .values()
            .any(|(_, c)| c.iter().any(|n| built.contains(n))),
        "no RFC declares a command this binary has, so the check below cannot fire for any \
         reason. Either every declared name is misspelled or the roster came back wrong."
    );
}

/// An RFC whose every declared command and Surface entry exists reads neither `Draft` nor
/// `Accepted`.
///
/// The gate #941 asked for. `Draft` means *under review, not accepted* and `Accepted` means
/// *implementation may begin*; a command in the built binary is neither of those, and the three
/// RFCs that read one anyway had shipped commands under them for between two weeks and a month.
///
/// Every command and not any, deliberately. An RFC that specifies three commands and has built
/// one is mid-implementation, which is exactly what `Accepted` says. RFC-0004 declares three
/// and has built none, so it stays `Draft`. The status has to move
/// on the day the last one lands, and this is what says so. A group counts the same way when
/// its line names subcommands: `source check` built and `source add` not is `Accepted` (#1329).
///
/// The `- **Surface:**` line counts toward *every* too (#2128). An RFC can build all its
/// commands before a path or check it also names, and between those two PRs `Accepted` is the
/// true status; `Draft` still fails it in `a_draft_rfc_declares_nothing_that_exists`. Read over
/// both lines, the rule is one sentence: an RFC with commands that has built everything it
/// declares is `Implemented`.
#[test]
fn an_rfc_whose_commands_and_surface_all_ship_is_not_draft_or_accepted() {
    let declaring = rfcs_declaring_commands();
    let built = built_surface(&declaring);
    let shipped = Shipped::read();
    let mut lagging = Vec::new();

    for (number, (path, commands)) in declaring {
        if !commands.iter().all(|c| built.contains(c)) {
            continue;
        }
        let text = read(&path);
        let surfaces = declared_surfaces(&text).unwrap_or_default();
        if !surfaces.iter().all(|e| shipped.has(e) == Some(true)) {
            continue;
        }
        let status = header_status(&text);
        if status == "Draft" || status == "Accepted" {
            lagging.push(format!(
                "RFC-{number}: `{status}`, and all of {commands:?} are in this binary and all of \
                 {surfaces:?} in the tree"
            ));
        }
    }

    assert!(
        lagging.is_empty(),
        "{} RFC(s) read a status everything they declare has outrun:\n  {}\nThe status is the \
         stale copy — move it to `Implemented` in the header and in docs/rfcs/README.md's index \
         row, or correct the `- **Commands:**` or `- **Surface:**` line if it names something \
         the RFC does not specify.",
        lagging.len(),
        lagging.join("\n  ")
    );
}

/// An `Implemented` RFC declares no command the binary does not have.
///
/// The other direction, and the cheaper mistake: a status moved ahead of the build, or a command
/// renamed out from under a document that claims to have landed it. `tonpa` is excluded because
/// a `--no-default-features` build legitimately does not have it. Every `- **Surface:**` entry is
/// held to the same rule, and none of them is exempt.
#[test]
fn an_implemented_rfc_declares_no_command_the_binary_lacks() {
    let declaring = rfcs_declaring_commands();
    let built = built_surface(&declaring);
    let mut overclaimed = Vec::new();

    for (number, (path, commands)) in declaring {
        if header_status(&read(&path)) != "Implemented" {
            continue;
        }
        let missing: Vec<&String> = commands
            .iter()
            .filter(|c| !built.contains(*c) && !feature_gated(top_level(c)))
            .collect();
        if !missing.is_empty() {
            overclaimed.push(format!("RFC-{number}: {missing:?}"));
        }
    }

    // The same direction over the Surface line (#1678): a check, tool, format or path an
    // `Implemented` RFC names is one the tree has.
    let shipped = Shipped::read();
    for (number, (path, entries)) in rfcs_declaring_surfaces() {
        if header_status(&read(&path)) != "Implemented" {
            continue;
        }
        let missing: Vec<&String> = entries
            .iter()
            .filter(|e| shipped.has(e) == Some(false))
            .collect();
        if !missing.is_empty() {
            overclaimed.push(format!("RFC-{number}: {missing:?}"));
        }
    }

    assert!(
        overclaimed.is_empty(),
        "these RFCs read `Implemented` and declare a command or surface the tree does not \
         have:\n  {}\nEither it was renamed and the header still names the old spelling, or the \
         status moved before the build did.",
        overclaimed.join("\n  ")
    );
}

/// The kinds a `- **Surface:**` entry may be, each read from one record the tree keeps.
const SURFACE_KINDS: [&str; 4] = ["check", "tool", "export", "path"];

/// The entries an RFC's `- **Surface:**` header line declares, or `None` where it has none.
///
/// Parsed as the Commands line is: comma-separated, backticks optional, nothing else on the
/// line. Each entry is `<kind> <name>`; a malformed one is kept, so that
/// `every_declared_surface_is_a_known_kind` can reject it instead of this reader dropping it.
fn declared_surfaces(text: &str) -> Option<Vec<String>> {
    let value = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("- **Surface:**"))?;
    Some(
        value
            .split(',')
            .map(|c| c.trim().trim_matches('`').trim().to_string())
            .filter(|c| !c.is_empty())
            .collect(),
    )
}

/// Every RFC that declares a Surface line, keyed by number.
fn rfcs_declaring_surfaces() -> BTreeMap<String, (PathBuf, Vec<String>)> {
    discover_rfc_files()
        .into_iter()
        .filter_map(|(number, path)| {
            let entries = declared_surfaces(&read(&path))?;
            Some((number, (path, entries)))
        })
        .collect()
}

/// What the tree ships, for each Surface kind but `path`, which is asked of the disk.
struct Shipped {
    checks: BTreeSet<String>,
    tools: BTreeSet<String>,
    exports: BTreeSet<String>,
}

impl Shipped {
    /// The check ids of the lint catalog golden, the contract's tool names, and the formats
    /// `yidam export --help` lists. Each is the record the binary's own surface is checked
    /// against elsewhere, so an RFC's claim is read from the same copy a release is.
    fn read() -> Self {
        let json = |rel: &str| -> serde_json::Value {
            let path = repo_root().join(rel);
            serde_json::from_str(&read(&path))
                .unwrap_or_else(|e| panic!("{} is not JSON ({e})", path.display()))
        };
        let checks = json("yidam/sdks/parity/fixtures/reports/checks.json")
            .as_array()
            .expect("checks.json is an array")
            .iter()
            .filter_map(|c| c["id"].as_str().map(str::to_string))
            .collect();
        let tools = json("yidam/cli/mcp-contract.json")["tools"]
            .as_array()
            .expect("mcp-contract.json has a `tools` array")
            .iter()
            .filter_map(|t| t["name"].as_str().map(str::to_string))
            .collect();
        let out = yidam()
            .args(["export", "--help"])
            .output()
            .unwrap_or_else(|e| panic!("running `yidam export --help` ({e})"));
        let help = String::from_utf8(out.stdout).expect("--help is utf-8");
        let exports = help
            .split_once("Possible values:\n")
            .map(|(_, rows)| {
                rows.lines()
                    .take_while(|l| !l.trim().is_empty())
                    .filter_map(|l| l.trim().strip_prefix("- "))
                    .filter_map(|l| l.split([':', ' ']).next())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            checks,
            tools,
            exports,
        }
    }

    /// Whether the tree has this entry, or `None` where the entry is not `<known kind> <name>`.
    fn has(&self, entry: &str) -> Option<bool> {
        let (kind, name) = entry.split_once(' ')?;
        if name.is_empty() || name.contains(' ') {
            return None;
        }
        match kind {
            "check" => Some(self.checks.contains(name)),
            "tool" => Some(self.tools.contains(name)),
            "export" => Some(self.exports.contains(name)),
            "path" if !name.starts_with('/') && !name.split('/').any(|s| s == "..") => {
                Some(repo_root().join(name).exists())
            }
            _ => None,
        }
    }
}

/// Every Surface entry is `<kind> <name>` with a kind this file can ask, and each reader sees a
/// population.
///
/// The floor under the three checks that read the line, which pass vacuously on an empty set. A
/// reader that stopped matching its record, or a line that grew a trailing clause, would
/// otherwise take the gate out of service without a failure.
#[test]
fn every_declared_surface_is_a_known_kind() {
    let declaring = rfcs_declaring_surfaces();
    assert!(
        declaring.len() >= 10,
        "only {} RFC(s) declare a `- **Surface:**` line — thirteen did when #1678 landed, and \
         this dropping is the parser breaking rather than the directory shrinking that far",
        declaring.len()
    );

    let shipped = Shipped::read();
    for (record, set, floor) in [
        ("checks.json", &shipped.checks, 50),
        ("mcp-contract.json", &shipped.tools, 10),
        ("`yidam export --help`", &shipped.exports, 5),
    ] {
        assert!(
            set.len() >= floor,
            "{record} read as {} name(s), under the floor of {floor}; the reader in \
             `Shipped::read` has stopped matching it",
            set.len()
        );
    }

    let mut malformed = Vec::new();
    for (number, (_, entries)) in &declaring {
        assert!(
            !entries.is_empty(),
            "RFC-{number}'s `- **Surface:**` line names nothing. Remove the line, or name the \
             surface it specifies."
        );
        for entry in entries {
            if shipped.has(entry).is_none() {
                malformed.push(format!("RFC-{number}: `{entry}`"));
            }
        }
    }
    assert!(
        malformed.is_empty(),
        "these entries on a `- **Surface:**` line are not `<kind> <name>`:\n  {}\nThe kind is \
         one of {SURFACE_KINDS:?}, the name has no spaces, and a path is relative to the \
         repository root. A clause explaining them belongs in the RFC's body.",
        malformed.join("\n  ")
    );
}

/// A `Draft` RFC declares nothing that already exists, on either header line.
///
/// The half #1678 needed. `Draft` says the design is under review; a check, tool, format, path
/// or command it specifies being in the tree says it was built, and the status is then the
/// stale copy. Any entry and not every, unlike the `Accepted` rule above: an RFC partway built is
/// `Accepted`, and a `Draft` has not reached that.
#[test]
fn a_draft_rfc_declares_nothing_that_exists() {
    let shipped = Shipped::read();
    let declaring = rfcs_declaring_commands();
    let built = built_surface(&declaring);
    let mut lagging = Vec::new();

    for (number, path) in discover_rfc_files() {
        let text = read(&path);
        if header_status(&text) != "Draft" {
            continue;
        }
        let commands = declared_commands(&text).unwrap_or_default();
        let surfaces = declared_surfaces(&text).unwrap_or_default();
        let present: Vec<&String> = commands
            .iter()
            .filter(|c| built.contains(*c))
            .chain(surfaces.iter().filter(|e| shipped.has(e) == Some(true)))
            .collect();
        if !present.is_empty() {
            lagging.push(format!("RFC-{number}: {present:?}"));
        }
    }

    assert!(
        lagging.is_empty(),
        "{} RFC(s) read `Draft` and declare something the tree already has:\n  {}\nThe status is \
         the stale copy — move it to `Accepted` where part is built or `Implemented` where all \
         of it is, in the header and in docs/rfcs/README.md's index row.",
        lagging.len(),
        lagging.join("\n  ")
    );
}

/// A command an RFC advertises in its own title is a command its header declares.
///
/// The one case the documents themselves make decidable, and so the only guard against the
/// `- **Commands:**` line simply being left off. A title reading *"(`yidam query`)"* has already
/// said what this RFC's command surface is; the header saying it again in a form a test can read
/// costs one line, and is what puts five of the thirteen beyond a reviewer's memory. A title
/// naming a group is satisfied by a line naming its subcommands.
#[test]
fn a_command_an_rfc_titles_itself_after_is_declared_in_its_header() {
    let mut undeclared = Vec::new();

    for (number, path) in discover_rfc_files() {
        let text = read(&path);
        let titled = commands_in_title(&text);
        if titled.is_empty() {
            continue;
        }
        let declared = declared_commands(&text).unwrap_or_default();
        for name in titled {
            if !declared.iter().any(|d| top_level(d) == name) {
                undeclared.push(format!("RFC-{number}: `{name}`"));
            }
        }
    }

    assert!(
        undeclared.is_empty(),
        "these RFCs name a command in their H1 and do not declare it in a `- **Commands:**` \
         header line:\n  {}\nAn RFC that titles itself after a command specifies that command.",
        undeclared.join("\n  ")
    );
}
