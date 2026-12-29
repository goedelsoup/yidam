//! A contract version says what kind of change it announces.
//!
//! `mcp_contract_digest.rs` holds that a changed `tools.json` takes a new number, and accepts
//! any number. So a removed tool could ship as a patch, and a client that reads the version to
//! decide whether to re-read the contract would be told that only prose moved (#2591).
//! `VERSIONING.md` has the table. This is the half of it a structure can answer.
//!
//! The comparison is with `tools.json` at the last `cli/v*` tag, because that is the contract
//! a client holds: the CLI carries it and nothing else releases it. The working tree is read
//! rather than HEAD, so an uncommitted edit is asked about too.
//!
//! | since the last release | below 1.0.0 | from 1.0.0 |
//! |---|---|---|
//! | a break | a higher minor | a higher major |
//! | something added | any version | a higher minor |
//!
//! ## What is read
//!
//! - `tools`: each name, its tier, its declared and required arguments, the declared and
//!   required keys of its `outputSchema` at every depth, and what each schema allows.
//! - `profiles`: each profile, and its tools the same way.
//! - `capabilities`: each key, and each key and type of a `shape`.
//! - `refusals`: each code.
//! - `transport`: as any other section, and each path's refusals. A code that is new on a path
//!   already there is a request that worked and may now fail, not only a new name. One that is
//!   new under `otherwise` is an addition, since every request there was refused already.
//! - `resources`: as any other section, and what its `prompt` requires and allows of a caller.
//! - any other section: all of it but its prose, by [`everything`]. A section added to
//!   `tools.json` is therefore read without a change here, and errs toward refusing.
//!
//! ## What is a break
//!
//! A name that is gone is one wherever it was: a tool, a tier, an argument, a result key, a
//! code, a capability. For the rest, an argument and a result have opposite rules (#2736). A
//! caller is broken by an argument that allows less, and a reader by a result that allows more.
//!
//! | what moved | on an argument | on a result |
//! |---|---|---|
//! | a `type` replaced by another | break | break |
//! | a `type` that lists more, or is dropped | addition | break |
//! | a `type` that lists fewer, or is new | break | addition |
//! | an `enum` value removed, or an `enum` new | break | addition |
//! | an `enum` value added, or the `enum` dropped | addition | break |
//! | a name added to `required` | break | addition |
//! | a name dropped from `required` | addition | break |
//! | `additionalProperties` stricter | break | not read |
//! | `additionalProperties` looser | addition | not read |
//!
//! - **A `type` is the set of types it lists.** So `string` to `["string", "null"]` lists more.
//!   `integer` to `number` is a replacement, and errs toward refusing.
//! - **A `const` is an `enum` of one value.**
//! - **Depth changes nothing.** The items of an array and the properties of an object are held
//!   to the rules of the argument or the result they are in. A line about the items themselves
//!   ends in `items`.
//! - **A result's `additionalProperties` is not read**, because `VERSIONING.md` has a reader
//!   ignore a key it does not know.
//! - **A capability is read at the handshake, so it is held to a result's rules.** A key added
//!   to `capabilities` or to a `shape` is an addition.
//!
//! ## What is not
//!
//! - **A refusal added for a call that used to work.** The code can be an old one and the schema
//!   the same, so nothing in the document moves but prose. Whoever makes the bump places it.
//! - **A meaning that moved in prose.** 0.15.0 renamed three codes that only `query`'s notes
//!   list, and no structure moved.
//! - **`minimum` and `maximum`.** Only results carry them, and no rule has been decided.
//!
//! Passing here is therefore not evidence that a change is additive. It is also silent on a
//! second break in one release: once the version has moved far enough, it is paid.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};
use yidam::git::Git;

use crate::common::{self, canonical_repo_root};
use crate::mcp_contract_digest::{contract, declared_version, semver, CONTRACT, FORMERLY};

/// One name in the contract, outermost part first: `["tool retrieve", "argument k"]`.
type Name = Vec<String>;

/// Top-level keys that hold no name the comparison reads.
const UNREAD: &[&str] = &["$schema", "contract", "description", "instructions"];

/// Keys whose value is prose wherever [`everything`] meets one.
const PROSE: &[&str] = &["description", "notes", "why"];

/// Schema keywords that would hide a name from [`arguments`] and [`result_keys`]. The contract
/// uses none, and one that arrives has to be taught here rather than skipped.
const UNTAUGHT: &[&str] = &[
    "$ref",
    "$defs",
    "allOf",
    "anyOf",
    "oneOf",
    "patternProperties",
    "prefixItems",
];

#[derive(Default)]
struct Surface {
    /// What a client can use. One gone is a break.
    offered: BTreeSet<Name>,
    /// What a caller must send. One new is a break, where what asks for it is not itself new.
    demanded: BTreeSet<Name>,
    /// What a path can refuse. One new is a break, where the path is not itself new.
    refused: BTreeSet<Name>,
    /// The result keys an answer always has. One that becomes optional is a break.
    promised: BTreeSet<Name>,
    /// What each schema allows, by the side it is on and its place. A place in one copy only is
    /// a name that came or went, and is reported as that.
    limits: BTreeMap<(Side, Name), Limits>,
}

/// Who sends the value a schema describes. A schema that allows less breaks the sender of an
/// argument, and one that allows more breaks the reader of a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Argument,
    Result,
}

impl Side {
    fn word(self) -> &'static str {
        match self {
            Self::Argument => "argument",
            Self::Result => "result",
        }
    }

    fn key(self, name: &str) -> String {
        match self {
            Self::Argument => format!("argument {name}"),
            Self::Result => format!("result key {name}"),
        }
    }
}

