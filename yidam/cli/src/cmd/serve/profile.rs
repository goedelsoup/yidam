//! A profile: the canonical contract rendered into a vocabulary somebody else owns (RFC-0027).
//!
//! One profile exists, `openai`, which serves `search` and `fetch` in the shapes ChatGPT deep
//! research and company knowledge read. Neither tool is implemented here. `search` calls
//! [`super::retrieve::retrieve`] and `fetch` calls [`super::graph::get_node`], and this module
//! only renders what they answered: a profile is a projection of the frozen list, never a
//! second one, and the conformance cases under `yidam/sdks/parity/mcp/profiles/openai/` check
//! that by comparing a `search` answer with the `retrieve` answer it carries.
//!
//! Everything a profile says about itself (its tools, their descriptions and input schemas, the
//! `k` its `search` passes, the notice sentences) is read from the `profiles` section of the
//! compiled-in contract. The output schemas are generated from that entry and the projected
//! tool's own `outputSchema`, so no shape is written twice.

use anyhow::Result;
use serde_json::{json, Map, Value};
use std::fmt::Write as _;
use std::path::Path;

use super::refusal::{Code, Refusal};
use super::resolve;
use super::tools;
use super::ServerState;

/// The profiles a server can be started under. `--profile <name>` on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ProfileName {
    /// `search` and `fetch`, for ChatGPT deep research and company knowledge.
    Openai,
}

impl ProfileName {
    /// The name as the contract's `profiles` section and the handshake spell it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
        }
    }
}

/// The profile a server was started under, with the base every `url` it renders sits under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Profile {
    pub name: ProfileName,
    /// An absolute URL with no trailing `/`, from `--public-base` or `public_base`. This corpus's
    /// own nodes and the notices sit under it; a dependency's node never does.
    pub base: String,
}

/// The prefix that marks a result as a notice rather than a node.
///
/// No node id in a conforming corpus can begin with it: a node id is `<class>/<name>`, a
/// dependency's is `pkg::class/name`, a reference is `yidam://…`, and `:` is not a slug
/// character (`yidam_core::uri::is_slug`). Conformance is reported rather than assumed, so
/// [`fetch`] tests the prefix before it hands an id to `get_node` instead of relying on that.
const NOTICE: &str = "yidam:notice/";

/// The profile these flags ask for, or why the server must not start (RFC-0027 §2, §5).
///
/// Read from the configuration before the corpus loads, for [`super::act_declared`]'s reason: a
/// server that will refuse should refuse at the command, not after a walk.
///
/// Two refusals. A profile with no public base cannot render a `url` a reader can follow, and
/// a `yidam://` identifier in that field would be a citation that leads nowhere. And a corpus
/// that declares `[serve] act = true` asked to be written, while both profile tools are
/// read-only: a server told to write that serves reads instead believes something false about
/// itself, so it refuses, naming both settings. `act = "when-identity"` asked conditionally,
/// so the profile withholds it instead, as an unmet identity clause would; see
/// [`withheld_act`].
pub(crate) fn declared(
    root: &Path,
    config: &crate::config::Config,
    name: Option<ProfileName>,
    flag_base: Option<&str>,
) -> Result<Option<Profile>> {
    let Some(name) = name else {
        return Ok(None);
    };
    let config = config.strict()?;
    let path = root.join(".yidam/config.toml");
    if config.serve.act == crate::config::Act::On {
        anyhow::bail!(
            "`--profile {}` serves only read-only tools, and `[serve] act = true` in {} asks this \
             server to write. Drop `--profile`, or remove the key (RFC-0027 §2).",
            name.as_str(),
            path.display()
        );
    }
    let base = match flag_base.or(config.public_base.as_deref()) {
        Some(base) => base,
        None => anyhow::bail!(
            "`--profile {}` renders every result's `url` under a public base, and none is \
             declared. Pass `--public-base <url>`, or set a top-level `public_base` in {} \
             (RFC-0027 §5). A loopback base such as `http://localhost:8787` is accepted.",
            name.as_str(),
            path.display()
        ),
    };
    Ok(Some(Profile {
        name,
        base: crate::public_base::normalise_base(base)?,
    }))
}

