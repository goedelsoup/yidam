//! MCP tools — retrieval and traversal over the domain computer.

use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::resources::has_open_claim;
use super::ServerState;

/// The frozen tool contract, compiled in.
///
/// `include_str!` and not a runtime read: a server that could not find its own contract
/// would have to decide what to serve without one, and there is no good answer to that. The
/// file is the single freeze — the E2E test reads it too, rather than restating the list,
/// which is what let three servers drift to one shared name out of five capabilities.
///
/// **Through `yidam/cli/mcp-contract.json`, which is a symlink to it**, and not up the tree
/// directly. `cargo package` copies only what lives under the crate root, so a path escaping
/// it compiles here and in CI — where the working tree is right there — and fails inside the
/// packaged tarball, which is the one build nothing runs until `cargo publish` runs it. That
/// is after the tag is pushed and the binaries are built. Cargo dereferences the symlink when
/// packaging, so the published crate carries the bytes and the repository keeps one copy.
const CONTRACT: &str = include_str!("../../../mcp-contract.json");

/// What this server can actually back.
///
/// Filled honestly rather than optimistically. `phases` and `sangha` need the working git
/// repository and this server reads a built model on disk, so both are false — an explicit
/// statement an agent can read once, instead of a hole it discovers through a
/// tool-not-found error on the call it cared about.
pub(crate) fn capabilities(state: &ServerState) -> Value {
    let reason = state.retrieval.degraded_reason();
    json!({
        "contract": contract()["contract"].clone(),
        // WHICH CORPUS, not what this server can do (contract 0.13.0). Every other key here
        // answers the second question; this one answers the first, and it had no home in the
        // protocol at all — it was a banner on stderr, which a stdio client can read and an
        // HTTP client cannot, because the server is on another machine (#424).
        //
        // It matters most in the case it is hardest to diagnose from outside: `serve` locates
        // the corpus by walking up from wherever it started, and a server launched from the
        // wrong directory does not fail — it answers every tool with nothing. From the client
        // side that is indistinguishable from an empty corpus, and `nodes: 0` is the tell.
        //
        // `stale` is a tri-state: see `ServerState::stale_index`.
        "corpus": {
            "domain": state.domain,
            "commit": state.commit,
            "nodes": state.nodes.len(),
            "skills": state.skills.len(),
            "decisions": state.decisions.len(),
            "indexed_commit": state.indexed_commit,
            // Whose index that is (contract 0.37.0, RFC-0069). A linked worktree with none of
            // its own reads its main worktree's, and `indexed_commit` alone would read as this
            // checkout's.
            "index_source": state.index_source,
            "stale": state.stale_index(),
        },
        // Not a tier: `retrieve` is core either way. This says whether the index is loaded,
        // which is the same fact `degraded` reports per call — so it is rendered from the
        // same source, and carries the same reason. A client that reads the handshake
        // learns at connect time what it would otherwise learn one failed search later.
        "retrieve": {"vector": reason.is_none(), "reason": reason},
        "graph": true,
        // The class contract, from `.ont.yml`. True because this server reads the corpus
        // on disk, ontology included. A projected mirror holding nodes and edges and no
        // class definitions declares false — optional is not the same as absent.
        "ontology": !state.classes.is_empty(),
        // Whether this server can say if a citation into a dependency holds. True iff it
        // resolved at least one — the same shape as `ontology` above, and a fact about THIS
        // CORPUS rather than about the build: `deps` is not behind the `tonpa` feature,
        // because knowing what a repository depends on needs none of the network that feature
        // buys.
        //
        // A server that resolved none could serve `check_citation` and answer
        // `external-citation-unresolved` to everything, and be literally correct every time.
        // That is the shape #358 caught one tier over: a diagnosis that asserts a fact about a
        // corpus the server does not have. A projected mirror carries no `.yidam/tonpa/`, and
        // telling its caller that `upstream` is not installed would be a statement about the
        // mirror dressed as one about the repository the mirror came from.
        "dependencies": !state.dependencies.is_empty(),
        // Whether this corpus enables a source pack (RFC-0048 §8, #1319). The same shape
        // again: a fact about the corpus, true iff there is a pack to search or resolve
        // through. A server answering `search_sources` with "no enabled pack" to every call
        // would be correct and would be telling its caller nothing it could not read here.
        "sources": super::sources::backed(state),
        "phases": false,
        "sangha": false,
        // Whether this server may write — RFC-0029's `act` tier, and the one capability here
        // that is a statement of PERMISSION rather than of ability.
        //
        // Every key above is filled honestly from what this server can back: a projected
        // mirror carries no class files, so `ontology` is false because it *cannot*. This one
        // is false unless the corpus's own `[serve] act` says otherwise, even on a server that
        // could write perfectly well — §2.1's rule, and the reason a second tier mechanism was
        // not needed to express the difference. A server permitted to discover that it can
        // write has discovered a policy, which is not a thing a policy can be.
        //
        // Of RFC-0029's four clauses, the two a server can check are checked before this value is
        // read: a git committer resolves, every socket is loopback (`serve::act_declared`).
        // Under `act = true` a failed clause refuses the server rather than downgrading it
        // here; under `"when-identity"` it is false and `state.act_withheld` says why.
        "act": state.act,
        "resources": true,
        // Which vocabulary this server was started to speak (contract 0.47.0, RFC-0027), or
        // null for the canonical one. A fact about how it was started, so it is orthogonal to
        // every key above: a server under a profile still degrades, and says so here.
        "profile": state.profile.as_ref().map(|p| p.name.as_str()),
        // Which canonical tools it was started to serve (contract 0.57.0, #2442), or null for
        // every tool its tiers back. Another fact about how it was started, beside `profile`.
        "tools": state.tools,
    })
}

/// The contract, parsed once. Every `tools/call` reads a tool's schema from it (#1624), and it
/// is over 100 KB of text.
#[expect(
    clippy::expect_used,
    reason = "`CONTRACT` is `include_str!` of `mcp-contract.json`, which the conformance tests parse; it is valid or the binary was built from a broken tree"
)]
pub(crate) fn contract() -> &'static Value {
    static PARSED: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    PARSED.get_or_init(|| {
        serde_json::from_str(CONTRACT).expect("the compiled-in MCP contract is valid JSON")
    })
}

/// Every tool the contract carries and its tier, in the contract's order.
///
/// For `yidam record`, which reports the tools a record never names. It asks the contract
/// rather than [`list`], because it runs without a server: *which tools were never called* is
/// a question about the surface, and a tier this corpus does not back is still a tool nobody
/// called.
pub(crate) fn contract_tools() -> Vec<(String, String)> {
    contract()["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| {
                    let name = t["name"].as_str()?.to_string();
                    let tier = t["tier"].as_str().unwrap_or("core").to_string();
                    Some((name, tier))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a tier is backed, given what this server declares.
fn backs(tier: &str, capabilities: &Value) -> bool {
    tier == "core" || capabilities[tier].as_bool().unwrap_or(false)
}

/// The tools this server serves: every core tool, plus the optional ones it declares.
///
/// Derived from the contract rather than written beside it, so a tool added to the contract
/// and not to this server fails the conformance check instead of quietly not existing.
pub(crate) fn list(state: &ServerState) -> Value {
    // Under a profile, exactly the profile's tools (RFC-0027 §2).
    if let Some(profile) = &state.profile {
        return super::profile::list(profile);
    }
    let contract = contract();
    let capabilities = capabilities(state);
    #[expect(
        clippy::expect_used,
        reason = "`tools` is a required array in the compiled-in contract, which the conformance tests check; `list` has no `Result` to carry a malformed one"
    )]
    let tools: Vec<Value> = contract["tools"]
        .as_array()
        .expect("tools is an array")
        .iter()
        .filter(|t| backs(t["tier"].as_str().unwrap_or("core"), &capabilities))
        .filter(|t| served(state, t["name"].as_str().unwrap_or_default()))
        .filter(|t| {
            super::drafts::not_served(state, t["name"].as_str().unwrap_or_default()).is_none()
        })
        .map(|t| {
            json!({
                "name": t["name"],
                "description": t["description"],
                "inputSchema": t["inputSchema"],
                // The shape `structuredContent` takes on a result (contract 0.39.0, #1677).
                // Copied from the contract like `inputSchema`, so the schema a client checks
                // against is the one the conformance run checks every case against.
                "outputSchema": t["outputSchema"],
                // Whether a call reads or writes, and whether it reaches past the corpus
                // (contract 0.53.0, #2447). Copied verbatim like the schemas: a client decides
                // from these whether a call needs a person's approval.
                "annotations": t["annotations"],
            })
        })
        .collect();
    json!({ "tools": tools })
}

/// Whether `--tools` or `[serve] tools` leaves `name` served: always, where neither was given.
fn served(state: &ServerState, name: &str) -> bool {
    state
        .tools
        .as_ref()
        .is_none_or(|tools| tools.iter().any(|t| t == name))
}

/// The refusal of a canonical tool the server was started not to serve (#2442), or `None`.
///
/// Before `refuse_unbacked`, for the profile's reason (RFC-0027 §2): no repair to the corpus
/// makes the tool reachable, so `capability-not-supported` would send the caller to fix
/// something that is not the obstacle. A name the contract does not carry falls through, so
/// `dispatch` refuses it as an unknown tool.
fn refuse_unserved(state: &ServerState, name: &str) -> Option<Refusal> {
    let tools = state.tools.as_ref()?;
    if served(state, name) || tier(name).is_none() {
        return None;
    }
    Some(Code::NotInProfile.refuse(format!(
        "`{name}` is a canonical tool, and this server was started to serve \
         only {} (`--tools` or `[serve] tools`). Restart it with `{name}` named to call it.",
        super::profile::names_sentence(tools)
    )))
}

/// The tier a tool sits at, or `None` for a name the contract does not carry.
fn tier(name: &str) -> Option<String> {
    contract()["tools"]
        .as_array()?
        .iter()
        .find(|t| t["name"] == name)
        .map(|t| t["tier"].as_str().unwrap_or("core").to_string())
}

/// Every argument a call sends checked against the type its tool's `inputSchema` declares
/// (#1624), before any tool reads one.
///
/// Each tool reads an argument as `args["k"].as_u64().unwrap_or(5)`, which cannot tell a key
/// that is absent from one of the wrong type: `"20"`, `20.0` and `-1` all answered with five
/// results, and a mistyped `dry_run: "true"` wrote the branch a dry run exists to avoid. Checked
/// here, once, from the schema `tools/list` serves, so no tool can read a type its contract
/// does not declare.
///
/// **A string is held to its `enum`** (#1690): `standing: "verifed"` filtered on a value nothing
/// carries and answered with an empty list, which reads as a corpus with no such claims.
///
/// **`null` is absent.** `yidam retrieve` sends `"class": null` for a filter nobody asked for,
/// and `retrieve`'s own `where` already read null that way.
///
/// **`integer` means a non-negative integer written without a fraction.** Every integer this
/// contract declares is a count read by `as_u64`, so `-1` and `20.0` are refused rather than
/// read as the default. A future integer that may be negative is a change to this function.
///
/// **A name the tool does not declare is refused** (#1689), whatever its value. A misspelt
/// `kk` was read as absent, so the call answered with `k`'s default and no sign of the
/// mistake. Every `inputSchema` says `additionalProperties: false` (contract 0.41.0), and this
/// is the server holding a call to it. Only the top level is checked: no tool declares an
/// argument of type `object`, and a test fails if one does.
///
/// A name the contract does not carry passes, so `dispatch` refuses it as an unknown tool.
fn check_arguments(name: &str, args: &Value) -> Result<(), Refusal> {
    let Some(tool) = contract()["tools"]
        .as_array()
        .and_then(|tools| tools.iter().find(|t| t["name"] == name))
    else {
        return Ok(());
    };
    let args = match args {
        Value::Null => return Ok(()),
        Value::Object(args) => args,
        other => {
            return Err(Code::InvalidArgument.refuse(format!(
                "the arguments must be an object, got {}",
                described(other)
            )))
        }
    };
    let properties = &tool["inputSchema"]["properties"];
    // A name the tool does not declare, refused before any type is looked at (#1689). The
    // first in code-point order, so which one a call carrying two is told about does not
    // depend on the order the map iterates in. Its value is not read: `"kk": null` is a
    // misspelt `k` as surely as `"kk": 1` is.
    if let Some(undeclared) = args
        .keys()
        .filter(|key| properties.get(key.as_str()).is_none())
        .min()
    {
        return Err(Code::InvalidArgument.refuse(format!(
            "{undeclared} is not an argument of {name}, which takes {}",
            takes(properties)
        )));
    }
    for (key, value) in args {
        let schema = &properties[key.as_str()];
        if value.is_null() {
            continue;
        }
        if has_type(value, schema) {
            if let (Some(allowed), Some(text)) = (schema["enum"].as_array(), value.as_str()) {
                if !allowed.iter().any(|a| a.as_str() == Some(text)) {
                    let names: Vec<&str> = allowed.iter().filter_map(Value::as_str).collect();
                    return Err(Code::InvalidArgument.refuse(format!(
                        "{key} must be one of {}, got {}",
                        names.join(", "),
                        described(value)
                    )));
                }
            }
            continue;
        }
        let expected = match schema["type"].as_str() {
            Some("integer") => "a non-negative integer".to_string(),
            Some("array") => match schema["items"]["type"].as_str() {
                Some(item) => format!("an array of {item}s"),
                None => "an array".to_string(),
            },
            Some("object") => "an object".to_string(),
            Some(other) => format!("a {other}"),
            None => continue,
        };
        return Err(Code::InvalidArgument.refuse(format!(
            "{key} must be {expected}, got {}",
            described(value)
        )));
    }
    Ok(())
}

/// The arguments a tool declares, as a refusal names them (#2448): in code-point order, or
/// `no arguments` for a tool that declares none. A caller told only that `kk` is wrong has to
/// read the contract to find `k`; one told what the tool takes can correct the call at once.
pub(super) fn takes(properties: &Value) -> String {
    let mut names: Vec<&str> = properties
        .as_object()
        .into_iter()
        .flat_map(|p| p.keys().map(String::as_str))
        .collect();
    names.sort_unstable();
    match names.is_empty() {
        true => "no arguments".to_string(),
        false => names.join(", "),
    }
}

/// Whether `value` is of the JSON type `schema` declares. A schema with no `type` this function
/// knows admits anything; an argument the contract does not declare is refused before this.
fn has_type(value: &Value, schema: &Value) -> bool {
    match schema["type"].as_str() {
        Some("string") => value.is_string(),
        Some("boolean") => value.is_boolean(),
        Some("integer") => value.is_u64(),
        Some("number") => value.is_number(),
        Some("object") => value.is_object(),
        Some("array") => value
            .as_array()
            .is_some_and(|items| items.iter().all(|item| has_type(item, &schema["items"]))),
        _ => true,
    }
}

