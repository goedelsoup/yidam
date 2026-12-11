//! The plugin's hooks module reads reports it did not write, and nothing compiles the two together.
//!
//! `yidam/plugin/hooks/` is TypeScript that Claude Code loads: a review pane, a review tool and
//! a loop row, each arranged from `yidam ... --format json`. It keeps the editors' rule
//! (RFC-0016): the module arranges what a report says and the CLI computes every verdict. So
//! the module is only as right as the field names it reads, and those names are strings in a
//! TypeScript file that no job in this repository type-checks. The module is written against
//! types Claude Code generates when it loads the plugin, which is why there is no
//! `package.json` beside it and no toolchain to ask.
//!
//! What a rename on the Rust side would do is quiet: a `reads` path that no report carries
//! makes the module call the binary "older than this plugin" and draw nothing, for everyone,
//! with every test in this repository green. This file is what turns that red.
//!
//! ## What it holds
//!
//! The module keeps every `yidam` invocation it can make in one table, `COMMANDS` in
//! `hooks/yidam.ts`, written to be read as text ([`common::plugin_commands`]). From it:
//!
//! - every field a row reads is one `report.schema.json` declares, or is on [`UNDECLARED`]
//!   with the reason the schema is silent;
//! - where a golden exists for the row's command and carries rows at that depth, the field is
//!   in the golden, which is what the binary wrote;
//! - `hooks/yidam.ts` is the one file that starts a process, and it starts the binary on one
//!   line, from a table row;
//! - the files the manifest and `hooks.json` name exist, the names the module registers are
//!   the ones the plugin's prose gives, and the key its state is kept under is the plugin's.
//!
//! ## What it cannot hold, and what does
//!
//! Gates start no process. Whether each command still exists, still answers `--format json`,
//! and is run with the flag that keeps a writer from writing is asked of the built binary, in
//! `tests/suite/claude_plugin.rs`. The same file runs `diff` over a corpus that changes, for
//! the fields [`UNDECLARED`] excuses here.
//!
//! Neither half runs the module. `claude plugin test yidam/plugin` does, with the module's own
//! tests, and no CI job has a Claude Code to run it with.

use std::collections::BTreeSet;

use crate::common;
use crate::common::repo_root;

const PLUGIN: &str = "yidam/plugin";
const SCHEMA: &str = "yidam/sdks/parity/fixtures/reports/report.schema.json";
const GOLDENS: &str = "yidam/sdks/parity/fixtures/reports/basic/expected";

/// Read paths the report schema does not declare, and why it does not.
///
/// The schema's own note on `nodes` says `diff`'s shape is unexercised, its array being empty
/// in the fixture, "so nothing here is invented for it". These are the `diff` row's fields
/// under that note. They are held to the binary instead, by
/// `the_diff_fields_the_schema_leaves_undeclared_are_ones_the_binary_writes` in
/// `tests/suite/claude_plugin.rs`.
///
/// The list may only shrink: an entry the table no longer reads, or one the schema has come
/// to declare, fails [`every_excused_field_is_still_read_and_still_undeclared`].
const UNDECLARED: &[(&str, &str)] = &[
    ("diff", "nodes[].status"),
    ("diff", "nodes[].claims_changed"),
    ("diff", "edges[].status"),
    ("diff", "edges[].from"),
    ("diff", "edges[].relationship"),
    ("diff", "edges[].to"),
    ("diff", "edges[].claims_changed"),
];

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn json(rel: &str) -> serde_json::Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

