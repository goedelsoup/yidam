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
//!   allows there. Each has one entry for each command that emits it, written
//!   `status: index_present` or `graph: nodes[].label`, from the `x-commands` the schema gives the
//!   field at the top (#2789). A field that is one name with several shapes has `x-commands` on
//!   each shape too, so a command has the paths and the values of its own shapes and no other's.
//!   The envelope's own fields are in every report and have one entry with no command.
//!   `tests/suite/report_goldens.rs` holds the schema, `x-commands` included, to what the binary
//!   emits. The schema is kept by hand, so a path that test exempts can stop being emitted while
//!   the roster still lists it, and a field emitted only in a state no test reaches is not
//!   noticed at all. `claims`, `covers`, `retrieve` and `show` print an MCP tool's answer, which
//!   `mcp/tools.json` declares, and have no entry (#2747). A command that is renamed and keeps
//!   its old name as an alias reads as every one of its fields removed, because `x-commands`
//!   holds one name for it.
//! - `checks`: every id a `check` field can carry, through [`yidam::declared_checks`].
//! - `config`: every path `sadhana/config.schema.json` declares, with the values an `enum` or
//!   `const` allows there. A unit test of the library derives it from the config types. Where a config type and this file both change, that
//!   test has to write the schema first; `cargo test` runs the library's tests first.
//! - every other kind in [`Kind::FILES`], such as `binding` and `tonpa`: a file a person writes,
//!   and every path `surface/<section>.schema.json` declares, enumerated as `config` is and
//!   written first in the same way (#2764, #2765). `src/cmd/file_keys.rs` derives each, holds it and
//!   this roster to what the parser says it accepts, and says which files are left out.
//! - `environment`: `yidam::env::REGISTRY`, the credential families built from it, and every
//!   `YIDAM_` variable a shell script we ship reads: `install.sh`, the plugin's launchers, and
//!   the tasks a corpus inherits in `mise.yidam.toml`. Not here: `GITHUB_TOKEN` and `GH_TOKEN`,
//!   which `install.sh` also reads, what a dependency reads, and the knobs of the repository's
//!   own build and tests. `docs/configuration.md` lists those as well.
//!
//! Cargo feature names and mise task names are left out on purpose. An entry's `tier`, and the
//! release it leaves in where it is `deprecated` or becomes experimental in (`experimental_in`),
//! come from [`yidam::tiers::SURFACES`]. That table marks commands, flags, keys and variables. A
//! report path has the tier of the command its entry names, so `lab: rows[].id` may be
//! `experimental` beside a `stable` `graph: rows[].id`. It has no
//! `deprecated` of its own, since it goes when its command does. The envelope and a check id are
//! always `stable`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use clap::CommandFactory as _;
use serde::Serialize;
use serde_json::Value;
use yidam::tiers::{self, Kind, Surface, Tier, SURFACES};

#[path = "../tests/common/golden.rs"]
mod golden;

/// Whether this build compiled the whole command tree. `tonpa` gates a command and `serve-http`
/// gates flags of `serve`. A feature that comes to gate a third is added here, or the builds
/// without it fail the comparison.
const WHOLE_TREE: bool = cfg!(all(feature = "tonpa", feature = "serve-http"));

#[derive(Serialize)]
struct Entry {
    name: String,
    /// The severity a check is declared at. `doctor`'s declare none.
    #[serde(skip_serializing_if = "Option::is_none")]
    severity: Option<&'static str>,
    /// The closed set of values a report path or a key may carry.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    values: BTreeSet<String>,
    tier: &'static str,
    /// The release a deprecated name leaves in.
    #[serde(skip_serializing_if = "Option::is_none")]
    deprecated: Option<String>,
    /// The release a stable name becomes experimental in.
    #[serde(skip_serializing_if = "Option::is_none")]
    experimental_in: Option<String>,
}

impl Entry {
    fn new(name: String) -> Self {
        Self {
            name,
            severity: None,
            values: BTreeSet::new(),
            tier: Tier::Stable.as_str(),
            deprecated: None,
            experimental_in: None,
        }
    }