/// What one schema allows. `None` is an absent keyword, which allows anything.
#[derive(Default)]
struct Limits {
    types: Option<BTreeSet<String>>,
    /// Its `enum`, or its `const` as an `enum` of one.
    values: Option<BTreeSet<String>>,
    undeclared: Undeclared,
}

/// What `additionalProperties` does with a name the schema does not declare, strictest first.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Undeclared {
    Refused,
    HeldToASchema,
    #[default]
    Accepted,
}

impl Undeclared {
    fn word(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::HeldToASchema => "held to a schema",
            Self::Accepted => "accepted",
        }
    }
}

fn under(at: &[String], part: String) -> Name {
    let mut name = at.to_vec();
    name.push(part);
    name
}

/// The schemas one level inside `schema`: its named properties, and those of its items.
fn inside<'a>(schema: &'a Value, at: &Name) -> Vec<(&'a str, &'a Value)> {
    for keyword in UNTAUGHT {
        assert!(
            schema.get(keyword).is_none(),
            "{} uses `{keyword}`, which this comparison does not read. Teach it to, or a name \
             removed from there ships unannounced.",
            at.join(", ")
        );
    }
    let mut out: Vec<(&str, &Value)> = schema["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v))
        .collect();
    for wrapper in ["items", "additionalProperties"] {
        if schema[wrapper].is_object() {
            out.extend(inside(&schema[wrapper], at));
        }
    }
    out
}

/// The names `required` lists, on the schema or on what it wraps.
fn required(schema: &Value) -> Vec<&str> {
    let mut out: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| r.as_str().expect("`required` lists names"))
        .collect();
    for wrapper in ["items", "additionalProperties"] {
        if schema[wrapper].is_object() {
            out.extend(required(&schema[wrapper]));
        }
    }
    out
}

fn arguments(schema: &Value, at: &Name, into: &mut Surface) {
    for name in required(schema) {
        into.demanded.insert(under(at, format!("argument {name}")));
    }
    for (name, schema) in inside(schema, at) {
        let at = under(at, format!("argument {name}"));
        into.offered.insert(at.clone());
        arguments(schema, &at, into);
    }
}

fn result_keys(schema: &Value, at: &Name, into: &mut Surface) {
    for name in required(schema) {
        let at = under(at, format!("result key {name}"));
        into.offered.insert(at.clone());
        into.promised.insert(at);
    }
    for (name, schema) in inside(schema, at) {
        let at = under(at, format!("result key {name}"));
        into.offered.insert(at.clone());
        result_keys(schema, &at, into);
    }
}

/// What `schema` allows, and everything in it. `place` is the schema's own. `at` is what its
/// named properties go under, which skips `items` as [`inside`] does.
fn limits(schema: &Value, side: Side, place: Name, at: &Name, into: &mut Surface) {
    let word = |value: &Value| {
        let text = value.as_str().map(str::to_string);
        text.unwrap_or_else(|| value.to_string())
    };
    let listed = |keyword: &str| match &schema[keyword] {
        Value::Null => None,
        Value::Array(several) => Some(several.iter().map(word).collect::<BTreeSet<_>>()),
        one => Some(BTreeSet::from([word(one)])),
    };
    let types = listed("type");

    // An array that says nothing of its items allows any, so its items are a place too.
    let is_array = types.as_ref().is_some_and(|t| t.contains("array"));
    if is_array || schema["items"].is_object() {
        let place = under(&place, "items".to_string());
        limits(&schema["items"], side, place, at, into);
    }
    let others = &schema["additionalProperties"];
    if others.is_object() {
        let place = under(&place, "any other key".to_string());
        limits(others, side, place, at, into);
    }
    for (name, schema) in schema["properties"].as_object().into_iter().flatten() {
        let at = under(at, side.key(name));
        limits(schema, side, at.clone(), &at, into);
    }
    // A name `required` lists and `properties` does not has a place, and no limit.
    for name in schema["required"].as_array().into_iter().flatten() {
        let name = name.as_str().expect("`required` lists names");
        let at = under(at, side.key(name));
        into.limits.entry((side, at)).or_default();
    }

    let own = Limits {
        types,
        values: listed("enum").or_else(|| listed("const")),
        undeclared: match others {
            Value::Bool(false) => Undeclared::Refused,
            Value::Object(_) => Undeclared::HeldToASchema,
            _ => Undeclared::Accepted,
        },
    };
    into.limits.insert((side, place), own);
}

/// The keys of a capability's `shape`, whose values are types written `string|null`. A client
/// reads them at the handshake, so they are held to the rules of a result.
fn shape(keys: &Value, at: &Name, into: &mut Surface) {
    for (key, value) in keys.as_object().expect("a `shape` is keyed by name") {
        let at = under(at, format!("key {key}"));
        if value.is_object() {
            shape(value, &at, into);
        } else {
            let types = value.as_str().unwrap_or_else(|| {
                panic!("{} is neither a type nor a shape: {value}", at.join(", "))
            });
            let own = Limits {
                types: Some(types.split('|').map(str::to_string).collect()),
                ..Limits::default()
            };
            into.limits.insert((Side::Result, at.clone()), own);
        }
        into.offered.insert(at);
    }
}

fn tool(name: &str, tool: &Value, at: &[String], into: &mut Surface) {
    let at = under(at, format!("tool {name}"));
    if let Some(tier) = tool["tier"].as_str() {
        into.offered.insert(under(&at, format!("tier {tier}")));
    }
    arguments(&tool["inputSchema"], &at, into);
    result_keys(&tool["outputSchema"], &at, into);
    limits(&tool["inputSchema"], Side::Argument, at.clone(), &at, into);
    limits(&tool["outputSchema"], Side::Result, at.clone(), &at, into);
    into.offered.insert(at);
}

