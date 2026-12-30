//! `docs/cli-reference.md` documents the command surface. This checks it still is the surface.
//!
//! A reference page listing forty commands is a copy of something the binary already knows,
//! and a copy goes stale in the direction nobody looks: a command added today is documented
//! never, and the page keeps rendering, keeps building, and keeps being wrong. That failure is
//! silent by construction — no reader can tell a page that omits a command from one whose
//! subject has none.
//!
//! Both sides are **discovered**, neither is a list in this file. A hardcoded roster is the
//! same rot one level up: it would stop covering new commands without ever going red.
//!
//! Narrow on purpose. It checks that the set of commands matches. It does not read the prose,
//! and it cannot tell a correct description from a plausible wrong one — that is review's job.

use crate::common;
use crate::common::repo_root;

use std::collections::BTreeSet;

fn reference() -> String {
    let p = repo_root().join("docs/cli-reference.md");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} is unreadable ({e})", p.display()))
}

/// Every command name the reference page writes in a table's first cell.
///
/// The page's command tables lead each row with the command in backticks, sometimes carrying
/// an argument or the `*` write-marker. Subcommand tables (`migrate`'s, `tonpa`'s) lead with a
/// bare subcommand name and would be indistinguishable here, so those rows are excluded by
/// requiring the row to be in a table whose first column header is `Command`.
fn commands_from_reference() -> BTreeSet<String> {
    writers_from_reference().into_keys().collect()
}

/// Every command the page names, and whether any of its rows carries the `*` marker.
///
/// *Any* row, because a parent command gets a row per subcommand: `vault push` writes and
/// `vault status` does not, and `--help-all` has one entry for `vault` carrying the marker. So the
/// page marks a command as writing when one of the things it can do writes, which is what the
/// single entry in `--help-all` means too.
fn writers_from_reference() -> std::collections::BTreeMap<String, bool> {
    let text = reference();
    let mut found = std::collections::BTreeMap::new();
    let mut in_command_table = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            in_command_table = false;
            continue;
        }
        let first_cell = trimmed
            .trim_start_matches('|')
            .split('|')
            .next()
            .unwrap_or_default()
            .trim();

        if first_cell == "Command" {
            in_command_table = true;
            continue;
        }
        if !in_command_table {
            continue;
        }
        // `| `neighbors <node>` | …` → `neighbors`
        let Some(inner) = first_cell.strip_prefix('`') else {
            continue;
        };
        let Some((code, _)) = inner.split_once('`') else {
            continue;
        };
        // The marker sits outside the backticks, in the same cell: `` `vault push` * ``.
        let writes = first_cell
            .split('`')
            .next_back()
            .unwrap_or_default()
            .trim()
            .starts_with('*');
        if let Some(name) = code.split_whitespace().next() {
            // `|=`: one writing subcommand makes the parent a writer.
            *found.entry(name.to_string()).or_insert(false) |= writes;
        }
    }

    assert!(
        found.len() > 20,
        "parsed only {} command(s) out of cli-reference.md — its tables changed shape and this \
         test is no longer reading them: {found:?}",
        found.len()
    );
    assert!(
        found.values().filter(|w| **w).count() > 10,
        "no row parsed as carrying the `*` marker, so this is not reading the cell it thinks \
         it is: {found:?}"
    );
    found
}

