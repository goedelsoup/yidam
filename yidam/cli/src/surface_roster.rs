//! `surface/roster.json` is every public name this build has (#2589, RFC-0099 D2).
//!
//! One file with a section per surface, so a removal is a deleted line in one diff. This test
//! only keeps the file true of the code, and regenerates like every other golden. What refuses
//! a removal is `tests/gates/surface_roster.rs`, which reads the same file at the last release.
//!
//! A test of the binary, because the command tree is built here and nowhere else. How each
//! section is enumerated:
//!
//! - `commands`, `flags`: the built clap tree, hidden entries and aliases included, since a
//!   script may use either. The `help` command, and `--help` on a subcommand, are clap's own.
//!   A positional argument has no name a caller writes, so it has no entry.
//! - `report`: every path `report.schema.json` declares, with the values an `enum` or `const`
//!   allows there. `tests/suite/report_goldens.rs` holds that schema to what the binary emits,
//!   with two limits. The schema is kept by hand, so a field in one of that test's `UNREACHED`
//!   families can stop being emitted while the schema, and so the roster, still lists it. And a
//!   path is not keyed by command, so a field can leave one report unnoticed while another has
//!   the same path: `index_present` is in both `status` and `index-status`.
//! - `checks`: every id a `check` field can carry, through [`yidam::declared_checks`].
//! - `config`: every path `sadhana/config.schema.json` declares, with the values an `enum` or
//!   `const` allows there. A unit test of the library derives it from the config types. Where a config type and this file both change, that
//!   test has to write the schema first; `cargo test` runs the library's tests first.
//! - `environment`: `yidam::env::REGISTRY`, the credential families built from it, and every
//!   `YIDAM_` variable a shell script we ship reads: `install.sh`, the plugin's launchers, and
//!   the tasks a corpus inherits in `mise.yidam.toml`. Not here: `GITHUB_TOKEN` and `GH_TOKEN`,
//!   which `install.sh` also reads, what a dependency reads, and the knobs of the repository's
//!   own build and tests. `docs/configuration.md` lists those as well.
//!
//! Cargo feature names and mise task names are left out on purpose. Every entry is `stable`:
//! the tier table that will say otherwise is #2536.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use clap::CommandFactory as _;
use serde::Serialize;
use serde_json::Value;

#[path = "../tests/common/golden.rs"]
mod golden;

/// Whether this build compiled the whole command tree. `tonpa` gates a command and `serve-http`
/// gates flags of `serve`. A feature that comes to gate a third is added here, or the builds
/// without it fail the comparison.
const WHOLE_TREE: bool = cfg!(all(feature = "tonpa", feature = "serve-http"));

const TIER: &str = "stable";

#[derive(Serialize)]
struct Entry {
    name: String,
    /// The severity a check is declared at. `doctor`'s declare none.
    #[serde(skip_serializing_if = "Option::is_none")]
    severity: Option<&'static str>,
    /// The closed set of values a report path or a config key may carry.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    values: BTreeSet<String>,
    tier: &'static str,
}

impl Entry {
    fn new(name: String) -> Self {
        Self {
            name,
            severity: None,
            values: BTreeSet::new(),
            tier: TIER,
        }
    }
}

fn entries(names: impl IntoIterator<Item = String>) -> Vec<Entry> {
    let sorted: BTreeSet<String> = names.into_iter().collect();
    sorted.into_iter().map(Entry::new).collect()
}

/// The names of every command below `command`, and of every flag on it and below.
fn walk_commands(
    command: &clap::Command,
    path: &str,
    commands: &mut BTreeSet<String>,
    flags: &mut BTreeSet<String>,
) {
    let under = |name: &str| {
        if path.is_empty() {
            name.to_string()
        } else {
            format!("{path} {name}")
        }
    };
    for arg in command.get_arguments() {
        if !path.is_empty() && arg.get_id() == "help" {
            continue;
        }
        let long = arg.get_long().into_iter();
        for name in long.chain(arg.get_all_aliases().into_iter().flatten()) {
            flags.insert(under(&format!("--{name}")));
        }
        let short = arg.get_short().into_iter();
        for name in short.chain(arg.get_all_short_aliases().into_iter().flatten()) {
            flags.insert(under(&format!("-{name}")));
        }
    }
    for sub in command.get_subcommands().filter(|c| c.get_name() != "help") {
        for name in std::iter::once(sub.get_name()).chain(sub.get_all_aliases()) {
            let here = under(name);
            commands.insert(here.clone());
            walk_commands(sub, &here, commands, flags);
        }
    }
}