/// The module's own sources, tests left out: `(repository path, text)`.
fn sources() -> Vec<(String, String)> {
    let root = repo_root();
    let mut found = Vec::new();
    for entry in common::repo_walk(&root.join(PLUGIN).join("hooks")) {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_source = name.ends_with(".ts") || name.ends_with(".tsx");
        if !entry.file_type().is_file() || !is_source || name.contains(".test.") {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(&root)
            .expect("the walk stays under the repository")
            .to_string_lossy()
            .replace('\\', "/");
        found.push((rel.clone(), read(&rel)));
    }
    assert!(
        found.len() >= 2,
        "found {} source file(s) under {PLUGIN}/hooks; the module moved and this reads nothing",
        found.len()
    );
    found
}

/// Every single-quoted literal that follows `before` in `text`.
fn literals_after(text: &str, before: &str) -> Vec<String> {
    text.match_indices(before)
        .filter_map(|(at, _)| {
            let rest = &text[at + before.len()..];
            rest.find('\'').map(|end| rest[..end].to_string())
        })
        .collect()
}

#[test]
fn every_file_the_plugin_names_for_its_module_exists() {
    let root = repo_root().join(PLUGIN);
    let hooks = json(&format!("{PLUGIN}/hooks/hooks.json"));
    let modules: Vec<&str> = hooks["modules"]
        .as_array()
        .expect("hooks.json has no `modules` array")
        .iter()
        .filter_map(|m| m.as_str())
        .collect();
    assert!(!modules.is_empty(), "hooks.json names no module");
    for module in modules {
        assert!(
            root.join("hooks").join(module).is_file(),
            "hooks.json names `{module}`, and {PLUGIN}/hooks holds no such file"
        );
    }

    let manifest = json(&format!("{PLUGIN}/.claude-plugin/plugin.json"));
    let types = manifest["types"].as_str().unwrap_or_else(|| {
        panic!(
            "plugin.json names no `types`. The module keeps values in `$.state`, and \
             `claude plugin validate` holds each key to the contract that field names"
        )
    });
    assert!(
        root.join(types).is_file(),
        "plugin.json names `{types}` as its types, and {PLUGIN} holds no such file"
    );

    // Claude Code lays its own types beside the manifest each time it loads the plugin.
    // Tracked, they would be scanned by every walk of this repository as though authored.
    let ignored = format!("{PLUGIN}/.claude-plugin/types/");
    assert!(
        read(".gitignore").lines().any(|l| l.trim() == ignored),
        ".gitignore no longer lists `{ignored}`, where Claude Code writes generated types"
    );
}

#[test]
fn every_field_the_module_reads_is_one_the_report_schema_declares() {
    let schema = json(SCHEMA);
    let mut undeclared = Vec::new();
    let mut checked = 0;
    for row in common::plugin_commands() {
        for path in &row.reads {
            if UNDECLARED.contains(&(row.id.as_str(), path.as_str())) {
                continue;
            }
            checked += 1;
            if !common::declares(&schema, path) {
                undeclared.push(format!("{}: {path}", row.id));
            }
        }
    }
    assert!(
        checked >= 30,
        "only {checked} read path(s) were held to the schema; the table shrank or the excuse \
         list swallowed it"
    );
    assert!(
        undeclared.is_empty(),
        "{} reads report fields that {SCHEMA} does not declare:\n  {}\n\nA report without \
         one of these makes the module call the binary older than the plugin and draw nothing. \
         Either the field was renamed and the table was not, or the table names a field no \
         report has.",
        common::PLUGIN_COMMAND_TABLE,
        undeclared.join("\n  ")
    );
}

#[test]
fn every_excused_field_is_still_read_and_still_undeclared() {
    let schema = json(SCHEMA);
    let rows = common::plugin_commands();
    for (id, path) in UNDECLARED {
        let read_by_the_table = rows
            .iter()
            .any(|row| row.id == *id && row.reads.iter().any(|r| r == path));
        assert!(
            read_by_the_table,
            "UNDECLARED excuses `{id}: {path}`, which the table no longer reads. Remove it."
        );
        assert!(
            !common::declares(&schema, path),
            "UNDECLARED excuses `{id}: {path}`, and {SCHEMA} now declares it. Remove the \
             entry, so the schema holds the field like any other."
        );
    }
}

/// The golden is what the binary wrote over the fixture, byte for byte, so a field found in it
/// is a field the binary writes. A golden says nothing about a row it does not have: `diff`'s
/// arrays are empty there, and so are the class files that did not parse. Where the golden
/// holds no row under one of a path's arrays the path is left to the schema; the array itself
/// must still be there.
///
/// `lint`'s golden is of a plain `lint`, and the module runs `lint --commits --range`. Both
/// write one report shape, with more checks in it.
#[test]
fn every_field_the_module_reads_is_in_the_golden_that_has_rows_for_it() {
    let mut missing = Vec::new();
    let mut held = 0;
    for row in common::plugin_commands() {
        let rel = format!("{GOLDENS}/{}.json", row.argv[0]);
        if !repo_root().join(&rel).is_file() {
            continue;
        }
        let mut carried = BTreeSet::new();
        common::paths_of(&json(&rel), "", &mut carried);

        'paths: for path in &row.reads {
            for (at, _) in path.match_indices("[]") {
                let array = &path[..at];
                if !carried.contains(array) {
                    missing.push(format!("{rel}: {path} (no `{array}`)"));
                    continue 'paths;
                }
                let under = format!("{}.", &path[..at + 2]);
                let is_last = at + 2 == path.len();
                if !is_last && !carried.iter().any(|c| c.starts_with(&under)) {
                    continue 'paths; // the golden holds no row here
                }
            }
            held += 1;
            if !carried.contains(path.trim_end_matches("[]")) && !carried.contains(path.as_str()) {
                missing.push(format!("{rel}: {path}"));
            }
        }
    }
    assert!(
        held >= 20,
        "only {held} read path(s) met a golden with rows; the goldens moved or the table did, \
         and this is no longer comparing them"
    );
    assert!(
        missing.is_empty(),
        "{} reads fields the binary's own goldens do not carry:\n  {}",
        common::PLUGIN_COMMAND_TABLE,
        missing.join("\n  ")
    );
}