/// A command that writes says so on the page, and one that does not says nothing.
///
/// The third place #831's defect turned up. `yidam vault-status` writes a tracked file with a
/// name one character from a read-only command; `decisions-log` writes one and was documented
/// *"Read-only."*. Each surface that could have said so had its own copy of the answer — the
/// command's `about`, the `*` in `--help-all`, this page's marker — and nothing held them to each
/// other, so all three could disagree and two of them did.
///
/// Both sides are rendered output, not source: `--help-all` as a reader sees it, the page as a
/// reader reads it.
#[test]
fn the_page_marks_the_writers_the_binary_marks() {
    let binary = common::writers();
    let page = writers_from_reference();

    let mut wrong: Vec<String> = Vec::new();
    for (name, &writes) in &binary {
        // A command the page omits is the other tests' finding, not this one's.
        let Some(&documented) = page.get(name) else {
            continue;
        };
        if documented != writes {
            wrong.push(format!(
                "{name}: --help says {}, the page says {}",
                if writes { "writes" } else { "reads" },
                if documented { "writes" } else { "reads" }
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "docs/cli-reference.md disagrees with `yidam --help-all` about which commands write:\n  \
         {}\nOne of the two is wrong about a command that modifies the repository.",
        wrong.join("\n  ")
    );
}

/// The commands with no row in a table of the page, each as one line of `command_roster.rs`'s
/// single failure. The row is prose a person writes: what the command is for. Its usage and
/// flags are written for it, in a block.
pub(crate) fn decisions_owed() -> Vec<String> {
    let documented = commands_from_reference();
    common::commands()
        .difference(&documented)
        .map(|command| {
            format!(
                "`{command}` has no row in docs/cli-reference.md. Add one to its group's \
                 `Command` table saying what it is for, with a `*` after the name if it writes"
            )
        })
        .collect()
}

#[test]
fn every_command_the_reference_lists_still_exists() {
    let built = common::commands();
    let documented = commands_from_reference();

    // `tonpa` is behind a default feature, so a `--no-default-features` build legitimately
    // has no such command while the page still documents it — the page says so in that row.
    // Nothing else in the surface is gated at the clap level: `index-build` and the gated
    // export formats are always present and refuse at runtime, which is what lets this
    // direction be checked at all.
    let gated: BTreeSet<String> = ["tonpa"].iter().map(|s| s.to_string()).collect();

    let stale: Vec<_> = documented
        .difference(&built)
        .filter(|c| !gated.contains(*c))
        .collect();
    assert!(
        stale.is_empty(),
        "docs/cli-reference.md documents commands this binary does not have: {stale:?}\n\
         Remove the row, or check whether the command was renamed."
    );
}

// ── the generated blocks ──────────────────────────────────────────────────────

/// A block's opening line is this, a key, and ` -->`. The key is a command's path (`lint`,
/// `gates run`) or `group: ` and a heading of the page that is also a [`yidam::help::GROUPS`]
/// title up to its dash.
const OPEN: &str = "<!-- GENERATED: yidam usage ";
const CLOSE: &str = "<!-- /GENERATED -->";
const GROUP: &str = "group: ";

/// A cell of a Markdown table: one line, no `|` that would end it, and no `<name>` outside a
/// code span, which a browser takes for a tag and drops.
fn cell(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let spans: Vec<String> = line
        .split('`')
        .enumerate()
        .map(|(n, part)| {
            if n % 2 == 0 {
                part.replace('<', "&lt;")
            } else {
                part.to_string()
            }
        })
        .collect();
    spans.join("`").replace('|', "\\|")
}

/// An argument as a caller writes it: `<NODE>`, `[RANGE]`, `--depth <N>`, `-k, --k <K>`.
fn spelled(arg: &clap::Arg) -> String {
    let values = arg.get_action().takes_values();
    let names: Vec<String> = arg
        .get_value_names()
        .map(|names| names.iter().map(ToString::to_string).collect())
        .unwrap_or_else(|| vec![arg.get_id().to_string().to_uppercase()]);
    let many = if arg.get_num_args().is_some_and(|n| n.max_values() > 1) {
        "..."
    } else {
        ""
    };
    if arg.is_positional() {
        let (open, close) = if arg.is_required_set() {
            ('<', '>')
        } else {
            ('[', ']')
        };
        return format!("{open}{}{close}{many}", names.join(" "));
    }
    let mut names_of: Vec<String> = Vec::new();
    if let Some(short) = arg.get_short() {
        names_of.push(format!("-{short}"));
    }
    if let Some(long) = arg.get_long() {
        names_of.push(format!("--{long}"));
    }
    let flag = names_of.join(", ");
    if !values {
        return flag;
    }
    let names: Vec<String> = names.iter().map(|n| format!("<{n}>")).collect();
    format!("{flag} {}{many}", names.join(" "))
}

/// What clap's help says of an argument: its text, the values it is held to, its default.
fn effect(arg: &clap::Arg) -> String {
    let help = arg.get_long_help().or_else(|| arg.get_help());
    let help = help.map(ToString::to_string).unwrap_or_default();
    // clap's long help is a summary line with no full stop, then paragraphs. In one cell each
    // is a sentence, so the summary is closed where a paragraph follows it.
    let paragraphs: Vec<String> = help.split("\n\n").map(cell).collect();
    let last = paragraphs.len().saturating_sub(1);
    let paragraphs: Vec<String> = paragraphs
        .into_iter()
        .enumerate()
        .filter(|(_, p)| !p.is_empty())
        .map(|(n, p)| {
            let open = n < last && !p.ends_with(['.', '!', '?', ':']);
            if open {
                format!("{p}.")
            } else {
                p
            }
        })
        .collect();
    let mut out = paragraphs.join(" ");
    let mut add = |sentence: String| {
        if !out.is_empty() && !out.ends_with('.') {
            out.push('.');
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&sentence);
    };
    if arg.get_action().takes_values() {
        let values: Vec<String> = arg
            .get_possible_values()
            .iter()
            .filter(|v| !v.is_hide_set())
            .map(|v| match v.get_help() {
                Some(help) => format!("`{}` ({})", v.get_name(), cell(&help.to_string())),
                None => format!("`{}`", v.get_name()),
            })
            .collect();
        if !values.is_empty() && !arg.is_hide_possible_values_set() {
            add(format!("Values: {}", values.join(", ")));
        }
        let defaults: Vec<String> = arg
            .get_default_values()
            .iter()
            .map(|v| format!("`{}`", v.to_string_lossy()))
            .collect();
        if !defaults.is_empty() && !arg.is_hide_default_value_set() {
            add(format!("Default: {}", defaults.join(" ")));
        }
    }
    out
}

/// One command: its usage line, then a row for each argument and flag it declares itself.
/// `--help` is on every command and is left out.
fn entry(command: &clap::Command) -> String {
    let mut command = command.clone();
    let usage = command.render_usage().to_string();
    let usage: Vec<String> = usage
        .lines()
        .map(|l| l.trim().trim_start_matches("Usage:").trim())
        .filter(|l| !l.is_empty())
        .map(|l| format!("`{l}`"))
        .collect();
    let mut out = format!("{}\n", usage.join(" or "));
    let (positional, flags): (Vec<&clap::Arg>, Vec<&clap::Arg>) = command
        .get_arguments()
        .filter(|a| !a.is_hide_set() && a.get_id() != "help")
        .partition(|a| a.is_positional());
    let rows: Vec<String> = positional
        .into_iter()
        .chain(flags)
        .map(|a| format!("| `{}` | {} |", spelled(a), effect(a)))
        .collect();
    if !rows.is_empty() {
        out.push_str("\n| Argument or flag | Effect |\n|---|---|\n");
        out.push_str(&rows.join("\n"));
        out.push('\n');
    }
    out
}

/// `command` and every subcommand below it a reader is offered, bar those `placed` in a block
/// of their own. `path` is the command's, as a block's key spells it.
fn entries(command: &clap::Command, path: &str, placed: &BTreeSet<String>, out: &mut Vec<String>) {
    out.push(entry(command));
    for sub in command
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
    {
        let below = format!("{path} {}", sub.get_name());
        if !placed.contains(&below) {
            entries(sub, &below, placed, out);
        }
    }
}

/// The heading of the page a group's block sits under: its title up to the dash.
fn heading_of(group: &yidam::help::Group) -> &'static str {
    group.title.split(" — ").next().unwrap_or(group.title)
}

/// The keys of the page's blocks, in order.
fn keys(page: &str) -> Vec<String> {
    page.lines()
        .filter_map(|l| l.strip_prefix(OPEN)?.strip_suffix(" -->"))
        .map(str::to_string)
        .collect()
}

/// What the block `key` holds, or what is wrong with the key.
fn body(key: &str, placed: &BTreeSet<String>) -> Result<String, String> {
    let mut out = Vec::new();
    if let Some(heading) = key.strip_prefix(GROUP) {
        let group = yidam::help::GROUPS
            .iter()
            .find(|g| heading_of(g) == heading)
            .ok_or_else(|| format!("`{key}` names no group of `help.rs`'s GROUPS"))?;
        for e in group.commands {
            if placed.contains(e.name) {
                continue;
            }
            // A command this build leaves out has no entry; the whole tree is checked above.
            if let Some(command) = common::command_at(&[e.name]) {
                entries(&command, e.name, placed, &mut out);
            }
        }
    } else {
        let path: Vec<&str> = key.split(' ').collect();
        let command = common::command_at(&path)
            .filter(|c| !c.is_hide_set())
            .ok_or_else(|| format!("`{key}` is no command this binary offers"))?;
        entries(&command, key, placed, &mut out);
    }
    Ok(out.join("\n"))
}

/// The page with every block written again from clap, or each thing that stops that.
fn regenerated(page: &str) -> Result<String, Vec<String>> {
    let found = keys(page);
    let placed: BTreeSet<String> = found
        .iter()
        .filter(|k| !k.starts_with(GROUP))
        .cloned()
        .collect();
    let mut problems = Vec::new();
    for (n, key) in found.iter().enumerate() {
        if found[..n].contains(key) {
            problems.push(format!("`{key}` has two blocks"));
        }
    }
    for group in yidam::help::GROUPS {
        let key = format!("{GROUP}{}", heading_of(group));
        if !found.contains(&key) {
            problems.push(format!(
                "no block `{OPEN}{key} -->`: a command of that group has nowhere to be written"
            ));
        }
    }

    let mut out = String::new();
    let mut inside: Option<String> = None;
    for line in page.lines() {
        if let Some(key) = &inside {
            if line == CLOSE {
                match body(key, &placed) {
                    Ok(text) => out.push_str(&text),
                    Err(problem) => problems.push(problem),
                }
                out.push_str(CLOSE);
                out.push('\n');
                inside = None;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if let Some(key) = line.strip_prefix(OPEN).and_then(|l| l.strip_suffix(" -->")) {
            inside = Some(key.to_string());
        }
    }
    if let Some(key) = inside {
        problems.push(format!("the block `{key}` is never closed with `{CLOSE}`"));
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// Whether this build has every command and flag. `tonpa` gates a command and `serve-http`
/// gates flags of `serve`, as `src/surface_roster.rs` says of the roster.
const WHOLE_TREE: bool = cfg!(all(feature = "tonpa", feature = "serve-http"));

/// Each usage line and each table of arguments and flags on the page is clap's own (#2692).
///
/// The blocks are written from the tree the binary parses with, so a flag is described once,
/// in its doc comment, and `--help` and the page cannot say different things about it. A
/// command or a flag added to the binary fails here until `UPDATE_GOLDENS=1 cargo test --test
/// suite cli_reference::` writes it; nobody writes a block by hand. The prose around a block
/// is a person's, and this does not read it.
#[test]
fn the_usage_blocks_are_claps_own() {
    if !WHOLE_TREE {
        ci_report::skipped(
            "build with the `tonpa` and `serve-http` features: the page lists the command and \
             the flags they add, and this build has neither",
        );
        return;
    }
    let path = repo_root().join("docs/cli-reference.md");
    let written = regenerated(&reference()).unwrap_or_else(|problems| {
        panic!(
            "docs/cli-reference.md's generated blocks cannot be written:\n  {}",
            problems.join("\n  ")
        )
    });
    common::golden::assert(&path, &written);
}