/// Every key and every value under `value` but its prose: the reader for a section nobody has
/// taught this file. An entry of a list is known by its `name`, so that adding a field to one
/// is an addition and not a different entry.
fn everything(value: &Value, at: &Name, into: &mut Surface) {
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter().filter(|(k, _)| !PROSE.contains(&k.as_str())) {
                let at = under(at, key.clone());
                everything(value, &at, into);
                into.offered.insert(at);
            }
        }
        Value::Array(items) => {
            for item in items {
                if !(item.is_object() || item.is_array()) {
                    everything(item, at, into);
                    continue;
                }
                let name = item["name"].as_str().unwrap_or_else(|| {
                    panic!(
                        "{} lists an entry with no `name`, so a changed entry cannot be told \
                         from a removed one. Name it, or key the section by it.",
                        at.join(", ")
                    )
                });
                let at = under(at, name.to_string());
                everything(item, &at, into);
                into.offered.insert(at);
            }
        }
        Value::String(text) => {
            into.offered.insert(under(at, format!("`{text}`")));
        }
        scalar => {
            into.offered.insert(under(at, format!("`{scalar}`")));
        }
    }
}

fn surface(doc: &Value) -> Surface {
    let mut out = Surface::default();
    for (key, section) in doc.as_object().expect("the contract is a JSON object") {
        match key.as_str() {
            unread if UNREAD.contains(&unread) => {}
            "tools" => {
                for t in section.as_array().expect("`tools` is a list") {
                    let name = t["name"].as_str().expect("a tool has a name");
                    tool(name, t, &[], &mut out);
                }
            }
            "profiles" => {
                for (name, profile) in section.as_object().expect("`profiles` is keyed by name") {
                    let at = vec![format!("profile {name}")];
                    let tools = profile["tools"].as_object();
                    for (name, t) in tools.expect("a profile keys its tools by name") {
                        tool(name, t, &at, &mut out);
                    }
                    out.offered.insert(at);
                }
            }
            "capabilities" => {
                let entries = section.as_object();
                for (name, entry) in entries.expect("`capabilities` is keyed by name") {
                    let at = vec![format!("capability {name}")];
                    // One that is a string is a flag, and the string is prose about it.
                    for (key, value) in entry.as_object().into_iter().flatten() {
                        match key.as_str() {
                            prose if PROSE.contains(&prose) => {}
                            "shape" => shape(value, &at, &mut out),
                            _ => {
                                let at = under(&at, key.clone());
                                everything(value, &at, &mut out);
                                out.offered.insert(at);
                            }
                        }
                    }
                    out.offered.insert(at);
                }
            }
            "refusals" => {
                for code in section.as_object().expect("`refusals` is keyed by code") {
                    out.offered.insert(vec![format!("refusal code {}", code.0)]);
                }
            }
            _ => {
                let at = vec![key.clone()];
                everything(section, &at, &mut out);
                let paths = under(&at, "paths".to_string());
                for (path, entry) in section["paths"].as_object().into_iter().flatten() {
                    let path = under(&paths, path.clone());
                    for code in entry["refusals"].as_array().into_iter().flatten() {
                        let code = code.as_str().expect("a path lists refusals by code");
                        out.refused.insert(under(&path, format!("`{code}`")));
                    }
                }
                // What a prompt's caller must send, where the section describes a prompt.
                let prompt = under(&at, "prompt".to_string());
                let schema = &section["prompt"]["arguments"];
                arguments(schema, &prompt, &mut out);
                limits(schema, Side::Argument, prompt.clone(), &prompt, &mut out);
                out.offered.insert(at);
            }
        }
    }
    out
}

/// The names in `these` and not in `those`, without what is inside one already listed.
fn only_in(these: &BTreeSet<Name>, those: &BTreeSet<Name>) -> Vec<Name> {
    let missing = |name: &[String]| these.contains(name) && !those.contains(name);
    these
        .iter()
        .filter(|name| missing(name) && !(1..name.len()).any(|n| missing(&name[..n])))
        .cloned()
        .collect()
}

#[derive(Debug, Default)]
struct Change {
    breaks: Vec<String>,
    adds: Vec<String>,
}

impl Change {
    fn record(&mut self, breaks: bool, line: String) {
        if breaks {
            self.breaks.push(line);
        } else {
            self.adds.push(line);
        }
    }

    /// One schema, before and after.
    fn limits(&mut self, side: Side, place: &Name, was: &Limits, is: &Limits) {
        let (word, place) = (side.word(), place.join(", "));
        // Allowing less breaks who sends an argument. Allowing more breaks who reads a result.
        let hurts = |less: bool, more: bool| match side {
            Side::Argument => less,
            Side::Result => more,
        };
        let became = |was: &Option<BTreeSet<String>>, is: &Option<BTreeSet<String>>| {
            let say = |set: &Option<BTreeSet<String>>| match set {
                None => "anything".to_string(),
                Some(set) => {
                    let quoted: Vec<String> = set.iter().map(|v| format!("`{v}`")).collect();
                    quoted.join(" or ")
                }
            };
            format!("{} became {}", say(was), say(is))
        };

        let less = allows_less(&was.types, &is.types);
        let more = allows_less(&is.types, &was.types);
        if less || more {
            let became = became(&was.types, &is.types);
            self.record(
                hurts(less, more),
                format!("{word} type changed: {place}, {became}"),
            );
        }

        if let (Some(before), Some(after)) = (&was.values, &is.values) {
            for value in before.difference(after) {
                self.record(
                    hurts(true, false),
                    format!("{word} enum value removed: {place}, `{value}`"),
                );
            }
            for value in after.difference(before) {
                self.record(
                    hurts(false, true),
                    format!("{word} enum value added: {place}, `{value}`"),
                );
            }
        } else if was.values != is.values {
            let became = became(&was.values, &is.values);
            self.record(
                hurts(is.values.is_some(), is.values.is_none()),
                format!("{word} enum changed: {place}, {became}"),
            );
        }

        // A result's reader ignores a key it does not know, so only an argument is asked.
        if side == Side::Argument && was.undeclared != is.undeclared {
            let (before, after) = (was.undeclared.word(), is.undeclared.word());
            self.record(
                is.undeclared < was.undeclared,
                format!("undeclared arguments: {place}, {before} became {after}"),
            );
        }
    }
}