/// The canonical tools this server serves, or `None` for every tool its tiers back (#2442).
///
/// `--tools` over `[serve] tools`. Under a profile neither applies, because the profile's own
/// tools replace the canonical ones and clap refuses the flag beside `--profile`; the key is
/// ignored there rather than refused, since it narrows a surface the profile already refuses
/// whole. Read before the corpus loads, like the profile: a name that is not a canonical tool
/// is a mistake in the command, and is refused there.
pub(crate) fn served_tools(
    root: &Path,
    config: &crate::config::Config,
    profile: Option<ProfileName>,
    flag: Option<&[String]>,
) -> Result<Option<Vec<String>>> {
    if profile.is_some() {
        return Ok(None);
    }
    let path = root.join(".yidam/config.toml");
    let (asked, source) = match flag {
        Some(names) => (names.to_vec(), "`--tools`".to_string()),
        None => match &config.strict()?.serve.tools {
            Some(names) => (
                names.clone(),
                format!("`[serve] tools` in {}", path.display()),
            ),
            None => return Ok(None),
        },
    };
    let canonical: Vec<String> = tools::contract_tools()
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let asked: Vec<&str> = asked
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect();
    if asked.is_empty() {
        anyhow::bail!(
            "{source} names no tool, so this server would serve nothing. Name at least one, \
             or drop it to serve every tool."
        );
    }
    if let Some(unknown) = asked.iter().find(|n| !canonical.iter().any(|c| c == *n)) {
        anyhow::bail!(
            "{source} names `{unknown}`, which is not a canonical tool. The canonical tools \
             are {}.",
            canonical
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(Some(
        canonical
            .into_iter()
            .filter(|c| asked.contains(&c.as_str()))
            .collect(),
    ))
}

/// The served tools as a sentence fragment: `a`, `b` and `c`.
pub(crate) fn names_sentence(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

/// Why `act` is withheld under a profile, for a corpus that asked for it conditionally.
pub(crate) fn withheld_act(profile: &Profile) -> String {
    format!(
        "`--profile {}` serves only read-only tools, so the `act` tier is withheld under it.",
        profile.name.as_str()
    )
}

/// This profile's entry in the contract's `profiles` section, or null for a name it lacks —
/// which `the_profile_lists_exactly_its_contract_entry` rules out for every variant.
fn entry(profile: &Profile) -> &'static Value {
    &tools::contract()["profiles"][profile.name.as_str()]
}

/// The profile's tools, by name, in the contract's order.
fn profile_tools(profile: &Profile) -> &'static Map<String, Value> {
    static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    entry(profile)["tools"]
        .as_object()
        .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
}

/// The handshake's `instructions` under a profile: the entry's own string, because the
/// canonical one sends a client to tools this server refuses under the profile.
pub(crate) fn instructions(profile: &Profile) -> &'static str {
    entry(profile)["instructions"].as_str().unwrap_or_default()
}

/// `tools/list` under a profile: exactly the profile's tools, each with the `outputSchema`
/// [`output_schema`] generates for it and the [`annotations`] of the tool it projects.
pub(crate) fn list(profile: &Profile) -> Value {
    let tools: Vec<Value> = profile_tools(profile)
        .iter()
        .map(|(name, t)| {
            json!({
                "name": name,
                "description": t["description"],
                "inputSchema": t["inputSchema"],
                "outputSchema": output_schema(t),
                "annotations": annotations(t),
            })
        })
        .collect();
    json!({ "tools": tools })
}