    /// This entry, standing where `table` puts any of the names it goes by.
    fn standing(self, table: &[Surface], kind: Kind, names: &[String]) -> Self {
        let found = tiers::standing(table, kind, names);
        Self {
            tier: found.tier.as_str(),
            deprecated: found.deprecated.map(|d| d.leaves.to_string()),
            experimental_in: found.tier.experimental_in(),
            ..self
        }
    }
}

/// A name, and every name the same surface goes by: an alias stands where its command does.
type Names = BTreeMap<String, Vec<String>>;

fn entries(table: &[Surface], kind: Kind, names: Names) -> Vec<Entry> {
    names
        .into_iter()
        .map(|(name, known_as)| Entry::new(name).standing(table, kind, &known_as))
        .collect()
}

/// The names of every command below `command`, and of every flag on it and below. `paths` is
/// the command's own path, as walked and then as declared.
fn walk_commands(
    command: &clap::Command,
    paths: &[String],
    commands: &mut Names,
    flags: &mut Names,
) {
    let at_root = paths[0].is_empty();
    let add = |out: &mut Names, spelled: String, declared: &str| {
        let own = [spelled, declared.to_string()];
        let name = tiers::joined(&paths[..1], &own[..1]).remove(0);
        let mut known_as = vec![name.clone()];
        known_as.extend(tiers::joined(paths, &own));
        out.insert(name, known_as.clone());
        known_as
    };
    for arg in command.get_arguments() {
        if !at_root && arg.get_id() == "help" {
            continue;
        }
        let Some(declared) = tiers::flag_name(arg) else {
            continue;
        };
        let long = arg.get_long().into_iter();
        for name in long.chain(arg.get_all_aliases().into_iter().flatten()) {
            add(flags, format!("--{name}"), &declared);
        }
        let short = arg.get_short().into_iter();
        for name in short.chain(arg.get_all_short_aliases().into_iter().flatten()) {
            add(flags, format!("-{name}"), &declared);
        }
    }
    for sub in command.get_subcommands().filter(|c| c.get_name() != "help") {
        for name in std::iter::once(sub.get_name()).chain(sub.get_all_aliases()) {
            let here = add(commands, name.to_string(), sub.get_name());
            walk_commands(sub, &here, commands, flags);
        }
    }
}

/// Every path a JSON Schema declares below `node`, with the values allowed at each.
///
/// An object's key is `a.b`, an array's element `a[]`, and a map's value `a.*`. Branches of a
/// composition keyword are unioned: the question is what a document may hold, not which branch
/// it took. An element or a value has an entry of its own only where it has values to list.
///
/// With `command`, only what that command emits: a node whose [`COMMANDS`] leaves it out is
/// passed over, and everything below it.
fn walk_schema(
    root: &Value,
    node: &Value,
    path: &str,
    command: Option<&str>,
    out: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if command.is_some_and(|c| !emits(node, c)) {
        return;
    }
    if let Some(pointer) = node.get("$ref").and_then(Value::as_str) {
        let target = pointer
            .strip_prefix('#')
            .and_then(|p| root.pointer(p))
            .unwrap_or_else(|| panic!("{pointer} at `{path}` resolves to nothing"));
        walk_schema(root, target, path, command, out);
    }
    for keyword in ["allOf", "oneOf", "anyOf"] {
        for branch in node
            .get(keyword)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk_schema(root, branch, path, command, out);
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
        if command.is_none_or(|c| emits(child, c)) {
            out.entry(here.clone()).or_default();
        }
        walk_schema(root, child, &here, command, out);
    }
    if let Some(items) = node.get("items") {
        walk_schema(root, items, &format!("{path}[]"), command, out);
    }
    if let Some(value) = node.get("additionalProperties").filter(|v| v.is_object()) {
        walk_schema(root, value, &format!("{path}.*"), command, out);
    }
}

fn schema_paths(schema: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let text = std::fs::read_to_string(schema)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", schema.display()));
    let doc: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} is not JSON ({e})", schema.display()));
    let mut out = BTreeMap::new();
    walk_schema(&doc, &doc, "", None, &mut out);
    out
}