/// Every path a JSON Schema declares below `node`, with the values allowed at each.
///
/// An object's key is `a.b`, an array's element `a[]`, and a map's value `a.*`. Branches of a
/// composition keyword are unioned: the question is what a document may hold, not which branch
/// it took. An element or a value has an entry of its own only where it has values to list.
fn walk_schema(
    root: &Value,
    node: &Value,
    path: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if let Some(pointer) = node.get("$ref").and_then(Value::as_str) {
        let target = pointer
            .strip_prefix('#')
            .and_then(|p| root.pointer(p))
            .unwrap_or_else(|| panic!("{pointer} at `{path}` resolves to nothing"));
        walk_schema(root, target, path, out);
    }
    for keyword in ["allOf", "oneOf", "anyOf"] {
        for branch in node
            .get(keyword)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk_schema(root, branch, path, out);
        }
    }
    let listed = node
        .get("enum")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for value in listed.chain(node.get("const")) {
        let text = value
            .as_str()
            .map_or_else(|| value.to_string(), String::from);
        out.entry(path.to_string()).or_default().insert(text);
    }
    for (key, child) in node
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let here = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        out.entry(here.clone()).or_default();
        walk_schema(root, child, &here, out);
    }
    if let Some(items) = node.get("items") {
        walk_schema(root, items, &format!("{path}[]"), out);
    }
    if let Some(value) = node.get("additionalProperties").filter(|v| v.is_object()) {
        walk_schema(root, value, &format!("{path}.*"), out);
    }
}

fn schema_paths(schema: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let text = std::fs::read_to_string(schema)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", schema.display()));
    let doc: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} is not JSON ({e})", schema.display()));
    let mut out = BTreeMap::new();
    walk_schema(&doc, &doc, "", &mut out);
    out
}

/// [`schema_paths`], one entry each.
fn schema_entries(schema: &str) -> Vec<Entry> {
    schema_paths(&crate_dir().join(schema))
        .into_iter()
        .map(|(name, values)| Entry {
            values,
            ..Entry::new(name)
        })
        .collect()
}

/// The `YIDAM_` variables a shell text expands. A comment line that names one is not a read.
fn shell_reads(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        for after in line.split('$').skip(1) {
            let name: String = after
                .strip_prefix('{')
                .unwrap_or(after)
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            if name.starts_with("YIDAM_") {
                out.insert(name);
            }
        }
    }
    out
}