/// The shape a profile tool answers with, generated from the tool it projects (RFC-0027 §4a).
///
/// Never written in the contract: a schema stated there and again here would be two freezes of
/// one shape. `search` declares the canonical `retrieve` schema under `yidam.retrieve`, so a
/// client validating against the schema finds the extra key declared rather than stray.
pub(crate) fn output_schema(tool: &Value) -> Value {
    let projected = canonical_output_schema(tool["projects"].as_str().unwrap_or_default());
    match tool["projects"].as_str() {
        Some("retrieve") => json!({
            "type": "object",
            "required": ["results"],
            "properties": {
                "results": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "title", "url"],
                        "properties": {
                            "id": {"type": "string"},
                            "title": {"type": "string"},
                            "url": {"type": "string"},
                        },
                    },
                },
                "yidam": {
                    "type": "object",
                    "required": ["retrieve", "omitted"],
                    "properties": {
                        "retrieve": projected,
                        "omitted": {
                            "type": "object",
                            "required": ["dependency_without_base"],
                            "properties": {
                                "dependency_without_base": {"type": "integer", "minimum": 0},
                            },
                        },
                    },
                },
            },
        }),
        _ => json!({
            "type": "object",
            "required": ["id", "title", "text", "url", "metadata"],
            "properties": {
                "id": {"type": "string"},
                "title": {"type": "string"},
                "text": {"type": "string"},
                "url": {"type": ["string", "null"]},
                "metadata": {
                    "type": "object",
                    "required": ["kind"],
                    "properties": {"kind": {"enum": ["node", "notice"]}},
                },
            },
        }),
    }
}

/// The canonical `outputSchema` of the tool named `name`, or null for one the contract lacks.
fn canonical_output_schema(name: &str) -> Value {
    canonical(name, "outputSchema")
}

/// The `annotations` a profile tool carries: the projected tool's own (contract 0.53.0).
///
/// A profile renders a tool and never adds behaviour to it, so `search` is exactly as
/// read-only as the `retrieve` it calls. Copied rather than written in the profile entry,
/// which would be a second statement of a fact the canonical tool already freezes.
fn annotations(tool: &Value) -> Value {
    canonical(tool["projects"].as_str().unwrap_or_default(), "annotations")
}