/// What a caller sent, for the refusal: the value itself where it is short, so `"20"` and
/// `20.0` read as what they are, and its type where it is not.
fn described(value: &Value) -> String {
    match value {
        Value::Array(_) => "an array".to_string(),
        Value::Object(_) => "an object".to_string(),
        Value::String(text) if text.chars().count() > 40 => "a string".to_string(),
        scalar => scalar.to_string(),
    }
}

/// A tool the contract carries and this server does not back, refused by name (#358).
///
/// The capability block exists so a client learns the holes at connect time "rather than
/// letting a client discover them through tool-not-found errors" — and a server that leaves
/// an unbacked tool dispatchable has re-opened the hole from the other side. Before this,
/// `query` on an unschematised corpus was absent from `tools/list` and answered anyway, with
/// `class-unpopulated` on a corpus that declares nothing: the one diagnosis the contract
/// names as a MUST NOT, delivered by a tool the same server had just said it does not serve.
///
/// It was unreachable to test until `corpus-unschematised/` shipped, because on the corpus
/// every case ran against this server backs every tier there is a tool for.
///
/// `capability-not-supported` and not `unknown-tool`: the two are different repairs. One says
/// the caller mistyped a name, the other says this server declines a name that exists — and a
/// client told the first when the second is true will go looking for a spelling error in a
/// tool the contract froze.
fn refuse_unbacked(state: &ServerState, name: &str) -> Option<Refusal> {
    let tier = tier(name)?;
    match backs(&tier, &capabilities(state)) {
        true => None,
        false => {
            let mut text = format!(
                "`{name}` is served only by a server declaring the \
                 `{tier}` capability, and this one declares it false. It is absent from \
                 `tools/list` for the same reason."
            );
            // A corpus that asked for `act` conditionally is told which clause withheld it, so
            // a caller can tell *this deployment will not* from *this checkout cannot yet*.
            if tier == "act" {
                if let Some(why) = &state.act_withheld {
                    text.push(' ');
                    text.push_str(why);
                }
            }
            Some(Code::CapabilityNotSupported.refuse(text))
        }
    }
}

/// Dispatch a tools/call, and record that it happened.
///
/// Tool-level failures come back as MCP tool errors (`isError: true`), not protocol errors — the
/// agent can read and react.
///
/// # The one write site
///
/// Every tool call in the system funnels through here, and [`super::record`] appends one line per
/// call — a success, a refusal, an unbacked tier and an unknown name alike. The alternative
/// considered was a write in each of [`wrap`]'s two arms, which the verification in #719 is
/// phrased against; it was rejected because it records neither early return above, and a record
/// that silently omits the refusal paths is a record whose emptiness reads as *nothing was
/// asked*. The mutation that must go red is therefore the narrowing one: record only the `Ok`
/// arm, and `a_refusal_is_recorded` fails.
///
/// The record is `None` unless the corpus declared `[serve] record`, so the default path here is
/// one `Instant::now()` and a `None` test.
pub(crate) fn call(state: &mut ServerState, name: &str, args: &Value) -> Value {
    call_as(state, &super::Caller::Local, name, args)
}

/// [`call`], from a caller a transport identified.
///
/// `caller` is who sent the call, as the transport verified it (#427). `propose` reads it on a
/// server that drafts ([`super::drafts`]), and nothing else does.
pub(crate) fn call_as(
    state: &mut ServerState,
    caller: &super::Caller,
    name: &str,
    args: &Value,
) -> Value {
    let started = std::time::Instant::now();
    let outcome = dispatch(state, caller, name, args);
    // `state.record` and `state.commit` are disjoint fields, and the commit is read here rather
    // than cached at open because an `act` call reloads the snapshot underneath this line.
    let elapsed = started.elapsed();
    let reason = match state.record {
        Some(_) => super::reason::of(state, name, args, &outcome),
        None => super::reason::Reason::default(),
    };
    if let Some(record) = state.record.as_mut() {
        record.append(&state.commit, name, args, &outcome, &reason, elapsed);
    }
    wrap(outcome)
}

/// Every path a `tools/call` can take, before it is wrapped for the wire.
///
/// Split out of [`call`] so the record above sees the outcome rather than the envelope. Reading
/// `results` and `degraded` back out of a pretty-printed string inside `content[0].text` would
/// have been a second parse of bytes this process had just serialised, on the read path, to
/// recover fields it was holding a moment earlier.
fn dispatch(
    state: &mut ServerState,
    caller: &super::Caller,
    name: &str,
    args: &Value,
) -> Result<Value, Refusal> {
    // Before `refuse_unbacked`: under a profile a canonical name refuses with `not-in-profile`
    // whether or not its tier is backed (RFC-0027 §2), and the profile's own tools render the
    // read arms below rather than adding to them.
    if let Some(profile) = state.profile.clone() {
        return super::profile::dispatch(state, &profile, name, args);
    }
    if let Some(refusal) = refuse_unserved(state, name) {
        return Err(refusal);
    }
    if let Some(refusal) = refuse_unbacked(state, name) {
        return Err(refusal);
    }
    if let Some(refusal) = super::drafts::not_served(state, name) {
        return Err(refusal);
    }
    check_arguments(name, args)?;
    // The write tier, dispatched before the read arms and returning early, because it is the
    // only path that may leave the snapshot below it stale. Everything after this line reads
    // `&*state` and could not tell a reload had happened.
    if let Some(outcome) = act(state, caller, name, args) {
        return outcome;
    }
    match name {
        "retrieve" => super::retrieve::retrieve(state, args),
        "get_node" => get_node(state, args),
        "neighbors" => neighbors(state, args),
        "list_nodes" => Ok(list_nodes(state, args)),
        "open_questions" => Ok(open_questions(state)),
        "claims" => Ok(claims(state, args)),
        "check_subject" => check_subject(state, args),
        "check_citation" => check_citation(state, args),
        "claim_tags" => Ok(claim_tags()),
        "licensed_edges" => licensed_edges(state, args),
        "query" => query(state, args),
        "paths" => paths(state, args),
        "pack" => pack(state, args),
        "estimate" => estimate(state, args),
        "covers" => super::covers::covers(state, args),
        "search_sources" => super::sources::search_sources(state, args),
        "resolve_source" => super::sources::resolve_source(state, args),
        other => Err(Code::UnknownTool.refuse(format!("{other} is not a tool of this server"))),
    }
}

/// One outcome as the MCP wire shape.
///
/// One function, where [`call`] and [`act`] each held a copy of the same two arms. They could
/// not drift while both were three lines long; they could once the record needed the outcome and
/// only one of them had it.
fn wrap(outcome: Result<Value, Refusal>) -> Value {
    match outcome {
        Ok(result) => {
            let text = serde_json::to_string_pretty(&result).unwrap_or_default();
            // The same value twice: as text, which every client reads, and as
            // `structuredContent`, which a 2025-06-18 client checks against the tool's
            // `outputSchema` (contract 0.39.0, #1677). Sent on every revision, because nothing
            // here varies by protocol version and an older client ignores a key it does not
            // know. The text block stays for that older client.
            json!({"content": [{"type": "text", "text": text}], "structuredContent": result})
        }
        Err(refusal) => {
            let text = refusal.to_string();
            json!({"content": [{"type": "text", "text": text}], "isError": true})
        }
    }
}

/// A failure this server did not expect to reach, such as serialising a report it built.
pub(super) fn internal(e: impl std::fmt::Display) -> Refusal {
    Code::InternalError.refuse(e)
}

// ── the act tier ──────────────────────────────────────────────────────────────

/// The `act` tier's three tools, or `None` for a name that is not one of them.
///
/// # Why this is a separate arm and not three more lines in the match below
///
/// Every read tool takes `&ServerState` and could take `&*state` here. These need the
/// mutable borrow — `propose` and `doubt` write, and a write reloads the snapshot — and
/// returning early keeps that borrow from spanning the read arms. It also puts the whole of
/// what this server may do to a repository in one function, which is the thing a reviewer asks
/// about.
///
/// # What a write may be
///
/// `propose` and `doubt`, and nothing else. RFC-0026's invariant is the licence: *a run
/// authors operational commits directly; every epistemic commit it produces goes to a proposal
/// branch, and nothing merges itself* — and `propose` is the command built to that shape. It
/// drafts `open:`, `withdraw:` and `close:` against a `propose/<head>` branch, never onto the
/// baseline, and a person reviews the branch as commits. `doubt` (RFC-0088) writes one `open:`
/// to a `propose/doubt/<head>` branch under the same invariant, carrying a reader's words
/// where `propose` carries a finding's; [`super::doubt`] holds what it may assert. `cycle`
/// joins the tier and writes nothing at all: RFC-0029 §2.3 puts it here because the tier means
/// *addressed to an agent that can act here*, not *performs a write*, so an agent never reads
/// "here is your next act" from a surface where it cannot act.
///
/// Nothing else is reachable. There is no `merge`, no `run`, no `index-build`, and adding one
/// is a contract event under RFC-0005 rather than an arm in this match.
fn act(
    state: &mut ServerState,
    caller: &super::Caller,
    name: &str,
    args: &Value,
) -> Option<Result<Value, Refusal>> {
    Some(match name {
        "propose" => match super::drafts::propose(state, caller, args) {
            Some(drafted) => drafted,
            None => act_propose(state, args),
        },
        "doubt" => super::doubt::doubt(state, args),
        "cycle" => act_cycle(state),
        _ => return None,
    })
}

/// `propose` over MCP — draft the commits the gate's findings license, onto a branch.
///
/// The CLI's own [`crate::cmd::propose::run`], called with this server's root rather than
/// re-implemented. That is `query`'s rule — a tool is a call into the CLI's traversal, not a
/// second walk — and it matters more here than anywhere it has been applied before: two
/// implementations of what a finding licenses would be two answers to what a tool may write
/// into a knowledge graph, and the disagreement would be invisible until somebody read the
/// branch.
///
/// **`dry_run` defaults to false and `force` is not offered.** A caller that wants the draft
/// without the branch asks for it; a caller that wants to replace an existing `propose/<head>`
/// is asking to discard commits nobody reviewed, and the repair — delete the branch, or merge
/// it — is a person's. The CLI keeps `--force` because a person can see what they are
/// replacing. So the refusal of a branch that already stands is rendered here from
/// [`crate::cmd::propose::write::AlreadyProposed::for_agent`], which names those repairs and
/// not the flag (#2159).
///
/// **The snapshot is reloaded after a write**, so the `get_node` the agent runs next answers
/// from the corpus this call produced. See [`ServerState::reload`] for what that changed about
/// a published promise.
fn act_propose(state: &mut ServerState, args: &Value) -> Result<Value, Refusal> {
    // Not read as absent: that would write a branch for a caller who asked a question.
    if !args["draft"].is_null() {
        return Err(Code::ProposeRefused.refuse(
            "this server writes its branch itself and leaves no drafts, so \
             there is no draft to ask about. Call it without `draft`.",
        ));
    }
    let dry_run = args["dry_run"].as_bool().unwrap_or(false);
    let opts = crate::cmd::propose::Options {
        dry_run,
        // Never from the caller. See above.
        force: false,
        format: crate::report::Format::Json,
    };
    let report = crate::cmd::propose::run(&state.root, &opts).map_err(|e| {
        // The CLI's text for this one ends "re-run with --force", which this tool does not
        // take (#2159). Every other refusal reads the same on both surfaces.
        match e.downcast_ref::<crate::cmd::propose::write::AlreadyProposed>() {
            Some(already) => Code::ProposeRefused.refuse(already.for_agent()),
            None => Code::ProposeRefused.refuse(format!("{e:#}")),
        }
    })?;
    let wrote = report.written.is_some();
    let value = proposed(&report)?;

    // Only where something was written. A dry run and a run with nothing to propose both
    // leave the corpus exactly as it was, and reloading for them would pay the startup cost
    // to arrive at the same snapshot.
    if wrote {
        state
            .reload()
            .map_err(|e| Code::ProposeWroteButReloadFailed.refuse(format!("{e:#}")))?;
    }
    Ok(value)
}

/// A `propose` report as the contract answers it.
pub(super) fn proposed(report: &crate::cmd::propose::ProposeReport) -> Result<Value, Refusal> {
    let mut value = serde_json::to_value(report).map_err(internal)?;
    // The CLI's report says which number licensed a usage question (#1909). The contract's
    // answer has no such field, and what is drafted reads the same without it.
    if let Some(answer) = value.as_object_mut() {
        answer.remove("open_gap_after");
    }
    Ok(value)
}

/// `cycle` over MCP — where this repository is in its loop, and what the next act is.
///
/// [`crate::cmd::cycle::read_cycle`] against this server's root. `strict` is not offered and
/// takes `false`: it is an exit code, and an exit code is a thing a scheduled job reads off a
/// process. There is no process here to exit, and the same report carries the counts a caller
/// would have branched on.
///
/// **The clocks are read live, not from the snapshot**, and the difference is deliberate: a
/// clock is a fact about the working repository — refs in flight, a source's age against
/// today, how far the index is behind HEAD — and none of it is in the corpus `ServerState`
/// loaded. A `cycle` answering from the startup snapshot would tell an agent that a phase it
/// settled this session is still in flight.
fn act_cycle(state: &ServerState) -> Result<Value, Refusal> {
    let report = crate::cmd::cycle::read_cycle(&state.root, false, crate::dates::today_days())
        .map_err(|e| Code::CycleUnreadable.refuse(format!("{e:#}")))?;
    serde_json::to_value(&report).map_err(internal)
}

/// Resolve an id to a node this repository owns.
///
/// Bare ids only. A reference naming a corpus never matches here, which is what keeps a
/// dependency from answering as though it were local.
///
/// **The spellings are [`yidam_core::uri`]'s, not this function's.** This tolerated three that
/// no contract mentioned — a bare id, a trailing `.yml`, and any path ending in
/// `corpus/<class>/<name>` — which is what an absent grammar looks like from the inside
/// (RFC-0032 §1). The parser now answers first and admits strictly more, including the
/// `yidam://` forms. The `ends_with` line stays underneath it as a fallback because the loose
/// path shape is *served* behaviour that no case pins in either direction, and narrowing it
/// silently is the mistake #777 was about; `the_parser_answers_every_shape_the_fallback_used_to`
/// records that it currently catches nothing.
pub(super) fn find_node<'a>(state: &'a ServerState, id: &str) -> Option<&'a super::Node> {
    let reference = yidam_core::uri::parse_reference(id)?;
    if reference.corpus.is_some() {
        return None;
    }
    let path = reference.path.as_str();
    state.node(path).or_else(|| state.node_ending(path))
}