/// [`schema_paths`], one entry each, standing where the tier table puts a key of `kind`.
fn schema_entries(schema: &str, kind: Kind) -> Vec<Entry> {
    schema_paths(&crate_dir().join(schema))
        .into_iter()
        .map(|(name, values)| {
            let known_as = [name.clone()];
            let entry = Entry {
                values,
                ..Entry::new(name)
            };
            entry.standing(SURFACES, kind, &known_as)
        })
        .collect()
}

/// The report contract, from the crate.
const REPORTS: &str = "../sdks/parity/fixtures/reports/report.schema.json";

/// The key `report.schema.json` lists the commands under that emit a field, or one shape of it.
const COMMANDS: &str = "x-commands";

/// The commands `node` is marked with, or `None` where it is not marked.
fn marked(node: &Value) -> Option<BTreeSet<&str>> {
    let listed = node.get(COMMANDS)?.as_array().expect("a list of commands");
    let names = listed.iter().map(|c| c.as_str().expect("a command's name"));
    Some(names.collect())
}

/// Whether `command` emits `node`, as far as the node's own mark says.
fn emits(node: &Value, command: &str) -> bool {
    marked(node).is_none_or(|own| own.contains(command))
}

/// What is wrong with the marks below `node`, which `given` emit.
///
/// Where more than one command emits a union, nothing but its marks says which has which branch,
/// and an unmarked branch would be every command's: that is how one command's path hides that
/// another dropped it. So each branch is marked, with commands the node above has, and between
/// them they leave no command without a shape. A branch that is only `null` has no path to give.
fn mark_problems(
    root: &Value,
    node: &Value,
    path: &str,
    given: &BTreeSet<&str>,
    out: &mut Vec<String>,
) {
    let own = marked(node);
    if let Some(stray) = own.as_ref().filter(|own| !own.is_subset(given)) {
        out.push(format!(
            "`{path}` is marked {stray:?}, and only {given:?} emit the field it is in"
        ));
        return;
    }
    let given = own.as_ref().unwrap_or(given);
    if let Some(pointer) = node.get("$ref").and_then(Value::as_str) {
        let target = root.pointer(pointer.trim_start_matches('#'));
        mark_problems(root, target.expect("a $ref resolves"), path, given, out);
    }
    for keyword in ["oneOf", "anyOf"] {
        let Some(branches) = node.get(keyword).and_then(Value::as_array) else {
            continue;
        };
        let shapes: Vec<&Value> = branches.iter().filter(|b| b["type"] != "null").collect();
        let mut shaped = BTreeSet::new();
        for (i, branch) in shapes.iter().enumerate() {
            match marked(branch) {
                Some(own) => shaped.extend(own),
                None if given.len() > 1 && shapes.len() > 1 => out.push(format!(
                    "shape {i} of `{path}` has no `{COMMANDS}`, and {given:?} emit the field"
                )),
                None => shaped.extend(given.iter().copied()),
            }
            mark_problems(root, branch, path, given, out);
        }
        let without: Vec<_> = given.difference(&shaped).collect();
        if !without.is_empty() && !shapes.is_empty() {
            out.push(format!("no shape of `{path}` is marked for {without:?}"));
        }
    }
    for branch in node
        .get("allOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        mark_problems(root, branch, path, given, out);
    }
    for (key, child) in node
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        mark_problems(root, child, &format!("{path}.{key}"), given, out);
    }
    if let Some(items) = node.get("items") {
        mark_problems(root, items, &format!("{path}[]"), given, out);
    }
    if let Some(value) = node.get("additionalProperties").filter(|v| v.is_object()) {
        mark_problems(root, value, &format!("{path}.*"), given, out);
    }
}