/// The field `key` of the canonical tool named `name`, or null for one the contract lacks.
fn canonical(name: &str, key: &str) -> Value {
    tools::contract()["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["name"] == name)
        .map(|t| t[key].clone())
        .unwrap_or(Value::Null)
}

/// A `tools/call` under a profile.
///
/// The profile check runs before any other (RFC-0027 §2): a canonical name refuses with
/// `not-in-profile` whether or not its tier is backed, because no repair to the corpus makes it
/// reachable under this vocabulary, and `capability-not-supported` would send the caller to fix
/// something that is not the obstacle.
pub(crate) fn dispatch(
    state: &ServerState,
    profile: &Profile,
    name: &str,
    args: &Value,
) -> Result<Value, Refusal> {
    let Some(tool) = profile_tools(profile).get(name) else {
        return match tools::contract_tools().iter().any(|(n, _)| n == name) {
            true => Err(Code::NotInProfile.refuse(format!(
                "`{name}` is a canonical tool, and this server was started with \
                 `--profile {}`, which serves only {}. Restart without `--profile` to call it.",
                profile.name.as_str(),
                served_names(profile)
            ))),
            false => Err(Code::UnknownTool.refuse(format!("{name} is not a tool of this server"))),
        };
    };
    check_arguments(name, tool, args)?;
    match tool["projects"].as_str() {
        Some("retrieve") => search(state, profile, tool, args),
        Some("get_node") => fetch(state, profile, args),
        other => Err(Code::InternalError.refuse(format!(
            "`{name}` projects `{}`, which this server does not render",
            other.unwrap_or_default()
        ))),
    }
}

/// The profile's tool names as a sentence fragment, for the refusal.
fn served_names(profile: &Profile) -> String {
    profile_tools(profile)
        .keys()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// An undeclared argument refuses, and a declared one must be a string — both profile tools
/// take exactly one string, and the canonical check reads the canonical tool's schema.
fn check_arguments(name: &str, tool: &Value, args: &Value) -> Result<(), Refusal> {
    let declared = &tool["inputSchema"]["properties"];
    if let Some(given) = args.as_object() {
        for (key, value) in given {
            if declared.get(key).is_none() {
                return Err(Code::InvalidArgument.refuse(format!(
                    "{key} is not an argument of {name}, which takes {}",
                    tools::takes(declared)
                )));
            }
            if !value.is_string() && !value.is_null() {
                return Err(Code::InvalidArgument.refuse(format!("{key} must be a string")));
            }
        }
    }
    for required in tool["inputSchema"]["required"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let key = required.as_str().unwrap_or_default();
        if !args[key].is_string() {
            return Err(Code::InvalidArgument.refuse(format!("{key} is required")));
        }
    }
    Ok(())
}

/// `search(query)` → `retrieve({query, k})`, rendered (RFC-0027 §3, §4).
fn search(
    state: &ServerState,
    profile: &Profile,
    tool: &Value,
    args: &Value,
) -> Result<Value, Refusal> {
    let query = args["query"].as_str().unwrap_or_default();
    let mut call = tool["call"].as_object().cloned().unwrap_or_default();
    call.insert("query".into(), json!(query));
    let canonical = super::retrieve::retrieve(state, &Value::Object(call))?;

    let mut results = Vec::new();
    let mut omitted = 0usize;
    for row in canonical["results"].as_array().into_iter().flatten() {
        // A dependency's row is rendered under the base that dependency declared, and one that
        // declared none has no `url` to give (RFC-0027 §5). A row with no id cannot be fetched.
        // Both are counted.
        let cited = row["id"]
            .as_str()
            .and_then(|id| Some((id, citation(state, profile, id, &row["origin"])?)));
        match cited {
            Some((id, url)) => results.push(json!({
                "id": id,
                "title": row["label"],
                "url": url,
            })),
            None => omitted += 1,
        }
    }

    if results.is_empty() {
        results.push(empty_notice(profile, &canonical, omitted));
    }
    // Appended, never prepended, so it does not displace a real hit.
    if canonical["degraded"] == Value::Bool(true) {
        let reason = canonical["degraded_reason"].as_str().unwrap_or_default();
        results.push(json!({
            "id": format!("{NOTICE}degraded"),
            "title": degraded_notice(profile, reason)["title"]
                .as_str()
                .unwrap_or("Results are keyword matches, not semantic."),
            "url": profile.base,
        }));
    }

    Ok(json!({
        "results": results,
        "yidam": {
            "retrieve": canonical,
            "omitted": {"dependency_without_base": omitted},
        },
    }))
}

/// The one result an empty answer carries, in place of zero results (RFC-0027 §4c).
///
/// *None of four* and *none of nine hundred* are different facts about a corpus, so the absence
/// travels with its denominator. Where every row was a dependency's with no base, the answer was
/// not empty, and the notice says what emptied it instead.
fn empty_notice(profile: &Profile, canonical: &Value, omitted: usize) -> Value {
    let absence = &canonical["absence"];
    let (id, title) = match absence["code"].as_str() {
        Some(code) => {
            let message = absence["message"].as_str().unwrap_or_default();
            let mut title = format!("No match ({code}): {message}");
            if let Some(n) = absence["instances"].as_u64() {
                if !message.contains(&n.to_string()) {
                    let _ = write!(title, " ({n} searched.)");
                }
            }
            (format!("{NOTICE}absence/{code}"), title)
        }
        None if omitted > 0 => (
            format!("{NOTICE}omitted"),
            format!(
                "Every match came from an installed dependency that has no public base its nodes \
                 can be cited under: {omitted} omitted."
            ),
        ),
        None => (
            format!("{NOTICE}absence/unexplained"),
            "No match, and the search gave no reason.".to_string(),
        ),
    };
    json!({"id": id, "title": title, "url": profile.base})
}

/// The contract's notice for one frozen `degraded_reason`, or null for a value it lacks.
fn degraded_notice(profile: &Profile, reason: &str) -> &'static Value {
    &entry(profile)["notices"]["degraded"][reason]
}

/// The address a node is cited at: RFC-0032 §4.2's locator, and where a published
/// `export --format web` of its own corpus serves it (#2566).
///
/// `id` is the canonical one and `origin` the canonical field beside it. This corpus's node is
/// under the profile's base. A dependency's is under the base that dependency declared, by the id
/// it has in its own corpus, and is `None` where it declared none (#2568). `search` and `fetch`
/// both ask here, so one node has one address.
fn citation(state: &ServerState, profile: &Profile, id: &str, origin: &Value) -> Option<String> {
    let (base, own_id) = match origin {
        Value::Null => (&profile.base, id),
        origin => {
            let package = origin.as_str()?;
            let own_id = id.strip_prefix(package)?.strip_prefix("::")?;
            (state.dep_bases.get(package)?, own_id)
        }
    };
    Some(crate::cmd::export_web::node_locator(base, own_id))
}

/// `fetch(id)` → `get_node({id})`, rendered — or the notice the id names (RFC-0027 §3, §4b).
fn fetch(state: &ServerState, profile: &Profile, args: &Value) -> Result<Value, Refusal> {
    let id = args["id"].as_str().unwrap_or_default();
    if let Some(notice) = id.strip_prefix(NOTICE) {
        return fetch_notice(state, profile, id, notice);
    }
    // Refused in this profile's words: `get_node`'s would send the caller to `retrieve` and
    // `list_nodes`, which this profile refuses, and to dependency ids `search` may not list.
    if resolve::find_any_node(state, id).is_none() {
        return Err(resolve::unknown_node(
            state,
            id,
            false,
            "the id `search` returns",
        ));
    }
    let node = super::graph::get_node(state, &json!({"id": id}))?;
    let text = [&node["description"], &node["content"]]
        .iter()
        .filter_map(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    // Null for a node of a dependency with no base, rather than a locator asserting that this
    // corpus publishes it.
    let url = citation(
        state,
        profile,
        node["id"].as_str().unwrap_or_default(),
        &node["origin"],
    );
    // The revision this text is, where it is a dependency's: the page at `url` is whatever the
    // dependency publishes now, and names its own.
    let revision = node["origin"]
        .as_str()
        .and_then(|package| state.dependencies.get(package)?.pin.as_deref());
    Ok(json!({
        "id": node["id"],
        "title": node["label"],
        "text": text,
        "url": url,
        "metadata": {
            "kind": "node",
            "class": node["class"],
            "origin": node["origin"],
            "revision": revision,
            "links": node["links"],
            "aliases": node["aliases"],
        },
    }))
}

/// A notice, read back. Never `node not found`: that would tell a research agent the citation
/// it just made was fabricated.
fn fetch_notice(
    state: &ServerState,
    profile: &Profile,
    id: &str,
    notice: &str,
) -> Result<Value, Refusal> {
    let (title, text) = if notice == "degraded" {
        // Re-read from the server as it is now. `remote_unavailable` and `model_unavailable`
        // describe one call rather than the deployment, so the condition the notice reported
        // may no longer hold, and the text says so rather than restating it.
        match state.retrieval.degraded_reason() {
            Some(reason) => {
                let n = degraded_notice(profile, reason);
                (
                    n["title"]
                        .as_str()
                        .unwrap_or("Results are keyword matches, not semantic.")
                        .to_string(),
                    format!(
                        "{} `degraded_reason` is `{reason}`. {}",
                        n["title"].as_str().unwrap_or_default(),
                        n["repair"].as_str().unwrap_or_default()
                    ),
                )
            }
            None => (
                "Results were keyword matches, not semantic.".to_string(),
                "This notice described an earlier search answered by keyword. The condition it \
                 reported no longer holds on this server: a search now is answered semantically."
                    .to_string(),
            ),
        }
    } else if let Some(code) = notice.strip_prefix("absence/") {
        (
            format!("An empty answer ({code})."),
            format!(
                "This notice stood for a `search` that matched nothing, with absence code \
                 `{code}`. The message it carried is that result's title. It describes that one \
                 search, not the corpus: search again to read it afresh."
            ),
        )
    } else if notice == "omitted" {
        (
            "Matches omitted: dependency nodes with no public base.".to_string(),
            "This notice stood for a `search` whose every match came from an installed \
             dependency that has no public base its nodes can be cited under. `search` lists none \
             of them, and counts them under `yidam.omitted`."
                .to_string(),
        )
    } else {
        return Err(Code::UnknownNode.refuse(format!(
            "`{id}` names no notice. A `{NOTICE}` id names a notice a `search` answered with: \
             `degraded`, `absence/<code>` or `omitted`."
        )));
    };
    Ok(json!({
        "id": id,
        "title": title,
        "text": text,
        "url": profile.base,
        "metadata": {"kind": "notice", "notice": notice},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn openai() -> Profile {
        Profile {
            name: ProfileName::Openai,
            base: "http://localhost:8787".into(),
        }
    }

    /// `fetch` refuses an unknown id in its own profile's words: it names `search`, never a
    /// canonical tool the profile refuses, and never a dependency id `search` does not list.
    #[test]
    fn fetch_refuses_an_unknown_id_in_the_profile_vocabulary() {
        let state = crate::cmd::serve::tests::test_state();
        let refused = |id: &str| {
            fetch(&state, &openai(), &json!({ "id": id }))
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            refused("nothing/here"),
            "unknown-node: `nothing/here` names no node in this corpus — write it as \
             `class/name`, the id `search` returns"
        );
        assert_eq!(
            refused("knowledge-graph"),
            "unknown-node: `knowledge-graph` names no node in this corpus — an id is \
             `class/name`, and `concept/knowledge-graph` is the one node named `knowledge-graph`"
        );
    }

    #[test]
    fn served_tools_read_as_a_sentence() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(names_sentence(&names(&["retrieve"])), "`retrieve`");
        assert_eq!(
            names_sentence(&names(&["retrieve", "get_node"])),
            "`retrieve` and `get_node`"
        );
        assert_eq!(
            names_sentence(&names(&["retrieve", "get_node", "claims"])),
            "`retrieve`, `get_node` and `claims`"
        );
    }

    #[test]
    fn the_profile_lists_exactly_its_contract_entry() {
        let listed = list(&openai());
        let names: Vec<&str> = listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        let declared: Vec<&str> = profile_tools(&openai())
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(names, declared);
        assert!(names.contains(&"search") && names.contains(&"fetch"));
    }

    /// The `yidam` key carries the canonical schema itself, not a copy written beside it.
    #[test]
    fn search_declares_the_retrieve_schema_under_yidam() {
        let schema = output_schema(&profile_tools(&openai())["search"]);
        assert_eq!(
            schema["properties"]["yidam"]["properties"]["retrieve"],
            canonical_output_schema("retrieve")
        );
        assert!(!canonical_output_schema("retrieve").is_null());
    }

    /// Every `degraded_reason` the server can produce has a notice sentence and a repair.
    #[test]
    fn every_degraded_reason_has_a_notice() {
        for reason in [
            "no_index",
            "no_vector_support",
            "stale_contract",
            "remote_unavailable",
            "model_unavailable",
        ] {
            let n = degraded_notice(&openai(), reason);
            assert!(n["title"].is_string(), "{reason} has no notice title");
            assert!(n["repair"].is_string(), "{reason} has no notice repair");
        }
    }

    #[test]
    fn a_node_is_cited_under_its_own_corpus_base_and_no_other() {
        let mut state = crate::cmd::serve::tests::test_state();
        state
            .dep_bases
            .insert("org/up".into(), "https://up.example.org/site".into());
        let cited = |id: &str, origin: Value| citation(&state, &openai(), id, &origin);
        for (id, origin, url) in [
            (
                "concept/weir",
                None,
                "http://localhost:8787/node/concept/weir",
            ),
            // A class may be named for a kind. Its nodes are still nodes.
            ("skill/weir", None, "http://localhost:8787/node/skill/weir"),
            (
                "org/up::skill/a/weir",
                Some("org/up"),
                "https://up.example.org/site/node/skill/a/weir",
            ),
        ] {
            assert_eq!(cited(id, json!(origin)).as_deref(), Some(url));
        }
        assert_eq!(cited("upstream::concept/weir", json!("upstream")), None);
        // An id that is not that package's is not cited as if it were.
        assert_eq!(cited("org/upper::concept/weir", json!("org/up")), None);
        assert_eq!(cited("concept/weir", json!("org/up")), None);
    }

    #[test]
    fn an_undeclared_argument_is_refused() {
        let tool = &profile_tools(&openai())["search"];
        let err = check_arguments("search", tool, &json!({"query": "x", "k": 3}))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "invalid-argument: k is not an argument of search, which takes query"
        );
        assert!(check_arguments("search", tool, &json!({})).is_err());
        assert!(check_arguments("search", tool, &json!({"query": "x"})).is_ok());
    }
}