/// Whether `is` leaves out something `was` allows.
fn allows_less(was: &Option<BTreeSet<String>>, is: &Option<BTreeSet<String>>) -> bool {
    match (was, is) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(was), Some(is)) => !was.is_subset(is),
    }
}

fn change(released: &Value, now: &Value) -> Change {
    let (was, is) = (surface(released), surface(now));
    let mut out = Change::default();
    for name in only_in(&was.offered, &is.offered) {
        out.breaks.push(format!("gone: {}", name.join(", ")));
    }
    for name in is.demanded.difference(&was.demanded) {
        // A new tool may require what it likes. Nobody calls it yet.
        if was.offered.contains(&name[..name.len() - 1]) {
            out.breaks
                .push(format!("newly required: {}", name.join(", ")));
        }
    }
    for name in is.refused.difference(&was.refused) {
        if was.offered.contains(&name[..name.len() - 1]) {
            out.breaks
                .push(format!("newly refused: {}", name.join(", ")));
        }
    }
    for name in was.promised.difference(&is.promised) {
        if is.offered.contains(name) {
            out.breaks
                .push(format!("no longer always sent: {}", name.join(", ")));
        }
    }
    for ((side, place), limits) in &was.limits {
        if let Some(now) = is.limits.get(&(*side, place.clone())) {
            out.limits(*side, place, limits, now);
        }
    }
    for name in is.promised.difference(&was.promised) {
        if was.offered.contains(name) {
            out.adds
                .push(format!("now always sent: {}", name.join(", ")));
        }
    }
    for name in only_in(&is.offered, &was.offered) {
        out.adds.push(format!("new: {}", name.join(", ")));
    }
    for name in was.demanded.difference(&is.demanded) {
        if is.offered.contains(name) {
            out.adds
                .push(format!("no longer required: {}", name.join(", ")));
        }
    }
    out
}

/// What the version owes the change, or nothing if it has paid it.
fn refusal(change: &Change, released: &str, now: &str) -> Option<String> {
    let (was, is) = (semver(released), semver(now));
    let (names, owed, paid) = if !change.breaks.is_empty() {
        if was.0 == 0 {
            (&change.breaks, "minor", (is.0, is.1) > (was.0, was.1))
        } else {
            (&change.breaks, "major", is.0 > was.0)
        }
    } else if !change.adds.is_empty() && was.0 > 0 {
        (&change.adds, "minor", (is.0, is.1) > (was.0, was.1))
    } else {
        return None;
    };
    (!paid).then(|| {
        format!(
            "contract {now} needs a higher {owed} than the released {released}:\n  {}",
            names.join("\n  ")
        )
    })
}

#[derive(Debug, PartialEq)]
enum Outcome {
    /// No release is reachable, so nothing was compared.
    NothingToCompare,
    Held,
    Refused(String),
}

fn against_the_last_release(root: &Path, now: &Value) -> Outcome {
    let Some(tag) = Git::new(root)
        .args(["describe", "--tags", "--abbrev=0", "--match", "cli/v*"])
        .try_run()
    else {
        return Outcome::NothingToCompare;
    };
    let released = Git::new(root)
        .arg("show")
        .rev(format!("{tag}:{CONTRACT}"))
        .run()
        .unwrap_or_else(|e| panic!("{tag} has no readable {CONTRACT}, so it moved: {e}"));
    let released: Value = serde_json::from_str(&released).expect("the released contract is JSON");
    match refusal(
        &change(&released, now),
        &declared_version(&released),
        &declared_version(now),
    ) {
        None => Outcome::Held,
        Some(why) => Outcome::Refused(format!("since {tag}, {why}")),
    }
}

/// Skipped where no release is reachable: a shallow clone, or a fork without the tags. Every CI
/// job that runs this checks out with `fetch-depth: 0`, so there a skip is a failure.
#[test]
fn the_contract_version_says_what_changed_since_the_last_release() {
    match against_the_last_release(&canonical_repo_root(), &contract()) {
        Outcome::Held => {}
        Outcome::NothingToCompare => ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: the MCP contract is compared with the \
             last `cli/v*` release, and no such tag is reachable here",
        ),
        Outcome::Refused(why) => panic!(
            "{why}\n\n`VERSIONING.md` has the table, and `yidam/sdks/parity/mcp/README.md` the \
             five places a bump edits."
        ),
    }
}

// ── constructed pairs ─────────────────────────────────────────────────────────