/// The variables read by the shell we ship outside the binary. Each source has to have some,
/// so one that moves fails here and does not take its names off the roster.
fn shipped_reads() -> BTreeSet<String> {
    let root = crate_dir().join("../..");
    let scripts = root.join("yidam/plugin/scripts");
    let mut launchers: Vec<PathBuf> = std::fs::read_dir(&scripts)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", scripts.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "sh"))
        .collect();
    launchers.sort();
    let sources = [
        vec![root.join("install.sh")],
        launchers,
        vec![root.join("mise.yidam.toml")],
    ];
    sources
        .iter()
        .flat_map(|files| {
            let found: BTreeSet<String> = files
                .iter()
                .flat_map(|f| {
                    let text = std::fs::read_to_string(f)
                        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", f.display()));
                    shell_reads(&text)
                })
                .collect();
            assert!(!found.is_empty(), "{files:?} read no `YIDAM_` variable");
            found
        })
        .collect()
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sections() -> Vec<(&'static str, Vec<Entry>)> {
    let mut tree = crate::Cli::command();
    // `build` is what propagates global flags and adds `--version`.
    tree.build();
    let (mut commands, mut flags) = (BTreeSet::new(), BTreeSet::new());
    walk_commands(&tree, "", &mut commands, &mut flags);

    let report = schema_entries("../sdks/parity/fixtures/reports/report.schema.json");

    let mut checks: Vec<Entry> = yidam::declared_checks()
        .into_iter()
        .map(|(name, severity)| Entry {
            severity,
            ..Entry::new(name)
        })
        .collect();
    checks.sort_by(|a, b| a.name.cmp(&b.name));

    let config = schema_entries("../../sadhana/config.schema.json");

    use yidam::env::{CREDENTIAL_SUFFIXES, INDEX_PREFIX, REGISTRY, VAULT_PREFIX};
    let environment = REGISTRY
        .iter()
        .map(|v| v.name.to_string())
        .chain(CREDENTIAL_SUFFIXES.iter().flat_map(|s| {
            [
                format!("{VAULT_PREFIX}<NAME>_{s}"),
                format!("{INDEX_PREFIX}{s}"),
            ]
        }))
        .chain(shipped_reads());

    vec![
        ("commands", entries(commands)),
        ("flags", entries(flags)),
        ("report", report),
        ("checks", checks),
        ("config", config),
        ("environment", entries(environment)),
    ]
}

/// One entry to a line, so a removal is one deleted line.
fn render(sections: &[(&str, Vec<Entry>)]) -> String {
    let sections: Vec<String> = sections
        .iter()
        .map(|(name, entries)| {
            let lines: Vec<String> = entries
                .iter()
                .map(|e| {
                    format!(
                        "    {}",
                        serde_json::to_string(e).expect("an entry is JSON")
                    )
                })
                .collect();
            format!("  \"{name}\": [\n{}\n  ]", lines.join(",\n"))
        })
        .collect();
    format!("{{\n{}\n}}\n", sections.join(",\n"))
}

#[test]
fn the_roster_is_what_this_binary_has() {
    if !WHOLE_TREE {
        ci_report::skipped(
            "build with the `tonpa` and `serve-http` features: the roster lists the commands \
             and flags they add, and this build has neither",
        );
        return;
    }
    golden::assert(
        &crate_dir().join("surface/roster.json"),
        &render(&sections()),
    );
}

/// The walk over a schema shaped like the two it reads: composition, a `$ref`, an array and a
/// map, each of which a walk could stop at without anything going red.
#[test]
fn a_schema_walk_reaches_below_every_keyword() {
    let schema = serde_json::json!({
        "$defs": { "level": { "enum": ["high", "low"] } },
        "properties": {
            "rows": { "type": "array", "items": { "oneOf": [
                { "properties": { "level": { "$ref": "#/$defs/level" } } },
                { "properties": { "only": { "const": "here" } } },
            ] } },
            "by_name": { "additionalProperties": { "properties": { "n": { "enum": [1, null] } } } },
            "open": { "additionalProperties": true },
            "kinds": { "items": { "allOf": [{ "enum": ["a"] }] } },
        },
    });
    let mut found = BTreeMap::new();
    walk_schema(&schema, &schema, "", &mut found);
    let found: Vec<(String, Vec<String>)> = found
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect();
    let want = [
        ("by_name", &[][..]),
        ("by_name.*.n", &["1", "null"]),
        ("kinds", &[]),
        ("kinds[]", &["a"]),
        ("open", &[]),
        ("rows", &[]),
        ("rows[].level", &["high", "low"]),
        ("rows[].only", &["here"]),
    ];
    let want: Vec<(String, Vec<String>)> = want
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect();
    assert_eq!(found, want);
}

#[test]
fn a_shell_read_is_an_expansion_outside_a_comment() {
    let text = "# set $YIDAM_NOT\nx=\"${YIDAM_A:-$YIDAM_B2}\"; YIDAM_SET=1 run $HOME $YIDAM_C\n";
    assert_eq!(
        Vec::from_iter(shell_reads(text)),
        ["YIDAM_A", "YIDAM_B2", "YIDAM_C"]
    );
}

/// An alias and a hidden name are names a script can use, and a nested command carries its path.
#[test]
fn a_command_walk_keeps_aliases_and_hidden_names() {
    let mut tree = clap::Command::new("x").subcommand(
        clap::Command::new("outer").alias("old").subcommand(
            clap::Command::new("inner").hide(true).arg(
                clap::Arg::new("deep")
                    .long("deep")
                    .short('d')
                    .alias("deeper")
                    .hide(true),
            ),
        ),
    );
    tree.build();
    let (mut commands, mut flags) = (BTreeSet::new(), BTreeSet::new());
    walk_commands(&tree, "", &mut commands, &mut flags);
    assert_eq!(
        Vec::from_iter(commands),
        ["old", "old inner", "outer", "outer inner"]
    );
    let deep: Vec<&str> = flags
        .iter()
        .filter_map(|f| f.strip_prefix("outer inner "))
        .collect();
    assert_eq!(deep, ["--deep", "--deeper", "-d"]);
}