/// The refusal of an id that names no node (#2448), in the CLI's words and under its code.
///
/// `unknown-node` is the code `paths` already answers with and `yidam neighbors` prints, so a
/// client meets one name for one mistake across every tool that takes an id. The hint names a
/// near miss or the nodes a bare name belongs to; failing both, the form an id takes. `deps`
/// says whether an installed dependency's qualified ids are candidates: `get_node` reads one,
/// and `neighbors` refuses to walk one, so offering one there would be offering a refusal.
/// `read_from` names where the caller reads an id, in the vocabulary it was offered: a profile
/// that lists no `retrieve` must not send a caller there.
pub(super) fn unknown_node(state: &ServerState, id: &str, deps: bool, read_from: &str) -> Refusal {
    let qualified: Vec<String> = match deps {
        true => state.dep_nodes.iter().map(|n| n.qualified_id()).collect(),
        false => Vec::new(),
    };
    let ids = state
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .chain(qualified.iter().map(String::as_str));
    let hint = crate::cmd::query::check::unknown_node_hint(id, ids)
        .unwrap_or_else(|| format!("write it as `class/name`, {read_from}"));
    Code::UnknownNode.refuse(format!("`{id}` names no node in this corpus — {hint}"))
}

/// Where a canonical caller reads an id, as [`unknown_node`] names it.
const CANONICAL_IDS: &str = "the id `retrieve` and `list_nodes` return";

/// Resolve an id that may name a dependency's node, as `pkg::class/name`.
///
/// `retrieve` hands back qualified ids, so they have to be usable — an id a client is shown
/// and then cannot fetch is a worse affordance than not surfacing the node at all. Reading
/// one is allowed; it is *citing* one that is not.
///
/// Which corpus a reference names is [`yidam_core::uri`]'s answer now, so a `yidam://<corpus>/…`
/// identifier reaches a dependency the same way `pkg::class/name` does. That is additive: the
/// `id` argument's schema is a string in both cases, and every spelling that resolved before
/// resolves to the same node.
pub(super) fn find_any_node<'a>(state: &'a ServerState, id: &str) -> Option<&'a super::Node> {
    let reference = yidam_core::uri::parse_reference(id)?;
    match &reference.corpus {
        Some(pkg) => state.installed_node(pkg, &reference.path),
        None => find_node(state, id),
    }
}

/// The aliases `n` declares that add a name, as the lint keeps them (RFC-0076 §1, §4).
///
/// Its own `aliases:`, then the values of the properties its class names in
/// `alias_properties:`. A dependency's node is read against no class: its class is its own
/// corpus's, and this server holds only this repository's ontology (RFC-0076 §8), so a
/// dependency node's own `aliases:` is all it is served with.
pub(super) fn node_aliases(state: &ServerState, n: &super::Node) -> Vec<crate::corpus::KeptAlias> {
    let class = n
        .is_local()
        .then(|| state.ontology.iter().find(|c| c.name == n.class))
        .flatten();
    aliases_under(n, class)
}

/// [`node_aliases`], with the node's class in hand.
fn aliases_under(
    n: &super::Node,
    class: Option<&crate::corpus::Class>,
) -> Vec<crate::corpus::KeptAlias> {
    crate::corpus::Node::parse(std::path::PathBuf::new(), n.id.clone(), n.content.clone())
        .kept_aliases(class)
}

/// Each alias as a read serves it: `{"name", "kind"?}`.
fn aliases_json(aliases: &[crate::corpus::KeptAlias]) -> Vec<Value> {
    aliases
        .iter()
        .map(crate::corpus::KeptAlias::to_json)
        .collect()
}

/// A typed path over the graph — #263's half of hybrid anchoring that an agent can reach.
///
/// The whole tool is a call into `cmd::query`, deliberately. Before this, an agent's only
/// traversal was `neighbors`, which chains outbound and inbound edges unconditionally and
/// filters on neither relationship nor direction — so the surface that argues a scan is the
/// wrong shape offered an agent a scan and a flood. Re-implementing the walk here would have
/// been a second answer to what an edge is, and `retrieve`'s own history is the argument
/// against that.
///
/// **`isError` is not set for a rejected query.** A rejection is an answer: it names the step,
/// the code and the near miss, which is exactly what #261 requires an unknown name to produce
/// instead of an empty result. `check_subject` returns its verdict in the payload for the same
/// reason. `isError` stays for a tool that could not run at all.
fn query(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let text = args["query"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("query is required"))?;
    let opts = crate::cmd::query::Options {
        select: match args["select"].as_str() {
            Some(select) => select
                .split(',')
                .map(|f| f.trim().to_string())
                .filter(|f| !f.is_empty())
                .collect(),
            None => crate::cmd::query::Options::default().select,
        },
        limit: args["limit"]
            .as_u64()
            .unwrap_or(crate::cmd::query::DEFAULT_LIMIT as u64)
            .max(1) as usize,
        anchor_k: args["anchor_k"]
            .as_u64()
            .unwrap_or(crate::cmd::query::DEFAULT_ANCHOR_K as u64)
            .max(1) as usize,
    };
    // ── the spanning boundary (#333) ─────────────────────────────────────────
    //
    // `across` defaults to false and a caller that did not ask cannot see a foreign node.
    // The two graphs are separate objects rather than one graph and a flag, so a local call
    // is *incapable* of spanning rather than merely instructed not to — see
    // `ServerState::graph_across`.
    //
    // Asking to span a repository with no dependencies is not an error and is not silently
    // downgraded either: the local graph answers, and `scope` reads `local`, which is the
    // same thing `yidam query --across` reports in that situation. A caller comparing
    // `scope` against what it asked for can tell the difference; one told only that nothing
    // matched could not.
    let graph = match args["across"].as_bool().unwrap_or(false) {
        true => state.graph_across.as_ref().unwrap_or(&state.graph),
        false => &state.graph,
    };
    // The `Retrieval` this server loaded at startup — the same one `retrieve` answers from,
    // so the two can never report different reasons for the same degradation. That sharing is
    // the one refactor RFC-0018 asked for, and this is the call site it was asked for.
    // The dependency set read at startup, never `tonpa.lock` now (#1995). A spanning graph
    // already reads its dependencies' nodes, so it has no `elsewhere` to offer.
    let installed = match graph.across.is_empty() {
        true => state.installed(),
        false => Vec::new(),
    };
    let ctx = crate::cmd::query::Context::served(graph, Some(&state.retrieval), installed);
    let report = crate::cmd::query::run_on(&ctx, text, &opts);
    // **Nothing translates the code, so the roster is what holds it frozen.** This function
    // serialises the CLI's report verbatim, which is the right shape — a second answer to
    // what a rejection is would be the `retrieve` mistake again — and it means `rejected.code`
    // is whatever `cmd::query` wrote. That is how the contract and the server diverged for
    // nine versions. The contract gate compares the two lists; this compares the value on the
    // way out, so a code added to `check` and not to `code::SURFACED` fails here rather than
    // reaching a client with no arm for it. `run_on` cannot reach the revision-only codes
    // today — it is not the `--at` path — and that is precisely what this is here to keep true.
    debug_assert!(
        report
            .rejected
            .as_ref()
            .is_none_or(|r| crate::cmd::query::check::code::SURFACED.contains(&r.code)),
        "`query` answered `{:?}`, which the contract does not freeze",
        report.rejected.as_ref().map(|r| r.code)
    );
    // The same, one field over. `diagnostics` is where the revision-only vocabulary would
    // leak from if `run_on` ever grew a history path: `ontology-moved` is emitted by `at`,
    // is not frozen, and would arrive here reading as an ordinary note about a query that
    // ran. Both halves are checked, because a `level` outside the two is the same defect —
    // an `error` on the field that exists to say the query was not refused.
    debug_assert!(
        report.diagnostics.iter().all(|d| {
            crate::cmd::query::check::diagnostic_code::SURFACED.contains(&d.code)
                && crate::cmd::query::check::level::FROZEN.contains(&d.level)
        }),
        "`query` reported a diagnostic the contract does not freeze: {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| (d.level, d.code))
            .collect::<Vec<_>>()
    );
    serde_json::to_value(&report).map_err(internal)
}

/// The typed paths between two nodes (#1225): `yidam query --paths`, as a tool.
///
/// The CLI's own function, serialised verbatim, for the reason `query` gives above. Every
/// path in the answer has already been run through `query`'s checker and executor on this same
/// graph, so a caller that sends one back gets the target in the answer.
///
/// **Local only, and no `across`.** A hop never crosses corpora, so a chain between two nodes
/// never leaves the corpus it started in, and a foreign id answers `unknown-node`.
fn paths(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    use crate::cmd::query::{check::code, paths};

    let from = args["from"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("from is required"))?;
    let to = args["to"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("to is required"))?;
    let max_hops = args["max_hops"]
        .as_u64()
        .unwrap_or(paths::DEFAULT_MAX_HOPS as u64)
        .max(1) as usize;
    let limit = args["limit"]
        .as_u64()
        .unwrap_or(paths::DEFAULT_LIMIT as u64)
        .max(1) as usize;
    let report = paths::run_on(&state.graph, from, to, max_hops, limit);
    // The same guard `query` keeps on its way out, over the two code fields this report has.
    debug_assert!(
        report
            .rejected
            .as_ref()
            .is_none_or(|r| code::PATHS_SURFACED.contains(&r.code)),
        "`paths` answered `{:?}`, which the contract does not freeze",
        report.rejected.as_ref().map(|r| r.code)
    );
    debug_assert!(
        report
            .withheld
            .iter()
            .filter_map(|w| w.code)
            .all(|c| code::SURFACED.contains(&c)),
        "`paths` withheld a path for a code `query`'s contract does not freeze"
    );
    serde_json::to_value(&report).map_err(internal)
}

/// What a query would cost, before paying for it (#284).
///
/// Returns no rows, which is the whole asymmetry: the traversal costs this server what an
/// answer costs, and costs the caller a few hundred bytes. The walk happens **once** — the
/// pack figure is derived from the same report rather than from a second run, because a quote
/// that resolved the similarity anchor twice would charge double for the thing it exists to
/// call affordable.
fn estimate(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let text = args["query"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("query is required"))?;
    let opts = crate::cmd::estimate::Options {
        select: match args["select"].as_str() {
            Some(select) => select
                .split(',')
                .map(|f| f.trim().to_string())
                .filter(|f| !f.is_empty())
                .collect(),
            None => crate::cmd::estimate::Options::default().select,
        },
        limit: args["limit"]
            .as_u64()
            .unwrap_or(crate::cmd::query::DEFAULT_LIMIT as u64)
            .max(1) as usize,
        budget: args["budget"].as_u64().map(|b| b as usize),
        anchor_k: args["anchor_k"]
            .as_u64()
            .unwrap_or(crate::cmd::query::DEFAULT_ANCHOR_K as u64)
            .max(1) as usize,
    };
    let ctx =
        crate::cmd::query::Context::served(&state.graph, Some(&state.retrieval), state.installed());
    serde_json::to_value(crate::cmd::estimate::run_on(&ctx, text, &opts)).map_err(internal)
}

/// A context pack for one goal (#282).
///
/// Answers from the same `Graph` and the same `Retrieval` as `query` and `retrieve`, so the
/// three can never come to disagree about what this corpus holds or about why retrieval is
/// degraded. That sharing is the whole reason the state is loaded once at startup.
fn pack(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let text = args["query"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("query is required"))?;
    let opts = crate::cmd::pack::Options {
        // Absent means unbounded, and there is no default. A server that picked one would
        // truncate the first pack a caller ever asked for, and report it honestly — which is
        // still a caller getting less than it asked for without having asked for less.
        budget: args["budget"].as_u64().map(|b| b as usize),
        anchor_k: args["anchor_k"]
            .as_u64()
            .unwrap_or(crate::cmd::query::DEFAULT_ANCHOR_K as u64)
            .max(1) as usize,
    };
    let ctx =
        crate::cmd::query::Context::served(&state.graph, Some(&state.retrieval), state.installed());
    serde_json::to_value(crate::cmd::pack::run_on(&ctx, text, &opts)).map_err(internal)
}

pub(super) fn get_node(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let id = args["id"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("id is required"))?;
    let node =
        find_any_node(state, id).ok_or_else(|| unknown_node(state, id, true, CANONICAL_IDS))?;
    Ok(node_answer(node, &node_aliases(state, node)))
}

/// `get_node`'s answer for one of this repository's nodes, from its file and its class's.
///
/// What `yidam show` prints without loading a server (#2685): over 64,000 nodes the load took
/// half a minute and the answer needs two files. `None` is not a refusal. It is an id this
/// cannot settle alone — a dependency's, a misspelled one, a looser spelling, a node whose class
/// file cannot be read — and the caller asks the tool, which can. The answer is [`node_answer`]'s either way.
pub(crate) fn get_one(root: &std::path::Path, id: &str) -> Option<Value> {
    let reference = yidam_core::uri::parse_reference(id)?;
    if reference.corpus.is_some() {
        return None;
    }
    let corpus_dir = crate::paths::yidam_corpus_dir(root);
    let node =
        crate::model::corpus_node(&crate::model::one_instance(&corpus_dir, &reference.path)?);
    let class = crate::model::one_class(&corpus_dir, &node.class).ok()?;
    Some(node_answer(&node, &aliases_under(&node, class.as_ref())))
}

fn node_answer(node: &super::Node, aliases: &[crate::corpus::KeptAlias]) -> Value {
    json!({
        "id": node.qualified_id(),
        "origin": node.origin,
        "class": node.class,
        "label": node.label,
        "description": node.description,
        "content": node.content,
        "links": node.links.iter().map(|(target, rel)| json!({
            "target": target,
            "relationship": rel,
        })).collect::<Vec<_>>(),
        // The other names the node goes by, as the lint keeps them (contract 0.45.0,
        // RFC-0076 §5). Always present: an empty list says the node declares none.
        "aliases": aliases_json(aliases),
    })
}