/// RFC-0016's process boundary, for this module: one file starts processes, and it starts the
/// binary on one line whose arguments are a row of the table.
///
/// The scan is on the text `.process.`, the only way the module reaches a child process. A
/// call that passes anything but the `argv` built from a row must open with a literal program
/// name, and that name is not the binary's. `at.bin` is the resolved binary, so it may be read
/// on the one line that builds `argv` and nowhere else.
#[test]
fn one_file_starts_processes_and_it_starts_the_binary_from_the_table() {
    const BUILDS_ARGV: &str = "const argv = [at.bin, ...command.argv, ...tail, '--format', 'json']";
    let mut starts_of_the_binary = 0;
    let mut other_starts = 0;
    for (rel, text) in sources() {
        for (number, line) in text.lines().enumerate() {
            let code = line.trim();
            if code.starts_with("//") || code.starts_with('*') || code.starts_with("/*") {
                continue;
            }
            let at = format!("{rel}:{}", number + 1);
            if code.contains(".process.") {
                assert_eq!(
                    rel,
                    common::PLUGIN_COMMAND_TABLE,
                    "{at} reaches a process outside the one file that may: {code}"
                );
                assert!(
                    code.contains(".process.run("),
                    "{at} reaches a process by something other than `run`: {code}"
                );
                if code.contains(".process.run(argv,") {
                    starts_of_the_binary += 1;
                } else {
                    let program = literals_after(code, ".process.run(['");
                    assert!(
                        program.len() == 1 && program[0] != "yidam" && !code.contains(".bin"),
                        "{at} starts a process that is neither a table row nor a named \
                         program other than the binary: {code}"
                    );
                    other_starts += 1;
                }
            }
            if code.contains("at.bin") && !code.contains(".process.") {
                let is_message = code.contains('`');
                assert!(
                    code == BUILDS_ARGV || is_message,
                    "{at} reads the binary's path outside the line that builds a table row's \
                     argv: {code}"
                );
            }
        }
    }
    let table = read(common::PLUGIN_COMMAND_TABLE);
    assert_eq!(
        table.matches(BUILDS_ARGV).count(),
        1,
        "{} no longer builds the binary's argv as `{BUILDS_ARGV}`",
        common::PLUGIN_COMMAND_TABLE
    );
    assert_eq!(
        starts_of_the_binary,
        1,
        "the binary should be started on exactly one line of {}",
        common::PLUGIN_COMMAND_TABLE
    );
    assert!(
        other_starts <= 1,
        "{other_starts} other process starts in {}; one, for where a branch left the \
         mainline, is what the module needs",
        common::PLUGIN_COMMAND_TABLE
    );
}