/// Every path of the report contract, once for each command that emits it and with that
/// command's tier. The envelope's own fields are in every report, and are stable once.
///
/// `commands` is the tree's own, so a name that is misspelled in the schema, or belongs to a
/// command that has gone, fails here. `table` says which of them are experimental.
fn report_entries(schema: &Value, commands: &Names, table: &[Surface]) -> Vec<Entry> {
    let envelope: BTreeSet<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut out = BTreeMap::new();
    for (field, node) in schema["properties"]
        .as_object()
        .expect("the report's fields")
    {
        let emitters = marked(node).unwrap_or_default();
        assert_eq!(
            emitters.is_empty(),
            envelope.contains(field.as_str()),
            "`{field}` needs `{COMMANDS}`, the commands that emit it, unless it is one of the \
             envelope's own fields: {emitters:?}"
        );
        let paths = |command| {
            let mut paths = BTreeMap::from([(field.clone(), BTreeSet::new())]);
            walk_schema(schema, node, field, command, &mut paths);
            paths
        };
        if emitters.is_empty() {
            let own = paths(None).into_iter();
            out.extend(own.map(|(path, values)| (path, (Tier::Stable, values))));
        }
        for command in emitters {
            let known_as = commands.get(command).unwrap_or_else(|| {
                panic!(
                    "the report contract says `{command}` emits a field, and there is no such \
                     command"
                )
            });
            let tier = tiers::standing(table, Kind::Command, known_as).tier;
            let own = paths(Some(command)).into_iter();
            out.extend(own.map(|(path, values)| (format!("{command}: {path}"), (tier, values))));
        }
    }
    out.into_iter()
        .map(|(name, (tier, values))| Entry {
            values,
            tier: tier.as_str(),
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
    let mut tree = yidam::cli::Cli::command();
    // `build` is what propagates global flags and adds `--version`.
    tree.build();
    let (mut commands, mut flags) = (Names::new(), Names::new());
    walk_commands(&tree, &[String::new()], &mut commands, &mut flags);

    let contract = crate_dir().join(REPORTS);
    let contract = std::fs::read_to_string(contract).expect("the report contract is readable");
    let contract = serde_json::from_str(&contract).expect("the report contract is JSON");
    let report = report_entries(&contract, &commands, SURFACES);

    let mut checks: Vec<Entry> = yidam::declared_checks()
        .into_iter()
        .map(|(name, severity)| Entry {
            severity,
            ..Entry::new(name)
        })
        .collect();
    checks.sort_by(|a, b| a.name.cmp(&b.name));

    let files = Kind::FILES.map(|kind| {
        let schema = match kind {
            Kind::Config => "../../sadhana/config.schema.json".to_string(),
            _ => format!("surface/{}.schema.json", kind.section()),
        };
        (kind.section(), schema_entries(&schema, kind))
    });

    use yidam::env::{
        CREDENTIAL_SUFFIXES, INDEX_PREFIX, REGISTRY, TONPA_TOKEN_PREFIX, VAULT_PREFIX,
    };
    let environment = REGISTRY
        .iter()
        .map(|v| v.name.to_string())
        .chain([format!("{TONPA_TOKEN_PREFIX}<NAME>")])
        .chain(CREDENTIAL_SUFFIXES.iter().flat_map(|s| {
            [
                format!("{VAULT_PREFIX}<NAME>_{s}"),
                format!("{INDEX_PREFIX}{s}"),
            ]
        }))
        .chain(shipped_reads())
        .map(|name| (name.clone(), vec![name]))
        .collect();

    let mut sections = vec![
        ("commands", entries(SURFACES, Kind::Command, commands)),
        ("flags", entries(SURFACES, Kind::Flag, flags)),
        ("report", report),
        ("checks", checks),
    ];
    sections.extend(files);
    let environment = entries(SURFACES, Kind::Environment, environment);
    sections.push(("environment", environment));
    sections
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

/// The walk over a schema shaped like the ones it reads: composition, a `$ref`, an array and a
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
    walk_schema(&schema, &schema, "", None, &mut found);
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

/// The marks of the contract itself.
#[test]
fn every_shape_of_a_shared_report_field_says_whose_it_is() {
    let text = std::fs::read_to_string(crate_dir().join(REPORTS)).expect("the report contract");
    let schema: Value = serde_json::from_str(&text).expect("JSON");
    let mut problems = Vec::new();
    for (field, node) in schema["properties"]
        .as_object()
        .expect("the report's fields")
    {
        let given = marked(node).unwrap_or_default();
        mark_problems(&schema, node, field, &given, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_shape_without_its_commands_is_refused() {
    let shape = |marks: Value| {
        let mut shape = serde_json::json!({ "properties": { "id": {} } });
        if !marks.is_null() {
            shape[COMMANDS] = marks;
        }
        shape
    };
    let found = |given: &[&'static str], shapes: [Value; 2]| -> Vec<String> {
        let [a, b] = shapes;
        let node = serde_json::json!({ "items": { "oneOf": [a, b, { "type": "null" }] } });
        let mut out = Vec::new();
        let given = given.iter().copied().collect();
        mark_problems(&node, &node, "rows", &given, &mut out);
        out
    };
    use serde_json::json;
    let two = ["graph", "lab"];
    let ok = [shape(json!(["graph"])), shape(json!(["lab"]))];
    assert_eq!(found(&two, ok), [""; 0]);
    let one = [shape(Value::Null), shape(Value::Null)];
    assert_eq!(found(&["graph"], one), [""; 0], "one command has both");

    let bare = found(&two, [shape(json!(["graph", "lab"])), shape(Value::Null)]);
    assert_eq!(bare.len(), 1, "{bare:?}");
    assert!(bare[0].contains("shape 1 of `rows[]` has no"), "{bare:?}");
    let stray = found(
        &two,
        [shape(json!(["graph", "lab"])), shape(json!(["due"]))],
    );
    assert_eq!(stray.len(), 1, "{stray:?}");
    assert!(
        stray[0].contains("only {\"graph\", \"lab\"} emit"),
        "{stray:?}"
    );
    let left = found(&two, [shape(json!(["graph"])), shape(json!(["graph"]))]);
    assert_eq!(left, ["no shape of `rows[]` is marked for [\"lab\"]"]);
}

/// A shared path is one name per command, and so is each value, whether the commands share a
/// shape or have one each.
#[test]
fn a_report_path_is_keyed_by_each_command_that_emits_it() {
    let schema = serde_json::json!({
        "$defs": { "row": { "properties": { "id": {}, "why": {} } } },
        "required": ["root"],
        "properties": {
            "root": { "properties": { "at": {} } },
            "kind": { "x-commands": ["a", "b c"], "oneOf": [
                { "x-commands": ["a"], "enum": ["one", "two"] },
                { "x-commands": ["b c"], "const": "three" },
            ] },
            "rows": { "x-commands": ["a", "b c"], "items": { "oneOf": [
                { "x-commands": ["a"], "$ref": "#/$defs/row" },
                { "x-commands": ["b c"], "properties": { "id": {}, "n": {
                    "x-commands": ["b c"], "enum": [1]
                } } },
            ] } },
            "same": { "x-commands": ["a", "b c"], "properties": {
                "id": {}, "mine": { "x-commands": ["a"] }
            } },
        },
    });
    let commands = Names::from(["a", "b c"].map(|c| (c.to_string(), Vec::new())));
    let found: Vec<(String, Vec<String>)> = report_entries(&schema, &commands, &[])
        .into_iter()
        .map(|e| (e.name, e.values.into_iter().collect()))
        .collect();
    let want = [
        ("a: kind", &["one", "two"][..]),
        ("a: rows", &[]),
        ("a: rows[].id", &[]),
        ("a: rows[].why", &[]),
        ("a: same", &[]),
        ("a: same.id", &[]),
        ("a: same.mine", &[]),
        ("b c: kind", &["three"]),
        ("b c: rows", &[]),
        ("b c: rows[].id", &[]),
        ("b c: rows[].n", &["1"]),
        ("b c: same", &[]),
        ("b c: same.id", &[]),
        ("root", &[]),
        ("root.at", &[]),
    ];
    let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(found, want.map(|(name, v)| (name.to_string(), own(v))));
}

/// A path stands where its command does, reached through the command's parent too. The same path
/// of another command stands where that one does, and the envelope is always stable.
#[test]
fn a_report_path_takes_the_tier_of_the_command_that_emits_it() {
    let below = serde_json::json!({ "properties": { "id": { "enum": ["x"] } } });
    let schema = serde_json::json!({
        "required": ["root"],
        "properties": {
            "root": { "properties": { "path": {} } },
            "own": { "x-commands": ["lab run"], "items": below },
            "record": { "x-commands": ["graph", "lab run"], "oneOf": [
                { "x-commands": ["graph"], "type": "string" },
                { "x-commands": ["lab run"], "properties": { "id": {} } },
            ] },
            "rows": { "x-commands": ["graph", "lab run"], "items": below },
        },
    });
    let known = |c: &str| (c.to_string(), vec![c.to_string()]);
    let commands = Names::from(["graph", "lab", "lab run"].map(known));
    let experimental = |names: &[&'static str]| -> Vec<String> {
        let entry = |name: &&'static str| Surface {
            kind: Kind::Command,
            name,
            tier: Tier::Experimental,
            deprecated: None,
        };
        let table: Vec<Surface> = names.iter().map(entry).collect();
        report_entries(&schema, &commands, &table)
            .into_iter()
            .filter(|e| e.tier == Tier::Experimental.as_str())
            .map(|e| e.name)
            .collect()
    };
    let lab = [
        "lab run: own",
        "lab run: own[].id",
        "lab run: record",
        "lab run: record.id",
        "lab run: rows",
        "lab run: rows[].id",
    ];
    let graph = ["graph: record", "graph: rows", "graph: rows[].id"];
    assert_eq!(experimental(&[]), [""; 0]);
    assert_eq!(experimental(&["lab"]), lab);
    assert_eq!(experimental(&["graph"]), graph);
    let both = [&graph[..], &lab[..]].concat();
    assert_eq!(experimental(&["graph", "lab run"]), both);
    // Neither does one that becomes experimental later, until it does.
    let later = [Surface {
        kind: Kind::Command,
        name: "graph",
        tier: Tier::StableUntil(2),
        deprecated: None,
    }];
    for entry in report_entries(&schema, &commands, &later) {
        assert_eq!(entry.tier, Tier::Stable.as_str(), "{}", entry.name);
        assert_eq!(entry.experimental_in, None, "{}", entry.name);
    }
    // A stable command that is going away takes nothing from its report's standing.
    let going = [Surface {
        kind: Kind::Command,
        name: "lab",
        tier: Tier::Stable,
        deprecated: Some(tiers::Deprecation {
            leaves: "cli/v2.0.0",
            replacement: "graph",
        }),
    }];
    let found = report_entries(&schema, &commands, &going);
    assert!(found.iter().any(|e| e.name == "lab run: own"));
    for entry in found {
        assert_eq!(entry.tier, Tier::Stable.as_str(), "{}", entry.name);
        assert_eq!(entry.deprecated, None, "{}", entry.name);
    }
}

/// The contract's own shared names, which one row for all of a path's commands got wrong (#2789).
/// `table` marks what no release does yet, so this holds whatever is marked.
#[test]
fn a_name_the_contract_shares_is_each_commands_own() {
    let text = std::fs::read_to_string(crate_dir().join(REPORTS)).expect("the report contract");
    let schema: Value = serde_json::from_str(&text).expect("JSON");
    let fields = schema["properties"]
        .as_object()
        .expect("the report's fields");
    let commands: Names = fields
        .values()
        .filter_map(marked)
        .flatten()
        .map(|c| {
            let parent = c.split(' ').next().unwrap_or(c);
            (c.to_string(), vec![c.to_string(), parent.to_string()])
        })
        .collect();
    let table = [Surface {
        kind: Kind::Command,
        name: "cluster",
        tier: Tier::Experimental,
        deprecated: None,
    }];
    let found: BTreeMap<String, Entry> = report_entries(&schema, &commands, &table)
        .into_iter()
        .map(|e| (e.name.clone(), e))
        .collect();
    let tier = |name: &str| {
        found
            .get(name)
            .unwrap_or_else(|| panic!("no `{name}`"))
            .tier
    };

    // `record` is a string in two stable commands, and an object in seven experimental ones.
    for command in ["migrate", "phase start"] {
        assert_eq!(tier(&format!("{command}: record")), "stable");
    }
    let below: Vec<&String> = found.keys().filter(|n| n.contains(": record.")).collect();
    assert!(!below.is_empty());
    for name in below {
        assert!(name.starts_with("cluster "), "{name}");
        assert_eq!(tier(name), "experimental", "{name}");
    }
    let kinds = |command: &str| Vec::from_iter(&found[&format!("{command}: kind")].values);
    assert_eq!(kinds("query"), ["paths", "query", "series"]);
    assert_eq!(kinds("gather"), ["gather"]);
    assert_eq!(kinds("dispatch"), ["dispatch"]);
    for (path, commands) in [
        ("skipped[].reason", ["cohort", "propose"]),
        ("findings[].check", ["check-diff", "migrate"]),
        ("violations[].node", ["intersect run", "migrate"]),
        ("seats[].seat", ["dispatch", "intersect diff"]),
        ("norms[].norm", ["cohort", "intersect run"]),
    ] {
        for command in commands {
            tier(&format!("{command}: {path}"));
        }
    }
    // `status` prints how many nodes there are, and not one of them.
    assert_eq!(tier("status: nodes"), "stable");
    assert!(!found.contains_key("status: nodes[].node"));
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
    let (mut commands, mut flags) = (Names::new(), Names::new());
    walk_commands(&tree, &[String::new()], &mut commands, &mut flags);
    assert_eq!(
        Vec::from_iter(commands.keys()),
        ["old", "old inner", "outer", "outer inner"]
    );
    let deep: Vec<&str> = flags
        .keys()
        .filter_map(|f| f.strip_prefix("outer inner "))
        .collect();
    assert_eq!(deep, ["--deep", "--deeper", "-d"]);
}

/// Each column is the table's: an entry for a command reaches its alias and its flags, and one
/// for an alias stays on the alias.
#[test]
fn a_tier_and_a_deprecation_are_read_from_the_table() {
    let mut tree = clap::Command::new("x").subcommand(
        clap::Command::new("outer")
            .alias("old")
            .arg(clap::Arg::new("deep").long("deep").alias("deeper")),
    );
    tree.build();
    let columns = |table: &[Surface]| -> Vec<String> {
        let (mut commands, mut flags) = (Names::new(), Names::new());
        walk_commands(&tree, &[String::new()], &mut commands, &mut flags);
        flags.retain(|name, _| name.contains("deep"));
        let commands = entries(table, Kind::Command, commands);
        commands
            .into_iter()
            .chain(entries(table, Kind::Flag, flags))
            .map(|e| format!("{} {} {}", e.name, e.tier, e.deprecated.unwrap_or_default()))
            .collect()
    };
    let entry = |kind, name, tier, leaves: Option<&'static str>| Surface {
        kind,
        name,
        tier,
        deprecated: leaves.map(|leaves| tiers::Deprecation {
            leaves,
            replacement: "new",
        }),
    };
    assert_eq!(
        columns(&[entry(Kind::Command, "outer", Tier::Experimental, None)]),
        [
            "old experimental ",
            "outer experimental ",
            "old --deep experimental ",
            "old --deeper experimental ",
            "outer --deep experimental ",
            "outer --deeper experimental ",
        ]
    );
    let gone = Some("cli/v2.0.0");
    assert_eq!(
        columns(&[
            entry(Kind::Command, "old", Tier::Stable, gone),
            entry(Kind::Flag, "outer --deeper", Tier::Stable, gone),
        ]),
        [
            "old stable cli/v2.0.0",
            "outer stable ",
            "old --deep stable cli/v2.0.0",
            "old --deeper stable cli/v2.0.0",
            "outer --deep stable ",
            "outer --deeper stable cli/v2.0.0",
        ]
    );
    // The release a name becomes experimental in is a column of its own, and a line without one
    // is written as it was before there was such a column.
    let at = |tier| {
        let table = [entry(Kind::Command, "outer", tier, None)];
        let names = Names::from([("outer".to_string(), vec!["outer".to_string()])]);
        serde_json::to_string(&entries(&table, Kind::Command, names)).unwrap()
    };
    assert_eq!(
        at(Tier::StableUntil(2)),
        r#"[{"name":"outer","tier":"stable","experimental_in":"cli/v2.0.0"}]"#
    );
    assert_eq!(at(Tier::Stable), r#"[{"name":"outer","tier":"stable"}]"#);
}
