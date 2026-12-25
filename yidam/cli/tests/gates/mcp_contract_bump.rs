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
//! | something gone, or newly required of a caller, or newly refused on a path | a higher minor | a higher major |
//! | something added | any version | a higher minor |
//!
//! ## What is read
//!
//! - `tools`: each name, its tier, its declared and required arguments, and the `required` keys
//!   of its `outputSchema` at every depth.
//! - `profiles`: each profile, and its tools the same way.
//! - `refusals`: each code.
//! - `transport`: as any other section, and each path's refusals. A code that is new on a path
//!   already there is a request that worked and may now fail, not only a new name. One that is
//!   new under `otherwise` is an addition, since every request there was refused already.
//! - `resources`: as any other section, and what its `prompt` requires of a caller.
//! - any other section: all of it but its prose, by [`everything`]. A section added to
//!   `tools.json` is therefore read without a change here, and errs toward refusing.
//!
//! ## What is not
//!
//! The type or `enum` of an argument, a result key that `properties` declares and `required`
//! does not, the `capabilities` block, and a meaning that moved in prose. A person chooses the
//! bump for those, from the table. Passing here is not evidence that a change is additive:
//! 0.41.0 made an undeclared argument a refusal, and no name moved. Over every pair of
//! consecutive releases to `cli/v0.36.0`, this comparison finds additions and no break.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};
use yidam::git::Git;

use crate::common::{self, canonical_repo_root};
use crate::mcp_contract_digest::{contract, declared_version, semver, CONTRACT};

/// One name in the contract, outermost part first: `["tool retrieve", "argument k"]`.
type Name = Vec<String>;

/// Top-level keys that hold no name the comparison reads.
const UNREAD: &[&str] = &[
    "$schema",
    "contract",
    "description",
    "instructions",
    "capabilities",
];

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
        into.offered.insert(under(at, format!("result key {name}")));
    }
    for (name, schema) in inside(schema, at) {
        result_keys(schema, &under(at, format!("result key {name}")), into);
    }
}

fn tool(name: &str, tool: &Value, at: &[String], into: &mut Surface) {
    let at = under(at, format!("tool {name}"));
    if let Some(tier) = tool["tier"].as_str() {
        into.offered.insert(under(&at, format!("tier {tier}")));
    }
    arguments(&tool["inputSchema"], &at, into);
    result_keys(&tool["outputSchema"], &at, into);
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
                arguments(&section["prompt"]["arguments"], &prompt, &mut out);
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
        "capabilities": { "graph": "prose" },
        "tools": [
            {
                "name": "find",
                "tier": "core",
                "description": "prose",
                "inputSchema": {
                    "properties": { "query": { "type": "string" }, "k": { "type": "integer" } },
                    "required": ["query"]
                },
                "outputSchema": {
                    "required": ["results", "total"],
                    "properties": {
                        "results": {
                            "type": "array",
                            "items": { "required": ["id"], "properties": { "id": {} } }
                        }
                    }
                }
            },
            { "name": "walk", "tier": "graph", "inputSchema": { "properties": { "id": {} } } }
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
    ("gone: tool find, result key results, result key id", |d| {
        d["tools"][0]["outputSchema"]["properties"]["results"]["items"]["required"] = json!([])
    }),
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
    ("new: tool find, result key scope", |d| {
        d["tools"][0]["outputSchema"]["required"] = json!(["results", "total", "scope"])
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

    let tools = read
        .offered
        .iter()
        .filter(|n| n.len() == 1 && n[0].starts_with("tool "));
    assert_eq!(tools.count(), doc["tools"].as_array().unwrap().len());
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