fn neighbors(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let id = args["id"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("id is required"))?;
    let depth = args["depth"].as_u64().unwrap_or(1).max(1) as usize;
    // A qualified id names a dependency's node. `retrieve` and `get_node` will both answer
    // for one; traversal will not, and the difference is the whole boundary — an edge is a
    // claim, and this repository has asserted none into a corpus it merely installed. Say
    // that, rather than reporting a node that demonstrably exists as missing.
    // The third of three places that asked "does this name a dependency?" in its own words.
    // One parser answers it now, so a `yidam://<corpus>/…` identifier is refused here for the
    // same reason `pkg::class/name` is, rather than being read as a local id with an odd name.
    if yidam_core::uri::parse_reference(id).is_some_and(|r| r.corpus.is_some()) {
        return Err(Code::CrossesCorpus.refuse(format!(
            "`{id}` belongs to an installed dependency, and traversal does not \
             cross corpus boundaries. Read it with get_node, or search it with retrieve."
        )));
    }
    let start =
        find_node(state, id).ok_or_else(|| unknown_node(state, id, false, CANONICAL_IDS))?;

    // The traversal itself lives in `cmd::graph`, in the light build, because `yidam
    // neighbors` and the editor's neighbourhood view have to answer this the same way.
    // It used to live here — behind the heavy `index` feature — where nothing else could
    // reach it.
    let edges: Vec<(String, String, String)> = state
        .nodes
        .iter()
        .flat_map(|n| {
            n.links
                .iter()
                .map(move |(target, rel)| (n.id.clone(), target.clone(), rel.clone()))
        })
        .collect();

    let found: Vec<Value> = crate::cmd::graph::walk_neighbors(&edges, &start.id, depth)
        .into_iter()
        .map(|hit| {
            let (label, description) = state
                .node(&hit.id)
                .map(|n| (n.label.clone(), n.description.clone()))
                .unwrap_or_default();
            json!({
                "id": hit.id,
                "label": label,
                "description": description,
                "relationship": hit.relationship,
                "direction": hit.direction,
                "depth": hit.depth,
            })
        })
        .collect();

    Ok(json!({"id": start.id, "neighbors": found}))
}

/// The tool form of `yidam://corpus/<class>`.
///
/// Core rather than optional so a tools-only server is first-class — one with no MCP
/// resource channel at all should still be able to answer "what is in this corpus" without
/// its callers learning a second access pattern.
///
/// **Bounded, as every other list is (#2449).** `limit` (default [`LIST_LIMIT`]) and `offset`
/// page through the matching nodes in corpus order, which the walk sorts, so a page read twice
/// against one commit is the same page. `total` is the count before either, and `next_offset`
/// is where the next page starts, or null on the last one: a caller told `here are 50 of 212`
/// can ask for the rest, and one told `here are 50` cannot know to.
///
/// **A description is its first paragraph unless `descriptions: "whole"` asks for all of it.**
/// The list answers *what is in this corpus*, and `get_node` serves a node whole. The cut is
/// at the author's own boundary, the first blank line, and the paragraph's hard wraps are
/// folded to one line, so a claim tag closing that paragraph stays with it.
fn list_nodes(state: &ServerState, args: &Value) -> Value {
    let (class, resolved_from) = class_argument(state, args);
    let class = class.as_deref();
    let limit = args["limit"].as_u64().map_or(LIST_LIMIT, |n| n as usize);
    let offset = args["offset"].as_u64().map_or(0, |n| n as usize);
    let whole = args["descriptions"].as_str() == Some("whole");
    let matching: Vec<&super::Node> = state
        .nodes
        .iter()
        .filter(|n| class.is_none_or(|c| n.class == c))
        .collect();
    let total = matching.len();
    let nodes: Vec<Value> = matching
        .iter()
        .skip(offset)
        .take(limit)
        .map(|n| {
            json!({
                "id": n.id,
                "class": n.class,
                "label": n.label,
                "description": if whole {
                    n.description.clone()
                } else {
                    first_paragraph(&n.description)
                },
            })
        })
        .collect();
    let returned = nodes.len();
    let next = offset.saturating_add(returned);
    json!({
        "nodes": nodes,
        "returned": returned,
        "total": total,
        "next_offset": (next < total).then_some(next),
        "class_resolved_from": resolved_from,
    })
}

/// How many nodes `list_nodes` returns when no `limit` is given, as `claims` and `query` do.
const LIST_LIMIT: usize = 50;

/// A description's first paragraph, its line breaks folded to single spaces.
fn first_paragraph(description: &str) -> String {
    description
        .trim()
        .lines()
        .map(str::trim)
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A filtering tool's `class` argument, resolved (RFC-0076 §5): the class to filter by, and
/// the argument as given when it reached that class through an alias.
///
/// `list_nodes` and `claims` have no rejection channel, so an argument that names no class —
/// or an alias two classes share — filters by the argument as written, which matches nothing.
/// That is what both did before aliases existed.
fn class_argument(state: &ServerState, args: &Value) -> (Option<String>, Option<String>) {
    let Some(arg) = args["class"].as_str() else {
        return (None, None);
    };
    match super::absence::resolve_class(state, arg) {
        super::absence::ClassArg::Class(c) => (Some(c.name), c.from),
        _ => (Some(arg.to_string()), None),
    }
}

/// Every open question the corpus holds — the node ones, and the edges (#857).
///
/// **An open edge is a question in its own right and is listed as one.** Folding it into the
/// node that authors it was the alternative, and it answers the wrong question: a node may
/// author a dozen edges, and *this node has an open question somewhere* does not tell a reader
/// which assertion is unsettled. The triple is the label, because the triple is the statement —
/// `agent-conduct.md` says so in as many words.
///
/// `scope` is on every entry, node and edge alike, so a consumer tells them apart by reading a
/// field rather than by noticing that `relationship` is absent.
fn open_questions(state: &ServerState) -> Value {
    let mut questions: Vec<Value> = Vec::new();
    for n in &state.nodes {
        let path = format!(".yidam/corpus/{}.yml", n.id);
        if has_open_claim(state, n) {
            let mut entry = json!({
                "id": n.id,
                "label": n.label,
                "path": path,
                "scope": "node",
            });
            with_terminal(
                &mut entry,
                &crate::claims::Terminal::of_node(
                    &n.label,
                    &n.content,
                    state.claim_fields.for_class(&n.class),
                ),
            );
            questions.push(entry);
        }
        for claim in crate::claims::edge_claims(&n.content) {
            if claim.standing != "open" {
                continue;
            }
            let terminal = crate::claims::Terminal::of_edge(&claim);
            let mut entry = json!({
                "id": n.id,
                "label": claim.text,
                "path": path,
                "scope": "edge",
                "relationship": claim.relationship,
                "target": claim.target,
            });
            with_terminal(&mut entry, &terminal);
            questions.push(entry);
        }
    }
    // Asks are listed beside the questions and never among them (#1486). An ask is a question
    // this repository has of a corpus it depends on, settled on the far side; folding it into
    // `open_questions` would count it as one the corpus itself raises. The CLI's own function,
    // not a second reading of `.yidam/asks/`, so `open-questions --format json` and this tool
    // cannot disagree about which asks are open.
    let asks = crate::cmd::corpus::open_asks(&state.root);
    json!({"open_questions": questions, "asks": asks})
}

/// `unanswerable` and `reasons` on an entry, each only when present (RFC-0061, contract 0.35.0).
///
/// Absent rather than null, as `open-questions --format json` writes them, so a client older
/// than 0.35.0 meets no field on an entry with no terminal claim.
fn with_terminal(entry: &mut Value, terminal: &crate::claims::Terminal) {
    if let (Value::Object(map), Ok(Value::Object(extra))) = (entry, serde_json::to_value(terminal))
    {
        map.extend(extra);
    }
}

// ── assertions, not documents (contract 0.5.0) ────────────────────────────────

/// The claims a corpus makes, with the standing each is made at.
///
/// Every other tool here returns a node. The unit of assertion is not the node — a node is
/// 2–10 sentences by the model's own rule, so an agent asking what is known about something
/// pays node-sized tokens for a claim-sized answer and learns the standing only if the tag
/// survived into the prose it was handed.
///
/// Extraction is [`crate::claims::claims_in_node`], the list form of the counter every
/// report already routes through — and deliberately not the SDK's `extract_claims`, which
/// is a line-oriented parser for the markdown node model and reads `class: gage` as a claim
/// over a YAML instance. The two are held equal per tag by a unit test.
///
/// **Local nodes only.** A dependency's assertions are its corpus's; composition is
/// retrieval-only and `retrieve` is where a foreign node is reachable, marked with `origin`.
fn claims(state: &ServerState, args: &Value) -> Value {
    let want_standing = args["standing"].as_str();
    let (want_class, resolved_from) = class_argument(state, args);
    let want_class = want_class.as_deref();
    // Once, not at every node. An id that names nothing matches none.
    let want_node = args["node"]
        .as_str()
        .map(|id| find_node(state, id).map(|n| n.id.as_str()));
    let k = args["k"].as_u64().unwrap_or(50) as usize;

    let mut all = Vec::new();
    for node in state.nodes.iter().filter(|n| n.is_local()) {
        if want_class.is_some_and(|c| c != node.class) {
            continue;
        }
        if want_node.is_some_and(|id| id != Some(node.id.as_str())) {
            continue;
        }
        let fields = state.claim_fields.for_class(&node.class);
        let node_and_edge = crate::claims::claims_in_node(&node.content, fields)
            .into_iter()
            .chain(crate::claims::edge_claims(&node.content));
        for claim in node_and_edge {
            if want_standing.is_some_and(|s| s != claim.standing) {
                continue;
            }
            all.push(json!({
                // A node-scoped standing has no sentence of its own — the subject is the
                // node, so the node is what a reader needs to see. `property` says where
                // the standing came from either way.
                //
                // An edge's is the triple, which `agent-conduct.md` already treats as a
                // sentence: `a →[requires]→ b` asserts that a requires b as flatly as one
                // would. `relationship` and `target` carry the halves for a consumer that
                // wants the graph rather than the prose.
                "text": match claim.scope {
                    crate::claims::ClaimScope::Node => node.label.clone(),
                    crate::claims::ClaimScope::Statement
                    | crate::claims::ClaimScope::Edge => claim.text.clone(),
                },
                "standing": claim.standing,
                // The scope the tag carries, when it carries one — `as proposed`, `for the
                // snapshot`. Free text and no vocabulary (RFC-0031): the corpora already write
                // it in the bracket, and 38 claims across them were served as nothing at all
                // until the counter learned to read it. Absent on a bare tag, which is most.
                "qualifier": claim.qualifier,
                "scope": claim.scope,
                "property": claim.property,
                "relationship": claim.relationship,
                "target": claim.target,
                "node": node.id,
                "class": node.class,
                "sources": state.citations.get(&node.id).cloned().unwrap_or_default(),
                // The decision records the node rests on (#2387), which `sources` does not
                // count (RFC-0091 §4). Always present, so `[]` says none and not "not asked".
                "decisions": state.decisions_rested_on.get(&node.id).cloned().unwrap_or_default(),
            }));
        }
    }

    // `total` before `k`, always. "Here are 5 claims" and "here are 5 of 41" license
    // different next actions, and only the second lets an agent decide to spend more.
    let total = all.len();
    all.truncate(k);
    json!({
        "claims": all,
        "returned": all.len(),
        "total": total,
        "class_resolved_from": resolved_from,
    })
}

/// What a class declares it may link to.
///
/// Asked before writing a link rather than discovered from a failing gate — which is the
/// whole difference between a practice an agent complies with by remembering and one it
/// complies with by asking.
///
/// **The class is its filename.** `load_classes` keys by the `<class>.ont.yml` stem and
/// `unknown-class` compares an instance's `class:` against the set of stems, so the stem is
/// what governs; answering from the file's own `class:` field would license edges for a
/// class no instance belongs to.
fn licensed_edges(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let want = args["class"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("class is required"))?
        .trim()
        .trim_end_matches(".ont.yml");

    // By name, else by alias (RFC-0076 §5). An alias two classes share names neither.
    let (want, resolved_from) = match super::absence::resolve_class(state, want) {
        super::absence::ClassArg::Class(c) => (c.name, c.from),
        super::absence::ClassArg::Ambiguous(owners) => {
            return Err(Code::UnknownClass.refuse(super::absence::ambiguous_message(want, &owners)));
        }
        super::absence::ClassArg::Unknown => (want.to_string(), None),
    };
    let want = want.as_str();
    let Some((name, class)) = state.classes.iter().find(|(n, _)| n == want) else {
        return Err(Code::UnknownClass.refuse(format!(
            "no class `{want}` — this corpus declares: {}",
            state
                .classes
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };
    // A class file that does not parse has declared nothing anyone could read, which is not
    // the same as declaring no edges: answering "has said nothing" would read a broken gate
    // as a silent class (#1636).
    let class = class.as_ref().map_err(|reason| {
        Code::ClassUnreadable.refuse(format!(
            "`{name}.ont.yml` does not parse ({reason}), so what `{name}` \
             may link to cannot be read. `yidam lint` reports it as malformed-yaml."
        ))
    })?;

    // Every declared edge, both directions. An edge is documented from both ends and the
    // licensing check ignores direction, so filtering to `out` would answer a question the
    // gate does not ask.
    //
    // A review is filed under the CLI reader's reading of the edge (`review::declarations`),
    // and yidam-core's differs on a `target` that is not a string: it holds `""` where the
    // CLI holds `42`. So the review is asked for with the CLI's edge at the same position.
    // Both read one list in order; were they ever to disagree on its length, no edge is
    // paired and none carries a review (#2100).
    let written = state
        .ontology
        .iter()
        .find(|c| c.name == *name)
        .map(|c| c.edges.as_slice())
        .filter(|w| w.len() == class.edges.len())
        .unwrap_or_default();
    let reviews = state.reviews().of(name);
    let edges: Vec<Value> = class
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut edge = json!({
                "relationship": e.relationship,
                // An empty target licenses ANY target class, rather than none.
                "target": if e.target.is_empty() { Value::Null } else { json!(e.target) },
                "direction": e.direction,
                "description": e.description,
            });
            // The bound as written, only when the edge declares one (RFC-0072 §6). Absent
            // rather than null, so an edge that declares none answers as it did before the key
            // existed. Whether it bounds anything is `edge-cardinality-invalid`'s answer, so a
            // value outside the four is still shown; one that is not a string reads as absent,
            // as every reader of the key reads it (RFC-0072 §2). yidam-core's reader holds
            // both as an empty string, which no bound is spelled as.
            if !e.cardinality.is_empty() {
                edge["cardinality"] = json!(e.cardinality);
            }
            // `true` when the edge declares `acyclic: true`, the group's name when it names one
            // (#2382), and absent otherwise, never `false`, so an edge that declares nothing
            // answers as it did before (RFC-0089 §4).
            if !e.acyclic_group.is_empty() {
                edge["acyclic"] = json!(e.acyclic_group);
            } else if e.acyclic {
                edge["acyclic"] = json!(true);
            }
            // Who wrote the declaration, as history reads it (RFC-0078 §5): absent, never null,
            // where history cannot say. Retrieval does not read it (§6).
            if let Some(review) = written
                .get(i)
                .zip(reviews)
                .and_then(|(w, r)| r.edge(&w.relationship, &w.target, w.direction.as_deref()))
            {
                edge["review"] = json!(review);
            }
            edge
        })
        .collect();

    // Silence is not a contract, and the two answers are opposite. A client that read an
    // empty list as "may link to nothing" would report every instance in a corpus whose
    // ontology is not filled in.
    let note = if edges.is_empty() {
        format!(
            "`{name}` declares no edges, so it has said nothing about what it may link to — \
             the gate does not check its links. This is not the same as licensing nothing."
        )
    } else {
        format!(
            "`{name}` licenses these {} relationship(s). Licensing applies to edges between \
             instances: the `instance-of` link to `../{name}.ont.yml` and a citation into \
             the catalog are not relationships and no class declares them.",
            edges.len()
        )
    };

    // The class's own other names, as the lint keeps them (contract 0.45.0): the class
    // listing an agent reads before writing a link is where it learns them.
    let aliases = state
        .ontology
        .iter()
        .find(|c| &c.name == name)
        .map(|c| aliases_json(&c.kept_aliases()))
        .unwrap_or_default();

    Ok(json!({
        "class": name,
        "declares_edges": !edges.is_empty(),
        "edges": edges,
        "note": note,
        "aliases": aliases,
        "class_resolved_from": resolved_from,
    }))
}

/// Whether a commit subject is in the closed vocabulary, before the commit is written.
///
/// Calls the function `yidam vocabulary --check` calls, and serializes what it returns.
/// Rebuilding the verb parse here would be its fourth copy and would lose the scope-suffix
/// rule, which is the one that catches the common mistake. That includes reading the
/// repository the way `--check` does — a merge in progress, a staged change that touches
/// only `[object]` paths — so the two never give one subject two verdicts (#1518).
///
/// **Never an error.** An unrecognized verb is a finding in the payload: the gate reports it
/// at warn severity because history cannot be rewritten to fix a verb, and a tool that
/// failed harder than the gate would assert a verdict nobody agreed to.
fn check_subject(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let subject = args["subject"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("subject is required"))?;
    let checked = crate::cmd::vocabulary::check_subject_at(&state.root, subject);
    let mut out = serde_json::to_value(&checked).map_err(internal)?;
    // The closed list travels with the verdict, so a caller that got it wrong can correct
    // without a second call — which is the point of asking before the act.
    out["vocabulary"] = json!(crate::cmd::vocabulary::vocabulary_verbs());
    Ok(out)
}

/// Whether a `cites:` into a dependency would hold, before it is written (#357).
///
/// # The gap this closes
///
/// RFC-0019 made `cites:` a field of a node and #266 made a citation into a dependency
/// verifiable — by four checks that all run at `lint` time, which is to say *after* the
/// citation has been written into a file and committed to. The surfaces that make a foreign
/// node reachable are exactly the ones that make a bad citation easy to write: `retrieve`
/// answers from a dependency, `get_node` reads one out of it, and #333 gave `query` the
/// dependency set — and none of them says whether leaning on what they returned would stand.
/// A `span:` in particular is a claim about text that no read-tool checks.
///
/// # It calls the checks' own predicate
///
/// [`citations::findings`] is the function the four checks are filters over, so this cannot
/// come to disagree with the gate about what a citation is. That is the same argument `query`
/// makes for being a call into `cmd::query` rather than a second traversal, and the argument
/// `retrieve`'s history makes against a second copy of anything.
///
/// # Never an error
///
/// A citation that will not hold is a verdict in the payload, exactly as `check_subject`
/// returns an unrecognized verb. `isError` stays for a tool that could not run — and this one
/// can always run, because a server that could not answer declines the tool by name at the
/// `dependencies` capability instead of guessing here.
///
/// `package` is required and `node` is not, which is a distinction rather than an oversight.
/// Without a package there is no question — nothing names a corpus to check against. Without
/// a node there is still a question, and its answer is a finding the gate would also give,
/// so it comes back as one.
fn check_citation(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    use crate::cmd::lint::citations;

    let field = |name: &str| args[name].as_str().map(str::to_string);
    let package =
        field("package").ok_or_else(|| Code::InvalidArgument.refuse("package is required"))?;
    let cite = crate::parse::ExternalCitation {
        package: Some(package),
        node: field("node"),
        commit: field("commit"),
        tag: field("tag"),
        span: field("span"),
    };

    let findings = citations::findings(&cite, &state.dependencies);
    // What the four severities mean for a caller about to act: any finding at all means the
    // citation is not clean, and an Error-severity one means the gate goes red. A pin that has
    // moved and an unpinnable path dependency are both worth saying and neither blocks, so a
    // caller that read only `holds` would over-report and one that read only `gates` would
    // write a citation it was told about.
    let gates = findings
        .iter()
        .any(|f| f.severity == crate::cmd::lint::model::Severity::Error);
    let rendered: Vec<Value> = findings
        .iter()
        .map(|f| {
            json!({
                "check": f.check,
                "severity": f.severity.as_str(),
                "message": f.message,
            })
        })
        .collect();

    Ok(json!({
        "citation": {
            "package": cite.package,
            "node": cite.node,
            "commit": cite.commit,
            "tag": cite.tag,
            "span": cite.span,
        },
        "holds": findings.is_empty(),
        "gates": gates,
        "findings": rendered,
        // The installed set travels with the verdict, for `check_subject`'s reason: a caller
        // that got it wrong can correct without a second call. `pin` is the part that cannot
        // be learned any other way over this surface — it is the value a correct `commit:`
        // must carry, and an agent that had to guess it would write
        // `external-citation-pin-moved` into the corpus on its first try.
        "dependencies": state
            .dependencies
            .iter()
            .map(|(name, dep)| json!({
                "package": name,
                "pin": dep.pin,
                "kind": match dep.kind {
                    crate::deps::DependencyKind::Fetched => "fetched",
                    crate::deps::DependencyKind::Path => "path",
                },
            }))
            .collect::<Vec<Value>>(),
    }))
}

/// The three evidence tags, what each means, and how each may be written.
///
/// Tens of tokens instead of a prose file held in context every session. The prose stays
/// where the reasoning lives; this is the content.
fn claim_tags() -> Value {
    let tags: Vec<Value> = crate::claims::TAG_MEANINGS
        .iter()
        .map(|(bare, bracketed, meaning)| {
            json!({
                "standing": bare,
                // Both spellings, because both are accepted — and they are accepted in
                // different places, which is the part worth saying.
                "in_prose": bracketed,
                "in_property": [bare, bracketed],
                "meaning": meaning,
            })
        })
        .collect();
    json!({
        "tags": tags,
        "note": "In prose, only the bracketed token is scanned — a bare `open` in a sentence \
                 is a word. In a property the class declared `type: claim`, both spellings \
                 are read. Write the tag alone and put any citation beside it: \
                 `[verified — Pearl 2009]` matches nothing and is counted as no claim at \
                 all, so it looks tagged to a reader and reads as bare assertion to every \
                 tool.",
    })
}

/// The handshake's `instructions` (contract 0.42.0): the contract's own top-level string,
/// verbatim. One constant for every corpus and tier — it points at `capabilities.yidam`
/// rather than restating it.
#[expect(
    clippy::expect_used,
    reason = "`instructions` is a required string in the compiled-in contract, which the conformance tests check; an empty fallback would send every client a blank handshake and fail nothing"
)]
pub(crate) fn instructions() -> &'static str {
    contract()["instructions"]
        .as_str()
        .expect("the compiled-in contract carries a top-level `instructions` string")
}