/// A small contract with one of everything the comparison reads.
fn sample() -> Value {
    json!({
        "contract": "0.0.0",
        "description": "prose",
        "capabilities": {
            "graph": "prose",
            "corpus": {
                "description": "prose",
                "shape": { "nodes": "integer", "commit": "string|null" }
            }
        },
        "tools": [
            {
                "name": "find",
                "tier": "core",
                "description": "prose",
                "inputSchema": {
                    "properties": {
                        "query": { "type": "string" },
                        "k": { "type": "integer" },
                        "text": { "type": "string", "enum": ["snippet", "passage"] },
                        "among": {
                            "type": ["array", "null"],
                            "items": {
                                "type": "object",
                                "properties": { "id": { "type": "string" }, "at": {} },
                                "required": ["id"]
                            }
                        }
                    },
                    "required": ["query"]
                },
                "outputSchema": {
                    "required": ["results", "total"],
                    "properties": {
                        "results": {
                            "type": "array",
                            "items": {
                                "required": ["id"],
                                "properties": {
                                    "id": { "type": "string" },
                                    "date": { "type": ["string", "null"] },
                                    "tags": { "type": "array", "items": { "type": "string" } }
                                }
                            }
                        },
                        "scope": { "enum": ["local", "across"] },
                        "per": { "const": "corpus" }
                    }
                }
            },
            {
                "name": "walk",
                "tier": "graph",
                "inputSchema": { "additionalProperties": false, "properties": { "id": {} } }
            }
        ],
        "profiles": {
            "vendor": {
                "why": "prose",
                "tools": { "fetch": { "inputSchema": { "properties": { "id": {} } } } }
            }
        },
        "refusals": { "unknown-tool": "prose", "unknown-node": "prose" },
        // The shape a section nobody has taught this file may take.
        "transport": {
            "description": "prose",
            "paths": { "/healthz": { "methods": ["GET"], "statuses": { "200": { "why": "prose" } }, "refusals": ["loading"] } },
            "otherwise": { "refusals": ["unknown-endpoint"] },
            "templates": [{ "name": "node", "uri": "yidam://corpus/{class}/{name}" }]
        },
        "resources": {
            "prompt": { "arguments": { "properties": { "topic": {} }, "required": [] } }
        }
    })
}

/// `sample()` before and after one edit, as the change between them.
fn edited(edit: impl Fn(&mut Value)) -> Change {
    let mut after = sample();
    edit(&mut after);
    assert_ne!(after, sample(), "the edit changed nothing");
    change(&sample(), &after)
}