/// The names a person types and Claude calls are literals in the module's matchers, and the
/// plugin's prose gives them again. Three copies, so each is held to the module's.
#[test]
fn the_names_the_module_registers_are_the_ones_the_plugin_documents() {
    let manifest = json(&format!("{PLUGIN}/.claude-plugin/plugin.json"));
    let plugin = manifest["name"].as_str().expect("plugin.json has no name");
    let register = read(&format!("{PLUGIN}/hooks/register.tsx"));

    let commands = literals_after(&register, "on('command.run', { command: '");
    let tools = literals_after(&register, "on('tool.run', { tool: '");
    assert!(
        !commands.is_empty() && !tools.is_empty(),
        "register.tsx matches no command or no tool by a literal; found {commands:?} and \
         {tools:?}"
    );

    let prefix = format!("mcp__{plugin}__");
    for page in [
        format!("{PLUGIN}/README.md"),
        "docs/mcp-server.md".to_string(),
    ] {
        let prose = read(&page);
        for command in &commands {
            assert!(
                register.contains(&format!("'{command}'"))
                    && prose.contains(&format!("`/{command}")),
                "{page} does not name the `/{command}` command the module registers"
            );
        }
        for tool in &tools {
            let name = tool.strip_prefix(&prefix).unwrap_or_else(|| {
                panic!(
                    "the module answers the tool `{tool}`, which is not listed under this \
                     plugin's name; Claude Code lists a plugin's tools as `{prefix}<name>`"
                )
            });
            assert!(
                register.contains(&format!("name: '{name}'")),
                "the module answers `{tool}` and registers no tool named `{name}`"
            );
            assert!(
                prose.contains(&format!("`{name}`")),
                "{page} does not name the `{name}` tool the module registers"
            );
        }
    }
}

/// State is kept under the plugin's own name. A module built under another name and copied in
/// keeps reading the old key, and reads nothing.
#[test]
fn the_module_keeps_its_state_under_the_plugins_own_name() {
    let manifest = json(&format!("{PLUGIN}/.claude-plugin/plugin.json"));
    let plugin = manifest["name"].as_str().expect("plugin.json has no name");
    let mut keys = 0;
    for (rel, text) in sources() {
        for key in literals_after(&text, "{ plugin: '") {
            keys += 1;
            assert_eq!(
                key, plugin,
                "{rel} keeps state under `{key}`, and the plugin is `{plugin}`"
            );
        }
    }
    assert!(
        keys >= 1,
        "no `{{ plugin: '...' }}` state key found in the module; this is reading nothing"
    );

    let types = read(&format!(
        "{PLUGIN}/{}",
        manifest["types"]
            .as_str()
            .expect("plugin.json has no types")
    ));
    let contract = types
        .split_once("interface PluginState {")
        .map(|(_, rest)| rest.lines().nth(1).unwrap_or_default().trim().to_string())
        .expect("the types file declares no `interface PluginState`");
    assert!(
        contract == format!("{plugin}: {{") || contract == format!("'{plugin}': {{"),
        "the state contract's first key reads `{contract}`, and the plugin is `{plugin}`"
    );
}