/// The handshake's `instructions` on a canonical server: [`instructions`], and where `--tools`
/// or `[serve] tools` narrowed what it serves, one sentence naming what is left (contract
/// 0.57.0, #2442). The contract's string names tools a narrowed server refuses, and the
/// sentence is how a client learns which, without a refusal per tool.
pub(crate) fn instructions_served(state: &ServerState) -> String {
    match &state.tools {
        None => instructions().to_string(),
        Some(tools) => format!(
            "{} This server was started to serve only {}, which `capabilities.yidam.tools` \
             lists: every other tool named here is refused with `not-in-profile`.",
            instructions(),
            super::profile::names_sentence(tools)
        ),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::BTreeSet;

    use super::super::tests::test_state;
    use super::*;

    /// The id the vector arm hands back is the id `get_node` takes.
    ///
    /// `retrieve` finds and `get_node` reads; the handle between them was on the degraded
    /// keyword path and absent from the semantic one, so a corpus that had done the work of
    /// building an index got results it could not follow (#425).
    ///
    /// This asserts the resolution, not the wiring: the vector arm is `--features
    /// vector-read` and its search loads model weights, so an end-to-end call is neither
    /// compiled by a pull request nor runnable without a download. What the arm now does is
    /// hand `VectorRow::path` to `find_node` and take `qualified_id`, and `find_node` is what
    /// `get_node` resolves with — so the round trip holds if this path form resolves at all.
    /// That tolerance existed and was undeclared; #425 is what made it load-bearing.
    #[test]
    fn an_index_row_path_resolves_to_the_id_get_node_takes() {
        let mut state = test_state();
        let node = state.nodes.first().expect("the fixture corpus has a node");
        let id = node.id.clone();

        // The shape `index_rows` yields, which is what the vector arm passes in.
        let row_path = format!(".yidam/corpus/{id}.yml");
        let resolved = find_node(&state, &row_path).map(|n| n.qualified_id());
        assert_eq!(
            resolved.as_deref(),
            Some(id.as_str()),
            "an index row path did not resolve; the vector arm would emit a null id"
        );

        // And what it resolves to is fetchable, which is the whole affordance.
        let fetched = call_ok(
            &mut state,
            "get_node",
            serde_json::json!({"id": resolved.unwrap()}),
        );
        assert_eq!(fetched["id"], id);
    }

    /// `&mut`, because `call` is: RFC-0029's write tier reloads the snapshot behind one
    /// dispatch arm. Every call in this module is a read tool and none of them reaches it.
    pub(in super::super) fn call_ok(state: &mut ServerState, name: &str, args: Value) -> Value {
        let result = call(state, name, &args);
        assert!(
            result["isError"].as_bool() != Some(true),
            "tool {name} errored: {result}"
        );
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    // ── structured results (contract 0.39.0, #1677) ───────────────────────────

    /// A result carries `structuredContent`, and it is the value the text block renders.
    ///
    /// Two renderings of one answer, so a client reading either reads the same thing.
    #[test]
    fn a_result_carries_structured_content_equal_to_its_text() {
        let mut state = test_state();
        let result = call(&mut state, "list_nodes", &json!({}));
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(result["structuredContent"].is_object(), "{result}");
        assert_eq!(result["structuredContent"], text);
    }

    /// An error carries none. `outputSchema` describes a result, and a refusal is not one.
    #[test]
    fn an_error_carries_no_structured_content() {
        let mut state = test_state();
        let result = call(&mut state, "get_node", &json!({"id": "no/such-node"}));
        assert_eq!(result["isError"], true, "{result}");
        assert!(result.get("structuredContent").is_none(), "{result}");
    }

    /// Every listed tool advertises the contract's `outputSchema`, and it is an object schema.
    ///
    /// The 2025-06-18 revision requires `type: object` at the root of an output schema.
    #[test]
    fn every_listed_tool_advertises_its_contract_output_schema() {
        let state = test_state();
        let listed = list(&state);
        let tools = listed["tools"].as_array().unwrap();
        assert!(!tools.is_empty());
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let frozen = contract()["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap();
            assert_eq!(tool["outputSchema"]["type"], "object", "{name}");
            assert_eq!(tool["outputSchema"], frozen["outputSchema"], "{name}");
        }
    }

    /// The text of the tool error `name` answers `args` with.
    fn checked_text(name: &str, args: &Value) -> Result<(), String> {
        check_arguments(name, args).map_err(|refusal| refusal.to_string())
    }

    fn refusal(name: &str, args: Value) -> String {
        let result = call(&mut test_state(), name, &args);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// An id one edit from a node's is answered with that node's id (#2448).
    #[test]
    fn an_unknown_id_names_its_near_miss() {
        assert_eq!(
            refusal("get_node", json!({"id": "concept/traversl"})),
            "unknown-node: `concept/traversl` names no node in this corpus — did you mean \
             `concept/traversal`?"
        );
    }

    /// A bare name is answered with the id it belongs to, and a dependency's node counts for
    /// `get_node`, which reads one, and not for `neighbors`, which refuses to walk one.
    #[test]
    fn a_bare_name_is_answered_with_the_ids_that_carry_it() {
        assert_eq!(
            refusal("get_node", json!({"id": "traversal"})),
            "unknown-node: `traversal` names no node in this corpus — an id is `class/name`, \
             and `concept/traversal` is the one node named `traversal`"
        );
        assert_eq!(
            refusal("get_node", json!({"id": "knowledge-graph"})),
            "unknown-node: `knowledge-graph` names no node in this corpus — an id is \
             `class/name`, and 2 nodes are named `knowledge-graph`: `concept/knowledge-graph`, \
             `upstream::concept/knowledge-graph`"
        );
        assert_eq!(
            refusal("neighbors", json!({"id": "knowledge-graph"})),
            "unknown-node: `knowledge-graph` names no node in this corpus — an id is \
             `class/name`, and `concept/knowledge-graph` is the one node named `knowledge-graph`"
        );
    }

    /// With nothing near it, the refusal says what an id looks like and where to read one.
    #[test]
    fn an_id_near_nothing_is_told_the_form() {
        assert_eq!(
            refusal("get_node", json!({"id": "nothing/here"})),
            "unknown-node: `nothing/here` names no node in this corpus — write it as \
             `class/name`, the id `retrieve` and `list_nodes` return"
        );
    }

    /// Every required argument the contract declares, left out, is refused with the frozen
    /// `invalid-argument:` code (contract 0.54.0) — or, where a tool is unbacked here or writes,
    /// with the code its own note freezes.
    #[test]
    fn every_required_argument_left_out_is_an_invalid_argument() {
        let mut checked = 0;
        for tool in contract()["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let Some(required) = tool["inputSchema"]["required"].as_array() else {
                continue;
            };
            if required.is_empty() {
                continue;
            }
            let text = refusal(name, json!({}));
            if [
                "capability-not-supported",
                "propose-refused",
                "doubt-refused",
            ]
            .iter()
            .any(|code| text.starts_with(code))
            {
                continue;
            }
            let key = required[0].as_str().unwrap();
            assert_eq!(
                text,
                format!("invalid-argument: {key} is required"),
                "{name}"
            );
            checked += 1;
        }
        assert!(checked >= 3, "only {checked} tools checked");
    }

    /// Every listed tool carries the contract's `annotations` verbatim (contract 0.53.0).
    #[test]
    fn every_listed_tool_advertises_its_contract_annotations() {
        let state = test_state();
        for tool in list(&state)["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let frozen = contract()["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap();
            assert!(tool["annotations"].is_object(), "{name}");
            assert_eq!(tool["annotations"], frozen["annotations"], "{name}");
        }
    }

    /// A node with a `label`, a `description` and a body, in the shape the keyword arm scans.
    ///
    /// `content` carries the description again because that is what a corpus file holds — the
    /// haystack is `label + description + content` and a fixture whose body did not repeat its
    /// own prose would score unlike any real node.
    pub(in super::super) fn node(id: &str, label: &str, description: &str) -> super::super::Node {
        super::super::Node {
            id: id.to_string(),
            class: "concept".to_string(),
            label: label.to_string(),
            description: description.to_string(),
            content: format!("class: concept\nlabel: {label}\ndescription: {description}\n"),
            links: vec![],
            origin: None,
        }
    }

    /// A class filter naming no declared class is refused before anything is searched.
    ///
    /// The bug this closes is not that the answer was empty — it is that the answer was empty
    /// and said nothing was wrong, which reads to a caller as a true negative. Searching first
    /// and diagnosing after would have produced `class-unpopulated`, i.e. a sentence about the
    /// corpus in answer to a typo.
    /// Asking to span a repository with no dependencies is not an error.
    ///
    /// It answers locally and says `local`, which is what `yidam query --across` already does
    /// and is the only reading that stays honest: the request was legal, nothing foreign
    /// exists, and `scope` is where a caller learns the difference. Refusing would make an
    /// agent's willingness to compose depend on whether anyone had run `tonpa install`;
    /// answering `across` would claim a dependency set that is not there.
    #[test]
    fn spanning_a_repository_with_no_dependencies_answers_locally_and_says_so() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "query",
            json!({"query": "concept", "across": true}),
        );

        assert_eq!(
            result["scope"], "local",
            "scope reports what happened, not what was asked"
        );
        assert!(result["rejected"].is_null());
    }

    /// A class file that does not parse is an error naming the file, and a class that
    /// declares no edges is still the "has said nothing" answer. Before #1636 both gave the
    /// second, so a broken ontology read as a silent one.
    #[test]
    fn licensed_edges_refuses_an_unparseable_class_and_answers_a_silent_one() {
        let mut state = test_state();
        let broken = call(&mut state, "licensed_edges", &json!({"class": "broken"}));
        assert_eq!(broken["isError"], true, "{broken}");
        let text = broken["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("`broken.ont.yml` does not parse") && text.contains("malformed-yaml"),
            "{text}"
        );

        let silent = call_ok(&mut state, "licensed_edges", json!({"class": "silent"}));
        assert_eq!(silent["declares_edges"], false);
        let concept = call_ok(&mut state, "licensed_edges", json!({"class": "concept"}));
        assert_eq!(concept["edges"][0]["relationship"], "enables");
    }

    /// RFC-0072 §6: an edge that declares a bound carries it as written, and one that declares
    /// none, or one that is not a string, carries no key at all — the shape it had before.
    #[test]
    fn licensed_edges_carries_a_declared_cardinality_and_omits_an_absent_one() {
        let mut state = test_state();
        state.classes.push((
            "case_report".to_string(),
            crate::corpus::Class::parse(
                "case_report.ont.yml",
                "class: case_report\nedges:\n\
                 \x20 - relationship: reported-in\n    target: region\n    cardinality: one\n\
                 \x20 - relationship: cites\n    target: source\n    direction: out\n\
                 \x20 - relationship: tags\n    target: topic\n    cardinality: [one]\n\
                 \x20 - relationship: about\n    target: topic\n    cardinality: several\n",
            )
            .contract(),
        ));
        let r = call_ok(
            &mut state,
            "licensed_edges",
            json!({"class": "case_report"}),
        );
        assert_eq!(
            r["edges"],
            json!([
                {"relationship": "reported-in", "target": "region", "direction": "",
                 "description": "", "cardinality": "one"},
                {"relationship": "cites", "target": "source", "direction": "out",
                 "description": ""},
                {"relationship": "tags", "target": "topic", "direction": "",
                 "description": ""},
                {"relationship": "about", "target": "topic", "direction": "",
                 "description": "", "cardinality": "several"},
            ])
        );
        let concept = call_ok(&mut state, "licensed_edges", json!({"class": "concept"}));
        assert_eq!(
            concept["edges"],
            json!([{"relationship": "enables", "target": "concept", "direction": "out",
                    "description": ""}]),
            "an edge declaring no bound answers exactly as before"
        );
    }

    /// RFC-0089 §4: an edge declaring `acyclic: true` says so, one naming an acyclic group
    /// carries the name (#2382), and one declaring `false`, a value that is neither, or
    /// nothing carries no key at all.
    #[test]
    fn licensed_edges_carries_a_declared_acyclic_and_omits_every_other_value() {
        let mut state = test_state();
        state.classes.push((
            "unit".to_string(),
            crate::corpus::Class::parse(
                "unit.ont.yml",
                "class: unit\nedges:\n\
                 \x20 - relationship: requires\n    target: unit\n    acyclic: true\n\
                 \x20 - relationship: part-of\n    target: course\n    acyclic: false\n\
                 \x20 - relationship: amends\n    target: unit\n    acyclic: \"true\"\n\
                 \x20 - relationship: cites\n    target: source\n\
                 \x20 - relationship: builds-on\n    target: unit\n    acyclic: prerequisite\n\
                 \x20 - relationship: notes\n    target: memo\n    acyclic: \"\"\n",
            )
            .contract(),
        ));
        let r = call_ok(&mut state, "licensed_edges", json!({"class": "unit"}));
        let acyclic: Vec<_> = r["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.get("acyclic").cloned())
            .collect();
        assert_eq!(
            acyclic,
            [
                Some(json!(true)),
                None,
                None,
                None,
                Some(json!("prerequisite")),
                None
            ],
            "{r:#}"
        );
    }

    #[test]
    fn get_node_returns_content_and_links() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "get_node",
            json!({"id": "concept/knowledge-graph"}),
        );
        assert_eq!(result["label"], "Knowledge graph");
        assert_eq!(result["links"][0]["target"], "concept/traversal");
        assert_eq!(result["links"][0]["relationship"], "enables");
    }

    #[test]
    fn neighbors_walks_both_directions() {
        let mut state = test_state();
        // traversal has no outgoing links, but knowledge-graph points at it
        let result = call_ok(&mut state, "neighbors", json!({"id": "concept/traversal"}));
        let found = result["neighbors"].as_array().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["id"], "concept/knowledge-graph");
        assert_eq!(found[0]["direction"], "in");
    }

    #[test]
    fn open_questions_flags_question_labels() {
        let mut state = test_state();
        let result = call_ok(&mut state, "open_questions", json!({}));
        let qs = result["open_questions"].as_array().unwrap();
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0]["id"], "concept/traversal");
    }

    /// An id `retrieve` hands out has to be usable, or surfacing the node was a worse
    /// affordance than hiding it.
    #[test]
    fn get_node_reads_a_dependency_by_its_qualified_id() {
        let mut state = super::super::tests::test_state();
        let out = call_ok(
            &mut state,
            "get_node",
            json!({"id": "upstream::concept/knowledge-graph"}),
        );
        assert_eq!(out["id"], "upstream::concept/knowledge-graph");
        assert_eq!(out["origin"], "upstream");
        assert_eq!(out["label"], "Knowledge graph (upstream)");
    }

    /// Every spelling `find_node` used to tolerate still resolves, and by the parser.
    ///
    /// The `ends_with` fallback under the primary lookup is what the old code did *instead* of
    /// parsing. It is kept because the loose path shape is served behaviour no case pins, and
    /// #777 is what happens when a narrowing is made quietly. This asserts it is currently
    /// dead: the parser answers every shape, and the fallback catches none of them.
    ///
    /// If the fallback ever starts catching one, that is a spelling the grammar does not cover
    /// and this test names it — which is the point of keeping it rather than deleting it.
    #[test]
    fn the_parser_answers_every_shape_the_fallback_used_to() {
        let state = super::super::tests::test_state();
        for id in [
            "concept/knowledge-graph",
            "concept/knowledge-graph.yml",
            ".yidam/corpus/concept/knowledge-graph.yml",
            ".yidam/corpus/concept/knowledge-graph",
            "  concept/knowledge-graph  ",
            "node/concept/knowledge-graph",
            "yidam://corpus/concept/knowledge-graph",
        ] {
            let node =
                find_node(&state, id).unwrap_or_else(|| panic!("{id:?} resolved to nothing"));
            assert_eq!(node.id, "concept/knowledge-graph", "{id:?}");

            // …and by the parser, not the fallback: the parsed path is the id exactly.
            let reference = yidam_core::uri::parse_reference(id)
                .unwrap_or_else(|| panic!("{id:?} did not parse"));
            assert_eq!(
                reference.path, "concept/knowledge-graph",
                "{id:?} reached the node through the fallback, not the grammar"
            );
        }
    }

    /// The fallback answers with the first node in corpus order whose id the path ends with, as
    /// a scan would, though it looks the endings up (#2685).
    #[test]
    fn a_path_ending_in_two_ids_names_the_first_in_corpus_order() {
        let mut state = super::super::tests::test_state();
        let named = |id: &str| super::super::Node {
            id: id.into(),
            class: String::new(),
            label: String::new(),
            description: String::new(),
            content: String::new(),
            links: vec![],
            origin: None,
        };
        state.nodes = vec![named("b/c"), named("é/b/c"), named("d/e")];
        for path in ["x/é/b/c", "é/b/c", "b/c", "/b/c", "xd/e", "b/c/", ""] {
            let scanned = state.nodes.iter().find(|n| path.ends_with(&n.id));
            assert_eq!(
                state.node_ending(path).map(|n| &n.id),
                scanned.map(|n| &n.id),
                "{path:?}"
            );
        }
    }

    /// A reference naming a corpus never resolves locally, however it is spelled.
    ///
    /// Three call sites asked this question in three different words before one parser
    /// answered it. `yidam://upstream/node/…` is refused here for the same reason
    /// `upstream::…` is, where previously only the second spelling was recognised at all and
    /// the first would have been read as a local id with a very odd name.
    #[test]
    fn a_reference_naming_a_corpus_is_never_local() {
        let state = super::super::tests::test_state();
        for id in [
            "upstream::concept/knowledge-graph",
            "yidam://upstream/node/concept/knowledge-graph",
        ] {
            assert!(find_node(&state, id).is_none(), "{id:?} resolved locally");
            let found = find_any_node(&state, id)
                .unwrap_or_else(|| panic!("{id:?} resolved to nothing at all"));
            assert_eq!(found.origin.as_deref(), Some("upstream"), "{id:?}");
        }
    }

    /// The bare id must keep answering with THIS repository's node, not the dependency's.
    ///
    /// Both corpora hold `concept/knowledge-graph`. If a bare lookup could fall through to a
    /// dependency, installing one would silently change what this repository says about
    /// itself — which is the failure the whole boundary exists to prevent.
    #[test]
    fn a_bare_id_never_resolves_to_a_dependency() {
        let mut state = super::super::tests::test_state();
        let out = call_ok(
            &mut state,
            "get_node",
            json!({"id": "concept/knowledge-graph"}),
        );
        assert_eq!(out["id"], "concept/knowledge-graph");
        assert!(
            out["origin"].is_null(),
            "a bare id must resolve locally: {out:#?}"
        );
        assert_eq!(out["label"], "Knowledge graph");
    }

    /// A bare id that only a dependency holds must not resolve at all.
    ///
    /// This is the assertion that actually pins the boundary. The colliding-id test above
    /// passes even with the rule removed, because the local node happens to be searched
    /// first — ordering rescues it, and a test rescued by ordering pins nothing. A node that
    /// exists *only* upstream has no local candidate to win, so it is reachable exactly when
    /// the boundary is gone.
    #[test]
    fn a_bare_id_holding_only_in_a_dependency_is_not_found() {
        let mut state = super::super::tests::test_state();
        let out = call(
            &mut state,
            "get_node",
            &json!({"id": "concept/only-upstream"}),
        );
        assert_eq!(
            out["isError"], true,
            "a bare id must never reach a dependency, even when nothing local shadows it: \
             {out:#?}"
        );

        // And it IS reachable by its qualified id — otherwise this test would pass by the
        // node simply being absent from the fixture.
        let ok = call_ok(
            &mut state,
            "get_node",
            json!({"id": "upstream::concept/only-upstream"}),
        );
        assert_eq!(ok["label"], "Only upstream");
    }

    /// Traversal does not cross into a dependency, and says so.
    ///
    /// An edge is a claim; this repository has asserted none into a corpus it installed. The
    /// node demonstrably exists, so reporting it as "not found" would be a lie about the
    /// reason.
    #[test]
    fn neighbors_refuses_to_cross_a_corpus_boundary() {
        let mut state = super::super::tests::test_state();
        let out = call(
            &mut state,
            "neighbors",
            &json!({"id": "upstream::concept/knowledge-graph"}),
        );
        let text = out["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(out["isError"], true, "crossing must be refused: {out:#?}");
        assert!(
            text.contains("does not cross"),
            "the refusal must give the reason, not just fail: {text}"
        );
    }

    #[test]
    fn unknown_tool_is_a_tool_error() {
        let mut state = test_state();
        let result = call(&mut state, "bogus", &json!({}));
        assert_eq!(result["isError"], true);
    }

    // ── argument types (#1624) ───────────────────────────────────────────────

    /// `"1"`, `1.0` and `-1` each answered as if `k` were absent, with the default five.
    #[test]
    fn a_wrong_typed_argument_is_refused_by_name() {
        let mut state = test_state();
        for (k, got) in [
            (json!("1"), "\"1\""),
            (json!(1.0), "1.0"),
            (json!(-1), "-1"),
        ] {
            let result = call(&mut state, "retrieve", &json!({"query": "graph", "k": k}));
            assert_eq!(result["isError"], true, "{result}");
            assert_eq!(
                result["content"][0]["text"],
                format!("invalid-argument: k must be a non-negative integer, got {got}")
            );
        }
        let result = call(
            &mut state,
            "retrieve",
            &json!({"query": "graph", "class": 7}),
        );
        assert_eq!(
            result["content"][0]["text"],
            "invalid-argument: class must be a string, got 7"
        );
        let result = call(
            &mut state,
            "retrieve",
            &json!({"query": "graph", "corpora": [1]}),
        );
        assert_eq!(
            result["content"][0]["text"],
            "invalid-argument: corpora must be an array of strings, got an array"
        );
        let result = call(&mut state, "retrieve", &json!(["graph"]));
        assert_eq!(
            result["content"][0]["text"],
            "invalid-argument: the arguments must be an object, got an array"
        );
    }

    /// A standing outside the enum filtered on a string nothing matches and answered with an
    /// empty list (#1690), which reads the same as a corpus with no such claims.
    #[test]
    fn a_standing_outside_the_enum_is_refused_by_name() {
        let mut state = test_state();
        let result = call(&mut state, "claims", &json!({"standing": "verifed"}));
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(
            result["content"][0]["text"],
            "invalid-argument: standing must be one of verified, inference, open, got \"verifed\""
        );
        for standing in ["verified", "inference", "open"] {
            call_ok(&mut state, "claims", json!({"standing": standing}));
        }
        call_ok(&mut state, "claims", json!({"standing": null}));
    }

    /// Absent and null both still take the default, which is what `yidam retrieve` sends.
    #[test]
    fn an_absent_or_null_argument_still_takes_its_default() {
        let mut state = test_state();
        let absent = call_ok(&mut state, "retrieve", json!({"query": "graph"}));
        let null = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "k": null, "class": null, "where": null}),
        );
        assert_eq!(absent["results"], null["results"]);
        assert!(!absent["results"].as_array().unwrap().is_empty());
        call_ok(&mut state, "retrieve", json!({"query": "graph", "k": 2}));
    }

    /// Every argument of every tool the contract carries, sent as the wrong type, is refused
    /// naming it — including the tools `test_state` does not back, which is why this asks the
    /// check rather than the dispatch.
    #[test]
    fn every_declared_argument_refuses_the_wrong_type() {
        let mut checked = 0;
        for tool in contract()["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let Some(properties) = tool["inputSchema"]["properties"].as_object() else {
                continue;
            };
            for (key, schema) in properties {
                let wrong = match schema["type"].as_str().unwrap() {
                    "string" => json!(1),
                    _ => json!("1"),
                };
                let Err(refused) = checked_text(name, &json!({ key.clone(): wrong.clone() }))
                else {
                    panic!("{name}.{key} accepted {wrong}");
                };
                assert!(refused.starts_with(&format!("invalid-argument: {key} must be ")));
                checked += 1;
            }
        }
        assert!(checked > 30, "only {checked} arguments were checked");
    }

    // ── undeclared argument names (#1689) ────────────────────────────────────

    /// A misspelt `k` was read as absent and answered with five results and no error.
    #[test]
    fn an_undeclared_argument_is_refused_by_name() {
        let mut state = test_state();
        let result = call(&mut state, "retrieve", &json!({"query": "graph", "kk": 1}));
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(
            result["content"][0]["text"],
            "invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where"
        );
        assert_eq!(
            checked_text("get_node", &json!({"id": "concept/graph", "node": "x"})),
            Err(
                "invalid-argument: node is not an argument of get_node, which takes id".to_string()
            )
        );
    }

    /// Beside every argument `retrieve` declares, each sent with its right type, the one it
    /// does not is still refused: a well-formed call does not carry a stray name through.
    #[test]
    fn an_undeclared_argument_beside_a_valid_call_is_refused() {
        let valid = json!({
            "query": "graph",
            "k": 2,
            "class": "concept",
            "corpora": [],
            "where": null,
        });
        assert_eq!(checked_text("retrieve", &valid), Ok(()));
        let mut with_stray = valid.clone();
        with_stray["limit"] = json!(2);
        assert_eq!(
            checked_text("retrieve", &with_stray),
            Err("invalid-argument: limit is not an argument of retrieve, which takes class, corpora, k, query, text, where".to_string())
        );
    }

    /// `null` is how a declared argument says *absent*, and is skipped before the type check.
    /// An undeclared name is refused for its name, so a null value does not carry it through.
    #[test]
    fn an_undeclared_argument_sent_as_null_is_refused() {
        assert_eq!(
            checked_text("retrieve", &json!({"query": "graph", "kk": null})),
            Err("invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where".to_string())
        );
        assert_eq!(
            checked_text("retrieve", &json!({"query": "graph", "k": null})),
            Ok(())
        );
    }

    /// A tool that declares nothing takes nothing, and `null` or `{}` is still no arguments.
    #[test]
    fn a_tool_that_declares_no_argument_refuses_any() {
        for name in ["open_questions", "claim_tags", "cycle"] {
            assert_eq!(
                checked_text(name, &json!({"k": 1})),
                Err(format!(
                    "invalid-argument: k is not an argument of {name}, which takes no arguments"
                ))
            );
            assert_eq!(checked_text(name, &json!({})), Ok(()));
            assert_eq!(checked_text(name, &Value::Null), Ok(()));
        }
        let mut state = test_state();
        let result = call(&mut state, "open_questions", &json!({"k": 1}));
        assert_eq!(result["isError"], true, "{result}");
    }

    /// Two undeclared names: the refusal names the first in code-point order, whichever was
    /// sent first, and an undeclared name is refused before a declared one's wrong type.
    #[test]
    fn of_two_undeclared_arguments_the_first_by_name_is_refused() {
        for args in [
            json!({"zz": 1, "kk": 1, "query": "graph"}),
            json!({"kk": 1, "zz": 1, "query": "graph"}),
        ] {
            assert_eq!(
                checked_text("retrieve", &args),
                Err("invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where".to_string())
            );
        }
        assert_eq!(
            checked_text("retrieve", &json!({"k": "20", "kk": 1})),
            Err("invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where".to_string())
        );
    }

    /// Every tool's `inputSchema` closes its argument names, so a client that validates a call
    /// against the schema refuses it before sending it — and the server refuses the same call.
    ///
    /// No argument is itself an object, which is why the check stops at the top level. A tool
    /// that declares one fails here, because `check_arguments` would pass any key inside it.
    #[test]
    fn every_input_schema_refuses_an_undeclared_name() {
        let tools = contract()["tools"].as_array().unwrap();
        assert!(tools.len() > 10, "only {} tools", tools.len());
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let schema = &tool["inputSchema"];
            assert_eq!(
                schema["additionalProperties"],
                json!(false),
                "{name}'s inputSchema does not say additionalProperties: false"
            );
            for (key, property) in schema["properties"].as_object().unwrap() {
                assert_ne!(
                    property["type"], "object",
                    "{name}.{key} is an object, and check_arguments does not look inside one"
                );
                assert_ne!(property["items"]["type"], "object", "{name}.{key}");
            }
            assert_eq!(
                checked_text(name, &json!({"undeclared": 1})),
                Err(format!(
                    "invalid-argument: undeclared is not an argument of {name}, which takes {}",
                    takes(&schema["properties"])
                ))
            );
        }
    }

    // ── check_citation (#357) ────────────────────────────────────────────────

    /// The verdict is read from the corpus this server walked at startup.
    ///
    /// The fixture's `corpus_dir` does not exist, so nothing here can be answered from disk.
    /// That is the assertion: a span judged against the working tree would report this node
    /// missing, and a server whose `check_citation` disagreed with its own `get_node` about
    /// what a node says is worse than one that is merely out of date.
    #[test]
    fn a_citation_is_checked_against_the_corpus_this_server_serves() {
        let mut state = test_state();
        let verdict = call_ok(
            &mut state,
            "check_citation",
            json!({
                "package": "upstream",
                "node": "concept/only-upstream",
                "commit": "abc1234",
                "span": "Exists in the dependency and nowhere else.",
            }),
        );
        assert_eq!(verdict["holds"], true, "{verdict}");
        assert_eq!(verdict["gates"], false);
        assert_eq!(verdict["findings"].as_array().unwrap().len(), 0);
    }

    /// `holds` and `gates` are two questions, and a moved pin is what separates them.
    ///
    /// A caller reading only `gates` writes a citation it was warned about; one reading only
    /// `holds` treats a warning as a refusal. The span still matches here, so nothing but the
    /// pin is under test.
    #[test]
    fn a_moved_pin_does_not_hold_and_does_not_gate() {
        let mut state = test_state();
        let verdict = call_ok(
            &mut state,
            "check_citation",
            json!({
                "package": "upstream",
                "node": "concept/only-upstream",
                "commit": "0000000",
                "span": "Exists in the dependency and nowhere else.",
            }),
        );
        assert_eq!(verdict["holds"], false);
        assert_eq!(verdict["gates"], false, "{verdict}");
        assert_eq!(
            verdict["findings"][0]["check"],
            "external-citation-pin-moved"
        );
        assert_eq!(verdict["findings"][0]["severity"], "warn");
    }

    /// The pin travels back, because it is reachable no other way on this surface.
    ///
    /// It is the value a correct `commit:` must carry. An agent that had to guess it writes
    /// `external-citation-pin-moved` into the corpus on its first try — which is the failure
    /// this tool exists to prevent, reintroduced by the tool itself.
    #[test]
    fn the_installed_set_travels_with_the_verdict() {
        let mut state = test_state();
        let verdict = call_ok(&mut state, "check_citation", json!({"package": "nowhere"}));
        assert_eq!(verdict["dependencies"][0]["package"], "upstream");
        assert_eq!(verdict["dependencies"][0]["pin"], "abc1234");
        assert_eq!(verdict["dependencies"][0]["kind"], "fetched");
    }

    /// A citation that will not hold is a verdict, and only an unaskable question is an error.
    ///
    /// `check_subject`'s rule, for `check_subject`'s reason: a tool that failed harder than
    /// the gate would assert a verdict nobody agreed to. Omitting `node` still leaves a
    /// question — and its answer is the frozen check id the gate would give — so it comes back
    /// as a finding. Omitting `package` leaves nothing to check against, and that is the error.
    #[test]
    fn only_a_call_naming_no_package_is_an_error() {
        let mut state = test_state();
        let answered = call_ok(&mut state, "check_citation", json!({"package": "upstream"}));
        assert_eq!(answered["holds"], false);
        assert_eq!(
            answered["findings"][0]["check"],
            "external-citation-unresolved"
        );

        let refused = call(&mut state, "check_citation", &json!({"node": "concept/x"}));
        assert_eq!(refused["isError"], true);
    }

    /// A server with nothing installed refuses the tool rather than answering it.
    ///
    /// It could answer `external-citation-unresolved` to every citation put to it and be
    /// correct every time — while asserting a fact about a dependency set it does not have.
    /// That is the shape #358 caught one tier over, where a server with no `.ont.yml` reported
    /// `class-unpopulated`; the repair there was to decline the tool, and it is the repair
    /// here.
    #[test]
    fn a_server_with_no_dependencies_declines_rather_than_reporting_them_all_unresolved() {
        let mut state = test_state();
        state.dependencies.clear();
        assert_eq!(capabilities(&state)["dependencies"], false);

        let listed = list(&state);
        assert!(
            !listed["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == "check_citation"),
            "an unbacked tool must not be listed: {listed}"
        );

        let result = call(
            &mut state,
            "check_citation",
            &json!({"package": "upstream"}),
        );
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(result["isError"], true);
        assert!(text.starts_with("capability-not-supported"), "{text}");
    }

    /// The check ids the contract freezes are the ones the gate actually reports.
    ///
    /// Both halves of this tool's promise are strings — the id in `citations` and the id in
    /// `tools.json`'s notes — and nothing else compares them. Renaming a check in the gate
    /// would leave a conforming server answering an id no document names, and a client
    /// branching on the frozen one would silently stop matching.
    #[test]
    fn the_contract_names_the_check_ids_the_gate_reports() {
        use crate::cmd::lint::citations;

        let contract = contract();
        let notes = contract["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "check_citation")
            .and_then(|t| t["response"]["notes"].as_str())
            .expect("check_citation documents its response");

        for id in [
            citations::UNRESOLVED.id,
            citations::SPAN_DRIFT.id,
            citations::PIN_MOVED.id,
            citations::UNPINNED.id,
        ] {
            assert!(
                notes.contains(id),
                "the contract does not name `{id}` — a client branching on the id this \
                 server answers with has nothing frozen to branch on"
            );
        }
    }

    /// The marker the `query` rejection enumeration is read out of.
    ///
    /// Reading a set out of a prose paragraph is not the shape a contract check wants, and
    /// it is the shape this contract has: the enumeration lives in `notes` because that is
    /// where an SDK author meets it, and restating it in a structured field beside the
    /// sentence would be a second freeze of the same list — the failure `tools.json`'s own
    /// description names. So the sentence is load-bearing rather than decorative, and this
    /// marker is the part of it that may not be reworded without moving this constant.
    const FROZEN_CODES: &str = "the codes are the contract's own (";

    /// The same, for `diagnostics[].code` — a distinct clause, because both live in one
    /// `notes` string and a marker that is a substring of the other would read whichever
    /// came first.
    const FROZEN_DIAGNOSTIC_CODES: &str = "the diagnostic codes are frozen too (";

    /// And for `diagnostics[].level`, whose two values are as much a closed set as the codes.
    const FROZEN_LEVELS: &str = "The level is one of (";

    /// A frozen set `tools.json` states in prose, read out of one tool's notes.
    ///
    /// The marker must occur **exactly once**. Reading the first of several would silently
    /// compare the wrong list, which is a gate that passes for the wrong reason — the failure
    /// this whole family exists to prevent, arriving through the gate itself.
    fn frozen_set(contract: &Value, tool: &str, marker: &str) -> BTreeSet<String> {
        let notes = contract["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == tool)
            .and_then(|t| t["response"]["notes"].as_str())
            .unwrap_or_else(|| panic!("{tool} documents its response"));
        let found: Vec<usize> = notes.match_indices(marker).map(|(i, _)| i).collect();
        assert_eq!(
            found.len(),
            1,
            "`{tool}`'s notes contain `{marker}` {} times. That clause is the only \
             machine-readable copy of the set it introduces: reword it and nothing compares \
             the contract to the server again, state it twice and this reads whichever came \
             first.",
            found.len()
        );
        let open = found[0] + marker.len();
        let close = notes[open..]
            .find(')')
            .expect("the frozen enumeration closes its parenthesis")
            + open;
        notes[open..close]
            .split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    /// The names in a roster, as the strings the wire carries.
    fn wire(roster: impl IntoIterator<Item = impl ToString>) -> BTreeSet<String> {
        roster.into_iter().map(|c| c.to_string()).collect()
    }

    /// Both directions of one frozen set, with the two failures named apart.
    fn assert_agrees(what: &str, frozen: &BTreeSet<String>, emitted: &BTreeSet<String>) {
        let unfrozen: Vec<&String> = emitted.difference(frozen).collect();
        assert!(
            unfrozen.is_empty(),
            "the server answers with {unfrozen:?} and the contract freezes no such {what} — a \
             client branching on it reaches its `else` arm on something this server considers \
             routine"
        );
        let unemitted: Vec<&String> = frozen.difference(emitted).collect();
        assert!(
            unemitted.is_empty(),
            "the contract freezes the {what} {unemitted:?} and nothing carries it — a client \
             that implemented the list as written has a branch that is never taken"
        );
    }

    /// The rejection codes the contract freezes are the ones `query` answers with.
    ///
    /// Read in both directions, because the two failures are different and both are silent.
    /// A code the server emits and the contract does not freeze arrives at a client that was
    /// told to branch on `rejected.code` and has no arm for it, so a typo'd property name
    /// comes back as an unclassified failure to the exact caller the code set exists to
    /// serve. A name the contract freezes and no server emits is worse the other way: it is
    /// a branch a client wrote, that compiles, that is never taken, and that nothing can
    /// distinguish from a case that has not come up yet.
    ///
    /// This went unnoticed for nine contract versions because three of the frozen names were
    /// borrowed from lint's vocabulary — `unknown-property`, `unlicensed-edge` and
    /// `edge-target-class` are check ids, and two of the three are one word away from a code
    /// `query` really answers with.
    #[test]
    fn the_contract_freezes_the_rejection_codes_query_answers_with() {
        use crate::cmd::query::check::code;

        assert_agrees(
            "rejection code",
            &frozen_set(contract(), "query", FROZEN_CODES),
            &wire(code::SURFACED.iter().copied()),
        );
    }

    /// The same, for the tool that answers the one code `query` cannot (#1225).
    ///
    /// Read out of `paths`' own notes, with the clause `query`'s uses, so the two tools freeze
    /// two sets and neither carries the other's names.
    #[test]
    fn the_contract_freezes_the_rejection_codes_paths_answers_with() {
        use crate::cmd::query::check::code;

        assert_agrees(
            "rejection code",
            &frozen_set(contract(), "paths", FROZEN_CODES),
            &wire(code::PATHS_SURFACED.iter().copied()),
        );
    }

    /// No code is frozen for both tools.
    ///
    /// The repair for a failing comparison is to add the missing name to the other side, and
    /// the obvious other side for `unknown-node` is `query`'s roster, which is the one #1225's
    /// issue text named. `query` takes no node id, so the name would be a branch every client
    /// writes and no `query` call reaches.
    #[test]
    fn a_code_is_frozen_only_for_the_tool_that_answers_it() {
        use crate::cmd::query::check::code;

        let both: Vec<_> = code::PATHS_SURFACED
            .iter()
            .filter(|c| code::SURFACED.contains(c))
            .collect();
        assert!(
            both.is_empty(),
            "{both:?} is frozen for `query` and for `paths`, and only one of them can answer it"
        );
    }

    /// A node that does not resolve is an answer, not a tool error.
    ///
    /// The fixture's graph is empty, so every id is unknown; what this holds is the envelope.
    /// What `paths` finds on a real corpus is in the contract's `cases/paths/`.
    #[test]
    fn an_unknown_node_is_rejected_in_the_payload() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "paths",
            json!({"from": "concept/knowledge-graph", "to": "concept/traversal"}),
        );
        assert_eq!(result["kind"], "paths");
        assert_eq!(result["rejected"]["code"], "unknown-node");
        assert_eq!(result["max_hops"], 4, "the CLI's default bound");

        let missing = call(&mut state, "paths", &json!({"from": "concept/traversal"}));
        assert_eq!(
            missing["isError"], true,
            "a call missing `to` could not run at all, which is what `isError` is for"
        );
    }

    /// The same, for the vocabulary the 0.15.0 freeze did not look at.
    ///
    /// `diagnostics[].code` had the shape `rejected.code` had and less protection: no
    /// enumeration to diverge from, so nothing could be compared and nothing could go red.
    /// Three of the five codes were named in no document at all, and each arrived in a
    /// feature PR that changed no contract — which is how three lint check ids got into the
    /// rejection list and stayed for nine versions.
    ///
    /// `Diagnostic::code`'s own doc said *from a closed set, so a client can branch without
    /// matching prose* the whole time. This is the sentence becoming true.
    #[test]
    fn the_contract_freezes_the_diagnostic_codes_query_answers_with() {
        use crate::cmd::query::check::diagnostic_code;

        assert_agrees(
            "diagnostic code",
            &frozen_set(contract(), "query", FROZEN_DIAGNOSTIC_CODES),
            &wire(diagnostic_code::SURFACED.iter().copied()),
        );
    }

    /// Two levels, and the contract names both.
    ///
    /// RFC-0018 says an error is not a diagnostic — it is the rejection — and until this the
    /// contract stated the `{level, step, code, message}` shape without saying what `level`
    /// may hold. A server emitting `error` there tells a client a query was refused on the
    /// field that exists to say it ran.
    #[test]
    fn the_contract_freezes_the_diagnostic_levels() {
        use crate::cmd::query::check::level;

        assert_agrees(
            "diagnostic level",
            &frozen_set(contract(), "query", FROZEN_LEVELS),
            &wire(level::FROZEN.iter().copied()),
        );
    }

    /// A revision-only code is not frozen, and the contract must not name one.
    ///
    /// `anchor-at-revision` and `history-unreadable` answer `--at` and `--between`, and the
    /// MCP surface supplies neither — the contract's `at` is null for a server answering
    /// about its loaded corpus. Freezing them would put two more never-taken branches in a
    /// client's `match`, which is the half of this that is hardest to notice.
    ///
    /// **Not implied by the test above.** That one asserts the two lists agree, and would
    /// stay green if a revision-only code were added to `SURFACED` and to the contract
    /// together — which is the shape the mistake actually takes, because the repair for a
    /// failing comparison is to add the missing name to the other side. This says which side
    /// that repair is wrong on.
    #[test]
    fn the_contract_does_not_freeze_a_code_only_the_cli_can_answer() {
        use crate::cmd::query::check::{code, diagnostic_code};

        let rejections = frozen_set(contract(), "query", FROZEN_CODES);
        for cli_only in [code::ANCHOR_AT_REVISION, code::HISTORY_UNREADABLE] {
            assert!(
                !rejections.contains(&cli_only.to_string()),
                "the contract freezes `{cli_only}`, which is reachable only through `--at` or \
                 `--between` — no MCP call can supply either, so the code is a branch no \
                 client will ever take"
            );
        }
        // `ontology-moved` says the vocabulary moved *between the revision asked about and
        // HEAD*, and no MCP call names a revision. Same argument, one field over.
        let diagnostics = frozen_set(contract(), "query", FROZEN_DIAGNOSTIC_CODES);
        assert!(
            !diagnostics.contains(&diagnostic_code::ONTOLOGY_MOVED.to_string()),
            "the contract freezes `{}`, which only a `--at` or `--between` run can produce",
            diagnostic_code::ONTOLOGY_MOVED
        );
    }

    // ── other names (contract 0.45.0, RFC-0076 §5) ────────────────────────────

    /// The test state with names to resolve: `concept` goes by `Notion` and, formerly, `idea`;
    /// `silent` goes by `quiet` and `IDEA`, so `idea` names two classes. The knowledge graph
    /// node goes by `KG` and, formerly, `semantic network`.
    /// #2455: each refusal that was free text now begins with a code the contract's
    /// `refusals` map freezes, and the code is the one its kind of mistake names.
    #[test]
    fn each_refusal_that_was_free_text_begins_with_its_code() {
        let mut aliased = aliased_state();
        let cases = [
            (refusal("no_such_tool", json!({})), "unknown-tool"),
            (
                refusal(
                    "neighbors",
                    json!({"id": "upstream::concept/knowledge-graph"}),
                ),
                "crosses-corpus",
            ),
            (
                refusal("licensed_edges", json!({"class": "nope"})),
                "unknown-class",
            ),
            (
                refusal("licensed_edges", json!({"class": "broken"})),
                "class-unreadable",
            ),
            (
                call(&mut aliased, "licensed_edges", &json!({"class": "idea"}))["content"][0]
                    ["text"]
                    .as_str()
                    .unwrap()
                    .to_string(),
                "unknown-class",
            ),
        ];
        for (text, code) in cases {
            assert!(text.starts_with(&format!("{code}: ")), "{text}");
        }
        assert_eq!(
            internal("a report that would not serialise").to_string(),
            "internal-error: a report that would not serialise"
        );
    }

    pub(in super::super) fn aliased_state() -> ServerState {
        let mut state = test_state();
        state.ontology = vec![
            crate::corpus::Class::parse(
                "concept.ont.yml",
                "class: concept\naliases: [Notion, {name: idea, kind: former}]\nedges:\n  - relationship: enables\n    target: concept\n    direction: out\n",
            ),
            crate::corpus::Class::parse("silent.ont.yml", "class: silent\naliases: [quiet, IDEA]\n"),
            crate::corpus::Class::parse("broken.ont.yml", "label: \"unclosed\n"),
        ];
        state.classes = state
            .ontology
            .iter()
            .map(|c| (c.name.clone(), c.contract()))
            .collect();
        state.nodes[0].content = "class: concept\nlabel: Knowledge graph\naliases:\n  - KG\n  - {name: semantic network, kind: former}\n  - Knowledge graph\n".into();
        state
    }

    #[test]
    fn get_node_serves_the_aliases_the_lint_keeps() {
        let mut state = aliased_state();
        let node = call_ok(
            &mut state,
            "get_node",
            json!({"id": "concept/knowledge-graph"}),
        );
        // The entry equal to the label is a finding, not a name, and is not served.
        assert_eq!(
            node["aliases"],
            json!([{"name": "KG"}, {"name": "semantic network", "kind": "former"}])
        );
        let bare = call_ok(&mut state, "get_node", json!({"id": "concept/traversal"}));
        assert_eq!(bare["aliases"], json!([]));
    }

    #[test]
    fn get_node_serves_a_class_alias_property() {
        let mut state = aliased_state();
        state.ontology[0] = crate::corpus::Class::parse(
            "concept.ont.yml",
            "class: concept\nalias_properties: [ticker]\nproperties:\n  - {name: ticker, type: string, description: d}\n",
        );
        state.nodes[1].content =
            "class: concept\nlabel: \"? Traversal strategy\"\nproperties:\n  ticker: TRV\n".into();
        let node = call_ok(&mut state, "get_node", json!({"id": "concept/traversal"}));
        assert_eq!(node["aliases"], json!([{"name": "TRV"}]));
    }

    #[test]
    fn list_nodes_and_claims_resolve_a_class_alias() {
        let mut state = aliased_state();
        let listed = call_ok(&mut state, "list_nodes", json!({"class": "NOTION"}));
        assert_eq!(listed["nodes"].as_array().unwrap().len(), 2, "{listed}");
        assert_eq!(listed["class_resolved_from"], "NOTION");
        let by_name = call_ok(&mut state, "list_nodes", json!({"class": "concept"}));
        assert!(by_name["class_resolved_from"].is_null());

        let claims = call_ok(&mut state, "claims", json!({"class": "notion"}));
        assert_eq!(claims["class_resolved_from"], "notion");
        let by_name = call_ok(&mut state, "claims", json!({"class": "concept"}));
        assert_eq!(claims["claims"], by_name["claims"]);
        assert!(by_name["class_resolved_from"].is_null());
    }

    /// #2449: a page of `limit` from `offset`, with the count before either and where the next
    /// page starts. `test_state` holds two concept nodes.
    #[test]
    fn list_nodes_pages_and_counts_what_it_did_not_return() {
        let mut state = test_state();
        let first = call_ok(&mut state, "list_nodes", json!({"limit": 1}));
        assert_eq!(first["nodes"].as_array().unwrap().len(), 1, "{first}");
        assert_eq!(
            (&first["returned"], &first["total"], &first["next_offset"]),
            (&json!(1), &json!(2), &json!(1)),
            "{first}"
        );
        let rest = call_ok(&mut state, "list_nodes", json!({"limit": 1, "offset": 1}));
        assert!(rest["next_offset"].is_null(), "the last page: {rest}");
        assert_ne!(first["nodes"][0]["id"], rest["nodes"][0]["id"]);

        let every = call_ok(&mut state, "list_nodes", json!({}));
        let ids = |v: &Value| {
            v["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n["id"].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(&every),
            [ids(&first), ids(&rest)].concat(),
            "pages in corpus order"
        );

        let past = call_ok(&mut state, "list_nodes", json!({"offset": 9}));
        assert_eq!((&past["returned"], &past["total"]), (&json!(0), &json!(2)));
        assert!(past["next_offset"].is_null(), "{past}");
        let count = call_ok(&mut state, "list_nodes", json!({"limit": 0}));
        assert_eq!(
            (&count["returned"], &count["next_offset"]),
            (&json!(0), &json!(0)),
            "{count}"
        );
    }

    /// #2449: a description is its first paragraph, folded to one line, unless the caller asks
    /// for the whole of it.
    #[test]
    fn list_nodes_cuts_a_description_to_its_first_paragraph() {
        let mut state = test_state();
        let whole = "A graph of knowledge\n  nodes and edges. [verified]\n\nA second paragraph.\n";
        state.nodes[0].description = whole.to_string();
        let id = state.nodes[0].id.clone();
        let of = |v: &Value| {
            v["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["id"] == id.as_str())
                .unwrap()["description"]
                .clone()
        };
        let cut = call_ok(&mut state, "list_nodes", json!({}));
        assert_eq!(of(&cut), "A graph of knowledge nodes and edges. [verified]");
        let asked = call_ok(&mut state, "list_nodes", json!({"descriptions": "whole"}));
        assert_eq!(of(&asked), whole);
        let refused = call(&mut state, "list_nodes", &json!({"descriptions": "all"}));
        assert_eq!(refused["isError"], true, "the enum holds: {refused}");
    }

    #[test]
    fn licensed_edges_resolves_an_alias_and_lists_the_class_aliases() {
        let mut state = aliased_state();
        let edges = call_ok(&mut state, "licensed_edges", json!({"class": "notion"}));
        assert_eq!(edges["class"], "concept");
        assert_eq!(edges["class_resolved_from"], "notion");
        assert_eq!(
            edges["aliases"],
            json!([{"name": "Notion"}, {"name": "idea", "kind": "former"}]),
            "`idea` collides with `silent`'s, but a collision is a finding about the pair, \
             and each class still declares it"
        );
        let by_name = call_ok(&mut state, "licensed_edges", json!({"class": "concept"}));
        assert!(by_name["class_resolved_from"].is_null());

        let shared = call(&mut state, "licensed_edges", &json!({"class": "idea"}));
        assert_eq!(shared["isError"], true, "{shared}");
    }
}