type Edit = (&'static str, fn(&mut Value));

/// The properties of `find`'s arguments, and of its answer.
fn takes(d: &mut Value) -> &mut Value {
    &mut d["tools"][0]["inputSchema"]["properties"]
}

fn answers(d: &mut Value) -> &mut Value {
    &mut d["tools"][0]["outputSchema"]["properties"]
}

/// The properties of one entry in `find`'s `results`.
fn entry(d: &mut Value) -> &mut Value {
    &mut answers(d)["results"]["items"]["properties"]
}

fn remove(from: &mut Value, key: &str) {
    let gone = from.as_object_mut().expect("an object").remove(key);
    assert!(gone.is_some(), "no `{key}` to remove");
}

/// Each edit breaks a client, and the text is the one line it is reported as.
const BREAKS: &[Edit] = &[
    ("gone: tool walk", |d| {
        d["tools"].as_array_mut().unwrap().pop();
    }),
    ("gone: tool find, argument k", |d| {
        remove(&mut d["tools"][0]["inputSchema"]["properties"], "k")
    }),
    ("newly required: tool find, argument k", |d| {
        d["tools"][0]["inputSchema"]["required"] = json!(["query", "k"])
    }),
    ("newly required: tool find, argument depth", |d| {
        d["tools"][0]["inputSchema"]["properties"]["depth"] = json!({});
        d["tools"][0]["inputSchema"]["required"] = json!(["query", "depth"]);
    }),
    ("gone: tool find, result key total", |d| {
        d["tools"][0]["outputSchema"]["required"] = json!(["results"])
    }),
    (
        "no longer always sent: tool find, result key results, result key id",
        |d| answers(d)["results"]["items"]["required"] = json!([]),
    ),
    // Declared and never required, so only `properties` names it.
    ("gone: tool find, result key scope", |d| {
        remove(answers(d), "scope")
    }),
    (
        "argument type changed: tool find, argument k, `integer` became `string`",
        |d| takes(d)["k"]["type"] = json!("string"),
    ),
    (
        "argument type changed: tool find, argument among, `array` or `null` became `array`",
        |d| takes(d)["among"]["type"] = json!("array"),
    ),
    (
        "argument type changed: tool find, argument among, items, `object` became `string`",
        |d| takes(d)["among"]["items"]["type"] = json!("string"),
    ),
    (
        "argument type changed: tool find, argument among, argument at, anything became `string`",
        |d| takes(d)["among"]["items"]["properties"]["at"]["type"] = json!("string"),
    ),
    (
        "newly required: tool find, argument among, argument at",
        |d| takes(d)["among"]["items"]["required"] = json!(["id", "at"]),
    ),
    (
        "argument enum value removed: tool find, argument text, `passage`",
        |d| takes(d)["text"]["enum"] = json!(["snippet"]),
    ),
    (
        "argument enum changed: tool find, argument query, anything became `a` or `b`",
        |d| takes(d)["query"]["enum"] = json!(["a", "b"]),
    ),
    (
        "undeclared arguments: tool find, accepted became refused",
        |d| d["tools"][0]["inputSchema"]["additionalProperties"] = json!(false),
    ),
    (
        "undeclared arguments: tool find, accepted became held to a schema",
        |d| d["tools"][0]["inputSchema"]["additionalProperties"] = json!({ "type": "string" }),
    ),
    (
        "undeclared arguments: tool find, argument among, items, accepted became refused",
        |d| takes(d)["among"]["items"]["additionalProperties"] = json!(false),
    ),
    (
        "undeclared arguments: resources, prompt, accepted became refused",
        |d| d["resources"]["prompt"]["arguments"]["additionalProperties"] = json!(false),
    ),
    (
        "result type changed: tool find, result key results, result key id, \
         `string` became `integer`",
        |d| entry(d)["id"]["type"] = json!("integer"),
    ),
    (
        "result type changed: tool find, result key results, result key id, \
         `string` became `null` or `string`",
        |d| entry(d)["id"]["type"] = json!(["string", "null"]),
    ),
    (
        "result type changed: tool find, result key results, result key id, \
         `string` became anything",
        |d| remove(&mut entry(d)["id"], "type"),
    ),
    (
        "result type changed: tool find, result key results, result key tags, items, \
         `string` became `object`",
        |d| entry(d)["tags"]["items"]["type"] = json!("object"),
    ),
    (
        "result enum value added: tool find, result key scope, `both`",
        |d| answers(d)["scope"]["enum"] = json!(["local", "across", "both"]),
    ),
    (
        "result enum value added: tool find, result key per, `class`",
        |d| answers(d)["per"] = json!({ "enum": ["corpus", "class"] }),
    ),
    (
        "result enum changed: tool find, result key scope, `across` or `local` became anything",
        |d| remove(&mut answers(d)["scope"], "enum"),
    ),
    ("gone: capability graph", |d| {
        remove(&mut d["capabilities"], "graph")
    }),
    ("gone: capability corpus, key nodes", |d| {
        remove(&mut d["capabilities"]["corpus"]["shape"], "nodes")
    }),
    (
        "result type changed: capability corpus, key nodes, `integer` became `integer` or `null`",
        |d| d["capabilities"]["corpus"]["shape"]["nodes"] = json!("integer|null"),
    ),
    ("gone: refusal code unknown-node", |d| {
        remove(&mut d["refusals"], "unknown-node")
    }),
    ("gone: tool walk, tier graph", |d| {
        d["tools"][1]["tier"] = json!("act")
    }),
    ("gone: profile vendor", |d| {
        remove(&mut d["profiles"], "vendor")
    }),
    ("gone: profile vendor, tool fetch", |d| {
        remove(&mut d["profiles"]["vendor"]["tools"], "fetch")
    }),
    // The probes go behind the token, and every probe that carried none now fails.
    (
        "newly refused: transport, paths, /healthz, `unauthorized`",
        |d| d["transport"]["paths"]["/healthz"]["refusals"] = json!(["loading", "unauthorized"]),
    ),
    ("newly required: resources, prompt, argument topic", |d| {
        d["resources"]["prompt"]["arguments"]["required"] = json!(["topic"])
    }),
    ("gone: transport", |d| remove(d, "transport")),
    ("gone: transport, paths, /healthz", |d| {
        remove(&mut d["transport"]["paths"], "/healthz")
    }),
    ("gone: transport, paths, /healthz, methods, `GET`", |d| {
        d["transport"]["paths"]["/healthz"]["methods"] = json!(["POST"])
    }),
    ("gone: transport, paths, /healthz, statuses, 200", |d| {
        remove(&mut d["transport"]["paths"]["/healthz"]["statuses"], "200")
    }),
    (
        "gone: transport, templates, node, uri, `yidam://corpus/{class}/{name}`",
        |d| d["transport"]["templates"][0]["uri"] = json!("yidam://node/{name}"),
    ),
];

/// Each edit adds to the contract and breaks nobody.
const ADDS: &[Edit] = &[
    ("new: tool pack", |d| {
        let tools = d["tools"].as_array_mut().unwrap();
        tools.push(json!({
            "name": "pack", "tier": "core",
            "inputSchema": { "properties": { "query": {} }, "required": ["query"] }
        }));
    }),
    ("new: tool find, argument class", |d| {
        d["tools"][0]["inputSchema"]["properties"]["class"] = json!({})
    }),
    ("no longer required: tool find, argument query", |d| {
        d["tools"][0]["inputSchema"]["required"] = json!([])
    }),
    ("new: tool find, result key cost", |d| {
        d["tools"][0]["outputSchema"]["required"] = json!(["results", "total", "cost"])
    }),
    ("new: tool find, result key cost", |d| {
        answers(d)["cost"] = json!({ "type": "integer" })
    }),
    ("now always sent: tool find, result key scope", |d| {
        d["tools"][0]["outputSchema"]["required"] = json!(["results", "total", "scope"])
    }),
    (
        "argument type changed: tool find, argument k, `integer` became `integer` or `null`",
        |d| takes(d)["k"]["type"] = json!(["integer", "null"]),
    ),
    (
        "argument type changed: tool find, argument k, `integer` became anything",
        |d| remove(&mut takes(d)["k"], "type"),
    ),
    (
        "argument enum value added: tool find, argument text, `whole`",
        |d| takes(d)["text"]["enum"] = json!(["snippet", "passage", "whole"]),
    ),
    (
        "argument enum changed: tool find, argument text, `passage` or `snippet` became anything",
        |d| remove(&mut takes(d)["text"], "enum"),
    ),
    (
        "undeclared arguments: tool walk, refused became accepted",
        |d| remove(&mut d["tools"][1]["inputSchema"], "additionalProperties"),
    ),
    (
        "result type changed: tool find, result key results, result key date, \
         `null` or `string` became `string`",
        |d| entry(d)["date"]["type"] = json!("string"),
    ),
    (
        "result type changed: tool find, result key total, anything became `integer`",
        |d| answers(d)["total"] = json!({ "type": "integer" }),
    ),
    (
        "result enum value removed: tool find, result key scope, `across`",
        |d| answers(d)["scope"]["enum"] = json!(["local"]),
    ),
    ("new: capability sources", |d| {
        d["capabilities"]["sources"] = json!("prose")
    }),
    ("new: capability corpus, key stale", |d| {
        d["capabilities"]["corpus"]["shape"]["stale"] = json!("boolean|null")
    }),
    ("new: refusal code internal-error", |d| {
        d["refusals"]["internal-error"] = json!("prose")
    }),
    ("new: resources, methods", |d| {
        d["resources"]["methods"] = json!(["resources/list"])
    }),
    ("new: licences", |d| {
        d["licences"] = json!({ "methods": ["x"] })
    }),
    ("new: transport, paths, /readyz", |d| {
        d["transport"]["paths"]["/readyz"] =
            json!({ "methods": ["GET"], "refusals": ["loading", "unauthorized"] })
    }),
    ("new: transport, otherwise, refusals, `unauthorized`", |d| {
        d["transport"]["otherwise"]["refusals"] = json!(["unknown-endpoint", "unauthorized"])
    }),
    ("new: transport, templates, node, mime", |d| {
        d["transport"]["templates"][0]["mime"] = json!("text/yaml")
    }),
];

#[test]
fn a_break_needs_the_breaking_position() {
    for (named, edit) in BREAKS {
        let change = edited(edit);
        assert_eq!(change.breaks, [*named]);
        for (released, now, enough) in [
            ("0.64.0", "0.64.0", false),
            ("0.64.0", "0.64.1", false),
            ("0.64.0", "0.65.0", true),
            ("0.64.0", "0.65.1", true),
            ("0.64.0", "1.0.0", true),
            ("0.9.0", "0.10.0", true),
            ("1.2.0", "1.2.1", false),
            ("1.2.0", "1.3.0", false),
            ("1.2.0", "2.0.0", true),
        ] {
            let refused = refusal(&change, released, now);
            assert_eq!(
                refused.is_none(),
                enough,
                "`{named}`, {released} to {now}: {refused:?}"
            );
            if let Some(why) = refused {
                assert!(why.contains(named), "{why}");
            }
        }
    }
}

#[test]
fn an_addition_needs_a_minor_from_1_0_0() {
    for (named, edit) in ADDS {
        let change = edited(edit);
        assert!(change.breaks.is_empty(), "`{named}`: {:?}", change.breaks);
        assert_eq!(change.adds, [*named]);
        for (released, now, enough) in [
            ("0.64.0", "0.64.1", true),
            ("1.2.0", "1.2.1", false),
            ("1.2.0", "1.3.0", true),
            ("1.2.0", "2.0.0", true),
        ] {
            let refused = refusal(&change, released, now);
            assert_eq!(
                refused.is_none(),
                enough,
                "`{named}`, {released} to {now}: {refused:?}"
            );
        }
    }
}

#[test]
fn prose_needs_no_more_than_the_ledger_asks() {
    let change = edited(|d| {
        d["description"] = json!("reworded");
        d["tools"][0]["description"] = json!("reworded");
        d["refusals"]["unknown-tool"] = json!("reworded");
        d["capabilities"]["graph"] = json!("reworded");
        d["capabilities"]["corpus"]["description"] = json!("reworded");
        d["transport"]["description"] = json!("reworded");
        d["transport"]["paths"]["/healthz"]["statuses"]["200"]["why"] = json!("reworded");
    });
    assert!(
        change.breaks.is_empty() && change.adds.is_empty(),
        "{change:?}"
    );
    assert_eq!(refusal(&change, "1.2.0", "1.2.1"), None);
}

#[test]
#[should_panic(expected = "no `name`")]
fn an_unnamed_entry_in_an_untaught_section_is_not_guessed_at() {
    surface(&json!({ "resources": { "templates": [{ "uri": "yidam://x" }] } }));
}

#[test]
#[should_panic(expected = "uses `oneOf`")]
fn a_schema_keyword_nobody_taught_is_not_skipped() {
    let mut doc = sample();
    doc["tools"][0]["outputSchema"]["oneOf"] = json!([]);
    surface(&doc);
}

/// The readers find the real document's names, one of each kind. A reader looking in the wrong
/// place finds nothing in either copy, and two empty sets agree.
#[test]
fn the_shipped_contract_is_read_rather_than_missed() {
    let doc = contract();
    let read = surface(&doc);
    let has = |set: &BTreeSet<Name>, parts: &[&str]| {
        let name: Name = parts.iter().map(|p| p.to_string()).collect();
        assert!(set.contains(&name), "{parts:?} was not read");
    };
    has(&read.offered, &["tool retrieve", "tier core"]);
    has(&read.offered, &["tool retrieve", "argument k"]);
    has(&read.demanded, &["tool retrieve", "argument query"]);
    has(
        &read.offered,
        &["tool retrieve", "result key results", "result key id"],
    );
    has(&read.offered, &["profile openai", "tool search"]);
    has(&read.offered, &["refusal code invalid-argument"]);
    has(
        &read.refused,
        &["transport", "paths", "/mcp", "`unauthorized`"],
    );
    has(
        &read.offered,
        &["transport", "paths", "/readyz", "methods", "`GET`"],
    );
    has(
        &read.offered,
        &["transport", "refusals", "body-too-large", "status", "`413`"],
    );
    has(
        &read.offered,
        &["resources", "templates", "yidam://skills/{name}"],
    );
    has(
        &read.offered,
        &["resources", "prompt", "fields", "description"],
    );

    has(&read.offered, &["capability corpus", "key stale"]);
    has(&read.promised, &["tool retrieve", "result key results"]);

    let allowed = |side: Side, parts: &[&str]| {
        let name: Name = parts.iter().map(|p| p.to_string()).collect();
        let found = read.limits.get(&(side, name));
        found.unwrap_or_else(|| panic!("{parts:?} has no limits"))
    };
    let set = |words: &[&str]| Some(words.iter().map(|w| w.to_string()).collect());
    let text = allowed(Side::Argument, &["tool retrieve", "argument text"]);
    assert_eq!(text.values, set(&["snippet", "passage"]));
    assert_eq!(text.types, set(&["string"]));
    let every_tool = allowed(Side::Argument, &["tool retrieve"]);
    assert!(every_tool.undeclared == Undeclared::Refused);
    let ids = ["tool retrieve", "result key results", "items"];
    assert_eq!(allowed(Side::Result, &ids).types, set(&["object"]));
    let stale = allowed(Side::Result, &["capability corpus", "key stale"]);
    assert_eq!(stale.types, set(&["boolean", "null"]));

    let tools = read
        .offered
        .iter()
        .filter(|n| n.len() == 1 && n[0].starts_with("tool "));
    assert_eq!(tools.count(), doc["tools"].as_array().unwrap().len());
}

/// What the rules say of the contract's own history: every pair of consecutive releases to
/// `cli/v0.37.0`. One pair holds a break, and it is the closing of every tool's arguments at
/// contract 0.41.0.
///
/// The parity README names 0.15.0 and 0.39.0 beside 0.41.0. The first moved codes that only
/// `query`'s notes list. The second gave every tool an `outputSchema` and took nothing away. The
/// releases that carried them therefore show additions or nothing.
#[test]
fn one_past_release_broke_a_client_in_a_way_the_document_shows() {
    let root = canonical_repo_root();
    let tags = Git::new(&root)
        .args(["tag", "--list", "cli/v*", "--sort=v:refname"])
        .run()
        .expect("git lists tags");
    let through = tags.lines().position(|tag| tag == "cli/v0.37.0");
    let first = tags.lines().position(|tag| tag == "cli/v0.2.0");
    let (Some(first), Some(through)) = (first, through) else {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags --unshallow` first: the MCP contract's rules are replayed over \
             the `cli/v*` releases, and they are not all reachable here",
        );
        return;
    };
    let tags: Vec<&str> = tags.lines().skip(first).take(through - first + 1).collect();
    assert_eq!(tags.len(), 38, "{tags:?}");
    let released: Vec<Value> = tags.iter().map(|tag| contract_at(&root, tag)).collect();

    let mut breaking = Vec::new();
    for (tags, pair) in tags.windows(2).zip(released.windows(2)) {
        let change = change(&pair[0], &pair[1]);
        let (was, is) = (declared_version(&pair[0]), declared_version(&pair[1]));
        assert_eq!(refusal(&change, &was, &is), None, "{tags:?}");
        if !change.breaks.is_empty() {
            breaking.push((tags[1], change.breaks));
        }
    }
    let [("cli/v0.28.0", breaks)] = &breaking[..] else {
        panic!("{breaking:#?}");
    };
    assert_eq!(breaks.len(), 18, "{breaks:#?}");
    for line in breaks {
        assert!(line.starts_with("undeclared arguments: tool "), "{line}");
        assert!(line.ends_with(", accepted became refused"), "{line}");
    }
}

/// `tools.json` as a release carried it, from wherever it lived then.
fn contract_at(root: &Path, tag: &str) -> Value {
    let text = std::iter::once(&CONTRACT)
        .chain(FORMERLY)
        .find_map(|path| {
            Git::new(root)
                .arg("show")
                .rev(format!("{tag}:{path}"))
                .try_run()
        })
        .unwrap_or_else(|| panic!("{tag} has no {CONTRACT}, where it is or where it was"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{tag}'s contract is not JSON: {e}"))
}

// ── finding the release ───────────────────────────────────────────────────────

fn commit_contract(dir: &Path, doc: &Value) {
    let path = dir.join(CONTRACT);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
    common::git::git(dir, &["add", "-A"]);
    common::git::git(dir, &["commit", "-qm", "genesis: a contract"]);
}

/// A tagless repository and a shallow clone answer that nothing was compared, for a contract
/// that the tagged one refuses. The answer is a value of its own, never `Held`.
#[test]
fn without_a_release_nothing_is_compared_and_it_says_so() {
    let versioned = |version: &str| {
        let mut doc = sample();
        doc["contract"] = json!(version);
        doc
    };
    let mut broken = versioned("0.64.1");
    remove(&mut broken["refusals"], "unknown-node");

    let tmp = tempfile::tempdir().unwrap();
    let origin = tmp.path().join("origin");
    std::fs::create_dir(&origin).unwrap();
    common::git::init(&origin, "gate@example.invalid", "gate");
    commit_contract(&origin, &versioned("0.64.0"));
    assert_eq!(
        against_the_last_release(&origin, &broken),
        Outcome::NothingToCompare
    );

    // Another layer's tag is not a release of the CLI.
    common::git::git(&origin, &["tag", "editor/v9.0.0"]);
    assert_eq!(
        against_the_last_release(&origin, &broken),
        Outcome::NothingToCompare
    );

    common::git::git(&origin, &["tag", "cli/v0.1.0"]);
    commit_contract(&origin, &broken);
    let Outcome::Refused(why) = against_the_last_release(&origin, &broken) else {
        panic!("a removed refusal code under a patch was not refused");
    };
    assert!(why.contains("since cli/v0.1.0"), "{why}");
    assert_eq!(
        against_the_last_release(&origin, &versioned("0.64.0")),
        Outcome::Held
    );

    let url = format!("file://{}", origin.display());
    common::git::git(
        tmp.path(),
        &["clone", "-q", "--depth", "1", &url, "shallow"],
    );
    assert_eq!(
        against_the_last_release(&tmp.path().join("shallow"), &broken),
        Outcome::NothingToCompare
    );
}
